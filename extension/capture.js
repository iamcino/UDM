"use strict";
/*
 * Universal Download Manager - wire v2 capture logic (0.7.0, design D6).
 *
 * Environment-free like integration.js: no browser API is touched here,
 * so Node runs the tests. background.js (I6/I7 wiring, not yet done)
 * connects these pieces to chrome.webRequest / chrome.downloads /
 * browser.webRequest.
 *
 * Contract points:
 *  - verdict before ownership: nothing cancels a browser download until
 *    UDM answered `take`; `leave`, an error, `unavailable` or the hold
 *    budget running out all leave the browser download untouched;
 *  - Chromium holds at downloads.onDeterminingFilename (suggest() is
 *    called exactly once on every path); Gecko holds in a blocking
 *    webRequest.onHeadersReceived and answers {cancel:true} only on take;
 *  - the v2 flow is used only when the app's `hello` lists the `offer`
 *    capability; otherwise the v1 flow runs unchanged (A2);
 *  - request context lives in a short-lived memory cache (30 s, 256
 *    entries), never in storage.
 */

/** Hold budget for a verdict (D6: 1.5 s). */
const VERDICT_BUDGET_MS = 1500;
/**
 * Hold budget for a cold offer: no hello has answered yet (UDM not
 * running, or the worker just woke for this download), so the offer goes
 * over native messaging and the host may start UDM and wait up to 10 s
 * for its pipe (crates/host/src/autostart.rs START_WAIT) before it can
 * answer. A cold hold that runs out leaves the download to the browser.
 */
const COLD_VERDICT_BUDGET_MS = 12000;
/** How long a hold waits for a pending hello before offering cold. */
const CONNECT_WAIT_MS = 3000;
/** Context cache bounds (D6). */
const CONTEXT_TTL_MS = 30000;
const CONTEXT_CAP = 256;
/** How far apart a request and its download may be to correlate (D6). */
const CORRELATE_MS = 10000;
/** Request bodies above this are not replayable (owner Q3). */
const BODY_CAP_BYTES = 256 * 1024;

/** Headers never copied into an offer (UDM re-applies the same list). */
const DENY_HEADERS = new Set([
  "host",
  "content-length",
  "range",
  "if-range",
  "connection",
  "te",
  "trailer",
  "upgrade",
  "transfer-encoding",
  "keep-alive",
  "accept-encoding",
  "expect",
  "cookie",
  "referer",
  "user-agent",
]);

/** A2: which flow to run for this app. */
function chooseFlow(helloReply) {
  if (!helloReply || helloReply.status !== "ok" || helloReply.v !== 2) return "v1";
  const caps = Array.isArray(helloReply.caps) ? helloReply.caps : [];
  return caps.includes("offer") ? "v2" : "v1";
}

function headerList(raw) {
  if (!Array.isArray(raw)) return [];
  return raw
    .filter((h) => h && typeof h.name === "string")
    .map((h) => [h.name, typeof h.value === "string" ? h.value : ""]);
}

function findHeader(list, name) {
  const lower = name.toLowerCase();
  const hit = list.find(([n]) => n.toLowerCase() === lower);
  return hit ? hit[1] : null;
}

function dispositionFilename(value) {
  if (!value) return null;
  const star = /filename\*\s*=\s*(?:UTF-8|utf-8)''([^;]+)/.exec(value);
  if (star) {
    try {
      return decodeURIComponent(star[1].trim().replace(/^"|"$/g, ""));
    } catch {
      /* fall through */
    }
  }
  const plain = /filename\s*=\s*("([^"]*)"|[^;]+)/i.exec(value);
  if (plain) return (plain[2] !== undefined ? plain[2] : plain[1]).trim() || null;
  return /^\s*attachment/i.test(value) ? "" : null;
}

/**
 * Memory-only request context cache, filled from webRequest events and
 * keyed by requestId; looked up by URL when the download appears.
 */
