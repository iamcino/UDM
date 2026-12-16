"use strict";
/* sent.html: extension-owned live handoff status. All network/native work
 * stays in background.js; this page renders text with textContent only. */
const api = globalThis.browser || globalThis.chrome;
const T = globalThis.UdmStrings.udmT();
const tx = decodeURIComponent((location.hash || "#").slice(1));

const title = document.getElementById("title");
const statusEl = document.getElementById("status");
const filenameEl = document.getElementById("filename");
const hostEl = document.getElementById("host");
const errorEl = document.getElementById("error");
const showButton = document.getElementById("show");
const returnButton = document.getElementById("returnBrowser");
const page = document.getElementById("page");

document.documentElement.lang = globalThis.UdmStrings.udmLang();
document.title = T.sent_title;
title.textContent = T.sent_title;
document.getElementById("showText").textContent = T.sent_show;
returnButton.textContent = T.sent_return_browser;
statusEl.textContent = T.sent_waiting;
filenameEl.textContent = T.sent_unknown_file;

function send(message) {
  return Promise.resolve(api.runtime.sendMessage(message));
}

function statusText(status, transport, error) {
  if (error || transport === "none") return T.sent_unreachable;
  switch (status) {
    case "committed": return T.sent_downloading;
    case "recovery-required": return T.sent_recovery;
    case "returned": return T.sent_returned;
    case "discarded": return T.sent_discarded;
    case "expired": return T.sent_expired;
    case "not-found": return T.sent_not_found;
    default: return T.sent_waiting;
  }
}

function terminal(status) {
  return ["committed", "recovery-required", "returned", "discarded", "expired", "not-found"].includes(status);
}

function render(data) {
  const row = (data && data.case) || {};
  const status = row.status || "prepared";
  filenameEl.textContent = row.filename || T.sent_unknown_file;
  hostEl.textContent = row.host || "—";
  const unreachable = !!(data && (data.error || data.transport === "none"));
  statusEl.textContent = statusText(status, data && data.transport, data && data.error);
  const failed = unreachable || status === "expired" || status === "not-found";
  statusEl.classList.toggle("error-state", failed);
  // The icon over the title: waiting spins, a taken download is done.
  page.dataset.state = failed || status === "recovery-required" ? "error"
    : status === "committed" || status === "returned" ? "done"
    : terminal(status) ? "idle" : "waiting";
  const caps = data && Array.isArray(data.caps) ? data.caps : ["show"];
  const showSupported = caps.includes("show");
  const downloadable = status === "committed" || status === "recovery-required";
  showButton.hidden = !downloadable || !showSupported;
  showButton.disabled = !downloadable || unreachable;
  returnButton.hidden = terminal(status);
  returnButton.disabled = terminal(status) || unreachable;
  if (!tx) {
    errorEl.hidden = false;
    errorEl.textContent = T.sent_missing_tx;
    returnButton.disabled = true;
  }
}

async function refresh() {
  if (!tx) {
    render(null);
    return;
  }
  try {
    render(await send({ type: "udm-sent-status", tx }));
  } catch {
    render({ transport: "none", error: "unreachable", case: { tx, status: "prepared" } });
  }
}

showButton.addEventListener("click", async () => {
  errorEl.hidden = true;
  showButton.disabled = true;
  try {
    const reply = await send({ type: "udm-sent-show", tx });
    if (!reply || reply.ok !== true) throw new Error("show failed");
  } catch {
    errorEl.hidden = false;
    errorEl.textContent = T.sent_action_failed;
    showButton.disabled = false;
  }
});

returnButton.addEventListener("click", async () => {
  errorEl.hidden = true;
  returnButton.disabled = true;
  try {
    const reply = await send({ type: "udm-sent-return", tx });
    if (!reply || reply.ok !== true) throw new Error("return failed");
    if (reply.status) render({ transport: "ws", case: { tx, status: reply.status, filename: filenameEl.textContent, host: hostEl.textContent } });
    refresh();
  } catch {
    errorEl.hidden = false;
    errorEl.textContent = T.sent_action_failed;
    returnButton.disabled = false;
  }
});

refresh();
setInterval(refresh, 1000);
title.focus();
