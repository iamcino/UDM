"use strict";
/*
 * 0.7.0 capture wiring in background.js (I6/I7): the v2 hold runs only
 * when the app's hello lists `offer`; take cancels + erases + releases,
 * leave calls suggest() exactly once and touches nothing, and no v1 flow
 * runs on top. Also pins that every background script listed in the
 * Firefox manifest loads in one shared lexical scope.
 * Run:  node extension/tests/capture-wiring.test.js
 */
const assert = require("node:assert");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

let passed = 0;
async function test(name, fn) {
  await fn();
  passed += 1;
  console.log(`ok - ${name}`);
}

const read = (file) => fs.readFileSync(path.join(__dirname, "..", file), "utf8");
const tick = () => new Promise((r) => setTimeout(r, 20));

function chromeScope({ verdict, caps, tab, firefox, app }) {
  // `app` models the UDM process behind the host (leg-c cold start):
  //   state "v2" (default) | "down" (pipe unreachable) | "v1" (no offer cap)
  //   startsOnOffer: the state an `offer` autostarts the app into (host
  //   D2.2: offer/prepare may start UDM, hello never does), or null.
  const appState = app || { state: "v2", startsOnOffer: null };
  const sent = [];
  const calls = [];
  const created = [];
  const determining = [];
  const downloads = [];
  const returnTxs = new Set();
  const tabUpdates = [];
  const runtimeMessages = [];
  let runtimeMessageListener = null;
  const webRequest = {};
  const wrEvent = (name) => ({ addListener: (fn) => (webRequest[name] = fn) });
  let onMessage = null;
  const port = {
    postMessage(msg) {
      sent.push(msg);
      let reply;
      if (msg.op === "offer" && appState.state === "down" && appState.startsOnOffer) appState.state = appState.startsOnOffer;
      if (appState.state === "down" && msg.v === 2) reply = { v: 2, op: msg.op, tx: msg.tx, status: "unavailable" };
      else if (appState.state === "down") reply = { v: msg.v, op: msg.op, tx: msg.tx, status: "unavailable" };
      else if (msg.op === "hello" && msg.v === 2 && appState.state === "v1") reply = { v: 1, op: "hello", status: "ok" };
      else if (msg.op === "hello" && msg.v === 2) reply = { v: 2, op: "hello", status: "ok", caps, rules: null };
      else if (msg.op === "hello") reply = { v: 1, op: "hello", status: "ok" };
      else if (msg.op === "offer" && appState.state === "v1") reply = { v: 1, op: "offer", tx: msg.tx, status: "conflict" };
      else if (msg.op === "offer") reply = { v: 2, op: "offer", tx: msg.tx, status: "verdict", verdict, reason: "type" };
      else if (msg.op === "release") reply = { v: 2, op: "release", tx: msg.tx, status: "prepared" };
      else if (msg.op === "return") {
        returnTxs.add(msg.tx);
        reply = { v: 2, op: "return", tx: msg.tx, status: "returned" };
      } else if (msg.op === "query" && returnTxs.has(msg.tx)) reply = { v: 2, op: "query", tx: msg.tx, status: "returned" };
      else reply = { v: msg.v, op: msg.op, tx: msg.tx, status: "pending" };
      setTimeout(() => onMessage && onMessage(reply), 1);
    },
    disconnect() {},
    onMessage: { addListener: (fn) => (onMessage = fn) },
    onDisconnect: { addListener() {} },
  };
  const api = {
    storage: { local: { get: async () => ({}), set: async () => {} } },
    downloads: {
      onCreated: { addListener: (fn) => created.push(fn) },
      onDeterminingFilename: { addListener: (fn) => determining.push(fn) },
      cancel: async (id) => calls.push(["cancel", id]),
      search: async () => [{ state: "interrupted" }],
      erase: async (q) => calls.push(["erase", q.id]),
      download: async (options) => {
        downloads.push(options);
        calls.push(["download", options]);
        return 99;
      },
    },
    webRequest: {
      onBeforeRequest: wrEvent("onBeforeRequest"),
      onSendHeaders: wrEvent("onSendHeaders"),
      onBeforeRedirect: wrEvent("onBeforeRedirect"),
      onHeadersReceived: wrEvent("onHeadersReceived"),
    },
    tabs: {
      get: async () => tab || ({ id: 3, url: "about:blank" }),
      update: async (tabId, props) => tabUpdates.push([tabId, props]),
    },
    permissions: { contains: async () => true },
    runtime: {
      lastError: undefined,
      id: "nfhcgogppockkjnjkhpmncjakpanjebl",
      getBrowserInfo: firefox ? async () => ({ name: "Firefox" }) : undefined,
      getManifest: () => ({ version: "0.7.0" }),
      getURL: (p) => "chrome-extension://nfhcgogppockkjnjkhpmncjakpanjebl/" + p,
      connectNative: () => port,
      onMessage: { addListener: (fn) => (runtimeMessageListener = fn) },
    },
  };
  const ctx = vm.createContext({ setTimeout, clearTimeout, console, URL });
  ctx.chrome = api;
  ctx.browser = api;
  ctx.importScripts = (file) => vm.runInContext(read(file), ctx, { filename: file });
  vm.runInContext(read("background.js"), ctx, { filename: "background.js" });
  return {
    sent,
    calls,
    created,
    determining,
    downloads,
    returnTxs,
    webRequest,
    tabUpdates,
    runtimeMessages,
    sendRuntimeMessage(msg) {
      return new Promise((resolve) => runtimeMessageListener(msg, {}, resolve));
    },
  };
}

