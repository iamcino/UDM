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
  download(url) {
    const now = Date.now();
    for (const [u, at] of reissuedAt) {
      if (now - at >= REISSUE_WINDOW_MS) reissuedAt.delete(u);
    }
    reissuedAt.set(url, now);
    return invoke(api.downloads.download, api.downloads, [{ url }]).then(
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

const inFlight = new Set();
api.downloads.onCreated.addListener((item) => {
  const reissued = reissuedAt.get(item.url);
  if (reissued !== undefined) {
    reissuedAt.delete(item.url);
    if (Date.now() - reissued < REISSUE_WINDOW_MS) return;
  }
  if (inFlight.has(item.id)) return;
  inFlight.add(item.id);
  (async () => {
    try {
      const settings = await getSettings();
      await applyShelfPreference(settings);
      if (!H.isEligible(item, settings)) return;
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
  })();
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
  });
}
