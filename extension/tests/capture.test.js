"use strict";
/*
 * 0.7.0 capture logic (extension/capture.js): A2 flow choice, A23/A24
 * Chromium hold, A25 Gecko blocking hold, context cache bounds and the
 * offer shape. Logic-level: the real-browser legs of A23-A25 are rig
 * cases (I10).
 * Run:  node extension/tests/capture.test.js
 */
const assert = require("node:assert");
const path = require("node:path");
const C = require(path.join(__dirname, "..", "capture.js"));
const R = require(path.join(__dirname, "..", "capture_rules.js"));

let passed = 0;
async function test(name, fn) {
  await fn();
  passed += 1;
  console.log(`ok - ${name}`);
}

function fakeTimers() {
  let t = 0;
  let seq = 0;
  const pending = new Map();
  return {
    setTimeout(fn, ms) {
      const id = ++seq;
      pending.set(id, { fn, at: t + ms });
      return id;
    },
    clearTimeout(id) {
      pending.delete(id);
    },
    advance(ms) {
      t += ms;
      for (const [id, p] of [...pending]) {
        if (p.at <= t) {
          pending.delete(id);
          p.fn();
        }
      }
    },
  };
}

function item(over) {
  return Object.assign(
    {
      id: 55,
      url: "https://h.example/x?sig=1",
      finalUrl: "https://cdn.example/x.zip",
      filename: "C:\\Users\\u\\Downloads\\x.zip",
      totalBytes: 734003200,
      mime: "application/zip",
      referrer: "https://h.example/page",
    },
    over,
  );
}

function recorder() {
  const calls = [];
  return {
    calls,
    cancel: async (id) => calls.push(["cancel", id]),
    erase: async (id) => calls.push(["erase", id]),
    release: async (msg) => calls.push(["release", msg.how, msg.browser_cancelled]),
    suggest: () => calls.push(["suggest"]),
  };
}

