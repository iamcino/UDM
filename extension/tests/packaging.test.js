"use strict";
/*
 * Regression test: every file the extension needs at runtime must be in
 * the packaging list. 0.5.0 shipped without menus.js because
 * packaging/windows/build.ps1 $extFiles omitted it while the Firefox
 * manifest lists it as a background script and Chrome's background.js
 * importScripts it (inside a guard, so Chrome silently lost its context
 * menus and the Firefox package referenced a missing file).
 *
 * This test derives the required file set from the sources of truth -
 * both manifests, the importScripts calls in background.js, and the
 * script/style references in the HTML pages - and asserts each one is
 * copied by build.ps1 (the $extFiles list, the icons copy, or the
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
    const r = m[1];
    if (/^(https?:|data:|#)/.test(r)) continue;
    refs.add(r);
  }
  return refs;
}

const buildPs1 = read(path.join(root, "packaging", "windows", "build.ps1"));
const extFilesMatch = buildPs1.match(/\$extFiles\s*=\s*@\(([^)]*)\)/);
assert.ok(extFilesMatch, "build.ps1 must define $extFiles");
const extFiles = new Set(
  [...extFilesMatch[1].matchAll(/"([^"]+)"/g)].map((m) => m[1]),
);
assert.ok(extFiles.size > 0, "$extFiles must not be empty");
const copiesIcons = /icons\\\*\.png/.test(buildPs1);
const copiesManifest = /manifest\.firefox\.json/.test(buildPs1) && /manifest\.json/.test(buildPs1);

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

for (const page of ["popup.html", "options.html"]) {
  for (const r of htmlRefs(read(path.join(extDir, page)))) {
    if (r.startsWith("icons/")) requiredIcons.add(r);
    else required.add(r);
  }
}

test("packaging copies the icons directory and both manifests", () => {
  assert.ok(copiesIcons, "build.ps1 must copy extension/icons/*.png");
  assert.ok(copiesManifest, "build.ps1 must copy the per-browser manifest");
});

test("every runtime file the extension references is in $extFiles", () => {
  const missing = [...required].filter((f) => !extFiles.has(f)).sort();
  assert.deepStrictEqual(
    missing,
    [],
    `build.ps1 $extFiles is missing runtime files: ${missing.join(", ")}`,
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

test("every file in $extFiles exists in the extension tree", () => {
  for (const f of extFiles) {
    assert.ok(
      fs.existsSync(path.join(extDir, f)),
      `$extFiles names a file that does not exist: ${f}`,
    );
  }
});

console.log(`\n${passed} tests passed`);
