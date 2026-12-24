"use strict";
/*
 * Universal Download Manager - the links of a page as a list: one row for
 * each address, what kind of file it is, and which rows a filter keeps.
 * Environment-free, so Node runs the tests.
 */
(() => {
  /** Endings that say what a link gives. Kept in step with the app's own. */
  const KINDS = {
    archives: "zip rar 7z tar gz tgz bz2 xz zst cab iso img dmg",
    documents: "pdf doc docx xls xlsx ppt pptx odt ods odp rtf txt csv epub mobi",
    images: "jpg jpeg png gif webp avif bmp svg tif tiff heic psd raw",
    videos: "mp4 mkv webm mov avi wmv flv m4v mpg mpeg ts m3u8 mpd",
    music: "mp3 flac wav m4a aac ogg opus wma",
    programs: "exe msi msix appx apk deb rpm appimage jar",
  };
  const KIND_OF = new Map(Object.entries(KINDS).flatMap(([kind, ends]) => ends.split(" ").map((end) => [end, kind])));

  function lastPart(url) {
    const part = url.pathname.split("/").filter(Boolean).pop() || "";
    try {
      return decodeURIComponent(part);
    } catch {
      return part;
    }
  }

  function describe(link) {
    let url;
    try {
      url = new URL(link.url);
    } catch {
      return null;
    }
    if (!/^https?:$/.test(url.protocol)) return null;
    const file = lastPart(url);
    const end = /\.([a-z0-9]{1,8})$/i.exec(file);
    const kind = (end && KIND_OF.get(end[1].toLowerCase())) || null;
    const isFile = !!(kind || link.file);
    return {
      url: link.url,
      kind: kind || "link",
      file: isFile,
      // A file is known by its name, a page by what the link says.
      name: (isFile && file) || link.text || file || url.hostname,
      where: url.hostname + url.pathname,
    };
  }

  /** One row for each address, in the order of the page. */
  function rows(links) {
    const byUrl = new Map();
    for (const link of links) {
      const row = byUrl.has(link.url) ? null : describe(link);
      if (row) byUrl.set(link.url, row);
    }
    return [...byUrl.values()];
  }

  /** The choices over the list: files, everything, and each kind there is. */
  function groups(all) {
    const count = (id) => all.filter((row) => inGroup(row, id)).length;
    const kinds = Object.keys(KINDS).map((id) => ({ id, count: count(id) })).filter((group) => group.count > 0);
    const files = { id: "files", count: count("files") };
    const list = [files, { id: "all", count: all.length }, ...(kinds.length > 1 ? kinds : [])];
    return list.filter((group) => group.count > 0);
  }

  function inGroup(row, id) {
    return id === "all" || (id === "files" ? row.file : row.kind === id);
  }

  function shown(all, id, text) {
    const words = text.toLowerCase().split(/\s+/).filter(Boolean);
    return all.filter((row) => {
      const hay = `${row.name} ${row.url}`.toLowerCase();
      return inGroup(row, id) && words.every((word) => hay.includes(word));
    });
  }

  const api = { rows, groups, shown };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  globalThis.UdmPageLinks = api;
})();
