const assert = require("node:assert");
const path = require("node:path");
const test = require("node:test");
const C = require(path.join(__dirname, "..", "capture.js"));
const R = require(path.join(__dirname, "..", "capture_rules.js"));

// Rig leg c seam: Chromium without granted host permission reports no
// webRequest events, so the context cache is empty when a form-POST
// download reaches onDeterminingFilename. The offer must not fabricate
// GET: an unknown method is not a GET, and the hold must leave the
// download to the browser (which already has the POST response).
test("seam: empty cache POST download must not offer GET", async () => {
  const cache = C.createContextCache();
  const item = { id: 7, url: "https://h.example/post", finalUrl: "https://h.example/post", filename: "post.bin", totalBytes: 2058, mime: "application/octet-stream" };
  const ctx = cache.match([item.finalUrl, item.url], Date.now());
  assert.strictEqual(ctx, null);
  const offer = C.buildOffer({ tx: "seam1", id: 7, engine: "chromium", trigger: "download", hold: "determining-filename", item, ctx, sendContext: true });
  assert.notStrictEqual(offer.request.method, "GET", "unknown method fabricated as GET");
  let sent = false;
  let suggested = false;
  const r = await C.chromiumHold({
    item, offer, suggest: () => { suggested = true; },
    deps: {
      sendOffer: async () => { sent = true; return { status: "verdict", verdict: "take" }; },
      cancel: async () => {}, erase: async () => {}, release: async () => {},
      prefilter: R.decide,
      rules: { enabled: true, all_browser_downloads: true, min_size: 0, types: [], mimes: [], exclude_hosts: [], exclude_urls: [], exclude_types: [], include_hosts: [] },
    },
  });
  assert.strictEqual(sent, false, "offer with unknown method sent to engine");
  assert.strictEqual(r.path, "leave");
  assert.strictEqual(suggested, true);
});

test("seam: observed GET still offers GET, observed POST empty body still POST", () => {
  const cache = C.createContextCache();
  cache.onBeforeRequest({ requestId: "g", url: "https://h.example/a.bin", method: "GET", type: "main_frame", tabId: 1, frameId: 0 });
  const gtx = cache.match(["https://h.example/a.bin"], Date.now());
  const goffer = C.buildOffer({ tx: "seam2", id: 8, engine: "chromium", trigger: "download", hold: "determining-filename", item: { id: 8, url: "https://h.example/a.bin", filename: "a.bin" }, ctx: gtx, sendContext: true });
  assert.strictEqual(goffer.request.method, "GET");
});