/** Base64 of webRequest `requestBody.raw` parts (bytes only). */
function rawBase64(parts) {
  let binary = "";
  for (const part of parts) {
    if (!part.bytes) continue;
    const view = new Uint8Array(part.bytes);
    for (let i = 0; i < view.length; i += 0x8000) {
      binary += String.fromCharCode.apply(null, view.subarray(i, i + 0x8000));
    }
  }
  return typeof btoa === "function" ? btoa(binary) : Buffer.from(binary, "binary").toString("base64");
}

function createContextCache(now) {
  const clock = typeof now === "function" ? now : () => Date.now();
  const entries = new Map(); // requestId -> entry

  function prune() {
    const t = clock();
    for (const [id, e] of entries) {
      if (t - e.at > CONTEXT_TTL_MS) entries.delete(id);
    }
    while (entries.size > CONTEXT_CAP) {
      const oldest = entries.keys().next().value;
      entries.delete(oldest);
    }
  }

  function entry(details) {
    const id = String(details.requestId);
    let e = entries.get(id);
    if (!e) {
      e = { requestId: id, url: details.url, finalUrl: details.url, method: details.method || "GET", at: clock(), redirects: [] };
      entries.set(id, e);
    }
    e.at = clock();
    if (typeof details.tabId === "number") e.tabId = details.tabId;
    if (typeof details.frameId === "number") e.frameId = details.frameId;
    return e;
  }

  function preservesOriginalNonGet(e, details) {
    const method = String((details && details.method) || "").toUpperCase();
    return !!(e && e.method && e.method !== "GET" && method === "GET" && !redirectConverted(e, details));
  }

  // A 301/302/303 redirect turns the browser's POST into a body-less GET
  // at the new URL (field case 2026-12-16: form POST -> 302 -> GET-only
  // file host). That GET is the real final request, not a download
  // handoff retry: keeping POST+body replays POST at final_url -> 405.
  // The same-URL GET with no converting redirect is the Chromium
  // handoff retry and still preserves the original POST above.
  function redirectConverted(e, details) {
    const method = String((details && details.method) || "").toUpperCase();
    if (!e || !e.method || e.method === "GET" || method !== "GET") return false;
    if ([301, 302, 303].includes(e.redirectStatus)) return true;
    return !!(details.url && details.url !== e.url && e.finalUrl === details.url);
  }

  function downloadLikeEntry(e) {
    const headers = (e && e.responseHeaders) || [];
    const disposition = findHeader(headers, "content-disposition");
    if (disposition && /^\s*attachment/i.test(disposition)) return true;
    const type = (findHeader(headers, "content-type") || "").split(";")[0].trim().toLowerCase();
    if (!type) return false;
    const renderable = /^(text\/|image\/|application\/(json|javascript|xml|xhtml\+xml|pdf)$)/;
    return !renderable.test(type);
  }

  return {
    onBeforeRequest(details) {
      const e = entry(details);
      const method = (details.method || "GET").toUpperCase();
      const preserve = preservesOriginalNonGet(e, details);
      if (preserve) {
        e.downloadRetry = true;
      } else if (redirectConverted(e, details)) {
        e.method = "GET";
        e.body = null;
        e.bodyTruncated = false;
        e.downloadRetry = false;
        e.requestHeaders = undefined;
        e.redirectStatus = undefined;
      } else {
        e.method = method;
        const body = details.requestBody;
        if (body && body.formData) {
          e.body = { encoding: "form", data: JSON.stringify(body.formData) };
          e.bodyTruncated = false;
        } else if (body && Array.isArray(body.raw)) {
          const size = body.raw.reduce((n, part) => n + (part.bytes ? part.bytes.byteLength : 0), 0);
          e.bodyTruncated = size > BODY_CAP_BYTES || body.raw.some((part) => part.file);
          e.body = e.bodyTruncated ? null : { encoding: "raw-base64", size, data: rawBase64(body.raw) };
        } else if (method === "POST") {
          const emptyFormError = !!(body && body.error && (details.type === "main_frame" || details.type === "sub_frame"));
          e.bodyTruncated = !!(body && body.error && !emptyFormError);
          e.body = e.bodyTruncated ? null : { encoding: "raw-base64", size: 0, data: "" };
        }
      }
      prune();
    },
    onSendHeaders(details) {
      const e = entry(details);
      if (!preservesOriginalNonGet(e, details) || !e.requestHeaders) {
        e.requestHeaders = headerList(details.requestHeaders);
      }
      prune();
    },
    onBeforeRedirect(details) {
      const e = entry(details);
      e.redirects.push(details.url);
      if (typeof details.statusCode === "number") e.redirectStatus = details.statusCode;
      if (details.redirectUrl) e.finalUrl = details.redirectUrl;
    },
    onHeadersReceived(details) {
      const e = entry(details);
      e.statusCode = details.statusCode;
      e.responseHeaders = headerList(details.responseHeaders);
      prune();
    },
    /** The context of one request, while it is remembered. */
    get: (requestId) => entries.get(String(requestId)) || null,
    /** Most recent entry whose url/finalUrl matches, within 10 s. */
    match(urls, at) {
      prune();
      const want = new Set(urls.filter((u) => typeof u === "string" && u));
      const t = typeof at === "number" ? at : clock();
      const matches = [];
      for (const e of entries.values()) {
        if (!want.has(e.finalUrl) && !want.has(e.url)) continue;
        if (Math.abs(t - e.at) > CORRELATE_MS) continue;
        matches.push(e);
      }
      matches.sort((a, b) => b.at - a.at);
      const post = matches.find((e) => e.method === "POST" && downloadLikeEntry(e));
      return post || matches[0] || null;
    },
    size() {
      prune();
      return entries.size;
    },
  };
}

