"use strict";
// Firefox is the only browser whose `browser` global implements
// runtime.getBrowserInfo; current Chrome also exposes a `browser`
// global, so its mere presence does not identify Firefox.
const isFirefox =
  !!globalThis.browser &&
  !!globalThis.browser.runtime &&
  typeof globalThis.browser.runtime.getBrowserInfo === "function";
const api = isFirefox ? globalThis.browser : globalThis.chrome || globalThis.browser;
const T = globalThis.UdmStrings.udmT();
const SETTINGS_KEY = "udmSettings";

document.title = `${T.title} - ${T.options}`;
document.getElementById("title").textContent = T.title;
document.getElementById("enabledLabel").textContent = T.enabled;
document.getElementById("enabledHint").textContent = T.enabledHint;
document.getElementById("hideShelfLabel").textContent = T.hideShelf;
document.getElementById("hideShelfHint").textContent = T.hideShelfHint;
document.getElementById("exclusionsLabel").textContent = T.exclusions;
document.getElementById("exclusionsHint").textContent = T.exclusionsHint;
document.getElementById("save").textContent = T.save;
document.getElementById("saved").textContent = T.saved;
document.getElementById("hostPermissionLabel").textContent = T.hostPermission;
document.getElementById("hostPermissionHint").textContent = T.hostPermissionHint;
document.getElementById("grantHostPermission").textContent = T.grantHostPermission;
document.getElementById("registrationLabel").textContent = T.registration;
document.getElementById("registrationHint").textContent =
  isFirefox ? T.registrationHintFirefox : T.registrationHintChrome;

// Registration happens in UDM Settings; this page only shows the ID.
// Chrome: the user pastes this ID into UDM. Firefox: the ID is fixed
// (udm-integration@cino.pw), so UDM needs no value at all.
document.getElementById("registrationCmd").textContent = api.runtime.id;

const enabledBox = document.getElementById("enabled");
const hideShelfBox = document.getElementById("hideShelf");
const exclusionsBox = document.getElementById("exclusions");

async function load() {
  const got = await api.storage.local.get(SETTINGS_KEY);
  const s = got[SETTINGS_KEY] || {};
  enabledBox.checked = s.enabled !== false;
  hideShelfBox.checked = s.hideShelf !== false;
  exclusionsBox.value = (Array.isArray(s.exclusions) ? s.exclusions : []).join("\n");
}

document.getElementById("save").addEventListener("click", async () => {
  const exclusions = exclusionsBox.value
    .split("\n")
    .map((l) => l.trim())
    .filter((l) => l.length > 0);
  // Read-modify-write (popup.js pattern): a full replace here would wipe
  // keys this page does not render.
  const got = await api.storage.local.get(SETTINGS_KEY);
  const s = got[SETTINGS_KEY] || {};
  s.enabled = enabledBox.checked;
  s.exclusions = exclusions;
  s.hideShelf = hideShelfBox.checked;
  await api.storage.local.set({ [SETTINGS_KEY]: s });
  const saved = document.getElementById("saved");
  saved.style.opacity = "1";
  setTimeout(() => (saved.style.opacity = "0"), 1500);
});

const HOST_PERMISSION = { origins: ["<all_urls>"] };
const grantHostButton = document.getElementById("grantHostPermission");
const hostPermissionStatus = document.getElementById("hostPermissionStatus");

async function refreshHostPermission() {
  if (isFirefox) {
    grantHostButton.hidden = true;
    hostPermissionStatus.textContent = T.hostPermissionFirefox;
    return;
  }
  if (!api.permissions || typeof api.permissions.contains !== "function") {
    grantHostButton.hidden = true;
    hostPermissionStatus.textContent = T.hostPermissionDenied;
    return;
  }
  const granted = await api.permissions.contains(HOST_PERMISSION).catch(() => false);
  grantHostButton.hidden = !!granted;
  hostPermissionStatus.textContent = granted ? T.hostPermissionGranted : T.hostPermissionDenied;
}

grantHostButton.addEventListener("click", async () => {
  if (!api.permissions || typeof api.permissions.request !== "function") return;
  await api.permissions.request(HOST_PERMISSION).catch(() => false);
  await refreshHostPermission();
});

refreshHostPermission();
load();
