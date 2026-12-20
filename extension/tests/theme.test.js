"use strict";
/*
 * Appearance sync: family/mode/frosted normalization, hello persistence,
 * cache fallback, transport refresh, and static page wiring.
 * Run:  node extension/tests/theme.test.js
 */
const assert = require("node:assert");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const T = require(path.join(__dirname, "..", "theme.js"));
const C = require(path.join(__dirname, "..", "capture.js"));

let passed = 0;
async function test(name, fn) {
  await fn();
  passed += 1;
  console.log(`ok - ${name}`);
}

const read = (file) => fs.readFileSync(path.join(__dirname, "..", file), "utf8");
const clean = (value) => JSON.parse(JSON.stringify(value));

function fakeElement() {
  const values = {};
  return {
    values,
    setAttribute(name, value) { values[name] = String(value); },
    removeAttribute(name) { delete values[name]; },
  };
}

function backgroundHarness(initialStore) {
  const store = Object.assign({}, initialStore);
  let sets = 0;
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
          sets += 1;
          Object.assign(store, obj);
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
  };
  const ctx = vm.createContext({ setTimeout, clearTimeout, console, URL });
  ctx.chrome = api;
  ctx.browser = api;
  ctx.importScripts = (file) => vm.runInContext(read(file), ctx, { filename: file });
  vm.runInContext(read("background.js"), ctx, { filename: "background.js" });
  return { ctx, store, sets: () => sets };
}

async function persist(ctx, hello) {
  ctx.__hello = hello;
  return vm.runInContext("globalThis.UdmPersistAppearance(globalThis.__hello)", ctx);
}

function transport(nativeRequest) {
  return C.createV2Transport({
    nativeRequest,
    WebSocketCtor: null,
    getCached: async () => null,
    setCached: async () => {},
    caller: "chromium:test",
    engine: "chromium",
    extVersion: "0.7.0",
    extOrigin: null,
    timers: { setTimeout, clearTimeout, setInterval, clearInterval },
  });
}

