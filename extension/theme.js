"use strict";
/* Universal Download Manager - appearance sync shared by every extension page. */

const KEY = "udmAppearance";
const ACCENTS = new Set(["blue", "green", "orange", "pink", "purple"]);
const DEFAULT = { theme: "auto", theme_name: "cinder", frosted: false, accent: "blue" };

function isPlainObject(value) {
  return !!value && typeof value === "object" && !Array.isArray(value);
}

function normalize(raw) {
  if (!isPlainObject(raw)) raw = DEFAULT;
  const theme = raw.theme === "dark" || raw.theme === "light" || raw.theme === "auto" ? raw.theme : "auto";
  const key = typeof raw.theme_name === "string" ? raw.theme_name.toLowerCase().replace(/[^a-z0-9]/g, "") : "";
  const family = key === "liquidglass" ? "glass" : "cinder";
  const accentKey = typeof raw.accent === "string" ? raw.accent.trim().toLowerCase() : "";
  const accent = ACCENTS.has(accentKey) ? accentKey : "blue";
  return { theme, family, frosted: raw.frosted === true, accent };
}

function fromHello(hello) {
  if (!hello || !isPlainObject(hello.appearance)) return null;
  const appearance = hello.appearance;
  return {
    theme: appearance.theme,
    theme_name: appearance.theme_name,
    frosted: appearance.frosted,
    accent: typeof appearance.accent === "string" ? appearance.accent : DEFAULT.accent,
  };
}

function resolveMode(theme, prefersDark) {
  if (theme === "dark") return "dark";
  if (theme === "light") return "light";
  return prefersDark ? "dark" : "light";
}

function attrs(raw, prefersDark) {
  const normalized = normalize(raw);
  return {
    family: normalized.family,
    mode: resolveMode(normalized.theme, prefersDark),
    frosted: normalized.frosted ? "on" : "off",
    accent: normalized.accent,
  };
}

function apply(docEl, raw, prefersDark) {
  const values = attrs(raw, prefersDark);
  docEl.setAttribute("data-family", values.family);
  docEl.setAttribute("data-mode", values.mode);
  docEl.setAttribute("data-frosted", values.frosted);
  docEl.setAttribute("data-accent", values.accent);
  docEl.removeAttribute("data-theme-pending");
}

function storageGet(local, key) {
  return new Promise((resolve) => {
    let done = false;
    const finish = (value) => {
      if (!done) {
        done = true;
        resolve(value);
      }
    };
    try {
      const result = local.get(key, finish);
      if (result && typeof result.then === "function") result.then(finish, () => finish({}));
      else if (result !== undefined) finish(result);
    } catch {
      finish({});
    }
  });
}

function boot() {
  const api = globalThis.browser || globalThis.chrome;
  const docEl = globalThis.document && globalThis.document.documentElement;
  if (!api || !api.storage || !api.storage.local || !docEl) return;

  docEl.setAttribute("data-theme-pending", "");
  let current = DEFAULT;
  let answered = false;
  const media = typeof globalThis.matchMedia === "function" ? globalThis.matchMedia("(prefers-color-scheme: dark)") : null;
  const prefersDark = () => !!(media && media.matches);
  const reapply = () => apply(docEl, current, prefersDark());

  globalThis.setTimeout(() => {
    if (!answered) {
      current = DEFAULT;
      reapply();
    }
  }, 300);

  storageGet(api.storage.local, KEY)
    .then((got) => {
      answered = true;
      current = got && Object.prototype.hasOwnProperty.call(got, KEY) ? got[KEY] : DEFAULT;
      reapply();
    })
    .catch(() => {
      answered = true;
      current = DEFAULT;
      reapply();
    });

  if (api.storage.onChanged && typeof api.storage.onChanged.addListener === "function") {
    api.storage.onChanged.addListener((changes, area) => {
      if (area !== "local" || !changes || !Object.prototype.hasOwnProperty.call(changes, KEY)) return;
      const change = changes[KEY];
      current = change && Object.prototype.hasOwnProperty.call(change, "newValue") ? change.newValue : DEFAULT;
      reapply();
    });
  }

  if (media) {
    const listener = () => reapply();
    if (typeof media.addEventListener === "function") media.addEventListener("change", listener);
    else if (typeof media.addListener === "function") media.addListener(listener);
  }

  if (api.runtime && typeof api.runtime.sendMessage === "function") {
    try {
      const sent = api.runtime.sendMessage({ type: "udm-appearance-refresh" });
      if (sent && typeof sent.catch === "function") sent.catch(() => {});
    } catch {
      /* no listener or a shutting-down worker */
    }
  }
}

const themeApi = { KEY, DEFAULT, normalize, fromHello, resolveMode, attrs, apply, boot };
if (typeof module !== "undefined" && module.exports) module.exports = themeApi;
if (typeof globalThis !== "undefined") globalThis.UdmTheme = themeApi;

if (
  typeof globalThis.document !== "undefined" &&
  typeof (globalThis.browser || globalThis.chrome) !== "undefined" &&
  (globalThis.browser || globalThis.chrome).storage &&
  (globalThis.browser || globalThis.chrome).storage.local
) {
  boot();
}
