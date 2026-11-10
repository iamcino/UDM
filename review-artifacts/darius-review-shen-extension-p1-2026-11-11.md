# Independent QA Review: Extension P1 Host Launch & Identity Readiness (`shen/extension-p1-host`)

**Reviewer:** Darius, UDM Independent Windows QA & Review Seat  
**Date:** 2026-11-11  
**Branch Under Review:** `shen/extension-p1-host`  
**Commit SHA:** `7eddf8c` (`7eddf8cbea6a1424ff07ebeaa551c529c47bf428`)  
**Base Commit SHA:** `471a209` (`471a2099a5fbe7d092511fb5f545d90765c88521`)  
**Preceding Verdict:** [`471a209`](file:///C:/projects/UDM/review-artifacts/darius-review-shen-u2-unit-u2-2026-11-10.md) (U2 Unit U2 Manifest Model & Ed25519 Verification: PASS)  
**Author Worktree:** `C:\projects\UDM-p1` (read-only audit, never edited)  
**Reviewer Worktree:** `C:\projects\UDM-p1gate` (fresh review worktree created from branch tip `7eddf8c`)  
**Governing Documents & Contracts:**
- Confirmed Extension P0 Contract: `review-artifacts/extension-p0-contract-2026-11-10.md` (rev. 3, on main `cb8c2b5`)
- Packaging Groundwork: `review-artifacts/zed-extension-packaging-groundwork-2026-11-10.md` (`fb25659`)
- Blockers: B1 (launch argument routing) and B2 (validated invocation identity / single-sidecar conflict)
- Owner Decision: Decision 3 (host identity validation)

---

## 1. Executive Summary & Verdict

Independent Windows native QA review of Shen's implementation of Extension Phase P1 (host launch dispatch and validated invocation identity) on branch `shen/extension-p1-host` at head `7eddf8c` (base `471a209`, 6 files changed across branch: `Cargo.lock`, `crates/host/Cargo.toml`, `crates/host/src/launch.rs`, `crates/host/src/main.rs`, `crates/host/tests/launch_stdio.rs`, `note_for_agents.md`).

Extension P1 resolves entry blockers B1 and B2 from the governing P0 contract and groundwork:
- **Blocker B1 (Argument Dispatch & Launch Shape Routing):** Pure classification in `crates/host/src/launch.rs` parses documented browser native-messaging invocation shapes (Chromium family: `chrome-extension://<id>/` with optional `--parent-window=<handle>`; Firefox: manifest `.json` path + add-on ID) and routes them into the framed stdio bridge carrying a parsed `BrowserInvocation`. Bare invocations route into the bridge carrying the legacy sidecar caller. Maintenance flags (`--register`, `--unregister`) route strictly to the registry CLI (`reg::run`) with behaviour and usage unchanged. All other argument shapes are rejected cleanly with usage on stderr, exit status 2, and stdout untouched (0 bytes).
- **Blocker B2 (Validated Invocation Identity & Decision 3):** Invocation identity for browser launches is validated against the registered allowed identity in that browser's own generated host manifest (`<data_root>/handoff/host-manifest-<browser>.json` containing `allowed_origins` for Chromium or `allowed_extensions` for Firefox). The shared `udm-host.caller` sidecar is never consulted for browser launches; unregistered, malformed, or cross-browser identities are answered `status: "unavailable"` and never pair with the coordinator.
- **Registration Integrity:** Verified that `crates/host/src/reg.rs` is completely unmodified against base `471a209` (0 diff lines).

### Verdict Table

| Gate | Description | Status | Evidence Summary |
|:---:|---|:---:|---|
| **Gate 1** | **Workspace Tooling & Build** | **PASS** | `cargo fmt --all -- --check` clean (exit 0); `cargo clippy --workspace --all-targets` clean (exit 0, baseline Slint deprecation and single-match warnings only, 0 warnings in `crates/host`); `cargo test --workspace` clean (exit 0, **301 passed, 0 failed, 3 ignored** across 24 suites); `cargo build --workspace` clean (exit 0, native PE x86-64 `usagi.lib`, `udm.exe`, `udm-cli.exe`, `udm-host.exe`). |
| **Gate 2** | **Targeted `udm-host` Suites** | **PASS** | `cargo test -p udm-host -- --nocapture` executed with exit 0: 11 unit tests passed (shape classification, rejection shapes, per-browser identity validation, cross-browser isolation, corrupt manifest handling), 7 process stdio tests passed (real binary execution, EOF handling, frame roundtrip, logging confirmation). |
| **Gate 3** | **Independent Binary Probing** | **PASS** | Directly probed `target\debug\udm-host.exe` across multiple invocation shapes. Unknown flags (`--unknown-flag`) and malformed shapes exit with code 2, usage on stderr, and 0 stdout bytes. Well-formed shapes with unregistered/mismatched identities exit with code 0 on EOF (0 stdout bytes), or respond with framed `status: "unavailable"` JSON replies, log refusal diagnostics, and never attempt coordinator pipe pairing. |
| **Gate 4** | **Bypass & Security Audit** | **PASS** | Audited `launch.rs` and `main.rs`. Zero fallback to `udm-host.caller` on browser launch validation failure. `read_caller()` is strictly isolated to bare launches (`None`). Cross-browser validation paths are strictly partitioned by hardcoded browser tokens (`"chrome"` vs `"firefox"`). `reg.rs` is verified bit-for-bit identical to base `471a209`. |

**Overall Package Verdict:** **PASS** across all gates.  
Branch `shen/extension-p1-host` remains unmerged on local disk. Merge authority rests exclusively with Cino.

---

## 2. Standard Workspace Quality Gates (Commit `7eddf8c`)

All standard workspace gates were executed on `C:\projects\UDM-p1gate` on Windows (`garen-pc`):

| Gate | Command | Exit Code | Details / Output Summary |
|---|---|:---:|---|
| **Format** | `cargo fmt --all -- --check` | `0` | Clean. Zero formatting discrepancies across workspace. |
| **Clippy** | `cargo clippy --workspace --all-targets` | `0` | Clean. Zero warnings in `crates/host` or new code. Pre-existing warnings only (`crates\gui\src\tray.rs:188` single-match, Slint viewport property deprecations). |
| **Tests** | `cargo test --workspace` | `0` | **301 passed, 0 failed, 3 ignored** across 24 test summaries. (Ignored tests: `campaign_actor`, `a12_probe_not_pass_case`, `s1_crash_actor`). |
| **Build** | `cargo build --workspace` | `0` | Clean build producing native Windows PE x86-64 binaries for `usagi.lib`, `udm.exe`, `udm-cli.exe`, `udm-host.exe`. |

---

## 3. Targeted `udm-host` Verification Suite

Executed `cargo test -p udm-host -- --nocapture` on `C:\projects\UDM-p1gate` (exit code 0):

### 3.1. Unit Tests (`crates/host/src/main.rs` & `launch.rs` & `reg.rs`)
**11 passed, 0 failed, 0 ignored**:
1. `launch::tests::bare_launch_is_bridge_without_invocation` — PASS: Bare launch `[]` yields `Launch::Bridge(None)`.
2. `launch::tests::chrome_launch_shapes_are_bridge_invocations` — PASS: `chrome-extension://abc123/` and `chrome-extension://abc123/ --parent-window=123456` yield `Launch::Bridge(Some(BrowserInvocation { browser: "chrome", extension_id: "abc123" }))`.
3. `launch::tests::firefox_launch_shape_is_a_bridge_invocation` — PASS: Manifest path + add-on ID yields `Launch::Bridge(Some(BrowserInvocation { browser: "firefox", extension_id: "udm-handoff@cino.pw" }))`.
4. `launch::tests::maintenance_surface_routes_to_the_registry_cli` — PASS: `--register` and `--unregister` yield `Launch::Maintenance`.
5. `launch::tests::undocumented_shapes_are_rejected` — PASS: 12 invalid/malformed shapes confirmed rejected (`--frobnicate`, naked `--parent-window`, malformed origins, non-numeric window handles, extra arguments, non-json Firefox paths, malformed add-on IDs).
6. `reg::tests::chrome_manifest_pins_the_single_extension` — PASS: Chrome manifest generation preserves `allowed_origins`.
7. `reg::tests::firefox_manifest_uses_allowed_extensions` — PASS: Firefox manifest generation preserves `allowed_extensions`.
8. `reg::tests::unknown_browser_is_rejected` — PASS: Registration CLI rejects unknown browsers.
9. `launch::tests::unregistered_browser_or_broken_manifest_validates_to_none` — PASS: Missing manifest or non-JSON manifest yields `None`.
10. `launch::tests::registered_identity_validates_per_browser` — PASS: Chrome and Firefox claims validate cleanly against their own registered manifests.
11. `launch::tests::identity_isolation_between_browsers` — PASS: Cross-browser spoofing attempts (Chrome claiming Firefox ID, Firefox claiming Chrome ID, unregistered ID) strictly yield `None`.

### 3.2. Integration & Process Tests (`crates/host/tests/launch_stdio.rs`)
**7 passed, 0 failed, 0 ignored**:
1. `bare_launch_enters_bridge_and_answers_a_frame` — PASS: Spawns real binary bare; framed ping returns `unavailable`; exits cleanly at stdin EOF.
2. `chrome_launch_shape_enters_bridge` — PASS: Spawns real binary with origin + `--parent-window`; framed ping enters bridge, stops at unregistered identity, logs `launch identity not registered`, exits cleanly at EOF.
3. `firefox_launch_shape_enters_bridge` — PASS: Spawns real binary with manifest path + add-on ID; framed ping enters bridge, stops at unregistered identity, logs refusal, exits cleanly at EOF.
4. `registered_chrome_identity_passes_validation` — PASS: Registered Chrome manifest validates identity; host log confirms validation passed and halted only at missing coordinator pairing key.
5. `chrome_launch_is_not_relabelled_by_a_firefox_registration` — PASS: Single-sidecar conflict elimination verified; Chrome launch under Firefox-only registration is refused at identity check and not relabelled.
6. `undocumented_shape_is_rejected_with_stdout_untouched` — PASS: Spawns `--frobnicate`; returns exit code 2; stdout empty.
7. `malformed_maintenance_still_belongs_to_the_registry_cli` — PASS: Spawns `--register`; handled by registry CLI with exit code 2, registry usage on stderr, stdout empty.

---

## 4. Independent Binary Probing from Built `udm-host.exe`

Darius directly executed `C:\projects\UDM-p1gate\target\debug\udm-host.exe` across independent probe scenarios to verify exit codes, stderr diagnostic output, stdout emptiness, and identity validation behaviour.

### Probe Results Summary

| Probe Scenario | Invocation Arguments | Input Stdin | Process Exit Code | Stdout Bytes | Stderr Output Summary | Host Log Diagnostic Outcome |
|---|---|:---:|:---:|:---:|---|---|
| **1. Unknown Flag** | `--unknown-flag` | Null / EOF | **2** | **0** | `usage: udm-host ... (bridge mode, run by the browser)` | N/A (Bridge never invoked) |
| **2a. Chromium Unregistered (CLI EOF)** | `chrome-extension://unregistered-id/` | Null / EOF | **0** | **0** | Empty | N/A (Immediate EOF clean shutdown) |
| **2b. Chromium Unregistered (Framed Ping)** | `chrome-extension://unregistered-id/` | Framed Ping | **0** | **59** | Empty | `launch identity not registered for this browser; answering unavailable` (Pipe connection never attempted) |
| **3a. Firefox Mismatched (CLI EOF)** | `host-manifest-firefox.json mismatched@addon` | Null / EOF | **0** | **0** | Empty | N/A (Immediate EOF clean shutdown) |
| **3b. Firefox Mismatched (Framed Ping)** | `host-manifest-firefox.json mismatched@addon` | Framed Ping | **0** | **59** | Empty | `launch identity not registered for this browser; answering unavailable` (Pipe connection never attempted) |
| **4. Chromium Missing ID** | `chrome-extension://` | Null / EOF | **2** | **0** | Usage on stderr | N/A |
| **5. Chromium Extraneous Flag** | `chrome-extension://abc123/ --bogus` | Null / EOF | **2** | **0** | Usage on stderr | N/A |
| **6. Firefox Missing Add-on ID** | `host-manifest-firefox.json` | Null / EOF | **2** | **0** | Usage on stderr | N/A |
| **7. Firefox Non-JSON Manifest** | `host-manifest-firefox.txt udm-handoff@cino.pw` | Null / EOF | **2** | **0** | Usage on stderr | N/A |

### Key Observations from Binary Probing:
1. **Stdout Emptiness on Rejection:** All undocumented or malformed shapes result in exit code 2, write usage to stderr, and leave stdout completely untouched (0 bytes). This prevents corrupting browser Native Messaging channels with unformatted text.
2. **Identity Refusal Response:** When a browser shape is syntactically valid but carries an unregistered or mismatched identity, the binary enters bridge mode, evaluates the claim against `<data>/handoff/host-manifest-<browser>.json`, logs `"launch identity not registered for this browser; answering unavailable"` to `host.log`, and sends the framed wire response `{"v":1,"op":"ping","tx":"probe-tx-1","status":"unavailable"}`. It terminates without opening the coordinator named pipe or attempting pairing.
3. **Clean EOF Termination:** When invoked without stdin data, the stdio bridge detects EOF on initial frame read and terminates cleanly with exit code 0 and 0 stdout bytes.

---

## 5. Security, Invariant, and Bypass Audit

1. **Sidecar Isolation & No Fallback on Validation Failure:**
   - Audited `crates/host/src/main.rs:106-131`:
     ```rust
     let caller = match invocation {
         Some(inv) => match launch::registered_caller(&paths.root, inv) {
             Some(c) => c,
             None => {
                 log(&paths, "launch identity not registered for this browser; answering unavailable");
                 return unavailable(op, tx);
             }
         },
         None => match read_caller() {
             Some(c) => c,
             None => {
                 log(&paths, "no registration sidecar; answering unavailable");
                 return unavailable(op, tx);
             }
         },
     };
     ```
   - Confirmed: When `invocation` is `Some(inv)` (any browser launch), refusal in `registered_caller` immediately logs and returns `unavailable`. It is structurally impossible to fall back to `read_caller()` / `udm-host.caller`.
   - `read_caller()` is strictly gated to `invocation == None` (bare launches only).

2. **Cross-Browser Identity Partitioning:**
   - In `registered_caller`: The path is constructed using `inv.browser` (`host-manifest-chrome.json` or `host-manifest-firefox.json`).
   - Chrome invocations inspect `manifest["allowed_origins"]` against `chrome-extension://{id}/`.
   - Firefox invocations inspect `manifest["allowed_extensions"]` against `{id}`.
   - Cross-browser identity injection is structurally prevented because the browser token is hardcoded in the classifier (`"chrome"` for Chromium family, `"firefox"` for Firefox).

3. **`crates/host/src/reg.rs` Immutability:**
   - Diff against base `471a209` (`git diff 471a209..7eddf8c -- crates/host/src/reg.rs`) confirmed 0 modifications. Registration logic and manifest schemas remain strictly untouched in P1.

---

## 6. Honest Accounting of NOT RUN Items

In accordance with QA reporting discipline, the following aspects were NOT RUN during this review:
1. **Live Browser Invocations:** Actual process launches driven by live installations of Google Chrome, Microsoft Edge, or Mozilla Firefox were NOT RUN. Browser-driven E2E validation against unpacked and temporary extensions is explicitly scheduled for Phase P3 under the governing P0 contract.
2. **Live Coordinator Integration:** Pairing and message forwarding against an active UDM GUI instance coordinator were NOT RUN (coordinator was deliberately not run in test environments to verify offline refusal behaviour).
3. **Installer / NSIS Integration:** Installer generation and uninstallation lifecycle were NOT RUN; registry and lifecycle enhancements are scheduled for Phase P2.
4. **Ignored Workspace Tests:** Workspace test suite contains 3 pre-existing ignored tests (`campaign_actor`, `a12_probe_not_pass_case`, `s1_crash_actor`) which were NOT RUN.

---

## 7. Deliverables & Actions Taken

1. **Review Artifact:** Generated and committed at [`review-artifacts/darius-review-shen-extension-p1-2026-11-11.md`](file:///C:/projects/UDM/review-artifacts/darius-review-shen-extension-p1-2026-11-11.md).
2. **Manifest Tracking:** Added artifact entry to [`PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md`](file:///C:/projects/UDM/PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md).
3. **Agent Notes:** Updated [`note_for_agents.md`](file:///C:/projects/UDM/note_for_agents.md) with Extension P1 review record.
4. **Verdict Commit on Local `main`:** Committed to local `main` checkout (`C:\projects\UDM`) per established pattern (no push, no merge).
5. **Gateway Dispatch:** Dispatched verdict report to `garen` via gateway `gw post` using the multi-argument SSH form.
6. **Branch Disposition:** Branch `shen/extension-p1-host` remains **unmerged** pending owner merge disposition.
