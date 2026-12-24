"use strict";
/*
 * Universal Download Manager - background entry point.
 *
 * Chrome MV3 loads this as the service worker (integration.js is pulled in
 * via importScripts); Firefox MV3 loads integration.js then this file as
 * background scripts. All contract logic lives in integration.js; this file
 * only wires browser APIs to it.
 */

if (typeof importScripts === "function") {
  try {
    importScripts("integration.js");
    importScripts("menus.js");
    importScripts("capture_rules.js");
    importScripts("capture.js");
    importScripts("media.js");
    importScripts("theme.js");
  } catch {
    /* Firefox script-list loading already provided UdmIntegration. */
  }
}

const H = globalThis.UdmIntegration;
// Firefox is the only browser whose `browser` global implements
// runtime.getBrowserInfo; current Chrome also exposes a `browser`
// global, so its mere presence does not identify Firefox. Picking the
// wrong host name here makes every integration fail with "host not found".
const IS_FIREFOX =
  !!globalThis.browser &&
  !!globalThis.browser.runtime &&
  typeof globalThis.browser.runtime.getBrowserInfo === "function";
const api = IS_FIREFOX ? globalThis.browser : globalThis.chrome || globalThis.browser;
const HOST_NAME = IS_FIREFOX ? H.HOST_NAMES.firefox : H.HOST_NAMES.chrome;

const SETTINGS_KEY = "udmSettings";
const LOG_KEY = "udmIntegrationLog";
const PENDING_KEY = "udmIntegrationPending";
const LOG_CAP = 20;

async function getSettings() {
  const got = await api.storage.local.get(SETTINGS_KEY);
  const s = got[SETTINGS_KEY] || {};
  return {
    enabled: s.enabled !== false, // auto-capture when the extension is enabled (product contract)
    exclusions: Array.isArray(s.exclusions) ? s.exclusions : [],
    hideShelf: s.hideShelf !== false, // suppress the browser shelf while capture is on (U2 default)
    mediaButton: s.mediaButton !== false, // the download button on videos
    mediaOff: Array.isArray(s.mediaOff) ? s.mediaOff : [], // sites without that button
  };
}

// Chrome-only: keep the downloads shelf from flashing under the integration
// dialog. setUiOptions is the current API; setShelfEnabled is the older
// one. Firefox has neither and needs nothing - its shelf is already
// suppressed by cancel-first timing. Every branch is feature-detected so
// a browser (or test fake) without the surface is a silent no-op.
function applyShelfPreference(settings) {
  const hide = settings.enabled && settings.hideShelf;
  const d = api.downloads;
  if (typeof d.setUiOptions === "function") {
    return invoke(d.setUiOptions, d, [{ enabled: !hide }]).catch(() => {});
  }
  if (typeof d.setShelfEnabled === "function") {
    return invoke(d.setShelfEnabled, d, [!hide]).catch(() => {});
  }
  return Promise.resolve();
}

// Log writes share one chain so a migration and a new attention row cannot
// clobber each other. This chain is not the pending-journal chain: the
// pending map's semantics stay on `storageChain`.
let logChain = Promise.resolve();
function mutateLog(mutator) {
  const run = logChain.then(async () => {
    const got = await api.storage.local.get(LOG_KEY);
    const stored = got && Object.prototype.hasOwnProperty.call(got, LOG_KEY) ? got[LOG_KEY] : undefined;
    await mutator(stored);
  });
  logChain = run.then(
    () => {},
    () => {},
  );
  return run;
}

// Drop handed-off rows already in storage. The key stays, including when
// the cleaned value is an empty array. A missing or non-array value is
// left alone.
function migrateStoredLog() {
  return mutateLog(async (stored) => {
    const migrated = H.migrateIntegrationLog(stored);
    if (!migrated || !Array.isArray(stored) || migrated.length === stored.length) return;
    await api.storage.local.set({ [LOG_KEY]: migrated });
  });
}

// U5: the attention log surfaces on the toolbar icon. Guarded so a fake
// or a browser without the action namespace is a silent no-op; the badge
// only reflects the log, never a modal or an error code.
function setAttentionBadge(count) {
  if (!api.action || typeof api.action.setBadgeText !== "function") return;
  try {
    const r = api.action.setBadgeText({ text: count > 0 ? String(count) : "" });
    if (r && typeof r.catch === "function") r.catch(() => {});
  } catch {
    /* a badge failure must never break log recording */
  }
}

async function record(entry) {
  return mutateLog(async (stored) => {
    const migrated = H.migrateIntegrationLog(stored);
    const hadArray = Array.isArray(stored);
    // Success presentation is not stored. An existing array that still
    // contains those rows is cleaned in place; the key is not removed.
    if (!entry || H.isSuccessLogStatus(entry.status)) {
      if (hadArray && migrated && migrated.length !== stored.length) {
        await api.storage.local.set({ [LOG_KEY]: migrated });
      }
      return;
    }
    const base = migrated ? migrated.slice() : [];
    base.unshift(entry);
    const next = base.slice(0, LOG_CAP);
    await api.storage.local.set({ [LOG_KEY]: next });
    setAttentionBadge(next.length);
  });
}

// Pending integrations, keyed by the extension's own transaction id. One
// chain so two downloads cannot clobber each other's record.
let storageChain = Promise.resolve();
function mutatePending(mutator) {
  const run = storageChain.then(async () => {
    const got = await api.storage.local.get(PENDING_KEY);
    const current = got && got[PENDING_KEY];
    const all =
      current && typeof current === "object" && !Array.isArray(current) ? Object.assign({}, current) : {};
    mutator(all);
    await api.storage.local.set({ [PENDING_KEY]: all });
  });
  storageChain = run.then(
    () => {},
    () => {},
  );
  return run;
}

function persistPending(rec) {
  return mutatePending((all) => {
    all[rec.tx] = rec;
  });
}

function clearPending(tx) {
  return mutatePending((all) => {
    delete all[tx];
  });
}

async function loadPending() {
  const got = await api.storage.local.get(PENDING_KEY);
  const all = got && got[PENDING_KEY];
  if (!all || typeof all !== "object" || Array.isArray(all)) return [];
  return Object.values(all).filter((rec) => rec && typeof rec.tx === "string" && rec.intent);
}

/** Call a chrome.* API that may be callback- or promise-style. */
function invoke(fn, thisArg, args) {
  return new Promise((resolve, reject) => {
    try {
      const r = fn.apply(thisArg, [
        ...args,
        (value) => {
          const err = api.runtime.lastError;
          if (err) reject(new Error(err.message || String(err)));
          else resolve(value);
        },
      ]);
      if (r && typeof r.then === "function") r.then(resolve, reject);
    } catch (e) {
      reject(e);
    }
  });
}

