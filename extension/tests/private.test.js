"use strict";
/*
 * Privacy gate (FF-CONSENT/PRIVATE): a download item with incognito:true
 * must never be captured or handed off - no native host connection, no
 * pending record - while an otherwise identical non-incognito item is
 * handed off. The context-menu re-issue must likewise skip a click that
 * originates from a private tab.
 * Modeled on the shared-scope harness of background-load.test.js.
 * Run:  node extension/tests/private.test.js
 * No dependencies beyond Node itself.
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

const H = require(path.join(__dirname, "..", "integration.js"));

function makeFakeApi(hostCalls) {
  const port = {
    postMessage() {},
    disconnect() {},
    onMessage: { addListener() {} },
    onDisconnect: { addListener() {} },
  };
  const listeners = [];
  const state = { stored: {} };
  const api = {
    storage: {
      local: {
        get: async (key) => {
          if (typeof key === "string") return { [key]: state.stored[key] };
          return Object.assign({}, state.stored);
        },
        set: async (obj) => {
          Object.assign(state.stored, obj);
        },
      },
    },
    downloads: {
      onCreated: { addListener: (fn) => listeners.push(fn) },
      pause: async () => {},
      resume: async () => {},
      cancel: async () => {},
      search: async () => [],
      erase: async () => {},
      download: async () => 99,
    },
    runtime: {
      lastError: undefined,
      id: "nfhcgogppockkjnjkhpmncjakpanjebl",
      connectNative: (name) => {
        hostCalls.push(name);
        return port;
      },
    },
  };
  return { api, listeners, state };
}

const ITEM = {
  id: 7,
  url: "https://example.com/file.bin",
  filename: "file.bin",
  state: "in_progress",
  fileSize: 10,
};
const tick = () => new Promise((r) => setTimeout(r, 150));
const read = (file) => fs.readFileSync(path.join(__dirname, "..", file), "utf8");

(async () => {
  // ---- pure gate -------------------------------------------------------
  await test("isEligible refuses incognito items, accepts identical non-incognito items", () => {
    const settings = { enabled: true, exclusions: [] };
    assert.strictEqual(H.isEligible(Object.assign({ incognito: true }, ITEM), settings), false);
    assert.strictEqual(H.isEligible(Object.assign({ incognito: false }, ITEM), settings), true);
    assert.strictEqual(H.isEligible(ITEM, settings), true);
  });

  // ---- end-to-end onCreated in the shared worker scope -----------------
  function loadChromeScope() {
    const hostCalls = [];
    const fake = makeFakeApi(hostCalls);
    const ctx = vm.createContext({ setTimeout, clearTimeout, console, URL });
    ctx.chrome = fake.api;
    ctx.browser = fake.api;
    ctx.importScripts = (file) => vm.runInContext(read(file), ctx, { filename: file });
    vm.runInContext(read("background.js"), ctx, { filename: "background.js" });
    return { hostCalls, fake, ctx };
  }

  await test("an incognito onCreated item is never handed off (no native connection)", async () => {
    const { hostCalls, fake } = loadChromeScope();
    assert.strictEqual(fake.listeners.length, 1);
    fake.listeners[0](Object.assign({ incognito: true }, ITEM));
    await tick();
    assert.deepStrictEqual(hostCalls, []);
    // No pending record was journaled for the private download either.
    const pending = fake.state.stored.udmIntegrationPending;
    assert.ok(!pending || !pending.length, "pending journal must stay empty");
  });

  await test("an identical non-incognito item IS handed off (native host connects)", async () => {
    const { hostCalls, fake } = loadChromeScope();
    fake.listeners[0](Object.assign({ incognito: false }, ITEM, { id: 8 }));
    await tick();
    assert.deepStrictEqual(hostCalls, ["pw.cino.udm.integration.chrome"]);
  });

  function loadCaptureScope({ verdict = "take", firefox = false } = {}) {
    const sent = [];
    const calls = [];
    const created = [];
    const determining = [];
    const webRequest = {};
    let onMessage = null;
    const port = {
      postMessage(msg) {
        sent.push(msg);
        let reply;
        if (msg.op === "hello" && msg.v === 2) reply = { v: 2, op: "hello", status: "ok", caps: ["offer", "release", "return"], rules: null };
        else if (msg.op === "hello") reply = { v: 1, op: "hello", status: "ok" };
        else if (msg.op === "offer") reply = { v: 2, op: "offer", tx: msg.tx, status: "verdict", verdict, reason: "test" };
        else if (msg.op === "release") reply = { v: 2, op: "release", tx: msg.tx, status: "prepared" };
        else reply = { v: msg.v, op: msg.op, tx: msg.tx, status: "pending" };
        setTimeout(() => onMessage && onMessage(reply), 1);
      },
      disconnect() {},
      onMessage: { addListener: (fn) => (onMessage = fn) },
      onDisconnect: { addListener() {} },
    };
    const wrEvent = (name) => ({ addListener: (fn) => (webRequest[name] = fn) });
    const api = {
      storage: { local: { get: async () => ({}), set: async () => {} } },
      downloads: {
        onCreated: { addListener: (fn) => created.push(fn) },
        onDeterminingFilename: { addListener: (fn) => determining.push(fn) },
        cancel: async (id) => calls.push(["cancel", id]),
        search: async () => [{ state: "interrupted" }],
        erase: async (q) => calls.push(["erase", q.id]),
        download: async () => 99,
      },
      webRequest: {
        onBeforeRequest: wrEvent("onBeforeRequest"),
        onSendHeaders: wrEvent("onSendHeaders"),
        onBeforeRedirect: wrEvent("onBeforeRedirect"),
        onHeadersReceived: wrEvent("onHeadersReceived"),
      },
      permissions: { contains: async () => true },
      tabs: {
        get: async () => ({ id: 3, url: "about:blank" }),
        update: async () => {},
      },
      runtime: {
        lastError: undefined,
        id: "nfhcgogppockkjnjkhpmncjakpanjebl",
        getBrowserInfo: firefox ? async () => ({ name: "Firefox" }) : undefined,
        getManifest: () => ({ version: "0.7.0" }),
        getURL: (p) => "chrome-extension://nfhcgogppockkjnjkhpmncjakpanjebl/" + p,
        connectNative: () => port,
        onMessage: { addListener() {} },
      },
    };
    const ctx = vm.createContext({ setTimeout, clearTimeout, console, URL });
    ctx.chrome = api;
    ctx.browser = api;
    ctx.importScripts = (file) => vm.runInContext(read(file), ctx, { filename: file });
    vm.runInContext(read("background.js"), ctx, { filename: "background.js" });
    return { sent, calls, created, determining, webRequest };
  }

  async function captureReady(scope) {
    for (let i = 0; i < 40 && !scope.sent.some((m) => m.v === 2 && m.op === "hello"); i++) {
      await new Promise((r) => setTimeout(r, 20));
    }
    await new Promise((r) => setTimeout(r, 30));
    assert.ok(scope.sent.some((m) => m.v === 2 && m.op === "hello"), "v2 hello sent");
  }

  await test("both manifests forbid incognito execution", () => {
    for (const file of ["manifest.json", "manifest.firefox.json"]) {
      assert.strictEqual(JSON.parse(read(file)).incognito, "not_allowed", file);
    }
  });

  await test("v2 Chromium: an incognito download is never held or offered", async () => {
    const s = loadCaptureScope({ verdict: "take" });
    await captureReady(s);
    assert.strictEqual(s.determining.length, 1);
    let suggested = 0;
    const ret = s.determining[0](Object.assign({ incognito: true }, ITEM), () => (suggested += 1));
    await tick();
    assert.strictEqual(ret, undefined, "no asynchronous filename hold");
    assert.strictEqual(suggested, 0);
    assert.ok(!s.sent.some((m) => m.op === "offer"), "no capture offer");
    assert.deepStrictEqual(s.calls, []);
  });

  await test("v2 Gecko: an incognito download response is never held or offered", async () => {
    const s = loadCaptureScope({ verdict: "take", firefox: true });
    await captureReady(s);
    const response = await s.webRequest.onHeadersReceived({
      incognito: true,
      requestId: "private-response",
      url: ITEM.url,
      method: "GET",
      tabId: 3,
      frameId: 0,
      statusCode: 200,
      responseHeaders: [{ name: "Content-Disposition", value: 'attachment; filename="file.bin"' }],
    });
    await tick();
    assert.ok(response && Object.keys(response).length === 0, "the response is left to the browser");
    assert.ok(!s.sent.some((m) => m.op === "offer"), "no capture offer");
  });

  await test("v2 webRequest context from incognito events is never cached", async () => {
    const s = loadCaptureScope({ verdict: "leave" });
    await captureReady(s);
    const details = {
      incognito: true,
      requestId: "private-context",
      url: ITEM.url,
      method: "GET",
      tabId: 3,
      frameId: 0,
    };
    s.webRequest.onBeforeRequest(details);
    s.webRequest.onSendHeaders(Object.assign({}, details, {
      requestHeaders: [
        { name: "Cookie", value: "private=secret" },
        { name: "Authorization", value: "Bearer private-secret" },
        { name: "X-Private", value: "yes" },
      ],
    }));
    s.webRequest.onHeadersReceived(Object.assign({}, details, {
      statusCode: 200,
      responseHeaders: [{ name: "Content-Disposition", value: 'attachment; filename="file.bin"' }],
    }));

    let suggested = 0;
    s.determining[0](Object.assign({ incognito: false }, ITEM, { id: 9 }), () => (suggested += 1));
    for (let i = 0; i < 30 && !s.sent.some((m) => m.op === "offer"); i++) {
      await new Promise((r) => setTimeout(r, 20));
    }
    const offer = s.sent.find((m) => m.op === "offer");
    assert.ok(offer, "the non-incognito control download is offered");
    assert.strictEqual(offer.request.headers.length, 0);
    assert.strictEqual(offer.request.cookies, null);
    assert.strictEqual(offer.source.request_id, null);
    assert.strictEqual(offer.request.body, null);
    assert.strictEqual(offer.request.redirects.length, 0);
    for (let i = 0; i < 30 && suggested === 0; i++) await new Promise((r) => setTimeout(r, 20));
    assert.strictEqual(suggested, 1);
  });

  // ---- context-menu guard ----------------------------------------------
  function loadMenuScope() {
    const created = [];
    const clicks = [];
    const downloads = [];
    const api = {
      contextMenus: {
        create: (item, cb) => {
          created.push(item);
          if (typeof cb === "function") cb();
        },
        onClicked: { addListener: (fn) => clicks.push(fn) },
      },
      downloads: {
        download: (opts) => {
          downloads.push(opts);
          return Promise.resolve(1);
        },
      },
      runtime: { lastError: undefined },
    };
    const ctx = vm.createContext({ setTimeout, clearTimeout, console, URL });
    vm.runInContext(read("menus.js"), ctx, { filename: "menus.js" });
    vm.runInContext("globalThis.UdmMenus.init", ctx);
    const init = vm.runInContext("globalThis.UdmMenus", ctx).init;
    init(api);
    return { clicks, downloads };
  }

  await test("a menu click from a private tab is not re-issued", async () => {
    const { clicks, downloads } = loadMenuScope();
    assert.strictEqual(clicks.length, 1);
    clicks[0]({ menuItemId: "udm-download-link", linkUrl: "https://example.com/x.bin" }, { incognito: true });
    await tick();
    assert.strictEqual(downloads.length, 0);
  });

  await test("a menu click from a normal tab is re-issued", async () => {
    const { clicks, downloads } = loadMenuScope();
    clicks[0]({ menuItemId: "udm-download-link", linkUrl: "https://example.com/x.bin" }, { incognito: false });
    await tick();
    assert.strictEqual(downloads.length, 1);
    assert.strictEqual(downloads[0].url, "https://example.com/x.bin");
  });

  console.log(`private.test.js: ${passed} tests passed`);
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
