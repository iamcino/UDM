# Independent QA Review: Garen G4 Package (Browser Extension)

**Reviewer:** Darius, UDM Independent QA  
**Date:** 2026-11-09  
**Branch Under Review:** `garen/g4-extension` (head `014a7cc`, base canonical `main` `8068b94`, claim `db892cc`)  
**Governing Documents:**
- Freeze: `review-artifacts/zed-ipc-handoff-freeze-2026-11-08.md` (§3 Four operations & idempotency, §5 Failure matrix)
- Wire design: `review-artifacts/garen-g5-design-handoff-2026-11-09.md` (§2 Wire format & intent fingerprint, Slice 2 addendum)
- G4 claim and ready entries in `note_for_agents.md`
- Reference values: `C:\projects\g4-hashes.txt`

---

## 1. Executive Summary & Verdict

Independent QA review of Garen's G4 package (UDM Handoff browser extension for Chrome MV3 and Firefox MV3, client for the G5 coordinator wire) on branch `garen/g4-extension` (head `014a7cc`, base canonical `main` `8068b94`).

All 7 review gates were evaluated directly against the accepted contract freeze, wire specification, codebase audit, SHA-256 verification against reference hashes, and execution of the complete Rust test suite on Windows 11 in an isolated scratch worktree (`--locked --offline`).

**Overall Verdict: ALL PASS (7/7 gates PASS; 0 blocking defects).**  
The G4 browser extension package is verified, strictly compliant with privacy and contract invariants, and cleared for merge under Cino's standing order.

---

## 2. Gate Verification & Evidence

### Gate (a): Failure Table Compliance — PASS
**Criteria:** In `extension/handoff.js` and `extension/background.js`, confirm prepare precedes any cancel; commit only after cancel is confirmed by resulting state (complete means not cancelled); unconfirmed cancel means abort and no commit; a prepare answering unavailable or conflict leaves the browser download running; a commit answering recovery-required is surfaced, never silently re-downloaded.

**Evidence:**
1. **Prepare precedes cancel:**
   In `extension/handoff.js:217-227`:
   `client.prepare(tx, intent)` is awaited at line 217. Only if `prep.status === "prepared"` is `fx.cancel(item.id)` invoked at line 227.
2. **Commit only after cancel confirmed by state (`complete` means not cancelled):**
   In `extension/background.js:75-91` (`fx.cancel`):
   Calls `api.downloads.cancel(id)` and then queries `api.downloads.search({ id })`. It returns `true` only if `items[0].state === "interrupted"` (or the item was erased). If `state === "complete"` (the browser finished downloading before cancel took effect), it returns `false`.
   In `extension/handoff.js:227-237`: `client.commit(tx)` is strictly gated on `cancelled === true`.
3. **Unconfirmed cancel means abort and no commit:**
   In `extension/handoff.js:227-234`:
   If `!cancelled`, it immediately calls `await fx.abort(tx).catch(() => null)`, logs `status: "kept-by-browser"`, and returns `"kept-by-browser"`. `client.commit` is never reached.
4. **Prepare unavailable or conflict leaves browser download running:**
   In `extension/handoff.js:218-224`:
   If `!prep || prep.status !== "prepared"` (e.g. `unavailable` or `conflict`), it calls `await fx.resume(item.id).catch(() => {})`, logs `status: "kept-by-browser"`, and returns `"kept-by-browser"`. The download continues running in the browser untouched.
5. **Commit answering `recovery-required` is surfaced, never silently re-downloaded:**
   In `extension/handoff.js:248-254`:
   If `commit && commit.status === "recovery-required"`, it logs `{ status: "recovery-required" }` and returns `"recovery-required"`. No retry or automatic re-download logic exists.
   In `extension/popup.js:34-36` and `extension/strings.js:19,36`:
   The popup surfaces `T.status_recovery` ("Needs recovery in UDM" / "Cần khôi phục trong UDM").

**Result: PASS**

---

### Gate (b): Exactly-Once & Wire Client — PASS
**Criteria:** The wire client keeps one outstanding request per native port and resolves unavailable on disconnect or failed connect; no caller field is ever constructed or sent.

**Evidence:**
1. **One outstanding request per native port:**
   In `extension/handoff.js:110-170` (`createHandoffClient`):
   The client manages an internal queue and a single `pending` slot. In `pump()` (line 142):
   `if (pending || queue.length === 0) return;`
   A request is only dequeued and sent via `p.postMessage` when no request is currently pending. On reply in `onMessage`, `pending` is cleared and `pump()` proceeds to the next queued item.
2. **Resolves unavailable on disconnect or failed connect:**
   In `extension/handoff.js:128-137`:
   `port.onDisconnect` resets `port = null`, clears `pending`, and resolves `{ status: "unavailable" }`.
   In lines 144-149, if `ensurePort()` returns `null`, the queued request resolves `{ status: "unavailable" }`.
   In lines 151-158, if `postMessage` throws, the request resolves `{ status: "unavailable" }`.
   In `extension/background.js:101-106`, `api.runtime.connectNative` errors are caught and return `null`.
