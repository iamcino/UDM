"use strict";
/*
 * Universal Download Manager - media seen on a page.
 *
 * Remembers what a tab plays: a stream's playlist (HLS, DASH) or a plain
 * video or audio file. It only watches the browser's own requests; it never
 * fetches, delays or changes one, so playback is untouched.
 *
 * Environment-free (no browser APIs) so Node runs the tests. IIFE: Firefox
 * loads the background scripts in one shared lexical scope.
 */
(() => {
  /** Media kept per tab, and how many tabs are remembered. */
  const ITEMS_PER_TAB = 20;
  const TABS = 60;
  /** Smaller plain files are interface sounds and previews. */
  const MIN_FILE_BYTES = 256 * 1024;
  /** A player asks for its first quality this soon after the main playlist. */
  const FIRST_QUALITY_MS = 3000;

  const PLAYLIST_TYPES = new Set([
    "application/vnd.apple.mpegurl",
    "application/x-mpegurl",
    "audio/mpegurl",
    "audio/x-mpegurl",
    "application/mpegurl",
    "application/dash+xml",
  ]);
  /** Pieces of a stream, useless one at a time. */
  const PIECE = /\.(ts|m4s|cmfv|cmfa|aac|m4f)$/;
  /** YouTube's rules do not allow downloads, so UDM leaves it alone. */
  const UNSUPPORTED = ["youtube.com", "youtu.be", "youtube-nocookie.com", "googlevideo.com"];

  function parse(url) {
    try {
      return new URL(url);
    } catch {
      return null;
    }
  }

  function hostOf(url) {
    const parsed = parse(url);
    return parsed ? parsed.hostname : "";
  }

  function unsupported(url) {
    const host = hostOf(url);
    return UNSUPPORTED.some((site) => host === site || host.endsWith("." + site));
  }

  function header(list, name) {
    const hit = (list || []).find((h) => h && String(h.name).toLowerCase() === name);
    return (hit && hit.value) || "";
  }

  /** The whole file's size, also from the answer to a ranged request. */
  function sizeOf(headers) {
    const range = /\/(\d+)\s*$/.exec(header(headers, "content-range"));
    if (range) return Number(range[1]);
    const length = header(headers, "content-length");
    return /^\d+$/.test(length) ? Number(length) : null;
  }

  /** What one response is: {kind: "stream"|"file", size} or null. */
  function classify(details) {
    const url = parse(details.url);
    if (!url || !/^https?:$/.test(url.protocol) || details.method !== "GET") return null;
    if (details.statusCode !== 200 && details.statusCode !== 206) return null;
    if (/^\s*attachment/i.test(header(details.responseHeaders, "content-disposition"))) return null;
    const path = url.pathname.toLowerCase();
    const type = header(details.responseHeaders, "content-type").split(";")[0].trim().toLowerCase();
    if (PLAYLIST_TYPES.has(type) || (/\.(m3u8|mpd)$/.test(path) && type !== "text/html")) {
      return { kind: "stream", size: null };
    }
    // Only what a <video> or <audio> loads by itself, or a tab opens: the
    // same types fetched by a script are pieces of a stream.
    if (!["media", "main_frame"].includes(details.type) || PIECE.test(path) || type === "video/mp2t") return null;
    if (!/^(video|audio)\//.test(type)) return null;
    const size = sizeOf(details.responseHeaders);
    return size !== null && size < MIN_FILE_BYTES ? null : { kind: "file", size };
  }

  function folder(url) {
    return url.slice(0, url.split(/[?#]/)[0].lastIndexOf("/") + 1);
  }

  /** Whether playlist `url` is one quality of the stream `parent`. */
  function belongs(parent, url, at) {
    const base = folder(parent.url);
    if (url.startsWith(base) && folder(url) !== base) return true;
    // Next to the main playlist or on another server, only the timing tells
    // a quality from another video.
    const near = folder(url) === base || hostOf(url) !== hostOf(parent.url);
    return near && at - parent.at <= FIRST_QUALITY_MS;
  }

  function sameLink(a, b) {
    return a.split("#")[0] === b.split("#")[0];
  }

  /** `saved` is what `dump` returned before the worker last stopped. */
  function createStore(saved) {
    const tabs = new Map(
      Object.entries(saved || {}).map(([id, items]) => [Number(id), Array.isArray(items) ? items : []]),
    );
    let next = 1;
    for (const items of tabs.values()) for (const item of items) next = Math.max(next, item.id + 1);

    return {
      /** Remember one item; null when the tab already has it. */
      add(tabId, item) {
        const items = tabs.get(tabId) || [];
        const known = items.find((old) => sameLink(old.url, item.url));
        if (known) {
          // The newest answer carries the cookies that still work.
          Object.assign(known, item, { id: known.id, at: known.at });
          return null;
        }
        if (item.kind === "stream") {
          const parent = items
            .filter((old) => old.kind === "stream" && old.frameId === item.frameId)
            .find((old) => belongs(old, item.url, item.at));
          if (parent) return null;
        }
        const added = Object.assign({ id: next++ }, item);
        items.push(added);
        if (items.length > ITEMS_PER_TAB) items.shift();
        tabs.delete(tabId);
        tabs.set(tabId, items);
        while (tabs.size > TABS) tabs.delete(tabs.keys().next().value);
        return added;
      },
      list: (tabId) => (tabs.get(tabId) || []).slice(),
      get: (tabId, id) => (tabs.get(tabId) || []).find((item) => item.id === id) || null,
      tabs: () => [...tabs.keys()],
      /** A new page: what the old one played is gone. */
      clear: (tabId) => tabs.delete(tabId),
      dump: () => Object.fromEntries(tabs),
    };
  }

  /** The part a page may see: no cookies, no headers. */
  function publicItem(item) {
    return { id: item.id, kind: item.kind, url: item.url, size: item.size, at: item.at, frameId: item.frameId };
  }

  const mediaApi = { classify, createStore, hostOf, publicItem, unsupported };
  if (typeof module !== "undefined" && module.exports) module.exports = mediaApi;
  if (typeof globalThis !== "undefined") globalThis.UdmMedia = mediaApi;
})();
