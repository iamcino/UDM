"use strict";
/*
 * Universal Download Manager - context menus (U1): link / page / image,
 * and the list of a page's links.
 * IIFE exposing only globalThis.UdmMenus: Firefox loads all background
 * scripts in one shared lexical scope, so no top-level names here.
 * A click resolves linkUrl || srcUrl || pageUrl and re-issues through
 * downloads.download; the existing onCreated handler owns the integration
 * (no second listener here). Every contextMenus touch is feature-
 * detected so a browser or test fake without the surface is a no-op.
 */
(() => {
  // Chrome worker scope: pull the shared strings once. Firefox gets
  // strings.js from the manifest script list; test fakes may lack it.
  if (typeof importScripts === "function" && !globalThis.UdmStrings) {
    try {
      importScripts("strings.js");
    } catch {
      /* titles() falls back to English below. */
    }
  }

  const FALLBACK_TITLES = {
    menuLink: "Download with UDM",
    menuPage: "Download page with UDM",
    menuImage: "Download image with UDM",
    menuLinks: "Choose links on this page",
  };

  function titles() {
    try {
      const S = globalThis.UdmStrings;
      if (S && typeof S.udmT === "function") {
        const t = S.udmT();
        return {
          menuLink: t.menuLink || FALLBACK_TITLES.menuLink,
          menuPage: t.menuPage || FALLBACK_TITLES.menuPage,
          menuImage: t.menuImage || FALLBACK_TITLES.menuImage,
          menuLinks: t.menuLinks || FALLBACK_TITLES.menuLinks,
        };
      }
    } catch {
      /* navigator absent in a bare vm scope: English fallback. */
    }
    return FALLBACK_TITLES;
  }

  function resolveUrl(info) {
    return (info && (info.linkUrl || info.srcUrl || info.pageUrl)) || "";
  }

  const MENU_IDS = new Set(["udm-download-link", "udm-download-page", "udm-download-image"]);
  const LINKS_ID = "udm-links";

  /** The list of a tab's links, beside that tab. */
  function openLinks(api, tab) {
    const r = api.tabs.create({ url: api.runtime.getURL(`links.html?tab=${tab.id}`), index: tab.index + 1, openerTabId: tab.id });
    if (r && typeof r.catch === "function") r.catch(() => {});
  }

  function createMenu(api, item) {
    // Callback style first (consumes runtime.lastError, so a duplicate
    // id after a worker restart stays silent); a host that rejects the
    // callback argument gets the promise-style retry.
    try {
      const r = api.contextMenus.create(item, () => {
        void (api.runtime && api.runtime.lastError);
      });
      if (r && typeof r.catch === "function") r.catch(() => {});
      return;
    } catch {
      /* fall through to promise-style */
    }
    try {
      const r = api.contextMenus.create(item);
      if (r && typeof r.catch === "function") r.catch(() => {});
    } catch {
      /* menu creation must never break the background */
    }
  }

  function init(api) {
    if (!api || !api.contextMenus || typeof api.contextMenus.create !== "function") return;
    const t = titles();
    createMenu(api, { id: "udm-download-link", title: t.menuLink, contexts: ["link"] });
    createMenu(api, { id: "udm-download-page", title: t.menuPage, contexts: ["page", "frame"] });
    createMenu(api, { id: "udm-download-image", title: t.menuImage, contexts: ["image"] });
    if (api.tabs && typeof api.tabs.create === "function") {
      createMenu(api, { id: LINKS_ID, title: t.menuLinks, contexts: ["page"], documentUrlPatterns: ["http://*/*", "https://*/*"] });
    }
    if (
      typeof api.contextMenus.onClicked === "object" &&
      api.contextMenus.onClicked &&
      typeof api.contextMenus.onClicked.addListener === "function"
    ) {
      api.contextMenus.onClicked.addListener((info, tab) => {
        if (info && info.menuItemId === LINKS_ID && tab && tab.incognito !== true) openLinks(api, tab);
        if (!info || !MENU_IDS.has(info.menuItemId)) return;
        // A click from a private (incognito) tab is never sent to UDM.
        if (tab && tab.incognito === true) return;
        const url = resolveUrl(info);
        if (!url) return;
        try {
          const r = api.downloads.download({ url });
          if (r && typeof r.catch === "function") r.catch(() => {});
        } catch {
          /* a failed re-issue must never break the menu */
        }
      });
    }
  }

  globalThis.UdmMenus = { init, resolveUrl };
})();