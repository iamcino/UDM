"use strict";
/*
 * All links on a page: the rows, the choices over them, and what the worker
 * sends the app.
 * Run:  node --test extension/tests/links.test.js
 */
const assert = require("node:assert");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const vm = require("node:vm");
const { rows, groups, shown } = require("../page_links.js");

const PAGE = "https://a.example/list?p=2#top";
const LINKS = [
  { url: "https://a.example/files/B%C3%A1o%20c%C3%A1o.pdf", text: "Download", file: false },
  { url: "https://a.example/files/B%C3%A1o%20c%C3%A1o.pdf", text: "again", file: false },
  { url: "https://cdn.example/x.ZIP?token=1", text: "", file: false },
  { url: "https://a.example/get/42", text: "Setup file", file: true },
  { url: "https://a.example/about", text: "About us", file: false },
  { url: "javascript:void(0)", text: "x", file: false },
  { url: "not a link", text: "x", file: false },
];

test("one row for each address, named by its file or by what the link says", () => {
  const all = rows(LINKS);
  assert.deepStrictEqual(all.map((row) => [row.name, row.kind, row.file]), [
    ["Báo cáo.pdf", "documents", true],
    ["x.ZIP", "archives", true],
    ["42", "link", true],
    ["About us", "link", false],
  ]);
  assert.strictEqual(rows([{ url: "https://a.example/%E0%A4%A.pdf" }])[0].name, "%E0%A4%A.pdf");
});

test("files come first, and only kinds that are there are offered", () => {
  const all = rows(LINKS);
  assert.deepStrictEqual(groups(all).map(({ id, count }) => [id, count]), [
    ["files", 3], ["all", 4], ["archives", 1], ["documents", 1],
  ]);
  assert.deepStrictEqual(groups(rows([LINKS[4]])).map(({ id }) => id), ["all"]);
  assert.strictEqual(shown(all, "files", "").length, 3);
  assert.deepStrictEqual(shown(all, "all", " A.example 42 ").map((row) => row.name), ["42"]);
});

/** The real worker with a fake browser and a fake app behind the host. */
function worker(caps) {
  const asked = [];
  let listen = null;
  let onMessage = null;
  const event = { addListener() {} };
  const port = {
    postMessage(msg) {
      asked.push(msg);
      queueMicrotask(() => listen && listen({ v: 2, op: msg.op, id: msg.id, status: "ok", caps }));
    },
    disconnect() {},
    onMessage: { addListener: (fn) => (listen = fn) },
    onDisconnect: event,
  };
  const api = {
    runtime: {
      id: "nfhcgogppockkjnjkhpmncjakpanjebl",
      getURL: (file) => `chrome-extension://nfhcgogppockkjnjkhpmncjakpanjebl/${file}`,
      getManifest: () => ({ version: "0.12.0" }),
      connectNative: () => port,
      onMessage: { addListener: (fn) => (onMessage = fn) },
    },
    storage: { local: { get: async () => ({}), set: async () => {} }, session: { get: async () => ({}), set: async () => {} } },
    downloads: { onCreated: event, onDeterminingFilename: event, search: async () => [], download: async () => 1 },
    webRequest: { onBeforeRequest: event, onBeforeSendHeaders: event, onHeadersReceived: event, onBeforeRedirect: event, onErrorOccurred: event, onCompleted: event },
    tabs: { get: async () => ({ id: 3, title: "List", url: PAGE }), onRemoved: event },
    scripting: { executeScript: async () => [{ result: [LINKS[0]] }, { result: null }, { result: [LINKS[4]] }] },
  };
  const context = vm.createContext({ setTimeout, clearTimeout, setInterval, clearInterval, queueMicrotask, console, URL, TextEncoder, crypto: globalThis.crypto, navigator: { userAgent: "UA", language: "en" } });
  context.chrome = api;
  const read = (file) => fs.readFileSync(path.join(__dirname, "..", file), "utf8");
  context.importScripts = (...files) => files.forEach((file) => vm.runInContext(read(file), context, { filename: file }));
  vm.runInContext(read("background.js"), context, { filename: "background.js" });
  const from = (url) => (msg) => new Promise((resolve) => onMessage(msg, { url }, resolve));
  return { asked, list: from(api.runtime.getURL("links.html?tab=3")), site: from("https://a.example/") };
}

const plain = (value) => JSON.parse(JSON.stringify(value));

test("the page is read, and the chosen links go with the referrer a browser gives", async () => {
  const w = worker(["offer", "links"]);
  const read = await w.list({ type: "udm-links-read", tabId: 3 });
  assert.deepStrictEqual(plain(read), { title: "List", page: PAGE, links: [LINKS[0], LINKS[4]] });
  const urls = [LINKS[0].url, LINKS[2].url, "http://plain.example/a.iso"];
  assert.deepStrictEqual(plain(await w.list({ type: "udm-links-send", page: PAGE, urls })), { say: "linksSent" });
  const sent = w.asked.filter((msg) => msg.op === "links");
  assert.strictEqual(sent.length, 1);
  assert.deepStrictEqual(plain(sent[0].links), [
    { url: urls[0], referrer: "https://a.example/list?p=2" },
    { url: urls[1], referrer: "https://a.example/" },
    { url: urls[2], referrer: null },
  ]);
});

test("an app that cannot take links is not sent any", async () => {
  const w = worker(["offer"]);
  assert.deepStrictEqual(plain(await w.list({ type: "udm-links-send", page: PAGE, urls: [LINKS[0].url] })), { say: "linksOld" });
  assert.ok(!w.asked.some((msg) => msg.op === "links"));
});

test("a website cannot send links or read a page", async () => {
  const w = worker(["offer", "links"]);
  assert.strictEqual(await w.site({ type: "udm-links-send", page: PAGE, urls: [LINKS[0].url] }), null);
  assert.strictEqual(await w.site({ type: "udm-links-read", tabId: 3 }), null);
  assert.ok(!w.asked.some((msg) => msg.op === "links"));
});