(async () => {
  await test("family, mode, frosted and accent normalization", async () => {
    for (const name of ["Liquid Glass", "liquid-glass", "liquid_glass", "LiquidGlass", "liquidglass"]) {
      assert.strictEqual(T.normalize({ theme_name: name }).family, "glass");
    }
    assert.strictEqual(T.normalize({ theme_name: "cinder" }).family, "cinder");
    for (const name of ["lagoon", "", undefined, 42]) {
      assert.strictEqual(T.normalize({ theme_name: name }).family, "cinder");
    }
    assert.strictEqual(T.normalize({ theme: "neon" }).theme, "auto");
    assert.strictEqual(T.normalize({}).theme, "auto");
    assert.strictEqual(T.normalize({ frosted: true }).frosted, true);
    for (const value of ["true", 1, undefined]) {
      assert.strictEqual(T.normalize({ frosted: value }).frosted, false);
    }
    for (const accent of ["blue", "green", "orange", "pink", "purple"]) {
      assert.strictEqual(T.normalize({ accent }).accent, accent);
      assert.strictEqual(T.normalize({ accent: ` ${accent.toUpperCase()} ` }).accent, accent);
    }
    for (const bad of ["cyan", "", undefined, 7]) {
      assert.strictEqual(T.normalize({ accent: bad }).accent, "blue");
    }
    assert.strictEqual(T.resolveMode("dark", false), "dark");
    assert.strictEqual(T.resolveMode("light", true), "light");
    assert.strictEqual(T.resolveMode("auto", true), "dark");
    assert.strictEqual(T.resolveMode("auto", false), "light");
    assert.deepStrictEqual(T.attrs({ theme: "auto", theme_name: "Liquid Glass", frosted: true, accent: "pink" }, true), {
      family: "glass",
      mode: "dark",
      frosted: "on",
      accent: "pink",
    });
  });

  await test("fromHello accepts only a plain appearance object", async () => {
    const appearance = { theme: "light", theme_name: "Liquid Glass", frosted: true, accent: "purple" };
    assert.deepStrictEqual(T.fromHello({ appearance }), appearance);
    assert.deepStrictEqual(
      T.fromHello({ appearance: { theme: "light", theme_name: "Liquid Glass", frosted: true } }),
      { theme: "light", theme_name: "Liquid Glass", frosted: true, accent: "blue" },
    );
    assert.strictEqual(T.fromHello(null), null);
    assert.strictEqual(T.fromHello({}), null);
    assert.strictEqual(T.fromHello({ appearance: "dark" }), null);
    assert.strictEqual(T.fromHello({ appearance: [] }), null);
  });

  await test("persist writes a hello appearance once and rewrites only changes", async () => {
    const h = backgroundHarness({});
    const first = { appearance: { theme: "light", theme_name: "Liquid Glass", frosted: true, accent: "pink" } };
    await persist(h.ctx, first);
    assert.deepStrictEqual(clean(h.store.udmAppearance), first.appearance);
    assert.strictEqual(h.sets(), 1);
    await persist(h.ctx, first);
    assert.strictEqual(h.sets(), 1);
    h.store.udmAppearance = Object.assign({ extra: true }, first.appearance);
    await persist(h.ctx, first);
    assert.strictEqual(h.sets(), 2);
    assert.deepStrictEqual(clean(h.store.udmAppearance), first.appearance);
    const changed = { appearance: { theme: "dark", theme_name: "cinder", frosted: false, accent: "green" } };
    await persist(h.ctx, changed);
    assert.deepStrictEqual(clean(h.store.udmAppearance), changed.appearance);
    assert.strictEqual(h.sets(), 3);
    const accentOnly = { appearance: { theme: "dark", theme_name: "cinder", frosted: false, accent: "orange" } };
    await persist(h.ctx, accentOnly);
    assert.deepStrictEqual(clean(h.store.udmAppearance), accentOnly.appearance);
    assert.strictEqual(h.sets(), 4);
  });

  await test("older app hello leaves the cached fallback untouched", async () => {
    const cached = { theme: "dark", theme_name: "cinder", frosted: false, accent: "blue" };
    const h = backgroundHarness({ udmAppearance: cached });
    await persist(h.ctx, { status: "ok", v: 2, caps: ["offer"] });
    assert.deepStrictEqual(clean(h.store.udmAppearance), cached);
    assert.strictEqual(h.sets(), 0);
  });

  await test("empty and corrupt cache normalize to safe page defaults", async () => {
    const el = fakeElement();
    el.setAttribute("data-theme-pending", "");
    T.apply(el, T.DEFAULT, true);
    assert.deepStrictEqual(el.values, {
      "data-family": "cinder",
      "data-mode": "dark",
      "data-frosted": "off",
      "data-accent": "blue",
    });
    assert.deepStrictEqual(T.normalize("x"), { theme: "auto", family: "cinder", frosted: false, accent: "blue" });
    assert.deepStrictEqual(T.normalize({ theme_name: 5 }), { theme: "auto", family: "cinder", frosted: false, accent: "blue" });
  });

  await test("boot applies an empty cache as cinder/off using prefersDark", async () => {
    const el = fakeElement();
    const media = { matches: true, addEventListener() {} };
    const sent = [];
    const api = {
      storage: {
        local: {
          get(key, callback) { callback({}); },
        },
        onChanged: { addListener() {} },
      },
      runtime: {
        sendMessage(msg) {
          sent.push(JSON.parse(JSON.stringify(msg)));
          return Promise.resolve({});
        },
      },
    };
    const ctx = vm.createContext({
      setTimeout,
      clearTimeout,
      console,
      document: { documentElement: el },
      matchMedia: () => media,
      browser: api,
    });
    vm.runInContext(read("theme.js"), ctx, { filename: "theme.js" });
    await new Promise((resolve) => setTimeout(resolve, 10));
    assert.deepStrictEqual(el.values, {
      "data-family": "cinder",
      "data-mode": "dark",
      "data-frosted": "off",
      "data-accent": "blue",
    });
    assert.deepStrictEqual(sent, [{ type: "udm-appearance-refresh" }]);
  });

  await test("transport refresh updates appearance and rules without dropping ws or caps", async () => {
    const requests = [];
    const initial = {
      v: 2,
      status: "ok",
      caps: ["offer", "release", "return", "show"],
      ws: { port: 39001, token: "t", caller: "chromium:test" },
      rules: { version: 1 },
      appearance: { theme: "dark", theme_name: "cinder", frosted: false },
    };
    const refreshed = {
      v: 2,
      status: "ok",
      rules: { version: 2 },
      appearance: { theme: "light", theme_name: "Liquid Glass", frosted: true },
    };
    const replies = [initial, refreshed];
    const tr = transport(async (msg) => {
      requests.push(msg);
      return replies.shift();
    });
    assert.strictEqual(await tr.connect(), "nm");
    assert.strictEqual(requests.length, 1);
    const hello = await tr.refresh();
    assert.strictEqual(requests.length, 2);
    assert.deepStrictEqual(hello.appearance, refreshed.appearance);
    assert.deepStrictEqual(hello.rules, { version: 2 });
    assert.deepStrictEqual(hello.ws, { port: 39001, token: "t", caller: "chromium:test" });
    assert.deepStrictEqual(hello.caps, ["offer", "release", "return", "show"]);
  });

  await test("transport refresh in mode none makes zero requests", async () => {
    let count = 0;
    const tr = transport(async () => {
      count += 1;
      return null;
    });
    assert.strictEqual(await tr.refresh(), null);
    assert.strictEqual(count, 0);
  });

  await test("all pages load theme.css first and theme.js in head; manifests and worker include it", async () => {
    for (const [page, own] of [["popup.html", "popup.css"], ["options.html", "popup.css"], ["sent.html", "sent.css"]]) {
      const html = read(page);
      const head = html.slice(0, html.indexOf("</head>"));
      assert.ok(head.includes('<script src="theme.js"></script>'), `${page} theme.js`);
      assert.ok(head.indexOf('href="theme.css"') !== -1, `${page} theme.css`);
      assert.ok(head.indexOf('href="theme.css"') < head.indexOf(`href="${own}"`), `${page} css order`);
    }
    const css = read("theme.css");
    for (const accent of ["green", "orange", "pink", "purple"]) {
      assert.ok(css.includes(`[data-accent="${accent}"]`), `light ${accent} css`);
      assert.ok(css.includes(`[data-mode="dark"][data-accent="${accent}"]`), `dark ${accent} css`);
    }
    const firefox = JSON.parse(read("manifest.firefox.json"));
    const scripts = firefox.background.scripts;
    assert.ok(scripts.indexOf("theme.js") !== -1 && scripts.indexOf("theme.js") < scripts.indexOf("background.js"));
    assert.ok(read("background.js").includes('importScripts("theme.js")'));
  });

  await test("forced colors preserve button and card edges despite page border resets", () => {
    const css = read("theme.css").replace(/\/\*[\s\S]*?\*\//g, "").split("@media (forced-colors: active) {")[1].split("\n}")[0];
    // Page styles load last and reset borders on .btn, .recent-head button and sent buttons.
    const hasBorder = (selector, value) => [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)]
      .some(([, selectors, body]) => selectors.split(",").some(s => s.trim() === selector)
        && body.includes(`border: 1px solid ${value}`));
    const missing = [];
    for (const [page, id, selector] of [
      ["popup.html", "optionsLink", ".icon-btn"],
      ["options.html", "addExclusion", "button"],
      ["options.html", "copyId", "button"],
      ["sent.html", "returnBrowser", "button"],
    ]) {
      const tag = read(page).match(new RegExp(`<[^>]*id="${id}"[^>]*>`))[0];
      assert.ok(selector === "button" ? tag.startsWith("<button ") : tag.includes('class="icon-btn"'));
      if (!hasBorder(selector, "ButtonText !important")) missing.push(id);
    }
    assert.deepStrictEqual(missing, [], "controls missing forced-color borders");
    assert.ok(hasBorder(".card", "CanvasText"));
  });

  console.log(`\n${passed} tests passed`);
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
