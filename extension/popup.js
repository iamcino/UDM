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

load();
showConnection();