/**
 * Build the D4.4 offer from a download item (Chromium) or response
 * details (Gecko) plus the cached context. `sendContext` false strips
 * cookies and Authorization at the source too.
 */
function buildOffer({ tx, id, engine, extVersion, trigger, hold, item, ctx, sendContext, userAgent }) {
  const url = (ctx && ctx.url) || (item && item.url) || "";
  const finalUrl = (item && item.finalUrl) || (ctx && ctx.finalUrl) || url;
  const reqHeaders = (ctx && ctx.requestHeaders) || [];
  const resHeaders = (ctx && ctx.responseHeaders) || [];
  const headers = reqHeaders.filter(([n]) => {
    const lower = n.toLowerCase();
    if (DENY_HEADERS.has(lower) || lower.startsWith("proxy-")) return false;
    if (!sendContext && lower === "authorization") return false;
    return true;
  });
  const cookies = sendContext ? findHeader(reqHeaders, "cookie") : null;
  const lengthHeader = findHeader(resHeaders, "content-length");
  const contentLength =
    item && typeof item.totalBytes === "number" && item.totalBytes > 0
      ? item.totalBytes
      : lengthHeader && /^\d+$/.test(lengthHeader)
        ? Number(lengthHeader)
        : null;
  const disposition = dispositionFilename(findHeader(resHeaders, "content-disposition"));
  const filename = item && item.filename ? item.filename.split(/[\\/]/).pop() : null;
  const offer = {
    v: 2,
    op: "offer",
    id,
    tx,
    source: {
      engine,
      ext_version: extVersion || null,
      tab_id: ctx && typeof ctx.tabId === "number" ? ctx.tabId : null,
      frame_id: ctx && typeof ctx.frameId === "number" ? ctx.frameId : null,
      request_id: ctx ? ctx.requestId : null,
      download_id: item && item.id !== undefined ? String(item.id) : null,
      trigger,
      hold,
    },
    request: {
      url,
      final_url: finalUrl,
      // Unknown is not GET: without host permission the cache is empty
      // and fabricating GET replays a form POST as GET (rig leg c).
      method: (ctx && ctx.method) || null,
      referrer: (item && item.referrer) || findHeader(reqHeaders, "referer") || null,
      user_agent: findHeader(reqHeaders, "user-agent") || userAgent || null,
      headers,
      cookies,
      body: ctx && ctx.body ? ctx.body : null,
      body_truncated: !!(ctx && ctx.bodyTruncated),
      redirects: ctx ? ctx.redirects.slice() : [],
    },
    response: {
      status: ctx && typeof ctx.statusCode === "number" ? ctx.statusCode : null,
      content_type: findHeader(resHeaders, "content-type") || (item && item.mime) || null,
      content_length: contentLength,
      disposition_filename: disposition || null,
      accept_ranges: /bytes/i.test(findHeader(resHeaders, "accept-ranges") || ""),
      headers: [],
    },
    hints: { filename: filename || disposition || null, size: contentLength },
  };
  return offer;
}

