"use strict";
/*
 * Regression test: every file the extension needs at runtime must be in
 * the packaging list. 0.5.0 shipped without menus.js because
 * packaging/windows/build.py ext_files omitted it while the Firefox
 * manifest lists it as a background script and Chrome's background.js
 * importScripts it (inside a guard, so Chrome silently lost its context
 * menus and the Firefox package referenced a missing file).
 *
 * This test derives the required file set from the sources of truth -
 * both manifests, the importScripts calls in background.js, and the
 * script/style references in the HTML pages - and asserts each one is
 * copied by build.py (the ext_files list, the icons copy, or the
 * manifest copy). A future runtime file added without a packaging entry
 * fails here instead of shipping broken.
 * Run:  node extension/tests/packaging.test.js
 */
const assert = require("node:assert");
const fs = require("node:fs");
const path = require("node:path");

const extDir = path.join(__dirname, "..");
const root = path.join(extDir, "..");
const read = (p) => fs.readFileSync(p, "utf8");

let passed = 0;
function test(name, fn) {
  fn();
  passed += 1;
  console.log(`ok - ${name}`);
}

function manifestRefs(manifest) {
  const refs = new Set();
  const bg = manifest.background || {};
  if (bg.service_worker) refs.add(bg.service_worker);
  for (const s of bg.scripts || []) refs.add(s);
  if (manifest.action && manifest.action.default_popup) refs.add(manifest.action.default_popup);
  if (manifest.options_page) refs.add(manifest.options_page);
  const icons = [];
  const collectIcons = (obj) => {
    if (!obj || typeof obj !== "object") return;
    for (const v of Object.values(obj)) {
      if (typeof v === "string" && v.startsWith("icons/")) icons.push(v);
      else if (v && typeof v === "object") collectIcons(v);
    }
  };
  collectIcons(manifest.icons);
  collectIcons(manifest.action);
  return { refs, icons };
}

function htmlRefs(html) {
  const refs = new Set();
  for (const m of html.matchAll(/(?:src|href)="([^"]+)"/g)) {
    if (/^(https?:|data:|#)/.test(m[1])) continue;
    const r = m[1].split("#")[0];
    refs.add(r);
  }
  return refs;
}

const buildPy = read(path.join(root, "packaging", "windows", "build.py"));
const extFilesMatch = buildPy.match(/ext_files\s*=\s*\[([^\]]*)\]/);
assert.ok(extFilesMatch, "build.py must define ext_files");
const extFiles = new Set(
  [...extFilesMatch[1].matchAll(/"([^"]+)"/g)].map((m) => m[1]),
);
assert.ok(extFiles.size > 0, "ext_files must not be empty");
const copiesIcons = /glob\("\*\.png"\)/.test(buildPy);
const copiesManifest = /manifest\.firefox\.json/.test(buildPy) && /manifest\.json/.test(buildPy);

const required = new Set();
const requiredIcons = new Set();
for (const name of ["manifest.json", "manifest.firefox.json"]) {
  const manifest = JSON.parse(read(path.join(extDir, name)));
  const { refs, icons } = manifestRefs(manifest);
  for (const r of refs) required.add(r);
  for (const i of icons) requiredIcons.add(i);
}

const background = read(path.join(extDir, "background.js"));
for (const m of background.matchAll(/importScripts\("([^"]+)"\)/g)) {
  required.add(m[1]);
}

// Scripts added to a page (the button on videos).
for (const m of background.matchAll(/files: \[([^\]]+)\]/g)) {
  for (const file of m[1].matchAll(/"([^"]+)"/g)) required.add(file[1]);
}

for (const page of ["popup.html", "options.html"]) {
  for (const r of htmlRefs(read(path.join(extDir, page)))) {
    if (r.startsWith("icons/")) requiredIcons.add(r);
    else required.add(r);
  }
}

test("packaging copies the icons directory and both manifests", () => {
  assert.ok(copiesIcons, "build.py must copy extension/icons/*.png");
  assert.ok(copiesManifest, "build.py must copy the per-browser manifest");
});

test("every runtime file the extension references is in ext_files", () => {
  const missing = [...required].filter((f) => !extFiles.has(f)).sort();
  assert.deepStrictEqual(
    missing,
    [],
    `build.py ext_files is missing runtime files: ${missing.join(", ")}`,
  );
});

test("every referenced icon exists in extension/icons", () => {
  for (const icon of requiredIcons) {
    assert.ok(
      fs.existsSync(path.join(extDir, icon)),
      `referenced icon missing from the tree: ${icon}`,
    );
  }
});

test("every file in ext_files exists in the extension tree", () => {
  for (const f of extFiles) {
    assert.ok(
      fs.existsSync(path.join(extDir, f)),
      `ext_files names a file that does not exist: ${f}`,
    );
  }
});

test("Chromium declares webRequest host permissions and keeps the grant flow wired", () => {
  const chromium = JSON.parse(read(path.join(extDir, "manifest.json")));
  // Error 23:25: the four webRequest listeners in background.js see
  // nothing without declared host grants; optional-only was the defect.
  assert.deepStrictEqual(chromium.host_permissions, ["<all_urls>"]);
  assert.ok(!Object.prototype.hasOwnProperty.call(chromium, "optional_host_permissions"));
  const html = read(path.join(extDir, "options.html"));
  const js = read(path.join(extDir, "options.js"));
  const strings = read(path.join(extDir, "strings.js"));
  assert.ok(html.includes('id="grantHostPermission"'));
  assert.ok(js.includes('api.permissions.request(HOST_PERMISSION)'));
  assert.ok(js.includes('api.permissions.contains(HOST_PERMISSION)'));
  for (const key of ["hostPermission", "hostPermissionHint", "grantHostPermission", "hostPermissionGranted", "hostPermissionDenied"]) {
    assert.ok(strings.includes(`${key}:`), `missing EN/VI string ${key}`);
  }
});

test("extension CSP keeps loopback capture on ws in Gecko/Zen", () => {
  // Firefox/Zen MV3 default CSP includes upgrade-insecure-requests, which
  // rewrites ws://127.0.0.1:<port>/capture to wss:// and breaks the local
  // capture socket (the app serves plain ws on loopback only). Both
  // manifests must declare an explicit policy without that directive and
  // allow only the loopback capture socket (any port: busy-port fallback).
  for (const name of ["manifest.json", "manifest.firefox.json"]) {
    const manifest = JSON.parse(read(path.join(extDir, name)));
    const csp = manifest.content_security_policy?.extension_pages;
    assert.strictEqual(
      csp,
      "script-src 'self'; object-src 'self'; connect-src ws://127.0.0.1:*;",
      `${name} CSP must opt out of upgrade-insecure-requests for loopback ws`,
    );
    assert.ok(!csp.includes("upgrade-insecure-requests"));
  }
});

console.log(`\n${passed} tests passed`);
