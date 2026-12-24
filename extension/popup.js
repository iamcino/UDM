"use strict";
const api = globalThis.browser || globalThis.chrome;
const T = globalThis.UdmStrings.udmT();
const SETTINGS_KEY = "udmSettings";
const LOG_KEY = "udmIntegrationLog";
const PENDING_KEY = "udmIntegrationPending";

// Elements the test fakes leave out come back undefined; touch them only
// when present.
const el = (id) => document.getElementById(id);

el("title").textContent = T.brand;
el("enabledLabel").textContent = T.enabled;
el("recentLabel").textContent = T.recent;
el("clearLog").textContent = T.clear;
// The options link is a gear icon: its name goes to the tooltip and the
// accessible label, never over the icon.
const optionsLink = el("optionsLink");
optionsLink.title = T.options;
if (typeof optionsLink.setAttribute === "function") optionsLink.setAttribute("aria-label", T.options);
if (el("enabledSub")) el("enabledSub").textContent = T.enabledSub;
if (el("version")) {
  const manifest =
    api.runtime && typeof api.runtime.getManifest === "function" ? api.runtime.getManifest() || {} : {};
  el("version").textContent = manifest.version ? `${T.extension} ${manifest.version}` : T.extension;
}
if (el("newsLink")) el("newsLink").textContent = T.whatsNew;

// Connection badge: asks the worker which way UDM answers. No network work
// happens here; the worker owns the loopback socket. Hidden when unknown.
async function showConnection() {
  const badge = el("conn");
  if (!badge || !api.runtime || typeof api.runtime.sendMessage !== "function") return;
  let reply = null;
  try {
    reply = await api.runtime.sendMessage({ type: "udm-popup-status" });
  } catch {
    reply = null;
  }
  if (!reply || typeof reply.connected !== "boolean") return;
  badge.textContent = reply.connected ? T.connected : T.notRunning;
  badge.classList.toggle("on", reply.connected);
  badge.hidden = false;
}

const enabledBox = document.getElementById("enabled");

// A stored reason is shown as written. A record without one gets the
// generic status wording — never a guessed cause such as a save prompt.
function statusLabel(item) {
  if (item.reason) return item.reason;
  switch (item.status) {
    case "pending":
      return T.status_pending;
    case "recovery-required":
      return T.status_recovery;
    case "discarded":
      return T.status_discarded;
    case "expired":
      return T.status_expired;
    case "aborted":
      return T.status_aborted;
    case "kept-by-browser":
      return T.status_kept;
    default:
      return T.status_attention;
  }
}

// Read-only view of the pending journal, plus attention rows from the
// shared log. Success rows are removed from the log when this page loads;
// the pending key and settings are not written here.
async function attentionLog(stored) {
  const migrated = globalThis.UdmIntegration.migrateIntegrationLog(stored);
  if (!Array.isArray(stored) || !migrated || migrated.length === stored.length) return migrated || [];
  const again = await api.storage.local.get(LOG_KEY);
  const latest = again[LOG_KEY];
  const cleaned = Array.isArray(latest) ? globalThis.UdmIntegration.migrateIntegrationLog(latest) : migrated;
  if (Array.isArray(latest) && cleaned && cleaned.length !== latest.length) {
    await api.storage.local.set({ [LOG_KEY]: cleaned });
  }
  return cleaned || [];
}

// U5: opening the popup acknowledges the attention badge. Guarded: the
// popup test fake has no action namespace.
function clearBadge() {
  if (!api.action || typeof api.action.setBadgeText !== "function") return;
  try {
    const r = api.action.setBadgeText({ text: "" });
    if (r && typeof r.catch === "function") r.catch(() => {});
  } catch {
    /* nothing to clear without the action API */
  }
}

async function load() {
  const got = await api.storage.local.get([SETTINGS_KEY, LOG_KEY, PENDING_KEY]);
  const s = got[SETTINGS_KEY] || {};
  enabledBox.checked = s.enabled !== false;
  const log = await attentionLog(got[LOG_KEY]);
  const items = globalThis.UdmIntegration.projectPopupItems(got[PENDING_KEY], log);
  const ul = document.getElementById("log");
  ul.textContent = "";
  const none = document.getElementById("none");
  none.hidden = items.length > 0;
  // Nothing to say takes no room.
  if (el("attention")) el("attention").hidden = items.length === 0;
  document.getElementById("clearLog").hidden = items.length === 0;
  if (items.length === 0) none.textContent = T.none;
  for (const item of items) {
    const li = document.createElement("li");
    if (item.needsAction) li.className = "needs-action";
    const name = document.createElement("span");
    name.className = "name";
    name.textContent = item.name || "";
    name.title = item.name || "";
    const status = document.createElement("span");
    status.className = "status " + item.status + (item.needsAction ? " needs-action" : "");
    status.textContent = statusLabel(item);
    li.append(name, status);
    ul.append(li);
  }
  clearBadge();
}