const MAX_POST_BODY = 256 * 1024;

function base64DecodedLength(data) {
  const trimmed = String(data).trim().replace(/=+$/, "");
  if (!/^[A-Za-z0-9+/]*$/.test(trimmed)) return null;
  return Math.floor((trimmed.length * 6) / 8);
}

function formEncode(data) {
  let fields;
  try {
    fields = JSON.parse(data);
  } catch (_) {
    return null;
  }
  if (!fields || typeof fields !== "object" || Array.isArray(fields)) return null;
  const pairs = [];
  for (const [name, values] of Object.entries(fields)) {
    if (!Array.isArray(values)) return null;
    for (const value of values) {
      if (typeof value !== "string") return null;
      pairs.push(new URLSearchParams([[name, value]]).toString());
    }
  }
  return pairs.join("&");
}

function formEncodedLength(data) {
  const encoded = formEncode(data);
  return encoded === null ? null : encoded.length;
}

function postBodyReplayable(body, contentType) {
  if (!body || typeof body.data !== "string") return false;
  let bytes = null;
  if (body.encoding === "raw-base64") {
    bytes = base64DecodedLength(body.data);
  } else if (body.encoding === "form") {
    if (!String(contentType || "").toLowerCase().startsWith("application/x-www-form-urlencoded")) return false;
    bytes = formEncodedLength(body.data);
  }
  return bytes !== null && bytes <= MAX_POST_BODY;
}

/** The decision view the shared prefilter takes (same as the Rust side). */
function offerView(offer) {
  const contentType = ((offer.request && offer.request.headers) || []).find(([n]) => String(n).toLowerCase() === "content-type");
  return {
    url: offer.request.final_url || offer.request.url,
    method: offer.request.method,
    body_truncated: offer.request.body_truncated,
    body_replayable: postBodyReplayable(offer.request.body, contentType && contentType[1]),
    content_length: offer.response.content_length,
    content_type: offer.response.content_type,
    disposition_filename: offer.response.disposition_filename,
    filename: offer.hints.filename,
    trigger: offer.source.trigger,
  };
}

/**
 * Await a verdict within the budget. Anything but an explicit `take`
 * (leave, error, unavailable, timeout) is `leave` (verdict before
 * ownership).
 */
function awaitVerdict(sendOffer, offer, budgetMs, timers) {
  const t = normalizeTimers(timers);
  const budget = typeof budgetMs === "number" ? budgetMs : VERDICT_BUDGET_MS;
  return new Promise((resolve) => {
    let done = false;
    const finish = (v) => {
      if (done) return;
      done = true;
      t.clearTimeout(timer);
      resolve(v);
    };
    const timer = t.setTimeout(() => finish({ take: false, answered: false, reason: "timeout" }), budget);
    Promise.resolve()
      .then(() => sendOffer(offer))
      .then(
        (reply) => {
          // `answered`: a v2 coordinator decided this offer. Anything else
          // (unavailable, a v1-only app's conflict, no reply) means nobody
          // owns the download yet and the browser keeps it.
          if (reply && reply.status === "verdict" && reply.verdict === "take") {
            finish({ take: true, answered: true, reason: reply.reason || "take", expiresAt: reply.expires_at });
          } else if (reply && reply.status === "verdict") {
            finish({ take: false, answered: true, reason: reply.reason || "leave" });
          } else {
            finish({ take: false, answered: false, reason: (reply && reply.status) || "no-reply" });
          }
        },
        () => finish({ take: false, answered: false, reason: "error" }),
      );
  });
}

