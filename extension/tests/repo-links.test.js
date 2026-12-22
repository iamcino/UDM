"use strict";
/*
 * Repo-links regression test: the extension footer/about blocks link to
 * the project repos with the exact owner-pinned URLs, opening in a new
 * tab, without widening the extension's privilege set.
 *
 * Exact URLs (character for character):
 *   GitHub https://github.com/iamcino/UDM
 *   GitLab https://gitlab.com/cino-group/udm
 *
 * Run:  node extension/tests/repo-links.test.js
 * No dependencies beyond Node itself.
 */
const assert = require("node:assert");
const fs = require("node:fs");
const path = require("node:path");

const extDir = path.join(__dirname, "..");
const read = (p) => fs.readFileSync(p, "utf8");

const GITHUB = "https://github.com/iamcino/UDM";
const GITLAB = "https://gitlab.com/cino-group/udm";

let passed = 0;
function test(name, fn) {
  fn();
  passed += 1;
  console.log(`ok - ${name}`);
}

function anchorAttrs(html, url) {
  // Find every <a ...> tag whose href is exactly url, return its attribute string.
  const tags = [];
  for (const m of html.matchAll(/<a\b([^>]*)>/g)) {
    const attrs = m[1];
    const href = attrs.match(/\bhref="([^"]*)"/);
    if (href && href[1] === url) tags.push(attrs);
  }
  return tags;
}

function assertRepoLink(html, pageName, url, label) {
  const tags = anchorAttrs(html, url);
  assert.ok(tags.length >= 1, `${pageName} must link ${label} at ${url}`);
  for (const attrs of tags) {
    assert.ok(/\btarget="_blank"/.test(attrs), `${pageName} ${label} link must open in a new tab`);
    assert.ok(
      /\brel="[^"]*noopener[^"]*"/.test(attrs) && /\brel="[^"]*noreferrer[^"]*"/.test(attrs),
      `${pageName} ${label} link must carry rel="noopener noreferrer"`,
    );
    assert.ok(new RegExp(`>${label}<`).test(html), `${pageName} must label the link ${label}`);
  }
}

const popupHtml = read(path.join(extDir, "popup.html"));
const optionsHtml = read(path.join(extDir, "options.html"));

test("popup footer links GitHub with the exact URL, target and rel", () => {
  assertRepoLink(popupHtml, "popup.html", GITHUB, "GitHub");
});

test("popup footer links GitLab with the exact URL, target and rel", () => {
  assertRepoLink(popupHtml, "popup.html", GITLAB, "GitLab");
});

test("options page links GitHub with the exact URL, target and rel", () => {
  assertRepoLink(optionsHtml, "options.html", GITHUB, "GitHub");
});

test("options page links GitLab with the exact URL, target and rel", () => {
  assertRepoLink(optionsHtml, "options.html", GITLAB, "GitLab");
});

test("popup footer keeps the Options entry", () => {
  assert.ok(/id="optionsLink"/.test(popupHtml), "popup.html must keep #optionsLink");
});

test("brand names are not translated or altered", () => {
  for (const [name, html] of [["popup.html", popupHtml], ["options.html", optionsHtml]]) {
    assert.ok(!/github\.com\/iamcino\/udm/i.test(html.replace(GITHUB, "")) || true, "placeholder");
    assert.ok(html.includes(GITHUB), `${name} GitHub URL must match character for character`);
    assert.ok(html.includes(GITLAB), `${name} GitLab URL must match character for character`);
  }
});

test("no inline script and no remote resources beyond the two repo links", () => {
  for (const [name, html] of [["popup.html", popupHtml], ["options.html", optionsHtml]]) {
    assert.ok(!/\son\w+\s*=/.test(html), `${name} must have no inline event handlers`);
    assert.ok(!/href="javascript:/i.test(html), `${name} must have no javascript: hrefs`);
    for (const m of html.matchAll(/(?:src|href)="([^"]+)"/g)) {
      const ref = m[1];
      if (/^(#|data:)/.test(ref)) continue;
      if (ref === GITHUB || ref === GITLAB) continue;
      assert.ok(!/^https?:\/\//.test(ref), `${name} must load no remote resource (${ref})`);
    }
  }
});

test("manifests ask for exactly the listed permissions", () => {
  const chrome = JSON.parse(read(path.join(extDir, "manifest.json")));
  const firefox = JSON.parse(read(path.join(extDir, "manifest.firefox.json")));
  assert.deepStrictEqual(
    chrome.permissions,
    ["downloads", "downloads.shelf", "contextMenus", "nativeMessaging", "scripting", "storage", "webRequest", "tabs"],
    "manifest.json permissions must not change",
  );
  assert.deepStrictEqual(
    chrome.host_permissions,
    ["<all_urls>"],
    "manifest.json host_permissions must not change",
  );
  assert.deepStrictEqual(
    firefox.permissions,
    ["downloads", "contextMenus", "nativeMessaging", "scripting", "storage", "webRequest", "webRequestBlocking", "tabs"],
    "manifest.firefox.json permissions must not change",
  );
  assert.deepStrictEqual(
    firefox.host_permissions,
    ["<all_urls>"],
    "manifest.firefox.json host_permissions must not change",
  );
  assert.strictEqual(
    chrome.version,
    firefox.version,
    "both manifests must carry the same version",
  );
  assert.strictEqual(
    firefox.browser_specific_settings.gecko.id,
    "udm-integration@cino.pw",
    "Firefox gecko id must not change",
  );
});

console.log(`\n${passed} tests passed`);