enabledBox.addEventListener("change", async () => {
  const got = await api.storage.local.get(SETTINGS_KEY);
  const s = got[SETTINGS_KEY] || {};
  s.enabled = enabledBox.checked;
  await api.storage.local.set({ [SETTINGS_KEY]: s });
});

document.getElementById("clearLog").addEventListener("click", async () => {
  const got = await api.storage.local.get([LOG_KEY, PENDING_KEY]);
  const cleared = globalThis.UdmIntegration.clearAttentionState(got[PENDING_KEY], got[LOG_KEY]);
  await api.storage.local.set({ [LOG_KEY]: cleared.log, [PENDING_KEY]: cleared.pending });
  await load();
});

optionsLink.addEventListener("click", (e) => {
  e.preventDefault();
  api.runtime.openOptionsPage();
});

function fileSize(bytes) {
  if (typeof bytes !== "number") return "";
  const mb = bytes / (1024 * 1024);
  return mb >= 1024 ? `${(mb / 1024).toFixed(1)} GB` : `${mb.toFixed(mb < 10 ? 1 : 0)} MB`;
}

const REFUSALS = { live: "mediaLive", drm: "mediaDrm" };

function mediaRow(item, tab) {
  const li = document.createElement("li");
  const what = document.createElement("span");
  what.className = "what";
  const name = document.createElement("span");
  name.className = "name";
  name.textContent = item.name;
  name.title = item.name;
  const detail = document.createElement("span");
  detail.className = "secondary-text";
  const about = item.kind === "stream" ? T.mediaStream : fileSize(item.size);
  detail.textContent = item.refusal ? T[REFUSALS[item.refusal]] : [item.host, about].filter(Boolean).join(" \u00b7 ");
  what.append(name, detail);
  li.append(what);
  if (item.refusal) return li;
  const button = document.createElement("button");
  button.type = "button";
  button.className = "key primary";
  button.textContent = T.mediaGet;
  button.setAttribute("aria-label", `${T.mediaDownload}: ${item.name}`);
  button.addEventListener("click", async () => {
    button.disabled = true;
    const reply = await api.runtime
      .sendMessage({ type: "udm-media-download", tabId: tab.id, id: item.id })
      .catch(() => null);
    const say = (reply && reply.say) || "mediaFailed";
    detail.textContent = T[say];
    button.disabled = say === "mediaSent";
  });
  li.append(button);
  return li;
}

/** What this tab plays. Hidden when there is nothing to say. */
async function loadMedia() {
  if (!el("media") || !api.tabs || typeof api.tabs.query !== "function") return;
  const [tab] = await api.tabs.query({ active: true, currentWindow: true });
  const page = tab && (await api.runtime.sendMessage({ type: "udm-media-list", tabId: tab.id }));
  if (!page || !page.supported || (!page.unsupportedSite && page.items.length === 0)) return;
  el("mediaLabel").textContent = T.mediaHere;
  el("mediaList").replaceChildren(...page.items.map((item) => mediaRow(item, tab)));
  el("mediaNote").hidden = !page.unsupportedSite;
  el("mediaNote").textContent = T.mediaYouTube;
  el("mediaSiteRow").hidden = page.unsupportedSite || !page.buttonAllowed;
  el("mediaSiteLabel").textContent = T.mediaButtonHere;
  const site = el("mediaSite");
  site.checked = page.button;
  site.addEventListener("change", () =>
    api.runtime.sendMessage({ type: "udm-media-site", tabId: tab.id, on: site.checked }),
  );
  el("media").hidden = false;
}

/** The way to the list of this page's links; web pages only. */
async function offerLinks() {
  if (!el("linksRow") || !api.tabs || typeof api.tabs.query !== "function") return;
  const [tab] = await api.tabs.query({ active: true, currentWindow: true });
  if (!tab || !/^https?:/.test(tab.url || "")) return;
  el("linksLabel").textContent = T.linksHere;
  el("linksHint").textContent = T.linksHereHint;
  el("linksRow").addEventListener("click", async (event) => {
    event.preventDefault();
    await api.tabs.create({ url: api.runtime.getURL(`links.html?tab=${tab.id}`), index: tab.index + 1, openerTabId: tab.id });
    window.close();
  });
  el("linksRow").hidden = false;
}

load();
offerLinks().catch(() => {});
showConnection();
loadMedia().catch(() => {});