/**
 * Chromium hold at onDeterminingFilename (D6). `suggest` is called
 * exactly once on every path except take, where the download is
 * cancelled and erased instead and UDM is told with `release`.
 * deps: {sendOffer, release, cancel, erase, prefilter?, rules?, budgetMs?, timers?}
 * Returns {path: "take"|"leave", reason, answered} where `answered` is
 * true only when a v2 coordinator returned a verdict.
 */
async function chromiumHold({ item, offer, suggest, deps }) {
  let suggested = false;
  const doSuggest = () => {
    if (!suggested) {
      suggested = true;
      try {
        suggest();
      } catch {
        /* a suggest after the browser moved on is harmless */
      }
    }
  };
  if (!offer.request.method) {
    doSuggest();
    return { path: "leave", reason: "method-unknown", answered: true };
  }
  if (deps.rules && deps.prefilter) {
    const pre = deps.prefilter(offerView(offer), deps.rules);
    if (!pre.take) {
      doSuggest();
      return { path: "leave", reason: "prefilter:" + pre.reason, answered: true };
    }
  }
  const verdict = await awaitVerdict(deps.sendOffer, offer, deps.budgetMs, deps.timers);
  if (!verdict.take) {
    doSuggest();
    return { path: "leave", reason: verdict.reason, answered: verdict.answered };
  }
  // take: only now does the browser copy go away.
  try {
    await deps.cancel(item.id);
    await deps.erase(item.id);
  } catch {
    // Could not take the browser copy away: give it back to the browser
    // and tell UDM to drop the offer.
    doSuggest();
    await Promise.resolve(deps.returnOffer ? deps.returnOffer(offer.tx) : null).catch(() => null);
    return { path: "leave", reason: "cancel-failed", answered: true };
  }
  await deps.release({ v: 2, op: "release", tx: offer.tx, browser_cancelled: true, how: "download-erased" });
  return { path: "take", reason: verdict.reason, answered: true };
}

/**
 * Gecko blocking onHeadersReceived (D6): returns the BlockingResponse.
 * {cancel:true} only on take (no Firefox download entry is created);
 * {} otherwise.
 */
async function geckoHeadersHold({ offer, deps }) {
  if (!offer.request.method) return { response: {}, path: "leave", reason: "method-unknown" };
  if (deps.rules && deps.prefilter) {
    const pre = deps.prefilter(offerView(offer), deps.rules);
    if (!pre.take) return { response: {}, path: "leave", reason: "prefilter:" + pre.reason };
  }
  const verdict = await awaitVerdict(deps.sendOffer, offer, deps.budgetMs, deps.timers);
  if (!verdict.take) return { response: {}, path: "leave", reason: verdict.reason };
  await deps.release({ v: 2, op: "release", tx: offer.tx, browser_cancelled: true, how: "request-cancelled" });
  return { response: { cancel: true }, path: "take", reason: verdict.reason };
}

/** A response's MIME type, without parameters. */
function contentType(details) {
  return (findHeader(headerList(details.responseHeaders), "content-type") || "").split(";")[0].trim().toLowerCase();
}

/** Whether a Gecko response looks like a download worth offering (D6). */
function geckoLooksLikeDownload(details) {
  const headers = headerList(details.responseHeaders);
  const disposition = findHeader(headers, "content-disposition");
  if (disposition && /^\s*attachment/i.test(disposition)) return true;
  const type = contentType(details);
  if (!type) return false;
  const renderable = /^(text\/|image\/|application\/(json|javascript|xml|xhtml\+xml|pdf)$)/;
  return !renderable.test(type);
}

/** WebSocket endpoint constants (D1). */
const WS_SUBPROTOCOL = "udm.capture.v2";
const WS_PAIR_TIMEOUT_MS = 2000;
const WS_UNAUTHORIZED = 4401;
const WS_KEEPALIVE_MS = 20000;
/** While degraded to NM, try the WebSocket again at most this often. */
const WS_RETRY_MS = 30000;
/** Over NM there is no push: poll `query` (RESEARCH U1: 1 s, 5 s in recovery). */
const NM_POLL_MS = 1000;
const TERMINAL_STATUSES = new Set(["committed", "discarded", "returned", "recovery-required", "failed", "expired", "unavailable"]);