(async () => {
  await test("A2: no `offer` cap (old app) runs the v1 flow", () => {
    assert.strictEqual(C.chooseFlow({ v: 1, op: "hello", status: "ok" }), "v1");
    assert.strictEqual(C.chooseFlow({ v: 2, status: "ok", caps: ["release"] }), "v1");
    assert.strictEqual(C.chooseFlow({ v: 1, status: "conflict", detail: "unsupported wire version" }), "v1");
    assert.strictEqual(C.chooseFlow({ status: "unavailable" }), "v1");
    assert.strictEqual(C.chooseFlow(null), "v1");
    assert.strictEqual(C.chooseFlow({ v: 2, status: "ok", caps: ["offer", "release", "return"] }), "v2");
  });

  await test("A23: verdict leave at the filename hold -> suggest once, no cancel", async () => {
    const r = recorder();
    const offer = C.buildOffer({ tx: "t1", id: 1, engine: "chromium", trigger: "download", hold: "determining-filename", item: item(), ctx: { method: "GET", requestId: "obs", tabId: 1, frameId: 0, requestHeaders: [], responseHeaders: [], redirects: [] }, sendContext: true });
    const out = await C.chromiumHold({
      item: item(),
      offer,
      suggest: r.suggest,
      deps: { ...r, sendOffer: async () => ({ status: "verdict", verdict: "leave", reason: "excluded-host" }) },
    });
    assert.deepStrictEqual(out, { path: "leave", reason: "excluded-host", answered: true });
    assert.deepStrictEqual(r.calls, [["suggest"]]);
  });

  await test("A24: UDM stalled past 1.5 s -> suggest, browser keeps the download", async () => {
    const r = recorder();
    const timers = fakeTimers();
    let resolveLate;
    const offer = C.buildOffer({ tx: "t2", id: 2, engine: "chromium", trigger: "download", hold: "determining-filename", item: item(), ctx: { method: "GET", requestId: "obs", tabId: 1, frameId: 0, requestHeaders: [], responseHeaders: [], redirects: [] }, sendContext: true });
    const p = C.chromiumHold({
      item: item(),
      offer,
      suggest: r.suggest,
      deps: { ...r, timers, sendOffer: () => new Promise((res) => (resolveLate = res)) },
    });
    await Promise.resolve();
    timers.advance(C.VERDICT_BUDGET_MS);
    const out = await p;
    assert.deepStrictEqual(out, { path: "leave", reason: "timeout", answered: false });
    // A late take after the budget changes nothing.
    resolveLate({ status: "verdict", verdict: "take" });
    await Promise.resolve();
    assert.deepStrictEqual(r.calls, [["suggest"]]);
  });

  await test("take -> cancel, erase, release; suggest never called", async () => {
    const r = recorder();
    const offer = C.buildOffer({ tx: "t3", id: 3, engine: "chromium", trigger: "download", hold: "determining-filename", item: item(), ctx: { method: "GET", requestId: "obs", tabId: 1, frameId: 0, requestHeaders: [], responseHeaders: [], redirects: [] }, sendContext: true });
    const out = await C.chromiumHold({
      item: item(),
      offer,
      suggest: r.suggest,
      deps: { ...r, sendOffer: async () => ({ status: "verdict", verdict: "take", reason: "type", expires_at: 1 }) },
    });
    assert.deepStrictEqual(out, { path: "take", reason: "type", answered: true });
    assert.deepStrictEqual(r.calls, [["cancel", 55], ["erase", 55], ["release", "download-erased", true]]);
  });

  await test("unavailable / error replies never cancel", async () => {
    for (const sendOffer of [
      async () => ({ v: 2, status: "unavailable" }),
      async () => ({ status: "conflict", detail: "invalid offer" }),
      async () => {
        throw new Error("port gone");
      },
    ]) {
      const r = recorder();
      const offer = C.buildOffer({ tx: "t4", id: 4, engine: "chromium", trigger: "download", hold: "determining-filename", item: item(), ctx: { method: "GET", requestId: "obs", tabId: 1, frameId: 0, requestHeaders: [], responseHeaders: [], redirects: [] }, sendContext: true });
      const out = await C.chromiumHold({ item: item(), offer, suggest: r.suggest, deps: { ...r, sendOffer } });
      assert.strictEqual(out.path, "leave");
      assert.deepStrictEqual(r.calls, [["suggest"]]);
    }
  });

  await test("a failed cancel after take gives the download back and returns the offer", async () => {
    const r = recorder();
    const returned = [];
    const offer = C.buildOffer({ tx: "t5", id: 5, engine: "chromium", trigger: "download", hold: "determining-filename", item: item(), ctx: { method: "GET", requestId: "obs", tabId: 1, frameId: 0, requestHeaders: [], responseHeaders: [], redirects: [] }, sendContext: true });
    const out = await C.chromiumHold({
      item: item(),
      offer,
      suggest: r.suggest,
      deps: {
        ...r,
        cancel: async () => {
          throw new Error("already complete");
        },
        returnOffer: async (tx) => returned.push(tx),
        sendOffer: async () => ({ status: "verdict", verdict: "take" }),
      },
    });
    assert.deepStrictEqual(out, { path: "leave", reason: "cancel-failed", answered: true });
    assert.deepStrictEqual(r.calls, [["suggest"]]);
    assert.deepStrictEqual(returned, ["t5"]);
  });

  await test("prefilter leave skips the offer entirely", async () => {
    const r = recorder();
    let sent = 0;
    const offer = C.buildOffer({ tx: "t6", id: 6, engine: "chromium", trigger: "download", hold: "determining-filename", item: item(), ctx: { method: "GET", requestId: "obs", tabId: 1, frameId: 0, requestHeaders: [], responseHeaders: [], redirects: [] }, sendContext: true });
    const rules = { enabled: false };
    const out = await C.chromiumHold({
      item: item(),
      offer,
      suggest: r.suggest,
      deps: { ...r, rules, prefilter: R.decide, sendOffer: async () => (sent++, {}) },
    });
    assert.deepStrictEqual(out, { path: "leave", reason: "prefilter:off", answered: true });
    assert.strictEqual(sent, 0);
  });

  await test("A25: Gecko take -> {cancel:true} + release request-cancelled; leave/timeout -> {}", async () => {
    const r = recorder();
    const offer = C.buildOffer({ tx: "g1", id: 1, engine: "gecko", trigger: "navigation", hold: "headers-received", item: null, ctx: { method: "GET", requestId: "obs", tabId: 1, frameId: 0, requestHeaders: [], responseHeaders: [], redirects: [] }, sendContext: true });
    offer.request.url = "https://x.example/a.zip";
    const take = await C.geckoHeadersHold({ offer, deps: { ...r, sendOffer: async () => ({ status: "verdict", verdict: "take" }) } });
    assert.deepStrictEqual(take.response, { cancel: true });
    assert.deepStrictEqual(r.calls, [["release", "request-cancelled", true]]);
    const leave = await C.geckoHeadersHold({ offer, deps: { ...r, sendOffer: async () => ({ status: "verdict", verdict: "leave" }) } });
    assert.deepStrictEqual(leave.response, {});
    const timers = fakeTimers();
    const p = C.geckoHeadersHold({ offer, deps: { ...r, timers, sendOffer: () => new Promise(() => {}) } });
    await Promise.resolve();
    timers.advance(C.VERDICT_BUDGET_MS);
    assert.deepStrictEqual((await p).response, {});
    assert.strictEqual(r.calls.length, 1, "only the take released");
  });

  await test("Gecko download heuristic", () => {
    const h = (pairs) => ({ responseHeaders: pairs.map(([name, value]) => ({ name, value })) });
    assert.ok(C.geckoLooksLikeDownload(h([["Content-Disposition", "attachment; filename=a.txt"], ["Content-Type", "text/plain"]])));
    assert.ok(C.geckoLooksLikeDownload(h([["Content-Type", "application/zip"]])));
    assert.ok(!C.geckoLooksLikeDownload(h([["Content-Type", "text/html; charset=utf-8"]])));
    assert.ok(!C.geckoLooksLikeDownload(h([["Content-Type", "image/png"]])));
    assert.ok(!C.geckoLooksLikeDownload(h([])));
  });

  await test("context cache: correlation, redirect, TTL 30 s, cap 256", () => {
    let now = 1000;
    const cache = C.createContextCache(() => now);
    cache.onBeforeRequest({ requestId: "9", url: "https://h.example/x?sig=1", method: "GET", tabId: 4, frameId: 0 });
    cache.onSendHeaders({ requestId: "9", url: "https://h.example/x?sig=1", requestHeaders: [{ name: "Cookie", value: "a=1" }, { name: "Authorization", value: "Bearer z" }, { name: "Accept", value: "*/*" }, { name: "Host", value: "h.example" }] });
    cache.onBeforeRedirect({ requestId: "9", url: "https://h.example/x?sig=1", redirectUrl: "https://cdn.example/x.zip" });
    cache.onHeadersReceived({ requestId: "9", url: "https://cdn.example/x.zip", statusCode: 200, responseHeaders: [{ name: "Content-Disposition", value: "attachment; filename=\"x.zip\"" }, { name: "Content-Type", value: "application/zip" }] });
    const hit = cache.match(["https://cdn.example/x.zip"], now + 500);
    assert.ok(hit && hit.requestId === "9");
    assert.strictEqual(cache.match(["https://cdn.example/x.zip"], now + 20000), null, "outside 10 s");
    now += 30001;
    assert.strictEqual(cache.size(), 0, "TTL");
    for (let i = 0; i < 300; i++) cache.onBeforeRequest({ requestId: String(i), url: `https://h.example/${i}` });
    assert.strictEqual(cache.size(), C.CONTEXT_CAP);
  });

  await test("Chromium POST download handoff keeps the original POST context", () => {
    let now = 1000;
    const cache = C.createContextCache(() => now);
    const url = "https://e.test/post.bin";
    cache.onBeforeRequest({ requestId: "77", url, method: "POST", type: "main_frame", requestBody: { formData: { a: ["1"] } } });
    cache.onSendHeaders({ requestId: "77", url, method: "POST", type: "main_frame", requestHeaders: [{ name: "Content-Type", value: "application/x-www-form-urlencoded" }, { name: "X-Cause", value: "form" }] });
    cache.onHeadersReceived({ requestId: "77", url, statusCode: 200, responseHeaders: [{ name: "Content-Disposition", value: "attachment; filename=post.bin" }, { name: "Content-Type", value: "application/octet-stream" }] });
    cache.onBeforeRequest({ requestId: "77", url, method: "GET", type: "other" });
    cache.onSendHeaders({ requestId: "77", url, method: "GET", type: "other", requestHeaders: [{ name: "Accept", value: "*/*" }] });
    const ctx = cache.match([url], now + 100);
    assert.strictEqual(ctx.method, "POST");
    assert.strictEqual(ctx.downloadRetry, true);
    assert.deepStrictEqual(ctx.body, { encoding: "form", data: JSON.stringify({ a: ["1"] }) });
    assert.deepStrictEqual(ctx.requestHeaders, [["Content-Type", "application/x-www-form-urlencoded"], ["X-Cause", "form"]]);
    const offer = C.buildOffer({ tx: "post-keep", id: 1, engine: "chromium", trigger: "download", hold: "determining-filename", item: null, ctx, sendContext: true });
    assert.strictEqual(offer.request.method, "POST");
    assert.strictEqual(R.decide(C.offerView(offer), { enabled: true, types: ["bin"], mimes: [], all_browser_downloads: true }).take, true);
  });

  await test("context match prefers the download-like POST over the browser handoff GET", () => {
    let now = 2000;
    const cache = C.createContextCache(() => now);
    const url = "https://e.test/post.bin";
    cache.onBeforeRequest({ requestId: "p", url, method: "POST", type: "main_frame", requestBody: { formData: { a: ["1"] } } });
    cache.onSendHeaders({ requestId: "p", url, method: "POST", type: "main_frame", requestHeaders: [{ name: "Content-Type", value: "application/x-www-form-urlencoded" }] });
    cache.onHeadersReceived({ requestId: "p", url, statusCode: 200, responseHeaders: [{ name: "Content-Disposition", value: "attachment; filename=post.bin" }, { name: "Content-Type", value: "application/octet-stream" }] });
    now += 150;
    cache.onBeforeRequest({ requestId: "g", url, method: "GET", type: "other" });
    const ctx = cache.match([url], now);
    assert.strictEqual(ctx.requestId, "p");
    assert.strictEqual(ctx.method, "POST");
  });

  await test("Gecko POST redirected 302 to a GET download offers GET without the body", () => {
    // Field case 2026-12-16: form POST -> 302 -> fs2 file host (GET only).
    // Keeping POST+body against final_url replayed POST at the file host: 405.
    let now = 3000;
    const cache = C.createContextCache(() => now);
    const postUrl = "https://filekeeper.example/download";
    const finalUrl = "https://fs2.example:8443/d/token";
    cache.onBeforeRequest({ requestId: "f", url: postUrl, method: "POST", type: "main_frame", requestBody: { formData: { id: ["1"] } } });
    cache.onSendHeaders({ requestId: "f", url: postUrl, method: "POST", type: "main_frame", requestHeaders: [{ name: "Content-Type", value: "application/x-www-form-urlencoded" }] });
    cache.onBeforeRedirect({ requestId: "f", url: postUrl, method: "POST", statusCode: 302, redirectUrl: finalUrl });
    cache.onBeforeRequest({ requestId: "f", url: finalUrl, method: "GET", type: "main_frame" });
    cache.onSendHeaders({ requestId: "f", url: finalUrl, method: "GET", type: "main_frame", requestHeaders: [{ name: "Accept", value: "*/*" }] });
    cache.onHeadersReceived({ requestId: "f", url: finalUrl, statusCode: 200, responseHeaders: [{ name: "Content-Disposition", value: "attachment; filename=movie.mkv" }, { name: "Content-Type", value: "video/x-matroska" }] });
    const ctx = cache.match([finalUrl], now + 100);
    assert.strictEqual(ctx.method, "GET");
    assert.strictEqual(ctx.body, null);
    const offer = C.buildOffer({ tx: "ff-302", id: 1, engine: "gecko", trigger: "navigation", hold: "headers", item: null, ctx, sendContext: true });
    assert.strictEqual(offer.request.method, "GET");
    assert.strictEqual(offer.request.body, null);
    assert.strictEqual(offer.request.final_url, finalUrl);
  });

  await test("POST redirected 307 keeps POST and body for the new URL", () => {
    let now = 4000;
    const cache = C.createContextCache(() => now);
    const postUrl = "https://e.test/start";
    const finalUrl = "https://cdn.example/post.bin";
    cache.onBeforeRequest({ requestId: "s", url: postUrl, method: "POST", type: "main_frame", requestBody: { formData: { a: ["1"] } } });
    cache.onBeforeRedirect({ requestId: "s", url: postUrl, method: "POST", statusCode: 307, redirectUrl: finalUrl });
    cache.onBeforeRequest({ requestId: "s", url: finalUrl, method: "POST", type: "main_frame", requestBody: { formData: { a: ["1"] } } });
    const ctx = cache.match([finalUrl], now + 100);
    assert.strictEqual(ctx.method, "POST");
    assert.deepStrictEqual(ctx.body, { encoding: "form", data: JSON.stringify({ a: ["1"] }) });
  });

  await test("browser-native timer functions stay bound inside the chromium hold", async () => {
    const browserSetTimeout = function (fn, ms) {
      if (this !== globalThis) throw new TypeError("Illegal invocation");
      return setTimeout(fn, ms);
    };
    const browserClearTimeout = function (id) {
      if (this !== globalThis) throw new TypeError("Illegal invocation");
      return clearTimeout(id);
    };
    const sent = [];
    const r = await C.chromiumHold({
      item: { id: 1 },
      offer: { tx: "timer-bind", request: { method: "POST" }, response: {}, source: {}, hints: {} },
      suggest: () => {},
      deps: {
        sendOffer: (offer) => {
          sent.push(offer.tx);
          return Promise.resolve({ status: "verdict", verdict: "leave" });
        },
        timers: { setTimeout: browserSetTimeout, clearTimeout: browserClearTimeout },
      },
    });
    assert.strictEqual(r.path, "leave");
    assert.deepStrictEqual(sent, ["timer-bind"]);
  });

  await test("rig regression: Chromium empty-form POST error must not fall back to v1", () => {
    const cache = C.createContextCache(() => 3100);
    const url = "https://e.test/post";
    cache.onBeforeRequest({ requestId: "21", url, method: "POST", type: "main_frame", requestBody: { error: "Unknown error." } });
    cache.onSendHeaders({ requestId: "21", url, method: "POST", type: "main_frame", requestHeaders: [{ name: "Content-Type", value: "application/x-www-form-urlencoded" }, { name: "Content-Length", value: "0" }] });
    cache.onHeadersReceived({ requestId: "21", url, method: "POST", statusCode: 200, responseHeaders: [{ name: "Content-Disposition", value: "attachment; filename=post.bin" }, { name: "Content-Type", value: "application/octet-stream" }, { name: "Content-Length", value: "2058" }] });
    const ctx = cache.match([url], 3100);
    assert.strictEqual(ctx.method, "POST");
    assert.deepStrictEqual(ctx.body, { encoding: "raw-base64", size: 0, data: "" });
    const offer = C.buildOffer({ tx: "rig-empty-post", id: 1, engine: "chromium", trigger: "download", hold: "determining-filename", item: null, ctx, sendContext: true });
    assert.strictEqual(offer.request.method, "POST");
    const decision = R.decide(C.offerView(offer), { enabled: true, types: ["bin"], mimes: [], all_browser_downloads: true });
    assert.strictEqual(decision.take, true, "v2 must own an empty form POST instead of leaving it to the v1 GET fallback");
  });

  await test("an empty POST body is replayable as zero bytes", () => {
    const cache = C.createContextCache(() => 3000);
    cache.onBeforeRequest({ requestId: "empty", url: "https://e.test/post.bin", method: "POST", type: "main_frame" });
    const ctx = cache.match(["https://e.test/post.bin"], 3000);
    assert.deepStrictEqual(ctx.body, { encoding: "raw-base64", size: 0, data: "" });
    const offer = C.buildOffer({ tx: "empty-post", id: 1, engine: "chromium", trigger: "download", hold: "determining-filename", item: null, ctx, sendContext: true });
    assert.strictEqual(C.offerView(offer).body_replayable, true);
  });

  await test("offer shape: context filtered, sendContext off strips credentials", () => {
    const cache = C.createContextCache(() => 5);
    cache.onBeforeRequest({ requestId: "1", url: "https://h.example/x", method: "GET" });
    cache.onSendHeaders({ requestId: "1", url: "https://h.example/x", requestHeaders: [{ name: "Cookie", value: "s=1" }, { name: "Authorization", value: "Bearer z" }, { name: "Accept", value: "*/*" }, { name: "Proxy-Authorization", value: "p" }, { name: "User-Agent", value: "UA/9" }] });
    cache.onHeadersReceived({ requestId: "1", url: "https://h.example/x", statusCode: 200, responseHeaders: [{ name: "Content-Length", value: "1234" }, { name: "Content-Disposition", value: "attachment; filename*=UTF-8''r%C3%A9sum%C3%A9.pdf" }] });
    const ctx = cache.match(["https://h.example/x"], 5);
    const on = C.buildOffer({ tx: "t", id: 1, engine: "chromium", trigger: "download", hold: "determining-filename", item: null, ctx, sendContext: true });
    assert.deepStrictEqual(on.request.headers, [["Authorization", "Bearer z"], ["Accept", "*/*"]]);
    assert.strictEqual(on.request.cookies, "s=1");
    assert.strictEqual(on.request.user_agent, "UA/9");
    assert.strictEqual(on.response.content_length, 1234);
    assert.strictEqual(on.response.disposition_filename, "résumé.pdf");
    const off = C.buildOffer({ tx: "t", id: 1, engine: "chromium", trigger: "download", hold: "determining-filename", item: null, ctx, sendContext: false });
    assert.deepStrictEqual(off.request.headers, [["Accept", "*/*"]]);
    assert.strictEqual(off.request.cookies, null);
    // The prefilter view of a download offer takes it with default rules.
    const vectors = require(path.join(__dirname, "..", "..", "crates", "core", "tests", "data", "capture_rules_vectors.json"));
    assert.strictEqual(R.decide(C.offerView(on), vectors.base_rules).take, true);
  });

  await test("POST body over 256 KiB is marked truncated (A22 source side)", () => {
    const cache = C.createContextCache(() => 1);
    cache.onBeforeRequest({ requestId: "p", url: "https://x.example/export", method: "POST", requestBody: { raw: [{ bytes: new ArrayBuffer(C.BODY_CAP_BYTES + 1) }] } });
    const ctx = cache.match(["https://x.example/export"], 1);
    const offer = C.buildOffer({ tx: "t", id: 1, engine: "chromium", trigger: "download", hold: "determining-filename", item: null, ctx, sendContext: true });
    assert.strictEqual(offer.request.method, "POST");
    assert.strictEqual(offer.request.body_truncated, true);
    assert.strictEqual(R.decide(C.offerView(offer), { enabled: true, types: ["zip"], mimes: [], all_browser_downloads: true }).reason, "not-replayable");
  });

  await test("A21 source side: a small raw POST body travels as base64 bytes", () => {
    const cache = C.createContextCache(() => 1000);
    const bytes = new TextEncoder().encode('{"q":"x"}').buffer;
    cache.onBeforeRequest({ requestId: "p1", url: "https://e.test/export", method: "post", requestBody: { raw: [{ bytes }] } });
    const ctx = cache.match(["https://e.test/export"], 1000);
    assert.strictEqual(ctx.method, "POST");
    assert.strictEqual(ctx.body.encoding, "raw-base64");
    assert.strictEqual(ctx.body.size, 9);
    assert.strictEqual(Buffer.from(ctx.body.data, "base64").toString(), '{"q":"x"}');
  });

  await test("A26 reissue options carry context headers and urlencoded POST body", () => {
    const offer = {
      request: {
        url: "https://x.example/export",
        final_url: "https://cdn.example/export.bin",
        method: "POST",
        headers: [
          ["X-Debug", "yes"],
          ["Authorization", "Bearer token"],
          ["Cookie", "never-copied"],
          ["Range", "bytes=0-"],
        ],
        body: { encoding: "form", data: JSON.stringify({ a: ["1"], b: ["hello world"] }) },
      },
    };
    // POST re-issues at the original URL: the body belongs there, and
    // the browser follows the redirect again (final_url may be GET-only).
    assert.deepStrictEqual(C.reissueDownloadOptions(offer), {
      url: "https://x.example/export",
      method: "POST",
      headers: [
        { name: "X-Debug", value: "yes" },
        { name: "Authorization", value: "Bearer token" },
      ],
      body: "a=1&b=hello+world",
    });
    const raw = {
      request: { url: "https://x.example/raw", method: "POST", headers: [], body: { encoding: "raw-base64", data: "//4=" } },
    };
    const rawOptions = C.reissueDownloadOptions(raw);
    assert.strictEqual(rawOptions.body, undefined, "raw bytes are not mangled into UTF-8 text");
  });

  // ------------------------------------------------------------ transport
  function fakeWsClass(behaviour) {
    const opened = [];
    class FakeWs {
      constructor(url, protocol) {
        this.url = url;
        this.protocol = protocol;
        this.sent = [];
        opened.push(this);
        Promise.resolve().then(() => behaviour.open(this));
      }
      send(text) {
        const msg = JSON.parse(text);
        this.sent.push(msg);
        Promise.resolve().then(() => behaviour.message(this, msg));
      }
      close() {
        this.closed = true;
      }
      reply(obj) {
        this.onmessage({ data: JSON.stringify(obj) });
      }
    }
    return { FakeWs, opened };
  }

  const goodServer = (token) => ({
    open(ws) {
      ws.onopen();
    },
    message(ws, msg) {
      if (msg.op === "pair") {
        if (msg.token === token) ws.reply({ v: 2, op: "pair", ok: true });
        else ws.onclose({ code: 4401 });
        return;
      }
      if (msg.op === "hello") ws.reply({ v: 2, op: "hello", id: msg.id, status: "ok", caps: ["offer"] });
      if (msg.op === "offer") ws.reply({ v: 2, op: "offer", id: msg.id, tx: msg.tx, status: "verdict", verdict: "take" });
    },
  });

  await test("transport: NM hello bootstraps the WS, which then carries requests with ids", async () => {
    let cached = null;
    const nm = [];
    const { FakeWs, opened } = fakeWsClass(goodServer("tok-1"));
    const t = C.createV2Transport({
      caller: "chromium:abc",
      engine: "chromium",
      WebSocketCtor: FakeWs,
      getCached: () => cached,
      setCached: (v) => (cached = v),
      nativeRequest: async (msg) => (nm.push(msg.op), { v: 2, op: "hello", status: "ok", caps: ["offer"], ws: { port: 39713, subprotocol: "udm.capture.v2", token: "tok-1", caller: "chromium:reg" } }),
    });
    assert.strictEqual(await t.connect(), "ws");
    assert.deepStrictEqual(nm, ["hello"]);
    assert.deepStrictEqual(cached, { port: 39713, token: "tok-1", caller: "chromium:reg" });
    assert.strictEqual(opened[0].url, "ws://127.0.0.1:39713/capture");
    assert.strictEqual(opened[0].protocol, C.WS_SUBPROTOCOL);
    // The pair names the registered caller from hello, not the local guess.
    assert.deepStrictEqual(opened[0].sent[0], { v: 2, op: "pair", token: "tok-1", caller: "chromium:reg" });
    const reply = await t.request({ v: 2, op: "offer", tx: "t1" });
    assert.strictEqual(reply.verdict, "take");
    assert.strictEqual(typeof opened[0].sent[1].id, "number");
  });

  await test("transport: connect is idempotent on a live socket", async () => {
    const { FakeWs, opened } = fakeWsClass(goodServer("tok-live"));
    const t = C.createV2Transport({
      caller: "chromium:abc",
      engine: "chromium",
      WebSocketCtor: FakeWs,
      getCached: () => ({ port: 39713, token: "tok-live", caller: "chromium:abc" }),
      setCached: () => {},
      nativeRequest: async () => ({ v: 2, status: "unavailable" }),
    });
    assert.strictEqual(await t.connect(), "ws");
    assert.strictEqual(await t.connect(), "ws");
    assert.strictEqual(await t.connect(), "ws");
    assert.strictEqual(opened.length, 1, "a live WS must not be re-paired for every caller");
    assert.strictEqual(opened[0].sent.filter((m) => m.op === "hello").length, 1);
  });

  await test("transport: a stale cached token (4401) falls back to NM bootstrap", async () => {
    let cached = { port: 39713, token: "old" };
    const { FakeWs } = fakeWsClass(goodServer("new"));
    const t = C.createV2Transport({
      caller: "chromium:abc",
      engine: "chromium",
      WebSocketCtor: FakeWs,
      getCached: () => cached,
      setCached: (v) => (cached = v),
      nativeRequest: async () => ({ v: 2, op: "hello", status: "ok", caps: ["offer"], ws: { port: 39713, token: "new" } }),
    });
    assert.strictEqual(await t.connect(), "ws");
    assert.deepStrictEqual(cached, { port: 39713, token: "new", caller: "chromium:abc" });
  });

  await test("A9 (extension side): WS refused -> v2 over native messaging", async () => {
    const refusing = fakeWsClass({ open(ws) { ws.onerror(); }, message() {} });
    const nmSent = [];
    const t = C.createV2Transport({
      caller: "chromium:abc",
      engine: "chromium",
      WebSocketCtor: refusing.FakeWs,
      getCached: () => null,
      setCached: () => {},
      nativeRequest: async (msg) => {
        nmSent.push(msg.op);
        if (msg.op === "hello") return { v: 2, op: "hello", status: "ok", caps: ["offer"], ws: { port: 1, token: "x" } };
        return { v: 2, op: msg.op, status: "verdict", verdict: "take" };
      },
    });
    assert.strictEqual(await t.connect(), "nm");
    const reply = await t.request({ v: 2, op: "offer", tx: "t" });
    assert.strictEqual(reply.verdict, "take");
    assert.deepStrictEqual(nmSent, ["hello", "offer"]);
  });

  await test("transport: an old app (no offer cap) leaves v2 off; unavailable likewise", async () => {
    for (const helloReply of [{ v: 1, op: "hello", status: "ok" }, { v: 2, status: "unavailable" }]) {
      const t = C.createV2Transport({ caller: "c", engine: "chromium", WebSocketCtor: null, getCached: () => null, setCached: () => {}, nativeRequest: async () => helloReply });
      assert.strictEqual(await t.connect(), "none");
    }
  });

  await test("transport: server events reach onEvent; a dropped socket fails pending requests", async () => {
    const events = [];
    let sockRef = null;
    const { FakeWs } = fakeWsClass({
      open(ws) {
        sockRef = ws;
        ws.onopen();
      },
      message(ws, msg) {
        if (msg.op === "pair") ws.reply({ v: 2, op: "pair", ok: true });
      },
    });
    const t = C.createV2Transport({
      caller: "c",
      engine: "chromium",
      WebSocketCtor: FakeWs,
      onEvent: (e) => events.push(e.status),
      getCached: () => ({ port: 2, token: "k" }),
      setCached: () => {},
      nativeRequest: async () => ({ v: 2, status: "ok", caps: ["offer"] }),
    });
    const connecting = t.connect();
    await new Promise((r) => setImmediate(r));
    sockRef.reply({ v: 2, op: "hello", id: 1, status: "ok", caps: ["offer"] });
    assert.strictEqual(await connecting, "ws");
    sockRef.reply({ v: 2, op: "event", tx: "t", status: "committed", task_ref: "7" });
    assert.deepStrictEqual(events, ["committed"]);
    const pending = t.request({ v: 2, op: "query", tx: "t" });
    sockRef.onclose({ code: 1006 });
    assert.strictEqual((await pending).status, "unavailable");
    assert.strictEqual(t.mode(), "nm");
  });

  await test("transport: 20 s ping keepalive on WS, stopped when the socket drops", async () => {
    let tick = null;
    let cleared = false;
    let sockRef = null;
    const { FakeWs } = fakeWsClass({
      open(ws) {
        sockRef = ws;
        ws.onopen();
      },
      message(ws, msg) {
        if (msg.op === "pair") ws.reply({ v: 2, op: "pair", ok: true });
        if (msg.op === "ping") ws.reply({ v: 2, op: "ping", id: msg.id, status: "ok" });
      },
    });
    const timers = {
      setTimeout,
      clearTimeout,
      setInterval: (fn, ms) => {
        assert.strictEqual(ms, C.WS_KEEPALIVE_MS);
        tick = fn;
        return 1;
      },
      clearInterval: () => (cleared = true),
    };
    const t = C.createV2Transport({
      caller: "c",
      engine: "chromium",
      timers,
      WebSocketCtor: FakeWs,
      getCached: () => null,
      setCached: () => {},
      nativeRequest: async () => ({ v: 2, status: "ok", caps: ["offer"], ws: { port: 3, token: "k" } }),
    });
    assert.strictEqual(await t.connect(), "ws");
    tick();
    await new Promise((r) => setImmediate(r));
    assert.ok(sockRef.sent.some((m) => m.op === "ping" && typeof m.id === "number"));
    sockRef.onclose({ code: 1006 });
    assert.ok(cleared);
  });

  await test("A9 (extension side): over NM the outcome comes from query polling", async () => {
    let queries = 0;
    const t = C.createV2Transport({
      caller: "c",
      engine: "chromium",
      timers: { setTimeout: (fn, ms) => setTimeout(fn, ms >= 5000 ? ms : 0), clearTimeout },
      WebSocketCtor: null,
      getCached: () => null,
      setCached: () => {},
      nativeRequest: async (msg) => {
        if (msg.op === "hello") return { v: 2, status: "ok", caps: ["offer"] };
        queries += 1;
        return { v: 2, op: "query", tx: msg.tx, status: queries < 3 ? "pending" : "committed" };
      },
    });
    assert.strictEqual(await t.connect(), "nm");
    const outcome = await t.awaitOutcome("tx-9", 5000);
    assert.strictEqual(outcome.status, "committed");
    assert.strictEqual(queries, 3);
  });

  await test("transport: on WS a pushed terminal event settles awaitOutcome", async () => {
    let sockRef = null;
    const { FakeWs } = fakeWsClass({
      open(ws) {
        sockRef = ws;
        ws.onopen();
      },
      message(ws, msg) {
        if (msg.op === "pair") ws.reply({ v: 2, op: "pair", ok: true });
      },
    });
    const t = C.createV2Transport({
      caller: "c",
      engine: "chromium",
      WebSocketCtor: FakeWs,
      getCached: () => null,
      setCached: () => {},
      nativeRequest: async () => ({ v: 2, status: "ok", caps: ["offer"], ws: { port: 4, token: "k" } }),
    });
    assert.strictEqual(await t.connect(), "ws");
    const waiting = t.awaitOutcome("tx-5", 5000);
    sockRef.reply({ v: 2, op: "event", tx: "tx-5", status: "returned" });
    assert.strictEqual((await waiting).status, "returned");
  });

  await test("transport: on WS query polling still settles awaitOutcome without an event emitter", async () => {
    let sockRef = null;
    let queries = 0;
    const { FakeWs } = fakeWsClass({
      open(ws) {
        sockRef = ws;
        ws.onopen();
      },
      message(ws, msg) {
        if (msg.op === "pair") ws.reply({ v: 2, op: "pair", ok: true });
        if (msg.op === "query") {
          queries += 1;
          ws.reply({ v: 2, op: "query", id: msg.id, tx: msg.tx, status: queries < 2 ? "prepared" : "recovery-required" });
        }
      },
    });
    const t = C.createV2Transport({
      caller: "c",
      engine: "chromium",
      WebSocketCtor: FakeWs,
      getCached: () => null,
      setCached: () => {},
      nativeRequest: async () => ({ v: 2, status: "ok", caps: ["offer"], ws: { port: 4, token: "k" } }),
    });
    assert.strictEqual(await t.connect(), "ws");
    const outcome = await t.awaitOutcome("tx-ws-poll", 5000);
    assert.strictEqual(outcome.status, "recovery-required");
    assert.ok(queries >= 2, `polling ran on WS, got ${queries}`);
  });

  await test("transport: on NM it re-tries the cached WS at most every 30 s", async () => {
    let now = 0;
    let wsUp = false;
    const { FakeWs, opened } = fakeWsClass({
      open(ws) {
        if (wsUp) ws.onopen();
        else ws.onerror();
      },
      message(ws, msg) {
        if (msg.op === "pair") ws.reply({ v: 2, op: "pair", ok: true });
        if (msg.op === "offer") ws.reply({ v: 2, op: "offer", id: msg.id, status: "verdict", verdict: "take" });
      },
    });
    const nmOps = [];
    const t = C.createV2Transport({
      caller: "c",
      engine: "chromium",
      now: () => now,
      WebSocketCtor: FakeWs,
      getCached: () => ({ port: 5, token: "k", caller: "c" }),
      setCached: () => {},
      nativeRequest: async (msg) => {
        nmOps.push(msg.op);
        if (msg.op === "hello") return { v: 2, status: "ok", caps: ["offer"], ws: { port: 5, token: "k" } };
        return { v: 2, status: "verdict", verdict: "leave" };
      },
    });
    assert.strictEqual(await t.connect(), "nm");
    const triesAfterConnect = opened.length;
    wsUp = true;
    now = 10000; // inside the window: no new attempt
    await t.request({ v: 2, op: "offer", tx: "a" });
    assert.strictEqual(opened.length, triesAfterConnect);
    now = 40000; // past the window: one background attempt
    await t.request({ v: 2, op: "offer", tx: "b" });
    for (let i = 0; i < 10 && t.mode() !== "ws"; i++) await new Promise((r) => setImmediate(r));
    assert.strictEqual(opened.length, triesAfterConnect + 1);
    assert.strictEqual(t.mode(), "ws");
    const reply = await t.request({ v: 2, op: "offer", tx: "c" });
    assert.strictEqual(reply.verdict, "take", "now served over the WS");
  });

  console.log(`${passed} tests passed`);
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
