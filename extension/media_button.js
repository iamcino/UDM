"use strict";
/*
 * Universal Download Manager - the download button on a playing video.
 *
 * Added to a page only after media was seen on it. The button sits in the
 * video's corner while the pointer is over the video, takes no other click
 * and never touches playback. Why a video cannot be downloaded is said when
 * the button is pressed, not before.
 */
(() => {
  if (globalThis.udmMediaButton) return;
  const api = globalThis.browser || globalThis.chrome;
  const T = globalThis.UdmStrings.udmT();
  /** Smaller videos are previews and decorations. */
  const MIN_WIDTH = 200;
  const MIN_HEIGHT = 110;
  const HIDE_AFTER_MS = 700;
  const SAY_FOR_MS = 6000;

  let items = [];
  let enabled = true;
  let current = null; // the video under the pointer
  let hideTimer = 0;
  let busy = false;
  const protectedVideos = new WeakSet();
  const loadedAt = new WeakMap();

  document.addEventListener("encrypted", (event) => protectedVideos.add(event.target), true);
  document.addEventListener(
    "loadstart",
    (event) => {
      loadedAt.set(event.target, Date.now());
      protectedVideos.delete(event.target);
    },
    true,
  );

  /** Why this element's media cannot be downloaded, or null. */
  function refusal(media) {
    if (protectedVideos.has(media) || media.mediaKeys) return "drm";
    if (media.duration === Infinity) return "live";
    return null;
  }

  /** The item a video plays: its own link, else the stream nearest in time. */
  function itemOf(video) {
    const link = video.currentSrc || "";
    const own = items.find((item) => item.url === link.split("#")[0]);
    if (own) return own;
    if (!link.startsWith("blob:") && !video.srcObject) return null;
    const streams = items.filter((item) => item.kind === "stream");
    const at = loadedAt.get(video);
    if (at === undefined) return streams[streams.length - 1] || null;
    return streams.reduce(
      (best, item) => (!best || Math.abs(item.at - at) < Math.abs(best.at - at) ? item : best),
      null,
    );
  }

  // The host page can neither style nor read what is inside a closed root.
  const holder = document.createElement("div");
  holder.style.cssText = "all:initial;position:fixed;z-index:2147483647;display:none";
  const root = holder.attachShadow({ mode: "closed" });
  const style = document.createElement("style");
  style.textContent = `
    :host { color-scheme: dark; }
    .bar, p { max-width: 320px; font: 600 13px/1.35 "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif; }
    .bar { display: flex; align-items: center; gap: 1px; }
    button { all: unset; box-sizing: border-box; display: flex; align-items: center; gap: 8px; min-height: 32px; padding: 0 12px;
      color: #fff; background: rgba(22, 22, 25, .9); cursor: pointer; border-radius: 8px 0 0 8px; white-space: nowrap; }
    button:hover { background: #2b2b31; }
    button:focus-visible { outline: 2px solid #7cb7ff; outline-offset: 2px; }
    button.close { padding: 0; width: 30px; justify-content: center; border-radius: 0 8px 8px 0; }
    p { box-sizing: border-box; margin: 0; padding: 8px 12px; color: #fff; background: rgba(22, 22, 25, .94); border-radius: 8px; font-weight: 400; }
    [hidden] { display: none; }`;
  const bar = document.createElement("div");
  bar.className = "bar";
  const download = document.createElement("button");
  download.type = "button";
  const logo = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  logo.setAttribute("viewBox", "0 0 24 24");
  logo.setAttribute("width", "16");
  logo.setAttribute("height", "16");
  logo.setAttribute("aria-hidden", "true");
  const arrow = document.createElementNS("http://www.w3.org/2000/svg", "path");
  arrow.setAttribute("fill", "currentColor");
  arrow.setAttribute(
    "d",
    "M13 3a1 1 0 1 0-2 0v12.1l-3.3-3.3a1 1 0 0 0-1.4 1.4l5 5a1 1 0 0 0 1.4 0l5-5a1 1 0 0 0-1.4-1.4L13 15.1V3ZM5 20a1 1 0 1 0 0 2h14a1 1 0 1 0 0-2H5Z",
  );
  logo.append(arrow);
  const label = document.createElement("span");
  label.textContent = T.mediaDownload;
  download.append(logo, label);
  const close = document.createElement("button");
  close.type = "button";
  close.className = "close";
  close.textContent = "\u00d7";
  close.title = T.mediaHideHere;
  close.setAttribute("aria-label", T.mediaHideHere);
  const said = document.createElement("p");
  said.setAttribute("role", "status");
  said.hidden = true;
  bar.append(download, close);
  root.append(style, bar, said);

  function hide() {
    clearTimeout(hideTimer);
    hideTimer = 0;
    current = null;
    holder.style.display = "none";
    said.hidden = true;
    bar.hidden = false;
  }

  function hideSoon(ms) {
    clearTimeout(hideTimer);
    hideTimer = setTimeout(hide, ms);
  }

  function place(rect) {
    holder.style.top = `${Math.max(rect.top, 0) + 10}px`;
    holder.style.right = `${Math.max(document.documentElement.clientWidth - rect.right, 0) + 10}px`;
  }

  function say(text) {
    said.textContent = text;
    said.hidden = false;
    bar.hidden = true;
    hideSoon(SAY_FOR_MS);
  }

  function videoAt(x, y) {
    for (const video of document.querySelectorAll("video")) {
      const rect = video.getBoundingClientRect();
      if (rect.width < MIN_WIDTH || rect.height < MIN_HEIGHT) continue;
      if (x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom) return { video, rect };
    }
    return null;
  }

  let lastLook = 0;
  document.addEventListener(
    "pointermove",
    (event) => {
      if (!enabled || items.length === 0 || event.timeStamp - lastLook < 100) return;
      lastLook = event.timeStamp;
      // While a reason is on screen it stays put.
      if (!said.hidden || event.composedPath().includes(holder)) return;
      const found = videoAt(event.clientX, event.clientY);
      if (!found || !itemOf(found.video)) {
        if (current && !hideTimer) hideSoon(HIDE_AFTER_MS);
        return;
      }
      clearTimeout(hideTimer);
      hideTimer = 0;
      current = found.video;
      if (!holder.isConnected) document.documentElement.append(holder);
      place(found.rect);
      holder.style.display = "block";
    },
    { capture: true, passive: true },
  );
  holder.addEventListener("pointerenter", () => {
    clearTimeout(hideTimer);
    hideTimer = 0;
  });
  holder.addEventListener("pointerleave", () => said.hidden && hideSoon(HIDE_AFTER_MS));
  document.addEventListener("scroll", () => said.hidden && current && hide(), { capture: true, passive: true });

  // A click here is for UDM alone: the player under it must not pause.
  for (const type of ["pointerdown", "pointerup", "mousedown", "mouseup", "click", "dblclick"]) {
    holder.addEventListener(type, (event) => event.stopPropagation());
  }

  download.addEventListener("click", async () => {
    const video = current;
    const item = video && itemOf(video);
    if (!item || busy) return;
    const why = refusal(video);
    if (why) return say(why === "drm" ? T.mediaDrm : T.mediaLive);
    busy = true;
    try {
      const reply = await api.runtime.sendMessage({ type: "udm-media-download", id: item.id });
      say(T[(reply && reply.say) || "mediaFailed"]);
    } catch {
      say(T.mediaFailed); // the extension was updated under this page
    } finally {
      busy = false;
    }
  });
  close.addEventListener("click", () => {
    enabled = false;
    hide();
    Promise.resolve(api.runtime.sendMessage({ type: "udm-media-site", on: false })).catch(() => {});
  });

  api.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
    if (!msg) return undefined;
    if (msg.type === "udm-media-items") {
      items = msg.items;
      enabled = msg.enabled;
      if (!enabled) hide();
      sendResponse(true);
    } else if (msg.type === "udm-media-refusals") {
      const refused = {};
      for (const media of document.querySelectorAll("video, audio")) {
        const item = itemOf(media);
        const why = refusal(media);
        if (item && why) refused[item.id] = why;
      }
      sendResponse(refused);
    }
    return undefined;
  });

  globalThis.udmMediaButton = true;
})();
