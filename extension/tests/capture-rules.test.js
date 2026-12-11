"use strict";
/*
 * A15: the extension prefilter (extension/capture_rules.js) agrees with
 * the Rust decision engine on every shared vector in
 * crates/core/tests/data/capture_rules_vectors.json.
 * Run:  node extension/tests/capture-rules.test.js
 */
const assert = require("node:assert");
const fs = require("node:fs");
const path = require("node:path");
const R = require(path.join(__dirname, "..", "capture_rules.js"));

const vectorsPath = path.join(__dirname, "..", "..", "crates", "core", "tests", "data", "capture_rules_vectors.json");
const doc = JSON.parse(fs.readFileSync(vectorsPath, "utf8"));

let passed = 0;
function test(name, fn) {
  fn();
  passed += 1;
  console.log(`ok - ${name}`);
}

test("vector file is non-trivial", () => {
  assert.ok(doc.vectors.length >= 20, "expected at least 20 vectors");
  assert.ok(doc.base_rules && typeof doc.base_rules === "object");
});

for (const vector of doc.vectors) {
  test(`A15 vector ${vector.name}`, () => {
    const rules = Object.assign({}, doc.base_rules, vector.rules);
    const verdict = R.decide(vector.offer, rules);
    const got = `${verdict.take ? "take" : "leave"}:${verdict.reason}`;
    assert.strictEqual(got, vector.expect, `vector ${vector.name}`);
  });
}

console.log(`${passed} tests passed`);