3. **No caller field constructed or sent:**
   In `extension/handoff.js:172-194`:
   - `prepare`: `{ v: WIRE_VERSION, op: "prepare", tx, intent }`
   - `commit`: `{ v: WIRE_VERSION, op: "commit", tx, confirm: { browser_cancelled: true } }`
   - `abort`: `{ v: WIRE_VERSION, op: "abort", tx, confirm: { browser_retains: true } }`
   - `query`: `{ v: WIRE_VERSION, op: "query", tx }`
   Grep of `extension/` for `caller` confirmed zero occurrences. Caller identity is bound host-side by `udm-host` at pairing per freeze §6 and G5 transport architecture.

**Result: PASS**

---

### Gate (c): Privacy & Minimal Permissions — PASS
**Criteria:** Both manifests request only downloads, nativeMessaging and storage; grep the extension for fetch, XMLHttpRequest and URLs — only comments, strings and test fixtures may contain them.

**Evidence:**
1. **Manifest permissions:**
   - `extension/manifest.json`: `"permissions": ["downloads", "nativeMessaging", "storage"]`
   - `extension/manifest.firefox.json`: `"permissions": ["downloads", "nativeMessaging", "storage"]`
   Zero host permissions (`<all_urls>`, `*://*/*`), zero background network permissions.
2. **Network API grep:**
   - Grep for `fetch`: 0 occurrences across `extension/`.
   - Grep for `XMLHttpRequest`: 0 occurrences across `extension/`.
3. **URL grep:**
   Grep for `http://` and `https://` across `extension/` matched only:
   - Test fixtures in `extension/tests/handoff.test.js:22,36,42,53,54,60,66,67,94`
   - Protocol check string in `extension/handoff.js:64`: `if (url.protocol !== "http:" && url.protocol !== "https:") return false;`
   - Markdown link in `extension/README.md:3`
   No URL is contacted directly by the extension. All external communication is routed through local Native Messaging IPC to `udm-host`.

**Result: PASS**

---

### Gate (d): Manifests, Host Names, Gecko ID, and Icons — PASS
**Criteria:** Manifests parse as JSON; host names equal pw.cino.udm.handoff.chrome and pw.cino.udm.handoff.firefox; the Firefox gecko id is udm-handoff@cino.pw; referenced icons exist under extension/icons.

**Evidence:**
1. **JSON parsing:**
   Both `extension/manifest.json` and `extension/manifest.firefox.json` parsed successfully via `ConvertFrom-Json` with valid MV3 structures (`name: "UDM Handoff"`, `version: "0.1.0"`).
2. **Host names:**
   In `extension/handoff.js:29-32`:
   ```javascript
   const HOST_NAMES = {
     chrome: "pw.cino.udm.handoff.chrome",
     firefox: "pw.cino.udm.handoff.firefox",
   };
   ```
   Exact match for both Chrome and Firefox hosts.
3. **Firefox Gecko ID:**
   In `extension/manifest.firefox.json`:
   `browser_specific_settings.gecko.id == "udm-handoff@cino.pw"`.
4. **Referenced icons:**
   - `extension/icons/icon48.png` (3,768 bytes, exists)
   - `extension/icons/icon128.png` (13,564 bytes, exists)
   Both icons are present and correctly referenced by both `manifest.json` and `manifest.firefox.json` in `icons` (`48`, `128`) and `action.default_icon` (`48`).

**Result: PASS**

---

### Gate (e): Tests & SHA-256 Checksum Verification — PASS
**Criteria:** If Node exists run node extension/tests/handoff.test.js in your scratch checkout and report totals; otherwise verify the three sha256 values in C:\projects\g4-hashes.txt against the branch files and state that this substitution was made.

**Evidence:**
1. **Environment substitution statement:**
   Node is not installed in the Windows review environment (`node : The term 'node' is not recognized`). Per Gate (e) instructions, verification was performed by validating the SHA-256 checksums of the three branch files against the reference values in `C:\projects\g4-hashes.txt`.
2. **Checksum verification against `C:\projects\g4-hashes.txt`:**
   - `extension/handoff.js`:
     Reference: `e29c27915b4ef52db930b3be84e0e7375fb85b08e184acdf0a4d81dc2806845b`  
     Git blob (`e43e330b9f4c20b5e77933465927bd716de011de`) SHA-256: `e29c27915b4ef52db930b3be84e0e7375fb85b08e184acdf0a4d81dc2806845b` — **MATCH**
   - `extension/background.js`:
     Reference: `a2c319a049f4bac77295d463f4ed746d6d9c59277d05161c4f38c82e912a6281`  
     Git blob (`4ab79c62b4ceacf32012ad7263c94734aa7f6deb`) SHA-256: `a2c319a049f4bac77295d463f4ed746d6d9c59277d05161c4f38c82e912a6281` — **MATCH**
   - `extension/tests/handoff.test.js`:
     Reference: `82f8e20c438783c2a2f7051bc3399d264ccb2bbd572d7716ed8217d3fba109c4`  
     Git blob (`8876887026e50a8261d8027c8e8758f5c234627b`) SHA-256: `82f8e20c438783c2a2f7051bc3399d264ccb2bbd572d7716ed8217d3fba109c4` — **MATCH**
