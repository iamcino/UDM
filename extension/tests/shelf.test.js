"use strict";
/*
 * U2 shelf suppression: applyShelfPreference must prefer setUiOptions,
 * fall back to setShelfEnabled (callback- or promise-style), re-apply on
 * udmSettings writes and on each onCreated, and stay a silent no-op where
 * the surface is absent (Firefox, the background-load fake).
 * Run:  node extension/tests/shelf.test.js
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

const unhandled = [];
process.on("unhandledRejection", (e) => unhandled.push(e));

const tick = () => new Promise((r) => setTimeout(r, 100));
const read = (file) => fs.readFileSync(path.join(__dirname, "..", file), "utf8");

const ITEM = {
  id: 7,
  url: "https://example.com/file.bin",
  filename: "file.bin",
  state: "in_progress",
  fileSize: 10,
};

function makeApi(store) {
  const created = [];
  const changed = [];
  const calls = [];
  const port = {
    postMessage() {},
    disconnect() {},
    onMessage: { addListener() {} },
    onDisconnect: { addListener() {} },
  };
  const api = {
    storage: {
      local: {
        get: async (key) => (key in store ? { [key]: store[key] } : {}),
        set: async (obj) => {
          Object.assign(store, obj);
        },
      },
      onChanged: { addListener: (fn) => changed.push(fn) },
    },
    downloads: {
      onCreated: { addListener: (fn) => created.push(fn) },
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
      connectNative: () => port,
    },
  };
  const stubs = {
    ui() {
      api.downloads.setUiOptions = async (opts) => {
        // opts crosses the vm realm; clone so deepStrictEqual sees host prototypes.
        calls.push(["ui", JSON.parse(JSON.stringify(opts))]);
      };
    },
    legacy() {
      api.downloads.setShelfEnabled = async (enabled) => {
        calls.push(["shelf", enabled]);
      };
    },
    legacyCallback() {
      api.downloads.setShelfEnabled = (enabled, cb) => {
        calls.push(["shelf", enabled]);
        cb();
      };
    },
    throwingUi() {
      api.downloads.setUiOptions = async () => {
        calls.push(["ui", "throw"]);
        throw new Error("shelf surface unavailable");
      };
    },
  };
  return { api, created, changed, calls, stubs };
}

function loadChrome(fake) {
  const ctx = vm.createContext({ setTimeout, clearTimeout, console, URL });
  ctx.chrome = fake.api;
  ctx.browser = fake.api;
  ctx.importScripts = (file) => vm.runInContext(read(file), ctx, { filename: file });
  vm.runInContext(read("background.js"), ctx, { filename: "background.js" });
  return ctx;
}

function loadFirefox(fake) {
  fake.api.runtime.getBrowserInfo = async () => ({ name: "Firefox", version: "160.0" });
  const ctx = vm.createContext({ browser: fake.api, setTimeout, clearTimeout, console, URL });
  vm.runInContext(read("integration.js"), ctx, { filename: "integration.js" });
  vm.runInContext(read("background.js"), ctx, { filename: "background.js" });
  return ctx;
}

(async () => {
  await test("absent shelf surface and absent storage.onChanged: silent no-op load", async () => {
    const fake = makeApi({});
    delete fake.api.storage.onChanged;
    loadChrome(fake);
    await tick();
    assert.strictEqual(fake.created.length, 1);
    assert.strictEqual(fake.changed.length, 0);
    assert.strictEqual(fake.calls.length, 0);
  });

  await test("setUiOptions preferred over setShelfEnabled; default suppresses", async () => {
    const fake = makeApi({});
    fake.stubs.ui();
    fake.stubs.legacy();
    loadChrome(fake);
    await tick();
    assert.deepStrictEqual(fake.calls, [["ui", { enabled: false }]]);
  });

  await test("legacy setShelfEnabled fallback (promise-style)", async () => {
    const fake = makeApi({});
    fake.stubs.legacy();
    loadChrome(fake);
    await tick();
    assert.deepStrictEqual(fake.calls, [["shelf", false]]);
  });

  await test("legacy setShelfEnabled fallback (callback-style)", async () => {
    const fake = makeApi({});
    fake.stubs.legacyCallback();
    loadChrome(fake);
    await tick();
    assert.deepStrictEqual(fake.calls, [["shelf", false]]);
  });

  await test("capture disabled re-enables the shelf", async () => {
    const fake = makeApi({ udmSettings: { enabled: false } });
    fake.stubs.ui();
    loadChrome(fake);
    await tick();
    assert.deepStrictEqual(fake.calls, [["ui", { enabled: true }]]);
  });

  await test("hideShelf off re-enables the shelf while capture stays on", async () => {
    const fake = makeApi({ udmSettings: { hideShelf: false } });
    fake.stubs.ui();
    loadChrome(fake);
    await tick();
    assert.deepStrictEqual(fake.calls, [["ui", { enabled: true }]]);
  });

  await test("a rejected shelf call is swallowed", async () => {
    const fake = makeApi({});
    fake.stubs.throwingUi();
    loadChrome(fake);
    await tick();
    assert.strictEqual(fake.created.length, 1);
    assert.strictEqual(fake.calls.length, 1);
  });

  await test("onCreated re-applies with the latest settings", async () => {
    const store = { udmSettings: { hideShelf: false, exclusions: ["example.com"] } };
    const fake = makeApi(store);
    fake.stubs.ui();
    loadChrome(fake);
    await tick();
    assert.deepStrictEqual(fake.calls, [["ui", { enabled: true }]]);
    store.udmSettings = { hideShelf: true, exclusions: ["example.com"] };
    fake.created[0](ITEM);
    await tick();
    assert.deepStrictEqual(fake.calls, [
      ["ui", { enabled: true }],
      ["ui", { enabled: false }],
    ]);
  });

  await test("storage.onChanged re-applies only for local udmSettings writes", async () => {
    const store = {};
    const fake = makeApi(store);
    fake.stubs.ui();
    loadChrome(fake);
    await tick();
    assert.strictEqual(fake.changed.length, 1);
    const before = fake.calls.length;
    fake.changed[0]({ udmSettings: {} }, "sync");
    fake.changed[0]({ otherKey: {} }, "local");
    await tick();
    assert.strictEqual(fake.calls.length, before);
    store.udmSettings = { enabled: false };
    fake.changed[0]({ udmSettings: {} }, "local");
    await tick();
    assert.deepStrictEqual(fake.calls[before], ["ui", { enabled: true }]);
  });

  await test("Firefox model: loads without shelf surface, registers onChanged, no shelf calls", async () => {
    const fake = makeApi({});
    loadFirefox(fake);
    await tick();
    assert.strictEqual(fake.created.length, 1);
    assert.strictEqual(fake.changed.length, 1);
    assert.strictEqual(fake.calls.length, 0);
  });

  await tick();
  assert.deepStrictEqual(unhandled, []);
  console.log(`shelf.test.js: ${passed} passed`);
})().catch((e) => {
  console.error(e);
  process.exit(1);
});