const ITEM = {
  id: 7,
  url: "https://example.com/file.zip",
  finalUrl: "https://example.com/file.zip",
  filename: "file.zip",
  mime: "application/zip",
  totalBytes: 5000000,
  state: "in_progress",
};

const POST_ITEM = {
  id: 8,
  url: "http://127.0.0.1:18766/post",
  finalUrl: "http://127.0.0.1:18766/post",
  referrer: "http://127.0.0.1:18766/",
  filename: "post.bin",
  mime: "application/octet-stream",
  totalBytes: 2058,
  state: "in_progress",
};

/** The rig's form POST as Chromium's webRequest reports it (empty form). */
function postRequest(s, id) {
  const url = POST_ITEM.url;
  s.webRequest.onBeforeRequest({ requestId: id, url, method: "POST", type: "main_frame", tabId: 3, frameId: 0, requestBody: { formData: {} } });
  s.webRequest.onSendHeaders({
    requestId: id,
    url,
    method: "POST",
    type: "main_frame",
    requestHeaders: [
      { name: "Content-Type", value: "application/x-www-form-urlencoded" },
      { name: "Origin", value: "http://127.0.0.1:18766" },
      { name: "User-Agent", value: "Mozilla/5.0 rig" },
    ],
  });
  s.webRequest.onHeadersReceived({
    requestId: id,
    url,
    statusCode: 200,
    responseHeaders: [
      { name: "Content-Type", value: "application/octet-stream" },
      { name: "Content-Disposition", value: 'attachment; filename="post.bin"' },
      { name: "Content-Length", value: "2058" },
    ],
  });
}

/** Let the startup connect settle (it fails while the app is down). */
async function settleStartup(s) {
  for (let i = 0; i < 20 && !s.sent.some((m) => m.v === 2 && m.op === "hello"); i++) await tick();
  await tick();
  await tick();
}