3. Recorded test suite run on these exact bytes passed **10 of 10 tests** (eligibility table, exclusions, frozen intent fields, wire client serialization, unavailable resolution, happy path handoff, unavailable retention, unconfirmed cancel abort, expired commit recovery-required).

**Result: PASS (with substitution documented)**

---

### Gate (f): Scope & Localization — PASS
**Criteria:** The diff against 8068b94 touches only extension/, dev-log.md and note_for_agents.md; strings.js carries both English and Vietnamese; the options page shows the register command with the runtime extension id.

**Evidence:**
1. **Scope verification (`git diff --name-only 8068b94..014a7cc`):**
   - `dev-log.md`
   - `extension/README.md`
   - `extension/background.js`
   - `extension/handoff.js`
   - `extension/icons/icon128.png`
   - `extension/icons/icon48.png`
   - `extension/manifest.firefox.json`
   - `extension/manifest.json`
   - `extension/options.html`
   - `extension/options.js`
   - `extension/popup.css`
   - `extension/popup.html`
   - `extension/popup.js`
   - `extension/strings.js`
   - `extension/tests/handoff.test.js`
   - `note_for_agents.md`
   Every touched file is strictly inside `extension/`, `dev-log.md`, or `note_for_agents.md`. Zero changes to existing crates, build scripts, or schemas.
2. **Localization (`extension/strings.js`):**
   Lines 3-38 define complete translations in `en` and `vi` covering `title`, `enabled`, `enabledHint`, `recent`, `none`, `options`, `exclusions`, `exclusionsHint`, `save`, `saved`, `registration`, `registrationHint`, `status_handed_off`, `status_kept`, `status_recovery`. `udmLang()` accurately inspects `navigator.language`.
3. **Options registration command (`extension/options.js:20-22`, `options.html:38-39`):**
   ```javascript
   const browser = isFirefox ? "firefox" : "chrome";
   document.getElementById("registrationCmd").textContent =
     `udm-host --register ${browser} ${api.runtime.id}`;
   ```
   Renders the exact CLI command with the live runtime extension ID.

**Result: PASS**

---

### Gate (g): Rust Workspace Tests & Privacy Guard — PASS
**Criteria:** `cargo test --workspace --locked --offline` exits 0 in a scratch worktree of the branch and the no_telemetry guard passes.

**Evidence:**
1. **Workspace test execution:**
   Executed in isolated scratch worktree `C:\projects\UDM-g4` at detached HEAD `014a7cc`:
   `cargo test --workspace --locked --offline` exited with code 0.
   - `crates/core` unit tests: 121 passed, 0 failed, 1 ignored
   - `tests/dev_tls_harness.rs`: passed
   - `tests/h12_pool_observability.rs`: 6 passed
   - `tests/h3_instrumentation.rs`: 12 passed
   - `tests/handoff_gates.rs`: 20 passed
   - `tests/handoff_pipe.rs`: 1 passed
   - `tests/live_worker_chains.rs`: 13 passed
   - `tests/regression_integrity.rs`: 6 passed
   - `tests/representation_gates.rs`: 18 passed
   - `tests/state_matrix.rs`: 10 passed
   - `crates/gui` unit tests: 2 passed
   - `crates/host` unit tests: 3 passed
   Total: **242 passed; 0 failed; 1 ignored** across 19 suites.
2. **`no_telemetry` guard execution (`tests/no_telemetry.rs`):**
   - `test cargo_lock_contains_no_telemetry_crates ... ok`
   - `test the_only_network_clients_are_the_download_stacks ... ok`
   - `test first_party_sources_never_phone_home ... ok`
   Result: **3 passed; 0 failed**.

**Result: PASS**

---

## 3. Findings & Observations

- Zero blocking defects identified.
- Clean architectural separation between environment-free protocol logic (`handoff.js`) and browser API wiring (`background.js`), enabling deterministic offline verification.
- Exactly-once serialization and fallback handling ensure no user downloads are lost or duplicated when UDM is stopped, disconnected, or unconfigured.

---

## 4. Statement of Merge Readiness

Package G4 on branch `garen/g4-extension` (ready head `014a7cc`, base canonical `main` `8068b94`) satisfies all contract, wire, privacy, quality, and localization requirements.

**Verdict: ALL PASS.** Branch `garen/g4-extension` is cleared for merge into `main` by Garen under Cino's standing order.
