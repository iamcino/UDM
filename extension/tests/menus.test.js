"use strict";
/*
 * U1 context menus: menus.js must be an IIFE exposing only UdmMenus,
 * load-safe without contextMenus, register exactly the three items,
 * resolve linkUrl || srcUrl || pageUrl, and re-issue through
 * downloads.download without touching downloads.onCreated.
 * Run:  node extension/tests/menus.test.js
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
const clone = (x) => JSON.parse(JSON.stringify(x));

function makeApi() {
  const created = [];
  const items = [];
  const clicks = [];
  const downloads = [];
  const port = {
    postMessage() {},
    disconnect() {},
    onMessage: { addListener() {} },
    onDisconnect: { addListener() {} },
  };
  const api = {
    storage: {
      local: { get: async () => ({}), set: async () => {} },
    },
    downloads: {
      onCreated: { addListener: (fn) => created.push(fn) },
      pause: async () => {},
      resume: async () => {},
      cancel: async () => {},
      search: async () => [],
      erase: async () => {},
      download: async (opts) => {
        downloads.push(clone(opts));
        return 99;
      },
    },
    runtime: {
      lastError: undefined,
      id: "nfhcgogppockkjnjkhpmncjakpanjebl",
      connectNative: () => port,
    },
    contextMenus: {
      create: (item, cb) => {
        items.push(clone(item));
        if (typeof cb === "function") cb();
      },
      onClicked: { addListener: (fn) => clicks.push(fn) },
    },
  };
  return { api, created, items, clicks, downloads };
}

(async () => {
  await test("menus.js alone in a bare shared scope: only UdmMenus, no top-level names", () => {
    const ctx = vm.createContext({ setTimeout, clearTimeout, console, URL });
    vm.runInContext(read("menus.js"), ctx, { filename: "menus.js" });
    assert.ok(vm.runInContext("globalThis.UdmMenus", ctx));
    for (const name of ["api", "H", "client", "flow", "inFlight", "UDM_STRINGS", "udmLang", "udmT"]) {
      assert.strictEqual(vm.runInContext(`typeof ${name}`, ctx), "undefined", name);
    }
  });

  await test("menus.js never touches downloads.onCreated (source pin)", () => {
    assert.ok(!/downloads\s*\.\s*onCreated/.test(read("menus.js")));
  });

  await test("init without contextMenus is a silent no-op", () => {
    const fake = makeApi();
    delete fake.api.contextMenus;
    const ctx = vm.createContext({ setTimeout, clearTimeout, console, URL, chrome: fake.api });
    vm.runInContext(read("menus.js"), ctx, { filename: "menus.js" });
    vm.runInContext("UdmMenus.init(chrome)", ctx);
    assert.strictEqual(fake.items.length, 0);
    assert.strictEqual(fake.clicks.length, 0);
  });

  await test("init registers exactly the three items (English fallback titles)", () => {
    const fake = makeApi();
    const ctx = vm.createContext({ setTimeout, clearTimeout, console, URL, chrome: fake.api });
    vm.runInContext(read("menus.js"), ctx, { filename: "menus.js" });
    vm.runInContext("UdmMenus.init(chrome)", ctx);
    assert.deepStrictEqual(fake.items, [
      { id: "udm-download-link", title: "Download with UDM", contexts: ["link"] },
      { id: "udm-download-page", title: "Download page with UDM", contexts: ["page", "frame"] },
      { id: "udm-download-image", title: "Download image with UDM", contexts: ["image"] },
    ]);
    assert.strictEqual(fake.clicks.length, 1);
  });

  await test("titles localize through strings.js (Vietnamese navigator)", () => {
    const fake = makeApi();
    const ctx = vm.createContext({
      setTimeout,
      clearTimeout,
      console,
      URL,
      chrome: fake.api,
      navigator: { language: "vi-VN" },
    });
    vm.runInContext(read("strings.js"), ctx, { filename: "strings.js" });
    vm.runInContext(read("menus.js"), ctx, { filename: "menus.js" });
    vm.runInContext("UdmMenus.init(chrome)", ctx);
    assert.deepStrictEqual(
      fake.items.map((i) => i.title),
      ["Tải bằng UDM", "Tải trang bằng UDM", "Tải ảnh bằng UDM"],
    );
  });

  await test("resolveUrl order: linkUrl, then srcUrl, then pageUrl", () => {
    const ctx = vm.createContext({ setTimeout, clearTimeout, console, URL });
    vm.runInContext(read("menus.js"), ctx, { filename: "menus.js" });
    const resolve = (info) => vm.runInContext(`UdmMenus.resolveUrl(${JSON.stringify(info)})`, ctx);
    assert.strictEqual(
      resolve({ linkUrl: "https://a/1", srcUrl: "https://a/2", pageUrl: "https://a/3" }),
      "https://a/1",
    );
    assert.strictEqual(resolve({ srcUrl: "https://a/2", pageUrl: "https://a/3" }), "https://a/2");
    assert.strictEqual(resolve({ pageUrl: "https://a/3" }), "https://a/3");
    assert.strictEqual(resolve({}), "");
    assert.strictEqual(resolve(null), "");
  });

  await test("click re-issues through downloads.download; foreign ids and empty urls ignored", async () => {
    const fake = makeApi();
    const ctx = vm.createContext({ setTimeout, clearTimeout, console, URL, chrome: fake.api });
    vm.runInContext(read("menus.js"), ctx, { filename: "menus.js" });
    vm.runInContext("UdmMenus.init(chrome)", ctx);
    const click = (info) => fake.clicks[0](info);
    click({ menuItemId: "udm-download-link", linkUrl: "https://example.com/file.zip" });
    click({ menuItemId: "udm-download-image", srcUrl: "https://example.com/pic.png" });
    click({ menuItemId: "udm-download-page", pageUrl: "https://example.com/page.html" });
    click({ menuItemId: "someone-elses-item", linkUrl: "https://example.com/x" });
    click({ menuItemId: "udm-download-link" });
    await tick();
    assert.deepStrictEqual(fake.downloads, [
      { url: "https://example.com/file.zip" },
      { url: "https://example.com/pic.png" },
      { url: "https://example.com/page.html" },
    ]);
    assert.strictEqual(fake.created.length, 0);
  });

  await test("a host rejecting the callback argument gets the promise-style retry", () => {
    const fake = makeApi();
    fake.api.contextMenus.create = (item, cb) => {
      if (typeof cb === "function") throw new TypeError("Incorrect argument types");
      fake.items.push(clone(item));
      return Promise.resolve();
    };
    const ctx = vm.createContext({ setTimeout, clearTimeout, console, URL, chrome: fake.api });
    vm.runInContext(read("menus.js"), ctx, { filename: "menus.js" });
    vm.runInContext("UdmMenus.init(chrome)", ctx);
    assert.strictEqual(fake.items.length, 3);
  });

  await test("duplicate-id lastError and promise rejection are swallowed", async () => {
    const fake = makeApi();
    fake.api.contextMenus.create = (item, cb) => {
      fake.api.runtime.lastError = { message: "duplicate id" };
      if (typeof cb === "function") cb();
      fake.api.runtime.lastError = undefined;
      return Promise.reject(new Error("duplicate id"));
    };
    const ctx = vm.createContext({ setTimeout, clearTimeout, console, URL, chrome: fake.api });
    vm.runInContext(read("menus.js"), ctx, { filename: "menus.js" });
    vm.runInContext("UdmMenus.init(chrome)", ctx);
    await tick();
    assert.deepStrictEqual(unhandled, []);
  });

  await test("full Chrome background model: menus created, still exactly one onCreated", async () => {
    const fake = makeApi();
    const ctx = vm.createContext({ setTimeout, clearTimeout, console, URL });
    ctx.chrome = fake.api;
    ctx.browser = fake.api;
    ctx.importScripts = (file) => vm.runInContext(read(file), ctx, { filename: file });
    vm.runInContext(read("background.js"), ctx, { filename: "background.js" });
    await tick();
    assert.strictEqual(fake.created.length, 1);
    assert.deepStrictEqual(
      fake.items.map((i) => i.id),
      ["udm-download-link", "udm-download-page", "udm-download-image"],
    );
  });

  await test("full Firefox model (manifest script order): no lexical collision, menus created", async () => {
    const fake = makeApi();
    fake.api.runtime.getBrowserInfo = async () => ({ name: "Firefox", version: "160.0" });
    const ctx = vm.createContext({ browser: fake.api, setTimeout, clearTimeout, console, URL });
    for (const file of ["integration.js", "strings.js", "menus.js", "background.js"]) {
      vm.runInContext(read(file), ctx, { filename: file });
    }
    await tick();
    assert.strictEqual(fake.created.length, 1);
    assert.strictEqual(fake.items.length, 3);
    assert.strictEqual(fake.clicks.length, 1);
  });

  await tick();
  assert.deepStrictEqual(unhandled, []);
  console.log(`menus.test.js: ${passed} passed`);
})().catch((e) => {
  console.error(e);
  process.exit(1);
});