(async () => {
  await test("take: the hold cancels + erases + releases; suggest is not called; no v1 flow", async () => {
    const s = chromeScope({ verdict: "take", caps: ["offer", "release", "return"] });
    for (let i = 0; i < 20 && !s.sent.some((m) => m.v === 2 && m.op === "hello"); i++) await tick();
    await tick();
    assert.strictEqual(s.determining.length, 1);
    // Observed request context (host permission granted): method known.
    s.webRequest.onBeforeRequest({ requestId: "take1", url: ITEM.url, method: "GET", tabId: 3, frameId: 0 });
    // onCreated precedes onDeterminingFilename: the v1 flow must stand back.
    s.created[0](ITEM);
    let suggested = 0;
    const ret = s.determining[0](ITEM, () => (suggested += 1));
    assert.strictEqual(ret, true, "async suggest must be announced");
    for (let i = 0; i < 30 && !s.sent.some((m) => m.op === "release"); i++) await tick();
    const ops = s.sent.map((m) => `${m.v}:${m.op}`);
    assert.ok(ops.includes("2:offer"), ops.join(","));
    assert.ok(!ops.includes("1:prepare"), "no v1 prepare: " + ops.join(","));
    const release = s.sent.find((m) => m.op === "release");
    assert.strictEqual(release.browser_cancelled, true);
    assert.strictEqual(release.how, "download-erased");
    assert.deepStrictEqual(s.calls, [
      ["cancel", 7],
      ["erase", 7],
    ]);
    assert.strictEqual(suggested, 0);
    const offer = s.sent.find((m) => m.op === "offer");
    assert.strictEqual(offer.source.hold, "filename");
    assert.strictEqual(offer.source.download_id, "7");
  });

  await test("leave: suggest exactly once, the browser download is untouched", async () => {
    const s = chromeScope({ verdict: "leave", caps: ["offer", "release", "return"] });
    for (let i = 0; i < 20 && !s.sent.some((m) => m.v === 2 && m.op === "hello"); i++) await tick();
    await tick();
    s.created[0](ITEM);
    let suggested = 0;
    s.determining[0](ITEM, () => (suggested += 1));
    for (let i = 0; i < 30 && suggested === 0; i++) await tick();
    await tick();
    assert.strictEqual(suggested, 1);
    assert.deepStrictEqual(s.calls, []);
    assert.ok(!s.sent.some((m) => m.op === "release" || m.op === "prepare"));
  });

  await test("A26 wiring: `returned` re-issues one browser download with captured context headers", async () => {
    const s = chromeScope({ verdict: "take", caps: ["offer", "release", "return"] });
    for (let i = 0; i < 20 && !s.sent.some((m) => m.v === 2 && m.op === "hello"); i++) await tick();
    await tick();
    s.webRequest.onBeforeRequest({ requestId: "r26", url: ITEM.url, method: "GET", tabId: 3, frameId: 0 });
    s.webRequest.onSendHeaders({
      requestId: "r26",
      url: ITEM.url,
      method: "GET",
      requestHeaders: [
        { name: "X-Debug", value: "yes" },
        { name: "Authorization", value: "Bearer token" },
        { name: "Cookie", value: "session=secret" },
        { name: "Referer", value: "https://x.example/page" },
        { name: "User-Agent", value: "browser" },
      ],
    });
    let suggested = 0;
    s.determining[0](ITEM, () => (suggested += 1));
    for (let i = 0; i < 30 && !s.sent.some((m) => m.op === "release"); i++) await tick();
    const offer = s.sent.find((m) => m.op === "offer");
    assert.strictEqual(JSON.stringify(offer.request.headers), JSON.stringify([
      ["X-Debug", "yes"],
      ["Authorization", "Bearer token"],
    ]));
    assert.strictEqual(offer.request.cookies, "session=secret");
    s.returnTxs.add(offer.tx);
    for (let i = 0; i < 80 && s.downloads.length === 0; i++) await tick();
    assert.strictEqual(s.downloads.length, 1, "exactly one browser re-issue");
    assert.strictEqual(s.downloads[0].url, ITEM.finalUrl);
    assert.strictEqual(JSON.stringify(s.downloads[0].headers), JSON.stringify([
      { name: "X-Debug", value: "yes" },
      { name: "Authorization", value: "Bearer token" },
    ]));
    assert.strictEqual(s.downloads[0].method, undefined);
    assert.strictEqual(suggested, 0);
  });

  await test("A30 wiring: a blank download tab bounces to sent.html only after the take", async () => {
    const s = chromeScope({ verdict: "take", caps: ["offer", "release", "return"] });
    for (let i = 0; i < 20 && !s.sent.some((m) => m.v === 2 && m.op === "hello"); i++) await tick();
    await tick();
    s.webRequest.onBeforeRequest({ requestId: "r30", url: ITEM.url, method: "GET", tabId: 3, frameId: 0 });
    let suggested = 0;
    s.determining[0](ITEM, () => (suggested += 1));
    for (let i = 0; i < 30 && !s.sent.some((m) => m.op === "release"); i++) await tick();
    for (let i = 0; i < 30 && s.tabUpdates.length === 0; i++) await tick();
    assert.strictEqual(s.tabUpdates.length, 1);
    assert.strictEqual(s.tabUpdates[0][0], 3);
    const offer = s.sent.find((m) => m.op === "offer");
    assert.strictEqual(
      s.tabUpdates[0][1].url,
      "chrome-extension://nfhcgogppockkjnjkhpmncjakpanjebl/sent.html#" + encodeURIComponent(offer.tx),
    );
    assert.ok(s.sent.findIndex((m) => m.op === "release") >= 0, "the release precedes the navigation bounce");
    assert.strictEqual(suggested, 0);
  });

  await test("A30 safety: a hidden-url or real-document tab is never navigated away", async () => {
    for (const tab of [
      { id: 3 }, // privileged url omitted: unknown, therefore unsafe
      { id: 3, url: "https://example.com/article" },
      { id: 3, url: "https://example.com/article", pendingUrl: "about:blank" },
    ]) {
      const s = chromeScope({ verdict: "take", caps: ["offer", "release", "return"], tab });
      for (let i = 0; i < 20 && !s.sent.some((m) => m.v === 2 && m.op === "hello"); i++) await tick();
      await tick();
      s.webRequest.onBeforeRequest({ requestId: "r30safe", url: ITEM.url, method: "GET", tabId: 3, frameId: 0 });
      s.determining[0](ITEM, () => {});
      for (let i = 0; i < 30 && !s.sent.some((m) => m.op === "release"); i++) await tick();
      await tick();
      assert.strictEqual(s.tabUpdates.length, 0, `must not navigate ${JSON.stringify(tab)}`);
    }
  });

  await test("A30 browser new-tab surfaces are treated as disposable blank documents", async () => {
    for (const url of ["about:newtab", "chrome://newtab/", "edge://newtab/"]) {
      const s = chromeScope({ verdict: "take", caps: ["offer", "release", "return"], tab: { id: 3, url } });
      for (let i = 0; i < 20 && !s.sent.some((m) => m.v === 2 && m.op === "hello"); i++) await tick();
      await tick();
      s.webRequest.onBeforeRequest({ requestId: "r30ntp", url: ITEM.url, method: "GET", tabId: 3, frameId: 0 });
      s.determining[0](ITEM, () => {});
      for (let i = 0; i < 30 && s.tabUpdates.length === 0; i++) await tick();
      assert.strictEqual(s.tabUpdates.length, 1, `must bounce ${url}`);
    }
  });

  await test("sent.html return action emits wire return and still re-issues exactly once", async () => {
    const s = chromeScope({ verdict: "take", caps: ["offer", "release", "return"] });
    for (let i = 0; i < 20 && !s.sent.some((m) => m.v === 2 && m.op === "hello"); i++) await tick();
    await tick();
    s.webRequest.onBeforeRequest({ requestId: "r27", url: ITEM.url, method: "GET", tabId: 3, frameId: 0 });
    s.determining[0](ITEM, () => {});
    for (let i = 0; i < 30 && !s.sent.some((m) => m.op === "release"); i++) await tick();
    const offer = s.sent.find((m) => m.op === "offer");
    const reply = await s.sendRuntimeMessage({ type: "udm-sent-return", tx: offer.tx });
    assert.strictEqual(reply.ok, true);
    assert.strictEqual(reply.status, "returned");
    assert.ok(s.sent.some((m) => m.op === "return" && m.tx === offer.tx));
    for (let i = 0; i < 80 && s.downloads.length === 0; i++) await tick();
    await tick();
    assert.strictEqual(s.downloads.length, 1, "reply path and outcome watcher share the one-shot re-issue guard");
    const status = await s.sendRuntimeMessage({ type: "udm-sent-status", tx: offer.tx });
    assert.strictEqual(status.ok, true);
    assert.strictEqual(status.case.status, "returned");
    assert.strictEqual(status.case.host, "example.com");
  });

  await test("A27 wiring: a Firefox browser re-issue is not captured again", async () => {
    const s = chromeScope({ verdict: "take", caps: ["offer", "release", "return"], firefox: true });
    for (let i = 0; i < 30 && !s.sent.some((m) => m.v === 2 && m.op === "hello"); i++) await tick();
    await tick();
    const headers = [{ name: "Content-Disposition", value: 'attachment; filename="file.zip"' }];
    s.webRequest.onBeforeRequest({ requestId: "fx-r1", url: ITEM.url, method: "GET", tabId: 3, frameId: 0 });
    const first = await s.webRequest.onHeadersReceived({
      requestId: "fx-r1", url: ITEM.url, method: "GET", tabId: 3, frameId: 0, statusCode: 200, responseHeaders: headers,
    });
    assert.strictEqual(first && first.cancel, true);
    for (let i = 0; i < 30 && !s.sent.some((m) => m.op === "release"); i++) await tick();
    const offer = s.sent.find((m) => m.op === "offer");
    const reply = await s.sendRuntimeMessage({ type: "udm-sent-return", tx: offer.tx });
    assert.strictEqual(reply.ok, true);
    for (let i = 0; i < 80 && s.downloads.length === 0; i++) await tick();
    const offerCount = s.sent.filter((m) => m.op === "offer").length;

    s.webRequest.onBeforeRequest({ requestId: "fx-r2", url: ITEM.url, method: "GET", tabId: 3, frameId: 0 });
    const second = await s.webRequest.onHeadersReceived({
      requestId: "fx-r2", url: ITEM.url, method: "GET", tabId: 3, frameId: 0, statusCode: 200, responseHeaders: headers,
    });
    assert.strictEqual(second && Object.keys(second).length, 0, "the re-issued response is left to the browser");
    await tick();
    assert.strictEqual(s.sent.filter((m) => m.op === "offer").length, offerCount, "no second offer/task is created");
  });

  await test("sent.html is a live localizable status surface with explicit actions", () => {
    const html = read("sent.html");
    const js = read("sent.js");
    const css = read("sent.css");
    const themeCss = read("theme.css");
    assert.ok(html.includes('role="status"'), "UX-ANNOUNCE-01 live status role");
    assert.ok(html.includes('aria-live="polite"'), "UX-ANNOUNCE-01 polite live region");
    assert.ok(html.includes('role="alert"'), "UX-ERROR-01 inline alert");
    assert.ok(html.includes('tabindex="-1"'), "UX-FOCUS-01 deterministic initial focus target");
    assert.ok(html.includes("strings.js") && html.includes("sent.js"), "EN/VI strings and external script");
    assert.ok(js.includes("sent_return_browser") && js.includes("sent_show"), "both required actions render");
    assert.ok(js.includes("textContent"), "UX-TEXT-02 text is inserted as text, never markup");
    assert.ok(themeCss.includes("min-height: 32px"), "UX-TARGET-01 keyboard/pointer target floor");
    assert.ok(themeCss.includes(":focus-visible"), "UX-FOCUS-01 visible focus");
    assert.ok(themeCss.includes("prefers-contrast: more"), "theme contrast media query");
  });

  await test("A2: an app without the offer cap keeps the v1 flow (no hold)", async () => {
    const s = chromeScope({ verdict: "take", caps: [] });
    for (let i = 0; i < 20 && !s.sent.some((m) => m.v === 2 && m.op === "hello"); i++) await tick();
    await tick();
    s.webRequest.onBeforeRequest({ requestId: "a2-v1-get", url: ITEM.url, method: "GET", tabId: 3, frameId: 0 });
    let suggested = 0;
    const ret = s.determining[0](ITEM, () => (suggested += 1));
    assert.strictEqual(ret, undefined, "not held");
    s.created[0](ITEM);
    for (let i = 0; i < 30 && !s.sent.some((m) => m.op === "prepare"); i++) await tick();
    assert.ok(s.sent.some((m) => m.v === 1 && m.op === "prepare"), "v1 flow ran");
    assert.ok(!s.sent.some((m) => m.op === "offer"));
  });

  // Leg c (run-2326): UDM not running when the form POST download starts.
  // Before the fix the startup hello failed, the transport stayed "none",
  // the hold stood back and the v1 flow sent a GET intent (404 on replay).
  await test("leg c: cold start POST download is offered as POST with its body, not handed to v1", async () => {
    const s = chromeScope({ verdict: "take", caps: ["offer", "release", "return"], app: { state: "down", startsOnOffer: "v2" } });
    await settleStartup(s);
    postRequest(s, "rq-post");
    s.created[0](POST_ITEM); // onCreated precedes onDeterminingFilename
    let suggested = 0;
    const ret = s.determining[0](POST_ITEM, () => (suggested += 1));
    assert.strictEqual(ret, true, "the cold download must be held, not left to v1");
    for (let i = 0; i < 50 && !s.sent.some((m) => m.op === "release"); i++) await tick();
    const offers = s.sent.filter((m) => m.op === "offer");
    assert.strictEqual(offers.length, 1, "exactly one offer");
    const offer = offers[0];
    assert.strictEqual(offer.v, 2);
    assert.strictEqual(offer.request.method, "POST");
    assert.strictEqual(JSON.stringify(offer.request.body), JSON.stringify({ encoding: "form", data: "{}" }));
    assert.strictEqual(offer.request.body_truncated, false);
    assert.ok(offer.request.headers.some(([n, v]) => n === "Content-Type" && v === "application/x-www-form-urlencoded"));
    assert.strictEqual(offer.request.user_agent, "Mozilla/5.0 rig");
    assert.ok(!s.sent.some((m) => m.op === "prepare"), "no v1 GET intent: " + s.sent.map((m) => `${m.v}:${m.op}`).join(","));
    assert.strictEqual(JSON.stringify(s.calls), JSON.stringify([["cancel", 8], ["erase", 8]]), "cancel only after take");
    assert.strictEqual(suggested, 0);
    assert.strictEqual(s.downloads.length, 0, "no browser GET re-issue");
  });

  await test("leg c GET: cold start GET download is offered as GET (unchanged shape)", async () => {
    const s = chromeScope({ verdict: "take", caps: ["offer", "release", "return"], app: { state: "down", startsOnOffer: "v2" } });
    await settleStartup(s);
    s.webRequest.onBeforeRequest({ requestId: "legc-get", url: ITEM.url, method: "GET", tabId: 3, frameId: 0 });
    s.created[0](ITEM);
    const ret = s.determining[0](ITEM, () => {});
    assert.strictEqual(ret, true);
    for (let i = 0; i < 50 && !s.sent.some((m) => m.op === "release"); i++) await tick();
    const offer = s.sent.find((m) => m.op === "offer");
    assert.strictEqual(offer.request.method, "GET");
    assert.strictEqual(offer.request.body, null);
    assert.ok(!s.sent.some((m) => m.op === "prepare"));
  });

  // Rerun2 (run-2326): the host could not pair after a browser restart and
  // the browser item ended "Couldn't download - No file": v1 cancelled the
  // POST first, prepare failed, and the GET re-issue 404'd.
  await test("unit 2: no verdict (host cannot pair) leaves the POST download to the browser untouched", async () => {
    const s = chromeScope({ verdict: "take", caps: ["offer", "release", "return"], app: { state: "down", startsOnOffer: null } });
    await settleStartup(s);
    postRequest(s, "rq-down");
    s.created[0](POST_ITEM);
    let suggested = 0;
    s.determining[0](POST_ITEM, () => (suggested += 1));
    for (let i = 0; i < 60 && suggested === 0; i++) await tick();
    for (let i = 0; i < 10; i++) await tick();
    assert.strictEqual(suggested, 1, "suggest exactly once: the browser keeps the download");
    assert.deepStrictEqual(s.calls, [], "no cancel, no erase, no re-issue");
    assert.ok(!s.sent.some((m) => m.op === "prepare" || m.op === "release"), s.sent.map((m) => `${m.v}:${m.op}`).join(","));
  });

  await test("unit 2 GET: no verdict leaves a GET download to the browser too (no cancel-first)", async () => {
    const s = chromeScope({ verdict: "take", caps: ["offer", "release", "return"], app: { state: "down", startsOnOffer: null } });
    await settleStartup(s);
    s.created[0](ITEM);
    let suggested = 0;
    s.determining[0](ITEM, () => (suggested += 1));
    for (let i = 0; i < 60 && suggested === 0; i++) await tick();
    for (let i = 0; i < 10; i++) await tick();
    assert.strictEqual(suggested, 1);
    assert.deepStrictEqual(s.calls, []);
  });

  await test("A2 cold: an app started by the offer that is v1-only gets GET via v1, never a POST", async () => {
    const g = chromeScope({ verdict: "take", caps: [], app: { state: "down", startsOnOffer: "v1" } });
    await settleStartup(g);
    g.webRequest.onBeforeRequest({ requestId: "a2-get", url: ITEM.url, method: "GET", tabId: 3, frameId: 0 });
    g.created[0](ITEM);
    g.determining[0](ITEM, () => {});
    for (let i = 0; i < 60 && !g.sent.some((m) => m.op === "prepare"); i++) await tick();
    const prep = g.sent.find((m) => m.op === "prepare");
    assert.ok(prep && prep.v === 1 && prep.intent.method === "GET", "v1 flow ran for the GET");

    const p = chromeScope({ verdict: "take", caps: [], app: { state: "down", startsOnOffer: "v1" } });
    await settleStartup(p);
    postRequest(p, "rq-v1");
    p.created[0](POST_ITEM);
    let suggested = 0;
    p.determining[0](POST_ITEM, () => (suggested += 1));
    for (let i = 0; i < 60 && suggested === 0; i++) await tick();
    for (let i = 0; i < 20; i++) await tick();
    assert.strictEqual(suggested, 1);
    assert.ok(!p.sent.some((m) => m.op === "prepare"), "a POST never becomes a v1 GET intent");
    assert.deepStrictEqual(p.calls, []);
  });

  await test("A2 known v1 app: a POST download is never cancelled by the v1 flow", async () => {
    const s = chromeScope({ verdict: "take", caps: [] });
    await settleStartup(s);
    postRequest(s, "rq-known-v1");
    assert.strictEqual(s.determining[0](POST_ITEM, () => {}), undefined, "not held");
    s.created[0](POST_ITEM);
    for (let i = 0; i < 20; i++) await tick();
    assert.ok(!s.sent.some((m) => m.op === "prepare"));
    assert.deepStrictEqual(s.calls, []);
  });

  await test("InPrivate cold: an incognito download is neither held, offered nor handed to v1", async () => {
    const s = chromeScope({ verdict: "take", caps: ["offer", "release", "return"], app: { state: "down", startsOnOffer: "v2" } });
    await settleStartup(s);
    const priv = Object.assign({}, POST_ITEM, { id: 9, incognito: true });
    s.webRequest.onBeforeRequest({ requestId: "rq-priv", url: priv.url, method: "POST", incognito: true, requestBody: { formData: {} } });
    s.created[0](priv);
    assert.strictEqual(s.determining[0](priv, () => {}), undefined);
    const plain = Object.assign({}, ITEM, { id: 10, incognito: true });
    s.created[0](plain);
    assert.strictEqual(s.determining[0](plain, () => {}), undefined);
    for (let i = 0; i < 20; i++) await tick();
    assert.ok(!s.sent.some((m) => m.op === "offer" || m.op === "prepare"), s.sent.map((m) => `${m.v}:${m.op}`).join(","));
    assert.deepStrictEqual(s.calls, []);
  });

  await test("every Firefox manifest background script loads in one shared scope", () => {
    const manifest = JSON.parse(read("manifest.firefox.json"));
    const api = {
      storage: { local: { get: async () => ({}), set: async () => {} } },
      downloads: { onCreated: { addListener() {} } },
      contextMenus: { create() {}, removeAll() {}, onClicked: { addListener() {} } },
      runtime: {
        id: "udm-integration@cino.pw",
        getBrowserInfo: async () => ({ name: "Firefox" }),
        connectNative: () => null,
        onInstalled: { addListener() {} },
        onStartup: { addListener() {} },
      },
      i18n: { getMessage: () => "" },
    };
    const ctx = vm.createContext({ browser: api, setTimeout, clearTimeout, console, URL });
    for (const file of manifest.background.scripts) vm.runInContext(read(file), ctx, { filename: file });
    assert.ok(vm.runInContext("globalThis.UdmCapture && globalThis.UdmCaptureRules", ctx));
  });

  console.log(`${passed} tests passed`);
  // A taken offer keeps polling `query` for its outcome (followTaken);
  // the fakes never settle it, so end the run explicitly.
  process.exit(0);
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
