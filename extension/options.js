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

const $ = (id) => document.getElementById(id);

document.documentElement.lang = globalThis.UdmStrings.udmLang();
document.title = T.optionsTitle;
$("title").textContent = T.optionsTitle;
$("subtitle").textContent = T.optionsSub;
$("captureGroup").textContent = T.groupCapture;
$("enabledLabel").textContent = T.enabled;
$("enabledHint").textContent = T.enabledHint;
$("hideShelfLabel").textContent = T.hideShelf;
$("hideShelfHint").textContent = T.hideShelfHint;
$("mediaButtonLabel").textContent = T.mediaButton;
$("mediaButtonHint").textContent = T.mediaButtonHint;
$("mediaSitesLabel").textContent = T.mediaSites;
$("chromeOnly").textContent = T.chromeOnly;
$("chromeOnly").hidden = isFirefox;
$("sitesGroup").textContent = T.groupSites;
$("hostPermissionLabel").textContent = T.hostPermission;
$("hostPermissionHint").textContent = T.hostPermissionHint;
$("grantHostPermission").textContent = T.grantHostPermission;
$("exclusionsLabel").textContent = T.exclusions;
$("exclusionsHint").textContent = T.exclusionsHint;
$("exclusionInput").placeholder = T.exclusionPlaceholder;
$("exclusionInput").setAttribute("aria-label", T.exclusionPlaceholder);
$("addExclusion").textContent = T.add;
$("connectGroup").textContent = T.groupConnect;
$("extensionIdLabel").textContent = T.extensionId;
$("copyId").textContent = T.copy;
$("registrationLabel").textContent = T.registration;
$("registrationHint").textContent =
  isFirefox ? T.registrationHintFirefox : T.registrationHintChrome;

// Registration happens in UDM Settings; this page only shows the ID.
// Chrome: the user pastes this ID into UDM. Firefox: the ID is fixed
// (udm-integration@cino.pw), so UDM needs no value at all.
$("registrationCmd").textContent = api.runtime.id;

const news = globalThis.UdmNews;
$("newsLabel").textContent = `${T.whatsNew} (${news.version})`;
for (const line of news[globalThis.UdmStrings.udmLang()]) {
  const row = document.createElement("li");
  row.textContent = line;
  $("newsList").append(row);
}

const enabledBox = $("enabled");
const hideShelfBox = $("hideShelf");
const chipsEl = $("exclusionChips");
const exclusionInput = $("exclusionInput");
let exclusions = [];
const mediaBox = $("mediaButton");
let mediaOff = []; // sites without the button on videos

// Every change saves at once: read-modify-write (popup.js pattern), since a
// full replace would wipe keys this page does not render.
let savedTimer = null;
async function save(patch) {
  const got = await api.storage.local.get(SETTINGS_KEY);
  const s = Object.assign(got[SETTINGS_KEY] || {}, patch);
  await api.storage.local.set({ [SETTINGS_KEY]: s });
  const saved = $("saved");
  saved.textContent = T.saved;
  clearTimeout(savedTimer);
  savedTimer = setTimeout(() => (saved.textContent = ""), 1500);
}

/** One chip with a remove button; removing keeps the focus on the page. */
function chip(label, remove) {
  const row = document.createElement("span");
  row.className = "chip";
  row.setAttribute("role", "listitem");
  const text = document.createElement("span");
  text.textContent = label;
  const button = document.createElement("button");
  button.type = "button";
  button.textContent = "\u00d7";
  button.title = `${T.remove} ${label}`;
  button.setAttribute("aria-label", `${T.remove} ${label}`);
  button.addEventListener("click", remove);
  row.append(text, button);
  return row;
}

function renderExclusions() {
  chipsEl.textContent = "";
  for (const item of exclusions) {
    chipsEl.append(
      chip(item, async () => {
        exclusions = exclusions.filter((e) => e !== item);
        renderExclusions();
        await save({ exclusions });
        exclusionInput.focus();
      }),
    );
  }
}

function renderMediaSites() {
  $("mediaSiteChips").textContent = "";
  $("mediaSites").hidden = mediaOff.length === 0;
  for (const site of mediaOff) {
    $("mediaSiteChips").append(
      chip(site, async () => {
        mediaOff = mediaOff.filter((other) => other !== site);
        renderMediaSites();
        await save({ mediaOff });
        mediaBox.focus();
      }),
    );
  }
}

async function load() {
  const got = await api.storage.local.get(SETTINGS_KEY);
  const s = got[SETTINGS_KEY] || {};
  enabledBox.checked = s.enabled !== false;
  hideShelfBox.checked = s.hideShelf !== false;
  exclusions = Array.isArray(s.exclusions) ? s.exclusions.slice() : [];
  renderExclusions();
  mediaBox.checked = s.mediaButton !== false;
  mediaOff = Array.isArray(s.mediaOff) ? s.mediaOff.slice() : [];
  renderMediaSites();
}

mediaBox.addEventListener("change", () => save({ mediaButton: mediaBox.checked }));
enabledBox.addEventListener("change", () => save({ enabled: enabledBox.checked }));
hideShelfBox.addEventListener("change", () => save({ hideShelf: hideShelfBox.checked }));

$("exclusionForm").addEventListener("submit", async (e) => {
  e.preventDefault();
  // A pasted list adds every line or comma-separated entry at once.
  const added = exclusionInput.value
    .split(/[\n,]/)
    .map((l) => l.trim())
    .filter((l) => l.length > 0 && !exclusions.includes(l));
  exclusionInput.value = "";
  if (added.length === 0) return;
  exclusions = exclusions.concat([...new Set(added)]);
  renderExclusions();
  await save({ exclusions });
});

$("copyId").addEventListener("click", async () => {
  const button = $("copyId");
  try {
    await navigator.clipboard.writeText(api.runtime.id);
    button.textContent = T.copied;
  } catch {
    // No clipboard access: select the ID so Ctrl+C works.
    const range = document.createRange();
    range.selectNodeContents($("registrationCmd"));
    const sel = window.getSelection();
    sel.removeAllRanges();
    sel.addRange(range);
  }
  setTimeout(() => (button.textContent = T.copy), 1500);
});

const HOST_PERMISSION = { origins: ["<all_urls>"] };
const grantHostButton = $("grantHostPermission");
const hostPermissionStatus = $("hostPermissionStatus");

async function refreshHostPermission() {
  if (isFirefox) {
    grantHostButton.hidden = true;
    hostPermissionStatus.textContent = T.hostPermissionFirefox;
    hostPermissionStatus.classList.add("on");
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
  hostPermissionStatus.classList.toggle("on", !!granted);
}

grantHostButton.addEventListener("click", async () => {
  if (!api.permissions || typeof api.permissions.request !== "function") return;
  await api.permissions.request(HOST_PERMISSION).catch(() => false);
  await refreshHostPermission();
});

refreshHostPermission();
load();