function bindTimerFn(fn) {
  return typeof fn === "function" ? (...args) => Reflect.apply(fn, globalThis, args) : undefined;
}

function normalizeTimers(timers) {
  const source = timers || {};
  return {
    setTimeout: bindTimerFn(source.setTimeout) || ((fn, ms, ...args) => setTimeout(fn, ms, ...args)),
    clearTimeout: bindTimerFn(source.clearTimeout) || ((id) => clearTimeout(id)),
    setInterval: bindTimerFn(source.setInterval),
    clearInterval: bindTimerFn(source.clearInterval),
  };
}

/**
 * Build the browser re-issue for a returned offer (A26). Cookies are not
 * copied: the browser jar supplies them. Filtered offer headers are passed
 * through as downloads.download header objects. A urlencoded form body is
 * representable as the API's string body; arbitrary raw bytes are not
 * representable there and are deliberately not mangled into UTF-8 text.
 */
function reissueDownloadOptions(offer) {
  const request = (offer && offer.request) || {};
  const method = String(request.method || "GET").toUpperCase();
  // A POST body belongs to the original URL; final_url is where the
  // redirect landed and may accept GET only (405 field case 2026-12-16).
  const url = method === "POST" ? request.url : request.final_url || request.url;
  const options = { url };
  if (method !== "GET") options.method = method;
  const headers = (Array.isArray(request.headers) ? request.headers : [])
    .filter(([name]) => {
      const lower = String(name).toLowerCase();
      return !DENY_HEADERS.has(lower) && !lower.startsWith("proxy-");
    })
    .map(([name, value]) => ({ name, value }));
  if (headers.length) options.headers = headers;
  if (method === "POST" && request.body && request.body.encoding === "form") {
    const body = formEncode(request.body.data);
    if (body !== null) options.body = body;
  }
  return options;
}

/**
 * The v2 transport (D2 fallback order): cached WebSocket port+token ->
 * native-messaging `hello` (bootstrap; the host may start UDM) -> WebSocket
 * with the fresh token -> v2 over native messaging (no push; the caller
 * polls `query`). deps:
 *   nativeRequest(msg) -> Promise<reply>   (the existing NM client)
 *   WebSocketCtor                           (globalThis.WebSocket)
 *   getCached() / setCached(v|null)         (storage.session on Chromium,
 *                                            memory on Gecko; never local)
 *   caller, extVersion, engine, extOrigin, onEvent(event), timers
 */
