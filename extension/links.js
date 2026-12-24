"use strict";
/* links.html: choose links of a page and send them to UDM in one go. The page
 * is read once, by the worker; nothing is requested from any address here. */
const api = globalThis.browser || globalThis.chrome;
const T = globalThis.UdmStrings.udmT();
const LIST = globalThis.UdmPageLinks;
const LIMIT = 1000;
const $ = (id) => document.getElementById(id);
const tabId = Number(new URLSearchParams(location.search).get("tab"));
const number = new Intl.NumberFormat(globalThis.UdmStrings.udmLang());

let page = "";
let all = [];
let view = [];
let group = "all";
let last = -1; // the row picked last, for Shift
const chosen = new Set();

document.documentElement.lang = globalThis.UdmStrings.udmLang();
document.title = T.linksTitle;
$("title").textContent = T.linksTitle;
$("filter").placeholder = T.linksFilter;
$("filter").setAttribute("aria-label", T.linksFilter);
$("send").textContent = T.linksSend;
$("note").textContent = T.linksReading;

function icon(kind) {
  const NS = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(NS, "svg");
  svg.setAttribute("class", "g");
  svg.setAttribute("width", "20");
  svg.setAttribute("height", "20");
  svg.setAttribute("aria-hidden", "true");
  // A copy, not <use>: the theme's colours reach the parts by class.
  for (const part of $(`k-${kind}`).children) svg.append(part.cloneNode());
  svg.setAttribute("viewBox", "0 0 20 20");
  return svg;
}

function span(className, text) {
  const node = document.createElement("span");
  node.className = className;
  node.textContent = text;
  return node;
}

function rowOf(row, index) {
  const li = document.createElement("li");
  const label = document.createElement("label");
  label.className = "row";
  const box = document.createElement("input");
  box.type = "checkbox";
  box.className = "check";
  box.checked = chosen.has(row.url);
  box.addEventListener("click", (event) => {
    const from = event.shiftKey && last >= 0 ? Math.min(last, index) : index;
    const to = event.shiftKey && last >= 0 ? Math.max(last, index) : index;
    for (let i = from; i <= to; i += 1) pick(i, box.checked);
    last = index;
    count();
  });
  const text = document.createElement("span");
  text.className = "text";
  text.append(span("ell", row.name), span("secondary-text ell", row.where));
  text.title = row.url;
  label.append(box, icon(row.kind), text);
  li.append(label);
  return li;
}

function pick(index, on) {
  if (on) chosen.add(view[index].url);
  else chosen.delete(view[index].url);
  $("links").children[index].querySelector("input").checked = on;
}

function count() {
  const here = view.filter((row) => chosen.has(row.url)).length;
  $("all").checked = here > 0 && here === view.length;
  $("all").indeterminate = here > 0 && here < view.length;
  $("allLabel").textContent = `${T.linksPick} (${number.format(view.length)})`;
  $("bar").hidden = chosen.size === 0;
  $("chosen").textContent = `${T.linksChosen} ${number.format(chosen.size)}`;
  const over = chosen.size > LIMIT;
  $("said").textContent = over ? T.linksLimit : T.linksSignIn;
  $("send").disabled = over;
}

function show() {
  view = LIST.shown(all, group, $("filter").value);
  last = -1;
  $("links").replaceChildren(...view.map(rowOf));
  $("listCard").hidden = view.length === 0;
  $("note").textContent = view.length === 0 ? T.linksNone : "";
  for (const key of $("kinds").children) {
    const on = key.dataset.id === group;
    key.classList.toggle("primary", on);
    key.setAttribute("aria-pressed", String(on));
  }
  count();
}

const NAMES = {
  files: T.linksFiles,
  all: T.linksAll,
  archives: T.linksArchives,
  documents: T.linksDocuments,
  images: T.linksImages,
  videos: T.linksVideos,
  music: T.linksMusic,
  programs: T.linksPrograms,
};

function groupKey({ id, count: many }) {
  const key = document.createElement("button");
  key.type = "button";
  key.className = "key";
  key.dataset.id = id;
  key.append(span("", NAMES[id]), span("count", number.format(many)));
  key.addEventListener("click", () => {
    group = id;
    show();
  });
  return key;
}

$("filter").addEventListener("input", show);
$("all").addEventListener("change", () => {
  const on = $("all").checked;
  view.forEach((_, index) => pick(index, on));
  count();
});

$("send").addEventListener("click", async () => {
  $("send").disabled = true;
  const urls = all.filter((row) => chosen.has(row.url)).map((row) => row.url);
  const reply = await api.runtime.sendMessage({ type: "udm-links-send", page, urls }).catch(() => null);
  const say = (reply && reply.say) || "linksFailed";
  $("said").textContent = T[say];
  $("send").disabled = say === "linksSent";
});

async function load() {
  const read = await api.runtime.sendMessage({ type: "udm-links-read", tabId }).catch(() => null);
  if (!read) {
    $("note").textContent = T.linksClosed;
    return;
  }
  page = read.page;
  $("from").textContent = read.title || read.page;
  all = LIST.rows(read.links);
  if (all.length === 0) {
    $("note").textContent = T.linksEmpty;
    return;
  }
  const groups = LIST.groups(all);
  group = groups[0].id;
  $("kinds").replaceChildren(...groups.map(groupKey));
  $("tools").hidden = false;
  show();
}

load();
