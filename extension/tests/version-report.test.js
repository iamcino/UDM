"use strict";
/*
 * Tray package unit 3: the extension reports its manifest version to the
 * coordinator so the app can detect a stale Firefox extension after an
 * update. Pins:
 *  - every wire op carries ext_version when the wiring layer injects one;
 *  - hello is the startup report (op hello, wire v1);
 *  - without an injected version the wire shape is byte-for-byte the
 *    shipped 0.5.1 shape (no ext_version key) - backward compatibility;
 *  - a missing host still resolves unavailable, never rejects.
 * Run:  node extension/tests/version-report.test.js
 * No dependencies beyond Node itself.
 */
const assert = require("node:assert");
const path = require("node:path");
const H = require(path.join(__dirname, "..", "integration.js"));

let passed = 0;
async function test(name, fn) {
  await fn();
  passed += 1;
  console.log(`ok - ${name}`);
}

function fakePort() {
  const listeners = { msg: [], disc: [] };
  return {
    sent: [],
    postMessage(m) {
      this.sent.push(m);
    },
    onMessage: { addListener: (f) => listeners.msg.push(f) },
    onDisconnect: { addListener: (f) => listeners.disc.push(f) },
    disconnect() {},
    reply(m) {
      for (const f of listeners.msg) f(m);
    },
  };
}

function intent() {
  return H.buildIntent({
    id: 1,
    url: "https://example.com/file.bin",
    filename: "file.bin",
    fileSize: 10,
    state: "in_progress",
  });
}

(async () => {
  await test("every op carries ext_version when the wiring injects one", async () => {
    const port = fakePort();
    const client = H.createIntegrationClient(() => port, { extVersion: "0.6.0" });
    // One request is outstanding at a time; queue all five and reply in
    // send order, the way the host answers.
    const ops = [
      client.hello(),
      client.prepare("tx-1", intent(), { browser_cancelled: true }),
      client.query("tx-1"),
      client.commit("tx-1"),
      client.abort("tx-1"),
    ];
    for (const op of ops) {
      port.reply({ v: 1, status: "ok" });
      await op;
    }
    assert.strictEqual(port.sent.length, 5);
    assert.deepStrictEqual(
      port.sent.map((m) => m.op),
      ["hello", "prepare", "query", "commit", "abort"],
    );
    for (const m of port.sent) {
      assert.strictEqual(m.v, 1);
      assert.strictEqual(m.ext_version, "0.6.0");
    }
    // hello carries no transaction: it is a report, not a integration step.
    assert.ok(!("tx" in port.sent[0]));
  });

  await test("without a version the wire shape is the shipped 0.5.1 shape", async () => {
    const port = fakePort();
    const client = H.createIntegrationClient(() => port, {});
    const pending = client.query("tx-2");
    port.reply({ v: 1, status: "not-found" });
    await pending;
    assert.strictEqual(port.sent.length, 1);
    assert.ok(!("ext_version" in port.sent[0]));
    assert.deepStrictEqual(Object.keys(port.sent[0]).sort(), ["op", "tx", "v"]);
  });

  await test("an empty version string reports nothing", async () => {
    const port = fakePort();
    const client = H.createIntegrationClient(() => port, { extVersion: "" });
    const pending = client.hello();
    port.reply({ v: 1, status: "ok" });
    await pending;
    assert.ok(!("ext_version" in port.sent[0]));
  });

  await test("hello resolves unavailable when the host cannot start", async () => {
    const client = H.createIntegrationClient(() => null, { extVersion: "0.6.0" });
    const reply = await client.hello();
    assert.strictEqual(reply.status, "unavailable");
  });

  console.log(`${passed} passed`);
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
