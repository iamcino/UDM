"use strict";
/*
 * Media detection: which responses are media, how a stream's playlists are
 * grouped, and what the worker offers UDM when the button is pressed.
 * Run:  node --test extension/tests/media.test.js
 */
const assert = require("node:assert");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const vm = require("node:vm");
const { classify, createStore, unsupported } = require("../media.js");

const seen = (url, type, mime, headers = {}) => ({
  url,
  type,
  method: "GET",
  statusCode: 200,
  responseHeaders: Object.entries({ "Content-Type": mime, ...headers }).map(([name, value]) => ({ name, value })),
});

test("a playlist is a stream, its pieces are nothing", () => {
  const stream = { kind: "stream", size: null };
  assert.deepStrictEqual(classify(seen("https://a.example/v/master.m3u8?t=1", "xmlhttprequest", "text/plain")), stream);
  assert.deepStrictEqual(classify(seen("https://a.example/play", "xmlhttprequest", "application/x-mpegURL; charset=utf-8")), stream);
  assert.deepStrictEqual(classify(seen("https://a.example/v.mpd", "xmlhttprequest", "application/dash+xml")), stream);
  assert.strictEqual(classify(seen("https://a.example/login.m3u8", "xmlhttprequest", "text/html")), null);
  assert.strictEqual(classify(seen("https://a.example/v/1.ts", "xmlhttprequest", "video/mp2t")), null);
  assert.strictEqual(classify(seen("https://a.example/v/1.m4s", "media", "video/mp4")), null);
  assert.strictEqual(classify(seen("https://a.example/v/1.mp4", "xmlhttprequest", "video/mp4")), null);
});

test("a file a <video> loads carries its whole size", () => {
  const part = seen("https://a.example/v.mp4", "media", "video/mp4", {
    "Content-Length": "1000",
    "Content-Range": "bytes 0-999/5000000",
  });
  part.statusCode = 206;
  assert.deepStrictEqual(classify(part), { kind: "file", size: 5000000 });
  assert.strictEqual(classify(seen("https://a.example/ding.mp3", "media", "audio/mpeg", { "Content-Length": "9000" })), null);
  const attached = seen("https://a.example/v.mp4", "main_frame", "video/mp4", { "Content-Disposition": "attachment" });
  assert.strictEqual(classify(attached), null);
});

test("the qualities of one stream are one item, two videos are two", () => {
  const store = createStore();
  const add = (url, at, frameId = 0) => store.add(1, { kind: "stream", url, at, frameId });
  assert.ok(add("https://cdn.example/a/master.m3u8", 0));
  assert.strictEqual(add("https://cdn.example/a/720/index.m3u8", 60000), null, "a deeper folder is a quality");
  assert.strictEqual(add("https://cdn.example/a/720p.m3u8", 500), null, "right after, in the same folder");
  assert.strictEqual(add("https://edge.example/x/720p.m3u8", 500), null, "right after, on another server");
  assert.ok(add("https://cdn.example/b/master.m3u8", 200), "another folder on the same server");
  assert.ok(add("https://cdn.example/a/other.m3u8", 90000), "much later, in the same folder");
  assert.ok(add("https://cdn.example/c/master.m3u8", 100, 5), "another frame");
  assert.strictEqual(store.list(1).length, 4);
  const again = createStore(JSON.parse(JSON.stringify(store.dump())));
  assert.strictEqual(again.add(1, { kind: "file", url: "https://a.example/v.mp4", at: 1, frameId: 0 }).id, 5);
  assert.strictEqual(again.clear(1), true);
  assert.deepStrictEqual(again.list(1), []);
});

test("YouTube is left alone, look-alikes are not", () => {
  for (const url of ["https://www.youtube.com/watch?v=1", "https://youtu.be/1", "https://r1.googlevideo.com/x"]) {
    assert.ok(unsupported(url), url);
  }
  assert.ok(!unsupported("https://notyoutube.com/"));
  assert.ok(!unsupported(""));
});

/** The real worker with a fake browser and a fake app behind the host. */
function worker({ caps = ["offer", "release", "media"], rules = null, settings } = {}) {
  const sent = [];
  const injected = [];
  const local = settings ? { udmSettings: settings } : {};
  const session = {};
  const area = (data) => ({
    get: async (key) => (typeof key === "string" ? { [key]: data[key] } : { ...data }),
    set: async (patch) => void Object.assign(data, patch),
    remove: async (key) => void delete data[key],
  });
  const event = {};
  const on = (name) => ({ addListener: (fn) => (event[name] = fn) });
  let answer = null;
  const port = {
    postMessage(msg) {
      sent.push(msg);
      const reply = { v: msg.v, op: msg.op, tx: msg.tx, status: "ok" };
      if (msg.op === "hello" && msg.v === 2) Object.assign(reply, { caps, rules });
      if (msg.op === "offer") Object.assign(reply, { status: "verdict", verdict: "take", reason: "media" });
      setTimeout(() => answer(reply), 1);
    },
    disconnect() {},
    onMessage: { addListener: (fn) => (answer = fn) },
    onDisconnect: { addListener() {} },
  };
  const tab = { id: 3, url: "https://site.example/watch", title: "(2) My talk" };
  const pages = new Map(); // frameId -> last items message
  const api = {
    storage: { local: area(local), session: area(session) },
    downloads: { onCreated: on("onCreated"), onDeterminingFilename: on("onDeterminingFilename") },
    webRequest: Object.fromEntries(
      ["onBeforeRequest", "onSendHeaders", "onBeforeRedirect", "onHeadersReceived"].map((name) => [name, on(name)]),
    ),
    tabs: {
      get: async () => tab,
      sendMessage: async (_tab, msg, { frameId }) => {
        if (!injected.some((target) => target.frameIds.includes(frameId))) throw new Error("no receiver");
        if (msg.type === "udm-media-refusals") return { 2: "live" };
        pages.set(frameId, msg);
        return true;
      },
    },
    scripting: { executeScript: async ({ target }) => void injected.push(target) },
    runtime: {
      id: "x",
      getManifest: () => ({ version: "0.11.0" }),
      getURL: (p) => "chrome-extension://x/" + p,
      connectNative: () => port,
      onMessage: on("onMessage"),
    },
  };
  const read = (file) => fs.readFileSync(path.join(__dirname, "..", file), "utf8");
  const ctx = vm.createContext({ setTimeout, clearTimeout, console, URL, chrome: api });
  ctx.importScripts = (file) => vm.runInContext(read(file), ctx, { filename: file });
  vm.runInContext(read("background.js"), ctx, { filename: "background.js" });
  let requestId = 0;
  return {
    sent,
    injected,
    local,
    session,
    pages,
    respond(response, requestHeaders = []) {
      const details = { requestId: ++requestId, tabId: 3, frameId: 0, initiator: "https://site.example", ...response };
      event.onBeforeRequest(details);
      event.onSendHeaders({ ...details, requestHeaders });
      event.onHeadersReceived(details);
      return new Promise((r) => setTimeout(r, 30));
    },
    ask: (msg, sender = {}) => new Promise((resolve) => event.onMessage(msg, sender, resolve)),
    tab,
  };
}

