"use strict";
/*
 * U5 attention badge: record() surfaces the attention log count on the
 * toolbar icon (never success rows), the popup clears it on open, and
 * both sides are silent no-ops without the action namespace. No modal,
 * no error code, no auto-relaunch - the badge is the whole surface.
 * Run:  node extension/tests/badge.test.js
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

const read = (file) => fs.readFileSync(path.join(__dirname, "..", file), "utf8");
const clone = (x) => JSON.parse(JSON.stringify(x));
const flush = () => new Promise((r) => setImmediate(r));

function makeBackground(store) {
  const badge = [];
  const port = {
    postMessage() {},
    disconnect() {},
    onMessage: { addListener() {} },
    onDisconnect: { addListener() {} },
  };
  const api = {
    storage: {
      local: {
        get: async (key) => (key in store ? { [key]: clone(store[key]) } : {}),
        set: async (obj) => {
          for (const [k, v] of Object.entries(obj)) store[k] = clone(v);
        },
      },
    },
    downloads: {
      onCreated: { addListener() {} },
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
    action: {
      setBadgeText: async (opts) => {
        badge.push(clone(opts));
      },
    },
  };
  const ctx = vm.createContext({ setTimeout, clearTimeout, console, URL });
  ctx.chrome = api;
  ctx.browser = api;
  ctx.importScripts = (file) => vm.runInContext(read(file), ctx, { filename: file });
  vm.runInContext(read("background.js"), ctx, { filename: "background.js" });
  const record = (entry) => vm.runInContext(`record(${JSON.stringify(entry)})`, ctx);
  return { api, ctx, badge, record };
}

function makeEl() {
  const node = {
    className: "",
    title: "",
    hidden: false,
    checked: false,
    children: [],
    append(...kids) {
      this.children.push(...kids);
    },
    addEventListener() {},
  };
  let text = "";
  Object.defineProperty(node, "textContent", {
    get() {
      return text;
    },
    set(v) {
      text = v == null ? "" : String(v);
      node.children = [];
    },
  });
  return node;
}

function loadPopup(store, withAction) {
  const sets = [];
  const badge = [];
  const ids = ["title", "enabledLabel", "recentLabel", "optionsLink", "enabled", "log", "none", "clearLog"];
  const els = {};
  for (const id of ids) els[id] = makeEl();
  const api = {
    storage: {
      local: {
        get: async (key) => {
          const keys = Array.isArray(key) ? key : [key];
          const out = {};
          for (const k of keys) {
            if (Object.prototype.hasOwnProperty.call(store, k)) out[k] = store[k];
          }
          return out;
        },
        set: async (obj) => {
          sets.push(clone(obj));
          for (const [k, v] of Object.entries(obj)) store[k] = clone(v);
        },
      },
    },
    runtime: { openOptionsPage() {} },
  };
  if (withAction) {
    api.action = {
      setBadgeText: async (opts) => {
        badge.push(clone(opts));
      },
    };
  }
  const document = {
    getElementById(id) {
      return els[id];
    },
    createElement() {
      return makeEl();
    },
  };
  const ctx = vm.createContext({
    document,
    navigator: { language: "en" },
    console,
    URL,
    setTimeout,
    clearTimeout,
  });
  ctx.chrome = api;
  for (const file of ["strings.js", "integration.js", "popup.js"]) {
    vm.runInContext(read(file), ctx, { filename: file });
  }
  return { ctx, els, sets, badge };
}

(async () => {
  await test("attention records set the badge to the log count", async () => {
    const bg = makeBackground({});
    await bg.record({ tx: "a", name: "a.bin", status: "discarded", at: 1 });
    await bg.record({ tx: "b", name: "b.bin", status: "recovery-required", at: 2 });
    assert.deepStrictEqual(bg.badge, [{ text: "1" }, { text: "2" }]);
  });

  await test("success records never touch the badge or the log", async () => {
    const store = {};
    const bg = makeBackground(store);
    await bg.record({ tx: "ok", name: "ok.pdf", status: "handed-off", at: 1 });
    assert.deepStrictEqual(bg.badge, []);
    assert.ok(!Object.prototype.hasOwnProperty.call(store, "udmIntegrationLog"));
  });

  await test("absent action namespace: record still writes the log, silently", async () => {
    const store = {};
    const bg = makeBackground(store);
    delete bg.api.action;
    await bg.record({ tx: "a", name: "a.bin", status: "discarded", at: 1 });
    assert.strictEqual(store.udmIntegrationLog.length, 1);
    assert.deepStrictEqual(bg.badge, []);
  });

  await test("a rejected setBadgeText is swallowed and the log still lands", async () => {
    const store = {};
    const bg = makeBackground(store);
    bg.api.action.setBadgeText = async () => {
      throw new Error("no badge here");
    };
    await bg.record({ tx: "a", name: "a.bin", status: "discarded", at: 1 });
    assert.strictEqual(store.udmIntegrationLog.length, 1);
    await flush();
    assert.deepStrictEqual(unhandled, []);
  });

  await test("the badge count follows the capped log (20)", async () => {
    const store = {};
    const bg = makeBackground(store);
    for (let i = 0; i < 21; i++) {
      await bg.record({ tx: `t${i}`, name: `f${i}.bin`, status: "discarded", at: i });
    }
    assert.strictEqual(store.udmIntegrationLog.length, 20);
    assert.strictEqual(bg.badge.length, 21);
    assert.deepStrictEqual(bg.badge[20], { text: "20" });
  });

  await test("popup open clears the badge without extra storage writes", async () => {
    const store = {
      udmSettings: { enabled: true, exclusions: [] },
      udmIntegrationLog: [{ tx: "bad", name: "bad.pdf", status: "discarded", at: 3 }],
    };
    const { els, sets, badge } = loadPopup(store, true);
    for (let i = 0; i < 10 && els.log.children.length === 0; i++) await flush();
    assert.deepStrictEqual(badge, [{ text: "" }]);
    assert.deepStrictEqual(sets, []);
  });

  await test("popup with an empty list still acknowledges the badge", async () => {
    const { els, badge } = loadPopup({ udmSettings: { enabled: true } }, true);
    for (let i = 0; i < 10 && els.none.textContent === ""; i++) await flush();
    assert.deepStrictEqual(badge, [{ text: "" }]);
  });

  await test("popup without action namespace loads unchanged (7-id fake)", async () => {
    const store = {
      udmSettings: { enabled: true, exclusions: [] },
      udmIntegrationLog: [{ tx: "bad", name: "bad.pdf", status: "discarded", at: 3 }],
    };
    const { els, sets, badge } = loadPopup(store, false);
    for (let i = 0; i < 10 && els.log.children.length === 0; i++) await flush();
    assert.strictEqual(els.log.children.length, 1);
    assert.deepStrictEqual(badge, []);
    assert.deepStrictEqual(sets, []);
  });

  await flush();
  assert.deepStrictEqual(unhandled, []);
  console.log(`badge.test.js: ${passed} passed`);
})().catch((e) => {
  console.error(e);
  process.exit(1);
});