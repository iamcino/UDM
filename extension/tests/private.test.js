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