function createV2Transport(deps) {
  const timers = normalizeTimers(deps.timers);
  let ws = null;
  let nextId = 1;
  const waiting = new Map(); // id -> resolve
  const outcomeWaiters = new Map(); // tx -> finish
  let mode = "none";
  let hello = null;
  let keepalive = null;
  let lastWsTry = 0;
  let upgrading = null;
  const clock = deps.now || (() => Date.now());

  /** Background re-try of the WS while on NM; never blocks a request. */
  function maybeUpgrade() {
    if (mode !== "nm" || upgrading || !deps.WebSocketCtor) return;
    if (clock() - lastWsTry < WS_RETRY_MS) return;
    lastWsTry = clock();
    upgrading = (async () => {
      const cached = await Promise.resolve(deps.getCached()).catch(() => null);
      let sock = cached ? await tryWs(cached) : false;
      if (!sock && mode === "nm") {
        // Re-bootstrap over NM so UDM re-registers ext_origin (e.g. after
        // an app restart) and issues a fresh port/token.
        const freshHello = await Promise.resolve(deps.nativeRequest(helloMsg())).catch(() => null);
        if (freshHello && freshHello.ws && freshHello.ws.port && freshHello.ws.token) {
          const endpoint = {
            port: freshHello.ws.port,
            token: freshHello.ws.token,
            caller: freshHello.ws.caller || deps.caller,
          };
          await Promise.resolve(deps.setCached(endpoint)).catch(() => null);
          sock = await tryWs(endpoint);
        }
      }
      if (sock && mode === "nm") {
        ws = sock;
        mode = "ws";
        startKeepalive();
      } else if (sock) {
        sock.close();
      }
    })().finally(() => (upgrading = null));
  }

  function startKeepalive() {
    stopKeepalive();
    if (!timers.setInterval) return;
    keepalive = timers.setInterval(() => {
      if (mode === "ws" && ws) wsRequest({ v: 2, op: "ping" });
    }, WS_KEEPALIVE_MS);
  }

  function stopKeepalive() {
    if (keepalive !== null && timers.clearInterval) timers.clearInterval(keepalive);
    keepalive = null;
  }

  function helloMsg() {
    return {
      v: 2,
      op: "hello",
      ext_version: deps.extVersion || null,
      engine: deps.engine,
      ext_origin: deps.extOrigin || null,
      caps: ["offer", "release", "return", "show"],
    };
  }

  function dropWs() {
    stopKeepalive();
    if (ws) {
      try {
        ws.close();
      } catch {
        /* already closed */
      }
    }
    ws = null;
    for (const resolve of waiting.values()) resolve({ status: "unavailable", detail: "ws-closed" });
    waiting.clear();
    if (mode === "ws") mode = hello && chooseFlow(hello) === "v2" ? "nm" : "none";
  }

  /** Open and pair one socket; resolves true when paired. */
  function tryWs(endpoint) {
    return new Promise((resolve) => {
      if (!endpoint || !deps.WebSocketCtor) return resolve(false);
      let settled = false;
      let opened = false;
      let sock;
      const done = (ok, clearCache) => {
        if (settled) return;
        settled = true;
        timers.clearTimeout(timer);
        if (!ok) {
          try {
            if (sock) sock.close();
          } catch {
            /* ignore */
          }
          if (clearCache) Promise.resolve(deps.setCached(null)).catch(() => null);
        }
        resolve(ok ? sock : false);
      };
      const timer = timers.setTimeout(() => done(false, !opened), WS_PAIR_TIMEOUT_MS);
      try {
        sock = new deps.WebSocketCtor(`ws://127.0.0.1:${endpoint.port}/capture`, WS_SUBPROTOCOL);
      } catch {
        return done(false, true);
      }
      sock.onopen = () => {
        opened = true;
        sock.send(JSON.stringify({ v: 2, op: "pair", token: endpoint.token, caller: endpoint.caller || deps.caller }));
      };
      sock.onerror = () => done(false, !opened);
      sock.onclose = (ev) => {
        if (!settled) done(false, !opened || (ev && ev.code === WS_UNAUTHORIZED));
        else if (ws === sock) dropWs();
      };
      sock.onmessage = (ev) => {
        let msg;
        try {
          msg = JSON.parse(ev.data);
        } catch {
          return;
        }
        if (!settled) {
          done(msg && msg.op === "pair" && msg.ok === true);
          return;
        }
        if (msg && msg.op === "event") {
          const waiter = TERMINAL_STATUSES.has(msg.status) && outcomeWaiters.get(msg.tx);
          if (waiter) waiter(msg);
          if (typeof deps.onEvent === "function") deps.onEvent(msg);
          return;
        }
        const resolve = msg && waiting.get(msg.id);
        if (resolve) {
          waiting.delete(msg.id);
          resolve(msg);
        }
      };
    });
  }

  function wsRequest(msg) {
    return new Promise((resolve) => {
      const id = nextId++;
      waiting.set(id, resolve);
      try {
        ws.send(JSON.stringify(Object.assign({}, msg, { id })));
      } catch {
        waiting.delete(id);
        resolve({ status: "unavailable", detail: "ws-send" });
      }
    });
  }

  async function connect() {
    // Connect is idempotent. sent.html polls once per second; reconnecting
    // for every poll would churn pair/hello traffic, leak the replaced
    // socket, and lose the server-side watched-transaction set.
    if (mode === "ws" && ws && (ws.readyState === undefined || ws.readyState === 1)) return mode;
    if (mode === "nm") {
      maybeUpgrade();
      return mode;
    }
    lastWsTry = clock();
    const cached = await Promise.resolve(deps.getCached()).catch(() => null);
    if (cached) {
      const sock = await tryWs(cached);
      if (sock) {
        ws = sock;
        mode = "ws";
        startKeepalive();
        hello = await wsRequest(helloMsg());
        return mode;
      }
    }
    hello = await Promise.resolve(deps.nativeRequest(helloMsg())).catch(() => null);
    if (chooseFlow(hello) !== "v2") {
      mode = "none";
      return mode;
    }
    if (hello.ws && hello.ws.port && hello.ws.token) {
      const endpoint = { port: hello.ws.port, token: hello.ws.token, caller: hello.ws.caller || deps.caller };
      await Promise.resolve(deps.setCached(endpoint)).catch(() => null);
      const sock = await tryWs(endpoint);
      if (sock) {
        ws = sock;
        mode = "ws";
        startKeepalive();
        return mode;
      }
    }
    mode = "nm";
    return mode;
  }

  /** Send one v2 request on the current transport. */
  function request(msg) {
    if (mode === "ws" && ws) return wsRequest(msg);
    maybeUpgrade();
    return Promise.resolve(deps.nativeRequest(msg)).catch(() => ({ status: "unavailable" }));
  }

  return {
    connect,
    mode: () => mode,
    hello: () => hello,
    request,
    /** Refresh the hello-held snapshots without rebuilding the transport. */
    async refresh() {
      if (mode === "none") return hello;
      const reply = await request(helloMsg());
      if (reply && reply.status === "ok" && reply.v === 2) {
        hello = Object.assign({}, hello, {
          appearance: reply.appearance,
          rules: reply.rules !== undefined ? reply.rules : hello && hello.rules,
          caps: Array.isArray(reply.caps) ? reply.caps : hello && hello.caps,
        });
      }
      return hello;
    },
    close: dropWs,
    /**
     * Resolve with the first terminal state of `tx`: a pushed event on WS
     * when the server has one, or `query` polling on either transport.
     * Polling on WS is deliberate: the wire permits a server without an
     * event emitter, and correctness of `returned` must not depend on one.
     * `stopAfterMs` bounds the wait.
     */
    awaitOutcome(tx, stopAfterMs) {
      return new Promise((resolve) => {
        let finished = false;
        let poll = null;
        const finish = (msg) => {
          if (finished) return;
          finished = true;
          if (poll !== null) timers.clearTimeout(poll);
          timers.clearTimeout(limit);
          outcomeWaiters.delete(tx);
          resolve(msg);
        };
        const limit = timers.setTimeout(() => finish({ tx, status: "pending" }), stopAfterMs || 60000);
        outcomeWaiters.set(tx, finish);
        const tick = async () => {
          poll = null;
          // Once polling, keep polling even if the WS comes back: a tx
          // offered over NM gets no push on a socket opened later.
          if (finished) return;
          const reply = await this.request({ v: 2, op: "query", tx });
          if (reply && TERMINAL_STATUSES.has(reply.status)) return finish(reply);
          if (!finished) poll = timers.setTimeout(tick, NM_POLL_MS);
        };
        tick();
      });
    },
  };
}

const captureApi = {
  VERDICT_BUDGET_MS,
  COLD_VERDICT_BUDGET_MS,
  CONNECT_WAIT_MS,
  CONTEXT_TTL_MS,
  CONTEXT_CAP,
  BODY_CAP_BYTES,
  chooseFlow,
  createV2Transport,
  WS_SUBPROTOCOL,
  WS_KEEPALIVE_MS,
  WS_RETRY_MS,
  createContextCache,
  buildOffer,
  postBodyReplayable,
  reissueDownloadOptions,
  offerView,
  awaitVerdict,
  chromiumHold,
  geckoHeadersHold,
  contentType,
  geckoLooksLikeDownload,
  dispositionFilename,
};
if (typeof module !== "undefined" && module.exports) module.exports = captureApi;
if (typeof globalThis !== "undefined") globalThis.UdmCapture = captureApi;