const settle = () => new Promise((r) => setTimeout(r, 30));
const MASTER = seen("https://cdn.example/talk/master.m3u8", "xmlhttprequest", "application/x-mpegurl", { "Content-Length": "812" });

test("a pressed button offers the stream with what the page sent for it", async () => {
  const w = worker();
  await settle();
  await w.respond(MASTER, [
    { name: "Cookie", value: "k=1" },
    { name: "Referer", value: "https://site.example/" },
  ]);
  assert.strictEqual(w.injected.length, 1);
  const shown = w.pages.get(0);
  assert.strictEqual(shown.enabled, true);
  assert.deepStrictEqual(Object.keys(shown.items[0]).sort(), ["at", "frameId", "id", "kind", "size", "url"], "no cookies in the page");

  const reply = await w.ask({ type: "udm-media-download", id: 1 }, { tab: w.tab });
  assert.strictEqual(reply.say, "mediaSent");
  const offer = w.sent.find((msg) => msg.op === "offer");
  assert.strictEqual(offer.source.trigger, "media");
  assert.strictEqual(offer.request.cookies, "k=1");
  assert.strictEqual(offer.request.referrer, "https://site.example/");
  assert.strictEqual(JSON.stringify(offer.hints), JSON.stringify({ filename: "My talk", size: null, media: true }));
  assert.ok(w.sent.some((msg) => msg.op === "release" && msg.tx === offer.tx));
});

test("the popup lists a page's media with the reasons its players give", async () => {
  const w = worker();
  await settle();
  await w.respond(MASTER);
  await w.respond(seen("https://files.example/clip.mp4", "media", "video/mp4", { "Content-Length": "9000000" }));
  const page = await w.ask({ type: "udm-media-list", tabId: 3 });
  assert.deepStrictEqual(
    [...page.items].map((item) => [item.name, item.kind, item.size, item.refusal]),
    [
      ["My talk", "stream", null, null],
      ["clip.mp4", "file", 9000000, "live"],
    ],
  );
  await w.respond(seen("https://site.example/next", "main_frame", "text/html"));
  assert.strictEqual((await w.ask({ type: "udm-media-list", tabId: 3 })).items.length, 0, "a new page starts empty");
});

test("an app without the media capability never sees a button", async () => {
  const w = worker({ caps: ["offer", "release"] });
  await settle();
  await w.respond(MASTER);
  assert.strictEqual(w.injected.length, 0);
  assert.strictEqual((await w.ask({ type: "udm-media-list", tabId: 3 })).supported, false);
  assert.strictEqual((await w.ask({ type: "udm-media-download", id: 1, tabId: 3 })).say, "mediaFailed");
  assert.ok(!w.sent.some((msg) => msg.op === "offer"));
});

test("a site that is switched off keeps its list and loses its button", async () => {
  const w = worker({ settings: { mediaOff: ["other.example"] } });
  await settle();
  await w.ask({ type: "udm-media-site", on: false, tabId: 3 });
  assert.strictEqual(JSON.stringify(w.local.udmSettings.mediaOff), '["other.example","site.example"]');
  await w.respond(MASTER);
  assert.strictEqual(w.injected.length, 0);
  const page = await w.ask({ type: "udm-media-list", tabId: 3 });
  assert.strictEqual(page.button, false);
  assert.strictEqual(page.items.length, 1);
});

test("nothing is taken from YouTube, also when it is embedded", async () => {
  const w = worker();
  await settle();
  await w.respond({ ...MASTER, initiator: "https://www.youtube.com", frameId: 4 });
  w.tab.url = "https://www.youtube.com/watch?v=1";
  const page = await w.ask({ type: "udm-media-list", tabId: 3 });
  assert.strictEqual(page.unsupportedSite, true);
  assert.strictEqual(page.items.length, 0);
});

test("rules in UDM that leave a site also stop the button's download", async () => {
  const rules = { rev: 1, enabled: true, exclude_hosts: ["cdn.example"], min_size: 0, types: [], mimes: [] };
  const w = worker({ rules });
  await settle();
  await w.respond(MASTER);
  assert.strictEqual((await w.ask({ type: "udm-media-download", id: 1, tabId: 3 })).say, "mediaLeft");
  assert.ok(!w.sent.some((msg) => msg.op === "offer"));
});