// Downloads this layer re-issued after a cancelled integration attempt
// (see integration.js): their onCreated must not start a second integration.
// Keyed by URL - the new download's id is not known before its
// onCreated can fire - consumed on first sight and expired after two
// minutes. A wrongly skipped item is harmless: skipping only means
// the browser keeps that download, which is the fallback outcome.
// Re-issue itself runs only for a download with no pending record, or
// for a pending record still at stage cancelled whose prepare answered
// unavailable. A prepared (or later) record is reconciled by query.
const reissuedAt = new Map();
const REISSUE_WINDOW_MS = 120000;
// Gecko URLs already decisively left (or suppressed as a re-issue) at
// onHeadersReceived so downloads.onCreated does not re-offer them.
const geckoHeadersDecided = new Map();
const GECKO_DECIDED_WINDOW_MS = 15000;

// sent.html metadata is deliberately small: transaction id, display name,
// host, and last outcome. Captured cookies/headers/bodies never enter this
// map. storage.session is the persistence layer where the browser has one;
// memory remains the fallback for test fakes and older Firefox.
const CAPTURE_CASES_KEY = "udmCaptureCases";
const captureCasesMemory = new Map();
const takenOffers = new Map();
const returnStarted = new Set();
let captureCasesChain = Promise.resolve();

function hostOf(url) {
  try {
    return new URL(url).host;
  } catch {
    return "";
  }
}

function filenameFromUrl(url) {
  try {
    const name = new URL(url).pathname.split("/").filter(Boolean).pop() || "";
    return decodeURIComponent(name);
  } catch {
    return "";
  }
}

function captureCaseFromOffer(offer) {
  const url = (offer.request && (offer.request.final_url || offer.request.url)) || "";
  return {
    tx: offer.tx,
    filename: (offer.hints && offer.hints.filename) || filenameFromUrl(url),
    host: hostOf(url),
    status: "prepared",
    at: Date.now(),
  };
}

function mutateCaptureCases(mutator) {
  const run = captureCasesChain.then(async () => {
    if (!api.storage || !api.storage.session) return;
    const got = await api.storage.session.get(CAPTURE_CASES_KEY);
    const cases = got && got[CAPTURE_CASES_KEY] && typeof got[CAPTURE_CASES_KEY] === "object"
      ? Object.assign({}, got[CAPTURE_CASES_KEY])
      : {};
    mutator(cases);
    const keys = Object.keys(cases).sort((a, b) => (cases[a].at || 0) - (cases[b].at || 0));
    while (keys.length > 50) delete cases[keys.shift()];
    await api.storage.session.set({ [CAPTURE_CASES_KEY]: cases });
  });
  captureCasesChain = run.then(
    () => {},
    () => {},
  );
  return run.catch(() => {});
}

function pruneCaptureCaseMemory() {
  while (captureCasesMemory.size > 50) captureCasesMemory.delete(captureCasesMemory.keys().next().value);
}

function rememberCaptureCase(offer) {
  const row = captureCaseFromOffer(offer);
  captureCasesMemory.set(row.tx, row);
  pruneCaptureCaseMemory();
  return mutateCaptureCases((cases) => {
    cases[row.tx] = row;
  });
}

async function readCaptureCase(tx) {
  let row = captureCasesMemory.get(tx) || null;
  if (api.storage && api.storage.session) {
    try {
      const got = await api.storage.session.get(CAPTURE_CASES_KEY);
      const stored = got && got[CAPTURE_CASES_KEY] && got[CAPTURE_CASES_KEY][tx];
      if (stored) row = Object.assign({}, stored, row || {});
    } catch {
      /* memory remains authoritative for this worker */
    }
  }
  return row;
}

function updateCaptureCase(tx, patch) {
  const current = captureCasesMemory.get(tx) || { tx, at: Date.now() };
  const row = Object.assign({}, current, patch, { tx });
  captureCasesMemory.set(tx, row);
  pruneCaptureCaseMemory();
  return mutateCaptureCases((cases) => {
    cases[tx] = Object.assign({}, cases[tx] || {}, row);
  });
}

const BLANK_TAB_URLS = new Set([
  "",
  "about:blank",
  "about:newtab",
  "chrome://newtab/",
  "chrome://new-tab-page/",
  "edge://newtab/",
]);

function blankDocument(tab) {
  // `url` is absent (undefined) without the tabs permission or a matching
  // host permission, but explicitly "" once a permitted tab has not yet
  // committed. Treat only the explicit value as blank; never infer safety
  // from a missing privileged field.
  if (!tab || typeof tab.url !== "string") return false;
  const url = tab.url || (typeof tab.pendingUrl === "string" ? tab.pendingUrl : "");
  return BLANK_TAB_URLS.has(url);
}

// D7/A30: a download typed into a new tab leaves that tab without a
// committed document. After the take is released, bounce only such a tab
// to the extension-owned status page; a real page is never navigated away.
function bounceTakenTab(offer) {
  const tabId = offer && offer.source && offer.source.tab_id;
  if (typeof tabId !== "number" || !api.tabs || !api.runtime || typeof api.runtime.getURL !== "function") return;
  invoke(api.tabs.get, api.tabs, [tabId])
    .then((tab) => {
      if (!blankDocument(tab)) return null;
      return invoke(api.tabs.update, api.tabs, [tabId, { url: api.runtime.getURL("sent.html#" + encodeURIComponent(offer.tx)) }]);
    })
    .catch(() => {});
}

function reissueReturned(tx) {
  if (returnStarted.has(tx)) return Promise.resolve(false);
  const offer = takenOffers.get(tx);
  if (!offer) return Promise.resolve(false);
  const options = CAP.reissueDownloadOptions(offer);
  if (!options.url) return Promise.resolve(false);
  returnStarted.add(tx);
  return fx.download(options).then(
    () => true,
    () => {
      // A failed browser re-issue may be retried by the explicit sent.html
      // action; a successful re-issue is never duplicated.
      returnStarted.delete(tx);
      return false;
    },
  );
}

function noteTaken(tx, offer) {
  takenOffers.set(tx, offer);
  if (takenOffers.size > 100) takenOffers.delete(takenOffers.keys().next().value);
  rememberCaptureCase(offer);
  bounceTakenTab(offer);
  followTaken(tx, offer);
}

// Transactions whose flow is in this worker right now. A service-worker
// restart begins empty, which is what makes startup reload the journal.
const inFlightTx = new Set();
let resumeTimer = null;

const fx = {
  async cancel(id) {
    // A resolved cancel request is not yet a confirmation: verify the
    // resulting state. "interrupted" (or the item being gone) confirms;
    // "complete" means the browser copy finished and owns the file.
    // Chrome applies a cancel asynchronously - the state can still read
    // "in_progress" for a few hundred ms after the request resolves
    // (field case 2026-11-16: a single immediate check raced that
    // transition and Chrome integrations aborted as unconfirmed), so poll
    // for the transition before giving up. A restart can also observe
    // an item that was already erased: the cancel request throws, and
    // an empty search is still confirmation, not a reason to skip prepare.
    let requested = false;
    try {
      await invoke(api.downloads.cancel, api.downloads, [id]);
      requested = true;
    } catch {
      requested = false;
    }
    for (let waited = 0; ; waited += 100) {
      try {
        const items = await invoke(api.downloads.search, api.downloads, [{ id }]);
        if (!items || items.length === 0) return true;
        if (items[0].state === "interrupted") return true;
        if (items[0].state === "complete") return false;
      } catch {
        return false;
      }
      if (!requested || waited >= 2000) return false;
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
  },
  erase(id) {
    return invoke(api.downloads.erase, api.downloads, [{ id }]).then(
      () => {},
      () => {},
    );
  },
  download(urlOrOptions) {
    const options = typeof urlOrOptions === "string" ? { url: urlOrOptions } : Object.assign({}, urlOrOptions);
    const url = options.url;
    const now = Date.now();
    for (const [u, at] of reissuedAt) {
      if (now - at >= REISSUE_WINDOW_MS) reissuedAt.delete(u);
    }
    reissuedAt.set(url, now);
    return invoke(api.downloads.download, api.downloads, [options]).then(
      (id) => id,
      (e) => {
        reissuedAt.delete(url);
        throw e;
      },
    );
  },
  record,
  persist: persistPending,
  clearPending,
  claimTx(tx) {
    if (inFlightTx.has(tx)) return false;
    inFlightTx.add(tx);
    return true;
  },
  releaseTx(tx) {
    inFlightTx.delete(tx);
  },
  notifyPending() {
    scheduleResume();
  },
};

function scheduleResume() {
  if (resumeTimer !== null) return;
  // The dropped port (or a lost reply) is not itself an outcome. Ask
  // again once the next connection can be opened.
  resumeTimer = setTimeout(() => {
    resumeTimer = null;
    resumePending();
  }, H.POLL_MS);
}

function resumePending() {
  loadPending()
    .then((records) => {
      for (const rec of records) flow.resume(rec);
    })
    .catch(() => {});
}

// Our own manifest version, reported to the coordinator so the app can
// detect a stale extension after an update. Guarded: the test fake has no
// getManifest, and a build without a version simply does not report.
const EXT_VERSION =
  api.runtime && typeof api.runtime.getManifest === "function"
    ? (api.runtime.getManifest() || {}).version
    : undefined;

const client = H.createIntegrationClient(
  () => {
    try {
      return api.runtime.connectNative(HOST_NAME);
    } catch {
      return null;
    }
  },
  { onDisconnect: scheduleResume, extVersion: EXT_VERSION },
);
const flow = H.createIntegrationFlow(client, fx);

// Report once at startup so a freshly installed extension pairs its version
// even before the first download integration. The reply is ignored: an older
// coordinator answers unknown-op, a missing host answers unavailable.
if (EXT_VERSION) client.hello();

// Guarded: the Firefox test model loads only integration.js + background.js,
// so UdmMenus may be absent; the real Firefox script list provides it.
if (globalThis.UdmMenus) globalThis.UdmMenus.init(api, H);

// ---------------------------------------------------------------------
// 0.7.0 capture (wire v2, design D2/D6). Active only when capture.js is
// loaded, the app's hello lists the `offer` capability and this browser
// has a hold point; otherwise everything below is inert and the v1
// onCreated flow runs unchanged (A2). Verdict before ownership: a hold
// that gets anything but `take` gives the download back untouched.
// ---------------------------------------------------------------------
const CAP = globalThis.UdmCapture;
const CAP_RULES = globalThis.UdmCaptureRules;
const CAPTURE_ENGINE = IS_FIREFOX ? "gecko" : "chromium";
const captureCache = CAP ? CAP.createContextCache() : null;
// Downloads the v2 hold owns, so onCreated does not start a v1 flow too.
const captureHeld = new Set();
let captureRules = null;
let geckoHoldReady = false;

// WS endpoint cache: storage.session on Chromium (survives worker
// suspension, never written to disk), memory on Gecko. Never local (D2).
let memoryEndpoint = null;
function getCachedEndpoint() {
  const session = api.storage && api.storage.session;
  if (!session || IS_FIREFOX) return memoryEndpoint;
  return session.get("udmCaptureWs").then((got) => (got && got.udmCaptureWs) || null);
}
function setCachedEndpoint(value) {
  const session = api.storage && api.storage.session;
  if (!session || IS_FIREFOX) {
    memoryEndpoint = value;
    return Promise.resolve();
  }
  return value ? session.set({ udmCaptureWs: value }) : session.remove("udmCaptureWs");
}

const captureTransport =
  CAP && typeof client.request === "function"
    ? CAP.createV2Transport({
        nativeRequest: (msg) => client.request(msg),
        WebSocketCtor: typeof WebSocket === "function" ? WebSocket : null,
        getCached: getCachedEndpoint,
        setCached: setCachedEndpoint,
        caller: `${CAPTURE_ENGINE}:${api.runtime.id}`,
        engine: CAPTURE_ENGINE,
        extVersion: EXT_VERSION,
        extOrigin:
          api.runtime && typeof api.runtime.getURL === "function" ? api.runtime.getURL("").replace(/\/$/, "") : null,
        onEvent: (msg) => {
          if (msg && msg.kind === "appearance" && msg.appearance) {
            persistAppearance({ appearance: msg.appearance }).catch(() => {});
          }
        },
        timers: { setTimeout, clearTimeout, setInterval: globalThis.setInterval, clearInterval: globalThis.clearInterval },
      })
    : null;

function sameAppearance(a, b) {
  if (!a || !b || typeof b !== "object" || Array.isArray(b)) return false;
  const keys = new Set([...Object.keys(a), ...Object.keys(b)]);
  return [...keys].every((key) => a[key] === b[key]);
}

// Cache the app's appearance snapshot for the pages. An older app carries
// no appearance in hello; then the last cached value remains the fallback.
async function persistAppearance(hello) {
  const theme = globalThis.UdmTheme;
  const raw = theme && typeof theme.fromHello === "function" ? theme.fromHello(hello) : null;
  if (!raw || !api.storage || !api.storage.local) return;
  const got = await api.storage.local.get(theme.KEY);
  const stored = got && got[theme.KEY];
  if (!sameAppearance(raw, stored)) await api.storage.local.set({ [theme.KEY]: raw });
}
globalThis.UdmPersistAppearance = persistAppearance;

// One connect at a time: a download hold, sent.html polling and worker
// startup may all ask for the transport at once.
let captureConnecting = null;
function captureConnect() {
  if (!captureTransport) return Promise.resolve("none");
  if (captureConnecting) return captureConnecting;
  captureConnecting = captureTransport
    .connect()
    .then(
      async (mode) => {
        const hello = captureTransport.hello();
        if (hello && hello.rules) captureRules = hello.rules;
        await persistAppearance(hello).catch(() => {});
        await noteMediaSupport(hello).catch(() => {});
        return mode;
      },
      () => "none",
    )
    .finally(() => (captureConnecting = null));
  return captureConnecting;
}

/** captureConnect(), but never waits longer than `ms`. */
function captureConnectWithin(ms) {
  return new Promise((resolve) => {
    const timer = setTimeout(() => resolve("pending"), ms);
    captureConnect().then((mode) => {
      clearTimeout(timer);
      resolve(mode);
    });
  });
}

/**
 * Which flow owns a new download (A2):
 *  - "v2": the transport is up and the app offered `offer`;
 *  - "v1": the app answered hello without the `offer` capability (or this
 *    build has no capture at all): the v1 onCreated flow runs unchanged;
 *  - "unknown": no hello has answered yet - UDM is not running, or the
 *    worker just woke for this very download. This was the leg-c defect:
 *    treating "unknown" as v1 handed every cold download, POST included,
 *    to the GET-only v1 flow. "unknown" now belongs to the v2 hold, which
 *    offers cold and leaves the download to the browser if nobody answers.
 */
function captureFlow() {
  if (!captureTransport || !EXT_VERSION) return "v1";
  if (captureTransport.mode() !== "none") return "v2";
  const hello = captureTransport.hello();
  return hello && hello.status === "ok" ? "v1" : "unknown";
}

/** The Chromium hold point decides this download (take or give back). */
function chromiumHoldOwns() {
  return !IS_FIREFOX && !!(api.downloads.onDeterminingFilename && api.downloads.onDeterminingFilename.addListener) && captureFlow() !== "v1";
}

/**
 * The v1 flow can only re-request a URL with GET (integration.js
 * buildIntent). A download whose request was not a GET (a form POST) is
 * never handed to it: cancelling it and re-issuing a GET loses the body
 * and 404s on POST-only endpoints ("Couldn't download - No file").
 */
function requestNotGet(item) {
  if (!captureCache || !item) return false;
  const ctx = captureCache.match([item.finalUrl, item.url], Date.now());
  return !!(ctx && ctx.method && ctx.method !== "GET");
}

/**
 * v1 may only re-request an observed GET. Unknown (empty cache, no host
 * permission) is not GET: a form POST must stay with the browser, never
 * become a v1 GET intent. Legacy builds without the capture cache keep
 * the old v1 behaviour.
 */
function requestIsGet(item) {
  if (!captureCache || !api.webRequest) return true;
  if (!item) return false;
  const ctx = captureCache.match([item.finalUrl, item.url], Date.now());
  return !!(ctx && ctx.method === "GET");
}

/** v2 owns this download only with a live transport and a hold point. */
function captureActive() {
  if (!captureTransport || captureTransport.mode() === "none") return false;
  if (IS_FIREFOX) return geckoHoldReady;
  return !!(api.downloads.onDeterminingFilename && api.downloads.onDeterminingFilename.addListener);
}

function captureOffer(fields) {
  const sendContext = !captureRules || captureRules.send_context !== false;
  return CAP.buildOffer(
    Object.assign(
      {
        tx: H.newTransactionId(),
        engine: CAPTURE_ENGINE,
        extVersion: EXT_VERSION,
        sendContext,
        userAgent: globalThis.navigator ? navigator.userAgent : null,
      },
      fields,
    ),
  );
}

function captureDeps() {
  return {
    sendOffer: (offer) => captureTransport.request(offer),
    release: (msg) => captureTransport.request(msg),
    returnOffer: (tx) => captureTransport.request({ v: 2, op: "return", tx }),
    cancel: (id) =>
      fx.cancel(id).then((ok) => {
        if (!ok) throw new Error("cancel unconfirmed");
      }),
    erase: (id) => fx.erase(id),
    prefilter: CAP_RULES ? CAP_RULES.decide : null,
    rules: captureRules,
  };
}

// After a take: keep sent.html live and, only for the reply-only
// `returned` outcome, re-issue exactly one browser download. Discard is a
// terminal no-op here (A27); it must never resurrect the download.
function followTaken(tx, offer) {
  captureTransport.awaitOutcome(tx, 10 * 60 * 1000).then((outcome) => {
    if (!(outcome && outcome.status)) return;
    updateCaptureCase(tx, { status: outcome.status });
    if (outcome.status === "returned") reissueReturned(tx).catch(() => {});
    // The offer may carry cookies/headers/body. It is memory-only and is
    // dropped at the terminal outcome; storage.session keeps only the small
    // sent.html display row. reissueDownloadOptions has already copied the
    // fields it needs before this delete.
    takenOffers.delete(tx);
  });
}

// ---------------------------------------------------------------------
// Media on a page. The requests a player makes anyway show what it plays;
// nothing here fetches, delays or changes one, so watching is untouched.
// Pages get the button only after media was seen on them, and only when the
// app can download streams: an older one would save the playlist itself.
// ---------------------------------------------------------------------
const MEDIA = globalThis.UdmMedia;
const MEDIA_KEY = "udmMedia";
const MEDIA_READY_KEY = "udmMediaReady";
let mediaStore = null;
let mediaReady = null; // null: nobody has said yet
// One step at a time, so a page is given its script once.
let mediaChain = Promise.resolve();

function mediaStep(step) {
  const run = mediaChain.then(async () => {
    if (!mediaStore) {
      const [local, session] = await Promise.all([
        api.storage.local.get(MEDIA_READY_KEY),
        api.storage.session ? api.storage.session.get(MEDIA_KEY) : {},
      ]);
      if (mediaReady === null) mediaReady = !!(local && local[MEDIA_READY_KEY]);
      mediaStore = MEDIA.createStore(session && session[MEDIA_KEY]);
    }
    return step();
  });
  mediaChain = run.then(
    () => {},
    () => {},
  );
  return run;
}

/** Session storage stays in memory; the browser drops it when it closes. */
function saveMedia() {
  if (!api.storage.session) return Promise.resolve();
  return api.storage.session.set({ [MEDIA_KEY]: mediaStore.dump() });
}

/** Remember whether the app takes media, also while it is not running. */
async function noteMediaSupport(hello) {
  if (!hello || hello.status !== "ok") return;
  const ready = Array.isArray(hello.caps) && hello.caps.includes("media");
  if (ready === mediaReady) return;
  mediaReady = ready;
  await api.storage.local.set({ [MEDIA_READY_KEY]: ready });
  // Pages opened before the app said so get their button now.
  if (ready) mediaStep(refreshMediaTabs).catch(() => {});
}

/** Ask the app again what it can do; it may have been updated meanwhile. */
async function refreshHello() {
  if (captureTransport.mode() === "none" || typeof captureTransport.refresh !== "function") return;
  await captureTransport.refresh();
  const hello = captureTransport.hello();
  if (hello && hello.rules) captureRules = hello.rules;
  await persistAppearance(hello);
  await noteMediaSupport(hello);
}

function noteMedia(details) {
  if (!MEDIA || !(details.tabId >= 0)) return;
  const type = CAP.contentType(details);
  const newPage = details.type === "main_frame" && !CAP.geckoLooksLikeDownload(details);
  const found = MEDIA.classify(details);
  if (!newPage && !found) return;
  const page = details.documentUrl || details.originUrl || details.initiator || "";
  const allowed = found && !MEDIA.unsupported(details.url) && !MEDIA.unsupported(page);
  const ctx = captureCache.get(details.requestId);
  const at = ctx ? ctx.at : Date.now();
  mediaStep(async () => {
    if (newPage || details.type === "main_frame") mediaStore.clear(details.tabId);
    if (allowed) {
      const frameId = Math.max(details.frameId, 0);
      mediaStore.add(details.tabId, {
        kind: found.kind,
        size: found.size,
        url: details.url,
        from: ctx ? ctx.url : details.url,
        frameId,
        at,
        type,
        headers: ctx ? ctx.requestHeaders : [],
        page,
      });
      await showMedia(details.tabId, frameId);
    }
    await saveMedia();
  }).catch(() => {});
}

function siteOff(settings, host) {
  return !settings.enabled || !settings.mediaButton || settings.mediaOff.includes(host);
}

/** Tell one frame what it plays, adding the button's script the first time. */
async function showMedia(tabId, frameId) {
  if (!mediaReady || !api.scripting || !api.tabs) return;
  const [settings, tab] = await Promise.all([getSettings(), invoke(api.tabs.get, api.tabs, [tabId])]);
  const url = (tab && tab.url) || "";
  if (MEDIA.unsupported(url)) return;
  const msg = {
    type: "udm-media-items",
    enabled: !siteOff(settings, MEDIA.hostOf(url)),
    items: mediaStore.list(tabId).filter((item) => item.frameId === frameId).map(MEDIA.publicItem),
  };
  const tell = () => invoke(api.tabs.sendMessage, api.tabs, [tabId, msg, { frameId }]);
  try {
    if (await tell()) return;
  } catch {
    /* no script in this frame yet */
  }
  if (!msg.enabled) return;
  await api.scripting.executeScript({
    target: { tabId, frameIds: [frameId] },
    files: ["strings.js", "media_button.js"],
  });
  await tell();
}

async function refreshMediaTabs() {
  for (const tabId of mediaStore.tabs()) {
    const frames = new Set(mediaStore.list(tabId).map((item) => item.frameId));
    for (const frameId of frames) await showMedia(tabId, frameId).catch(() => {});
  }
}

function mediaName(item, title) {
  const plain = String(title || "").replace(/^\(\d+\)\s*/, "").trim();
  if (item.kind === "stream") return plain || MEDIA.hostOf(item.page || item.url);
  return filenameFromUrl(item.url) || plain;
}

/** What the popup shows for one tab. */
async function mediaList(tab) {
  const settings = await getSettings();
  const site = MEDIA.hostOf(tab.url || "");
  const items = mediaStore.list(tab.id);
  const refused = {};
  for (const frameId of new Set(items.map((item) => item.frameId))) {
    const reply = await invoke(api.tabs.sendMessage, api.tabs, [tab.id, { type: "udm-media-refusals" }, { frameId }]).catch(
      () => null,
    );
    Object.assign(refused, reply);
  }
  return {
    supported: mediaReady,
    unsupportedSite: MEDIA.unsupported(tab.url || ""),
    site,
    button: !siteOff(settings, site),
    buttonAllowed: settings.enabled && settings.mediaButton,
    items: items.map((item) => ({
      id: item.id,
      kind: item.kind,
      size: item.size,
      name: mediaName(item, tab.title),
      host: MEDIA.hostOf(item.url),
      refusal: refused[item.id] || null,
    })),
  };
}

/** Offer one item to UDM; answers the text to show. The page keeps playing. */
async function sendMedia(tab, id) {
  const item = mediaStore.get(tab.id, id);
  if (!item || !captureTransport) return "mediaFailed";
  await captureConnectWithin(CAP.CONNECT_WAIT_MS);
  if (!mediaReady) return "mediaFailed";
  const offer = captureOffer({
    trigger: "media",
    hold: "none",
    ctx: {
      url: item.from,
      finalUrl: item.url,
      method: "GET",
      tabId: tab.id,
      frameId: item.frameId,
      requestHeaders: item.headers,
      responseHeaders: [["content-type", item.type]],
      redirects: [],
    },
  });
  offer.request.referrer = offer.request.referrer || item.page || tab.url || null;
  offer.response.content_length = item.size;
  offer.hints = { filename: item.kind === "stream" ? mediaName(item, tab.title) : null, size: item.size, media: item.kind === "stream" };
  const deps = captureDeps();
  if (deps.rules && deps.prefilter && !deps.prefilter(CAP.offerView(offer), deps.rules).take) return "mediaLeft";
  // UDM may have to start first.
  const budget = captureTransport.mode() === "none" ? CAP.COLD_VERDICT_BUDGET_MS : CAP.VERDICT_BUDGET_MS;
  const verdict = await CAP.awaitVerdict(deps.sendOffer, offer, budget);
  if (!verdict.take) return verdict.answered ? "mediaLeft" : "mediaFailed";
  await deps.release({ v: 2, op: "release", tx: offer.tx, browser_cancelled: true, how: "media" });
  return "mediaSent";
}

async function setMediaSite(host, on) {
  if (!host) return;
  const got = await api.storage.local.get(SETTINGS_KEY);
  const s = Object.assign({}, got[SETTINGS_KEY]);
  const off = (Array.isArray(s.mediaOff) ? s.mediaOff : []).filter((site) => site !== host);
  s.mediaOff = on ? off : off.concat(host);
  await api.storage.local.set({ [SETTINGS_KEY]: s });
}

/** Media messages from a page's button or the popup (which names its tab). */
async function answerMedia(msg, sender) {
  const tab = typeof msg.tabId === "number" ? await invoke(api.tabs.get, api.tabs, [msg.tabId]) : sender.tab;
  if (msg.type === "udm-media-list") {
    await mediaStep(() => {}); // what is stored is loaded
    if (!mediaReady && captureTransport) {
      await captureConnectWithin(800);
      await refreshHello().catch(() => {});
    }
    return mediaStep(() => mediaList(tab));
  }
  if (msg.type === "udm-media-site") {
    await setMediaSite(MEDIA.hostOf(tab.url || ""), msg.on === true);
    return { ok: true };
  }
  await mediaStep(() => {}); // the list is loaded
  return { say: await sendMedia(tab, msg.id) };
}

// ---------------------------------------------------------------------
// All links on a page (links.html). The page is read once, when the person
// opens the list, and only the links they choose go to the app.
// ---------------------------------------------------------------------

/** Runs in the page: every link, and every picture that is not decoration. */
function collectLinks() {
  const found = [];
  const add = (url, text, file) => {
    if (/^https?:/i.test(url)) found.push({ url: url.split("#")[0], text: (text || "").trim().slice(0, 200), file });
  };
  for (const a of document.querySelectorAll("a[href], area[href]")) {
    const inner = a.querySelector && a.querySelector("img[alt]");
    add(a.href, a.download || a.textContent.replace(/\s+/g, " ") || a.title || (inner && inner.alt), a.hasAttribute("download"));
  }
  for (const img of document.images) if (img.naturalWidth >= 200 && img.naturalHeight >= 200) add(img.currentSrc || img.src, img.alt, true);
  for (const media of document.querySelectorAll("video[src], audio[src], source[src]")) {
    if (media.closest("video, audio")) add(media.src, "", true);
  }
  return found.slice(0, 5000);
}

async function pageLinks(tabId) {
  const tab = await invoke(api.tabs.get, api.tabs, [tabId]);
  const frames = await api.scripting.executeScript({ target: { tabId, allFrames: true }, func: collectLinks });
  return {
    title: tab.title || "",
    page: tab.url || "",
    links: frames.flatMap((frame) => (Array.isArray(frame.result) ? frame.result : [])),
  };
}

/** What a browser names as the referrer of `url` by default. */
function referrerFor(page, url) {
  try {
    const from = new URL(page);
    const to = new URL(url);
    if (from.protocol === "https:" && to.protocol === "http:") return null;
    from.hash = from.username = from.password = "";
    return from.origin === to.origin ? from.href : `${from.origin}/`;
  } catch {
    return null;
  }
}

/** Hand the chosen links to the app; answers the text to show. */
async function sendLinks(page, urls) {
  if (!captureTransport) return "linksFailed";
  await captureConnectWithin(CAP.CONNECT_WAIT_MS);
  await refreshHello().catch(() => {});
  const cold = captureTransport.mode() === "none";
  const hello = captureTransport.hello();
  if (!cold && !(hello && Array.isArray(hello.caps) && hello.caps.includes("links"))) return "linksOld";
  const links = urls.map((url) => ({ url, referrer: referrerFor(page, url) }));
  let timer;
  const late = new Promise((resolve) => {
    timer = setTimeout(() => resolve(null), cold ? CAP.COLD_VERDICT_BUDGET_MS : CAP.VERDICT_BUDGET_MS);
  });
  const reply = await Promise.race([captureTransport.request({ v: 2, op: "links", links }), late]);
  clearTimeout(timer);
  return reply && reply.status === "ok" ? "linksSent" : "linksFailed";
}

/** Only the extension's own list may ask. */
async function answerLinks(msg, sender) {
  const own = api.runtime.getURL("links.html");
  if (!sender || String(sender.url || "").split(/[?#]/)[0] !== own) return null;
  if (msg.type === "udm-links-read") return pageLinks(msg.tabId);
  return { say: await sendLinks(String(msg.page || ""), msg.urls) };
}

if (MEDIA && api.tabs && api.tabs.onRemoved) {
  api.tabs.onRemoved.addListener((tabId) => {
    mediaStep(async () => {
      if (mediaStore.clear(tabId)) await saveMedia();
    }).catch(() => {});
  });
}

if (captureCache && api.webRequest) {
  // Context cache (D3). Without host permission the browser simply
  // reports nothing and offers carry only what the download item has.
  const filter = { urls: ["<all_urls>"], types: ["main_frame", "sub_frame", "other", "xmlhttprequest", "media"] };
  const extra = IS_FIREFOX ? [] : ["extraHeaders"];
  const listen = (event, fn, opts) => {
    try {
      if (event && event.addListener) event.addListener(fn, filter, opts);
    } catch {
      /* missing permission or option: the cache stays empty */
    }
  };
  const cacheInput = (fn) => (d) => {
    if (d && d.incognito === true) return;
    fn(d);
  };
  listen(api.webRequest.onBeforeRequest, cacheInput((d) => captureCache.onBeforeRequest(d)), ["requestBody"]);
  listen(api.webRequest.onSendHeaders, cacheInput((d) => captureCache.onSendHeaders(d)), ["requestHeaders", ...extra]);
  listen(api.webRequest.onBeforeRedirect, cacheInput((d) => captureCache.onBeforeRedirect(d)));
  listen(
    api.webRequest.onHeadersReceived,
    cacheInput((d) => {
      // Gecko fills the cache in its blocking listener below.
      if (!IS_FIREFOX) captureCache.onHeadersReceived(d);
      noteMedia(d);
    }),
    ["responseHeaders", ...extra],
  );
}

// Gecko hold (D6): blocking onHeadersReceived; {cancel:true} only on take.
if (captureTransport && IS_FIREFOX && api.webRequest && api.webRequest.onHeadersReceived) {
  try {
    const isDecisiveGeckoLeave = (reason) =>
      typeof reason === "string" &&
      reason !== "" &&
      reason !== "prefilter:not-a-download" &&
      reason !== "not-a-download" &&
      reason !== "timeout" &&
      reason !== "error" &&
      reason !== "unavailable" &&
      reason !== "no-reply" &&
      reason !== "method-unknown";
    api.webRequest.onHeadersReceived.addListener(
      (details) => {
        if (details.incognito === true) return {};
        if (captureCache) captureCache.onHeadersReceived(details);
        // Our own re-issue after `returned` belongs to the browser. The
        // Gecko hold happens before downloads.onCreated, so carry the
        // suppression to geckoHeadersDecided for the matching onCreated too.
        const reissued = reissuedAt.get(details.url);
        if (reissued !== undefined) {
          reissuedAt.delete(details.url);
          if (Date.now() - reissued < REISSUE_WINDOW_MS) {
            geckoHeadersDecided.set(details.url, Date.now());
            return {};
          }
        }
        if (!captureActive() || !CAP.geckoLooksLikeDownload(details)) return {};
        const ctx = captureCache ? captureCache.match([details.url], Date.now()) : null;
        const offer = captureOffer({ trigger: "navigation", hold: "headers", ctx });
        return getSettings()
          .then((settings) => {
            if (!settings.enabled) return { response: {} };
            return CAP.geckoHeadersHold({ offer, deps: captureDeps() });
          })
          .then(
            (r) => {
              if (r.path === "take") {
                noteTaken(offer.tx, offer);
              } else if (r.path === "leave" && isDecisiveGeckoLeave(r.reason)) {
                geckoHeadersDecided.set(details.url, Date.now());
              }
              return r.response;
            },
            () => ({}),
          );
      },
      { urls: ["<all_urls>"], types: ["main_frame", "sub_frame", "other"] },
      ["blocking", "responseHeaders"],
    );
    // R2c: without host permission webRequest sees nothing; keep v1.
    if (api.permissions && typeof api.permissions.contains === "function") {
      Promise.resolve(api.permissions.contains({ origins: ["<all_urls>"] }))
        .then((ok) => (geckoHoldReady = !!ok))
        .catch(() => (geckoHoldReady = false));
    }
  } catch {
    geckoHoldReady = false; // no webRequestBlocking: v1 stays in charge
  }
}

// Chromium hold (D6): onDeterminingFilename waits for suggest(). It owns
// every download unless the app is known to be v1-only: with the flow still
// unknown it connects first and, failing that, offers cold over native
// messaging (the host may start UDM for an offer). No verdict means no
// owner: the browser keeps its download untouched (verdict before
// ownership), and only a GET may still go to a v1-only app.
if (captureTransport && !IS_FIREFOX && api.downloads.onDeterminingFilename) {
  api.downloads.onDeterminingFilename.addListener((item, suggest) => {
    if (item.incognito === true) return;
    if (captureFlow() === "v1") return; // v1-only app: onCreated owns it
    // Our own re-issue (after `returned`) is the browser's to keep.
    const reissued = reissuedAt.get(item.url);
    if (reissued !== undefined) {
      reissuedAt.delete(item.url);
      if (Date.now() - reissued < REISSUE_WINDOW_MS) return;
    }
    captureHeld.add(item.id);
    let suggested = false;
    const giveBack = () => {
      if (suggested) return;
      suggested = true;
      try {
        suggest();
      } catch {
        /* a suggest after the browser moved on is harmless */
      }
    };
    getSettings()
      .then(async (settings) => {
        if (!settings.enabled) return giveBack();
        if (captureFlow() === "unknown") await captureConnectWithin(CAP.CONNECT_WAIT_MS);
        const known = captureFlow();
        if (known === "v1") {
          giveBack();
          if (requestIsGet(item)) await runV1(item);
          return;
        }
        const ctx = captureCache ? captureCache.match([item.finalUrl, item.url], Date.now()) : null;
        const offer = captureOffer({ trigger: "download", hold: "filename", item, ctx });
        const deps = captureDeps();
        if (known === "unknown") deps.budgetMs = CAP.COLD_VERDICT_BUDGET_MS;
        const r = await CAP.chromiumHold({ item, offer, suggest: giveBack, deps });
        if (r.path === "take") {
          noteTaken(offer.tx, offer);
          if (known === "unknown") captureConnect(); // settle the transport for the next one
          return;
        }
        if (known === "unknown" && !r.answered) {
          // Nobody decided. If the (possibly just started) app turns out to
          // be v1-only, a GET still gets the v1 flow; otherwise the browser
          // finishes its own download.
          await captureConnectWithin(CAP.CONNECT_WAIT_MS);
          if (captureFlow() === "v1" && requestIsGet(item)) await runV1(item);
        }
      })
      .catch(giveBack)
      .finally(() => captureHeld.delete(item.id));
    return true; // suggest() comes asynchronously
  });
}

// sent.html is intentionally thin: the page owns presentation, while this
// worker owns every wire request and every browser download re-issue.
if (api.runtime && api.runtime.onMessage && api.runtime.onMessage.addListener) {
  api.runtime.onMessage.addListener((msg, sender, sendResponse) => {
    if (MEDIA && msg && ["udm-media-list", "udm-media-site", "udm-media-download"].includes(msg.type)) {
      answerMedia(msg, sender).then(sendResponse, () => sendResponse(null));
      return true;
    }
    if (msg && ["udm-links-read", "udm-links-send"].includes(msg.type)) {
      answerLinks(msg, sender).then(sendResponse, () => sendResponse(null));
      return true;
    }
    if (msg && msg.type === "udm-appearance-refresh" && typeof msg.tx === "undefined") {
      if (!captureTransport) {
        sendResponse({});
        return undefined;
      }
      captureConnectWithin(800)
        .then(refreshHello)
        .then(
          () => sendResponse({ ok: true }),
          () => sendResponse({ ok: true }),
        );
      return true;
    }
    // The popup's connection badge. Loopback only, and only while the
    // popup is open; a build without the capture transport answers nothing.
    if (msg && msg.type === "udm-popup-status" && typeof msg.tx === "undefined") {
      if (!captureTransport) {
        sendResponse({});
        return undefined;
      }
      captureConnectWithin(800).then(() => {
        const hello = captureTransport.hello();
        sendResponse({
          connected: captureTransport.mode() !== "none" || !!(hello && hello.status === "ok"),
        });
      });
      return true;
    }
    if (!msg || typeof msg.tx !== "string") return undefined;
    const respond = (promise) => {
      promise.then(
        (value) => sendResponse(value),
        (error) => sendResponse({ ok: false, error: String((error && error.message) || error || "request failed") }),
      );
      return true;
    };
    if (msg.type === "udm-sent-status") {
      return respond((async () => {
        const row = (await readCaptureCase(msg.tx)) || { tx: msg.tx };
        let status = row.status || "prepared";
        let transport = captureTransport ? captureTransport.mode() : "none";
        let error = null;
        if (captureTransport) {
          transport = await captureConnect();
          if (transport !== "none") {
            try {
              const reply = await captureTransport.request({ v: 2, op: "query", tx: msg.tx });
              if (reply && typeof reply.status === "string") {
                status = reply.status;
                await updateCaptureCase(msg.tx, { status });
              }
            } catch (e) {
              error = String((e && e.message) || e || "query failed");
            }
          }
        }
        const hello = captureTransport && typeof captureTransport.hello === "function" ? captureTransport.hello() : null;
        const caps = hello && Array.isArray(hello.caps) ? hello.caps : [];
        return { ok: true, tx: msg.tx, case: Object.assign({}, row, { status }), transport, error, caps };
      })());
    }
    if (msg.type === "udm-sent-return") {
      return respond((async () => {
        if (!captureTransport || (await captureConnect()) === "none") throw new Error("UDM is not reachable");
        const reply = await captureTransport.request({ v: 2, op: "return", tx: msg.tx });
        if (reply && reply.status === "returned") {
          await updateCaptureCase(msg.tx, { status: "returned" });
          const reissued = await reissueReturned(msg.tx);
          return { ok: true, status: "returned", reissued };
        }
        if (reply && typeof reply.status === "string") await updateCaptureCase(msg.tx, { status: reply.status });
        return { ok: true, status: reply && reply.status, reissued: false };
      })());
    }
    if (msg.type === "udm-sent-show") {
      return respond((async () => {
        if (!captureTransport || (await captureConnect()) === "none") throw new Error("UDM is not reachable");
        const hello = typeof captureTransport.hello === "function" ? captureTransport.hello() : null;
        if (hello && Array.isArray(hello.caps) && !hello.caps.includes("show")) {
          return { ok: false, error: "UDM does not support the show action" };
        }
        const reply = await captureTransport.request({ v: 2, op: "show", tx: msg.tx });
        return { ok: true, status: reply && reply.status };
      })());
    }
    return undefined;
  });
}

// Same gate as the v1 startup hello: a real browser always has a manifest
// version; the v1 test fakes (no getManifest) stay on the v1 path.
if (EXT_VERSION) captureConnect();

const inFlight = new Set();

/** The v1 flow for one browser download (never for a non-GET request). */
async function runV1(item) {
  if (inFlight.has(item.id)) return;
  inFlight.add(item.id);
  try {
    const settings = await getSettings();
    await applyShelfPreference(settings);
    if (!H.isEligible(item, settings)) return;
    if (!requestIsGet(item)) return;
    // Same browser download already has a transaction. Resume that
    // record instead of allocating a second one.
    const existing = (await loadPending()).find(
      (rec) => rec.intent && rec.intent.browser_download_id === String(item.id),
    );
    if (existing) {
      await flow.resume(existing);
      return;
    }
    await flow.integration(item);
  } catch {
    // A integration failure must never disturb the browser download.
  } finally {
    inFlight.delete(item.id);
  }
}

/**
 * Gecko v2 fallback at downloads.onCreated: onHeadersReceived only sends
 * trigger="navigation" (so rule 9 all_browser_downloads never fires there,
 * and <a download> / Save Link As / unlisted MIME or suffix fall through).
 * Once Firefox creates a download item, the browser itself confirmed it is
 * a download, so offer with trigger="download" just like Chromium.
 */
function runGeckoDownloadV2(item) {
  if (!item || item.incognito === true) return;
  const now = Date.now();
  for (const [u, at] of geckoHeadersDecided) {
    if (now - at >= GECKO_DECIDED_WINDOW_MS) geckoHeadersDecided.delete(u);
  }
  const decided = geckoHeadersDecided.get(item.url) ?? (item.finalUrl ? geckoHeadersDecided.get(item.finalUrl) : undefined);
  if (decided !== undefined) {
    geckoHeadersDecided.delete(item.url);
    if (item.finalUrl) geckoHeadersDecided.delete(item.finalUrl);
    if (now - decided < GECKO_DECIDED_WINDOW_MS) return;
  }
  captureHeld.add(item.id);
  getSettings()
    .then(async (settings) => {
      if (!settings.enabled) return;
      const ctx = captureCache ? captureCache.match([item.finalUrl, item.url], Date.now()) : null;
      const offer = captureOffer({ trigger: "download", hold: "created", item, ctx });
      const r = await CAP.chromiumHold({ item, offer, suggest: () => {}, deps: captureDeps() });
      if (r.path === "take") noteTaken(offer.tx, offer);
    })
    .catch(() => {})
    .finally(() => captureHeld.delete(item.id));
}

api.downloads.onCreated.addListener((item) => {
  // The v2 hold decides this download (take or give back); a v1 flow
  // on top would cancel what UDM left to the browser. Checked first:
  // onCreated precedes onDeterminingFilename, which consumes the
  // re-issue marker itself. On Chromium the hold also owns downloads
  // while the flow is still unknown (cold start).
  if (captureHeld.has(item.id) || chromiumHoldOwns()) return;
  const reissued = reissuedAt.get(item.url);
  if (reissued !== undefined) {
    reissuedAt.delete(item.url);
    if (Date.now() - reissued < REISSUE_WINDOW_MS) return;
  }
  if (captureActive()) {
    if (IS_FIREFOX) runGeckoDownloadV2(item);
    return;
  }
  runV1(item);
});

// Service-worker startup: strip handed-off history from the shared log,
// then reconcile whatever was durable when the worker last stopped.
// Prepared (and later) records are queried; they are not cancelled and
// not re-issued. Migration does not read or write the pending journal.
migrateStoredLog().then(
  () => resumePending(),
  () => resumePending(),
);

getSettings().then(applyShelfPreference).catch(() => {});

// Options/popup are pure storage writers; re-apply the shelf preference
// when their udmSettings write lands. Guarded: the test fake (and any
// browser without the event) simply skips registration.
if (api.storage.onChanged) {
  api.storage.onChanged.addListener((changes, area) => {
    if (area !== "local" || !changes[SETTINGS_KEY]) return;
    getSettings().then(applyShelfPreference).catch(() => {});
    if (MEDIA) mediaStep(refreshMediaTabs).catch(() => {});
  });
}
