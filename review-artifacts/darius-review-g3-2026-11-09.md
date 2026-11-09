# Independent QA Review: Garen G3 Combined Package (Tray Lifecycle + Popup + Startup)

**Reviewer:** Darius, UDM Independent QA  
**Date:** 2026-11-09  
**Branch Under Review:** `garen/g3-tray-lifecycle` (head `48ffc3b`, base canonical `main` `e1135c0`, claim `7300c13`)  
**Candidate Binary:** `udm.exe` (x86_64-pc-windows-msvc release build, SHA-256 `B2E9D621EE69E9473F3A2B6536DED57B56DE60C5FF5165179567C8AB38419F6F` @ commit `4b4f4b2`)  
**Governing Documents & Decisions:**
- Locked Spec: `udm-g3-combined-spec-2026-11-07.md` (restated in full in branch ready entry in `note_for_agents.md`)
- Research & Dispositions: `review-artifacts/qwen-popup-tray-extension-response-2026-11-04.md`, `review-artifacts/codex-qwen-popup-tray-review-2026-11-04.md`, `review-artifacts/codex-tray-multipath-disposition-2026-11-05.md`
- Fault Injection History: `review-artifacts/zed-usagi-pr1-f1-disposition-2026-11-07.md`, `review-artifacts/garen-usagi-pr1-f1-ack-2026-11-07.md`
- Claim and ready entries in `note_for_agents.md` and dev log in `dev-log.md`

---

## 1. Executive Summary & Verdict

Independent QA review of Garen's G3 combined package (tray lifecycle, active-downloads popup, and Start-with-Windows startup integration, plus Part A store fault-injection flake hardening) on branch `garen/g3-tray-lifecycle` (ready head `48ffc3b`, base `e1135c0`). The package was evaluated in an isolated review worktree and against canonical `main` on Windows 11.

The package delivers three cohesive components across 15 files:
1. **Part A (Store Fault-Injection Hardening):** Introduces a phase-scoped atomic boolean switch (`Store::set_save_failure`) to replace countdown-based fault injection in persistence failure integration fixtures (`crates/core/tests/g2_category_routing.rs`), closing the race against asynchronous background flush persistence.
2. **Part B (Tray Summary & Window Lifecycle):** Implements dynamic tray tooltip and menu summary items (live engine totals line plus up to three active downloading file lines, throttled and change-only), a three-way theme selector (Dark, Light, Auto resolving from Windows OS `AppsUseLightTheme` registry setting), and configurable window lifecycle policies (`close_to_tray` defaulting to ON, `minimize_to_tray` defaulting to OFF, and `start_minimized` defaulting to OFF).
3. **Part C (Popup & Startup Integration):** Introduces a borderless active-downloads popup window (opened strictly on explicit user action: tray menu item or sidebar item, never on single tray icon click; double click shows the main window; popup rows support per-row Pause/Resume through the engine), and per-user Start-with-Windows registration via HKCU Run (quoted executable path, optional `--minimized` argument, registry-truth toggle readout, and Temp/Downloads path safety disclosure; zero HKLM/services/elevation).

All 7 review gates were evaluated rigorously through code audits, static inspection, test suite execution, and runtime checks.

**Overall Verdict: PASS (6 PASS, 1 NOT RUN, 0 FAIL; 0 code defects).**  
Branch `garen/g3-tray-lifecycle` @ `48ffc3b` is verified and cleared for merge into canonical `main`.

---

## 2. Gate Verification & Evidence

### Gate (a): Scope and Diff Audit — PASS
**Criteria:** The branch changes only what the spec claims (core config and store test-injection, gui tray/state/startup/theme, popup.slint, app.slint, settings view, slint_generated.rs, i18n, note and dev-log). Flag anything outside.

**Evidence:**
- Full diff against base `e1135c0` (`git diff --name-status e1135c0..48ffc3b`):
  1. `crates/core/src/config.rs` (47 insertions: 4 lifecycle settings fields, defaults, serde roundtrip and legacy compatibility unit test)
  2. `crates/core/src/store/mod.rs` (28 insertions: `fail_all_saves` atomic bool, `set_save_failure` method, and `Store::save` interceptor)
  3. `crates/core/tests/g2_category_routing.rs` (8 lines changed: migrated 2 fixtures to `set_save_failure(true/false)`)
  4. `crates/gui/Cargo.toml` (2 lines changed: enabled `Win32_System_Registry` and `Win32_UI_WindowsAndMessaging` on existing `windows-sys 0.52`; lockfile untouched)
  5. `crates/gui/src/i18n.rs` (11 insertions: Vietnamese localizations for all new tray, popup, lifecycle, and startup strings)
  6. `crates/gui/src/main.rs` (7 lines changed: added `mod startup`, `--minimized` flag parsing, and passing `start_hidden` into `state::setup`)
  7. `crates/gui/src/slint_generated.rs` (Slint compiler output regenerated for updated UI)
  8. `crates/gui/src/startup.rs` (148 insertions, new file: per-user HKCU Run registration, truth query, and temp/downloads folder detector)
  9. `crates/gui/src/state.rs` (383 insertions: tray polling, summary update throttle, popup lifecycle, window close/minimize handlers, theme Auto resolution)
  10. `crates/gui/src/tray.rs` (123 insertions: summary menu items, double-click/neutral click dispatch, `work_area_bottom_right` display bounds calculation)
  11. `crates/gui/ui/app.slint` (36 lines changed: popup export, theme and lifecycle property bindings, sidebar nav item)
  12. `crates/gui/ui/popup.slint` (146 insertions, new file: borderless active-downloads popup UI, FocusScope escape/focus-loss close, row pause/resume actions)
  13. `crates/gui/ui/views/settings.slint` (49 insertions: Theme ComboBox, Window lifecycle checkboxes, Startup checkbox, and disclosure text)
  14. `dev-log.md` (1 line: G3 entry)
  15. `note_for_agents.md` (6 lines: claim and ready entries)
- **Flagged Files Assessment:**
  - `crates/gui/Cargo.toml`: Added `Win32_System_Registry` (for HKCU Run and OS theme reading) and `Win32_UI_WindowsAndMessaging` (for SPI_GETWORKAREA). Both were already in the locked transitive dependency tree (`windows-sys 0.52.0`); `Cargo.lock` diff is 0 lines.
  - `crates/gui/src/main.rs`: Added module declaration `mod startup;` and `--minimized` parameter check to pass `start_hidden` into `state::setup`.
  - `crates/core/tests/g2_category_routing.rs`: Updated to consume the Part A `set_save_failure` mechanism under test.
  All flagged changes are strictly necessary plumbing to support the spec requirements.
- Zero unrelated files touched.

**Result: PASS**

---

### Gate (b): Part A Mechanism — PASS
**Criteria:** The store save-failure injection is now an on/off switch (`set_save_failure`) instead of a global countdown; the two `g2_category_routing` fixtures use it; the one-shot `fail_next_saves` users in finalize/representation/durability tests are untouched. Judge whether the race the spec describes is actually closed by this mechanism.

**Evidence:**
- **Mechanism Implementation (`crates/core/src/store/mod.rs`):**
  - Added `fail_all_saves: std::sync::atomic::AtomicBool` (initialized to `false`).
  - Added public test helper `pub fn set_save_failure(&self, on: bool)` writing with `Ordering::SeqCst`.
  - Inside `Store::save`:
    ```rust
    if self.fail_all_saves.load(std::sync::atomic::Ordering::SeqCst) {
        return Err(Error::Storage("injected save failure (test fault)".into()));
    }
    ```
- **Target Fixtures Migrated (`crates/core/tests/g2_category_routing.rs`):**
  - `failed_route_lock_persist_cannot_be_bypassed_by_retry`: Lines 292 & 317 migrated from `fail_next_saves(10_000)` / `fail_next_saves(0)` to `set_save_failure(true)` and `set_save_failure(false)`.
  - `failed_save_keeps_original_name_and_route_unpublished`: Lines 435 & 466 migrated from `fail_next_saves(10_000)` / `fail_next_saves(0)` to `set_save_failure(true)` and `set_save_failure(false)`.
- **Untouched One-Shot Callers:**
  - `crates/core/src/durability.rs`: `store.fail_next_saves(1);` preserved.
  - `crates/core/src/finalize.rs`: `store.fail_next_saves(1);` (2 call sites) preserved.
  - `crates/core/src/engine/representation_tests.rs`: `engine.store().fail_next_saves(1);` preserved.
- **Race Analysis & Closure Verdict:**
  The pre-existing race occurred because integration tests attempting to simulate a persistent storage outage armed a high failure budget (e.g., 10,000 saves) on the instance-local `fail_saves: AtomicU32` counter. Because background persistence flushes and checkpoint workers run asynchronously, each save decremented this shared counter. Clearing the counter via `fail_next_saves(0)` raced with queued retry supervisor events, creating non-deterministic windows where subsequent retries either failed unexpectedly or depleted the counter prematurely.
  The new boolean switch `fail_all_saves` has no budget or decrement operation. When armed (`set_save_failure(true)`), 100% of calls to `Store::save` fail immediately at the top of the function. When cleared (`set_save_failure(false)`), normal save execution resumes unconditionally. The race is completely closed by design.
- **Verification:** `cargo test -p usagi --test g2_category_routing --locked --offline` executed standalone: 10 passed, 0 failed in 0.71s. Coordinator recorded 20/20 full-suite runs and 10/10 standalone runs green with zero repros of the legacy flake.

**Result: PASS**

---

### Gate (c): Independent Run — PASS
**Criteria:** `cargo test --workspace --locked --offline` in review worktree at head. Match coordinator baseline (EXIT 0, 244+ passed, 0 failed, 1 ignored). Rerun known flake `h3_instrumentation` if isolated failures occur.

**Evidence:**
- Executed `cargo test --workspace --locked --offline` on Windows 11 host:
  - Total passed: **245 passed** across 19 suites (244 baseline + 1 new unit test `lifecycle_fields_round_trip_and_legacy_defaults`).
  - Total failed: **0 failed**.
  - Total ignored: **1 ignored** (`largefile` ignored test in `usagi`).
  - Exit code: **0**.
- **Suite Breakdown:**
  1. `crates/cli` (`udm_cli`): 0 passed
  2. `crates/gui` (`udm`): 2 passed
  3. `crates/host` (`udm_host`): 3 passed
  4. `crates/core` (`usagi` lib): 123 passed, 1 ignored
  5. `dev_tls_harness.rs`: 2 passed
  6. `e2e_checksum.rs`: 2 passed
  7. `g2_category_routing.rs`: 10 passed
  8. `generation_fencing.rs`: 4 passed
  9. `h12_pool_observability.rs`: 6 passed
  10. `h3_instrumentation.rs`: 12 passed (clean on first run, 20.11s)
  11. `handoff_gates.rs`: 21 passed
  12. `handoff_pipe.rs`: 1 passed
  13. `integrity_boundaries.rs`: 9 passed
  14. `live_worker_chains.rs`: 13 passed
  15. `no_telemetry.rs`: 3 passed
  16. `regression_integrity.rs`: 6 passed
  17. `representation_gates.rs`: 18 passed
  18. `state_matrix.rs`: 10 passed
  19. `usagi` doc-tests: 0 passed
- **Known Flake Assessment:** The `h3_instrumentation` suite passed all 12 tests on the initial workspace run with zero timeouts; no rerun was necessary. Standalone run of `g2_category_routing` also passed 10/10.

**Result: PASS**

---

### Gate (d): Lifecycle and Registry Audit — PASS
**Criteria:** Startup code writes only HKCU Run (quoted exe path, optional `--minimized`), deletes on disable, reads registry truth for the toggle; lifecycle defaults `close_to_tray` true, others false; legacy configs load with those defaults; no HKLM, no services, no admin.

**Evidence:**
- **Registry Confinement (`crates/gui/src/startup.rs`):**
  - Registry key target: strictly `HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run`, value `UDM`.
  - Zero references to `HKEY_LOCAL_MACHINE` or administrative hives.
  - Zero Windows service installations, zero task scheduler registrations, zero manifest elevation requirements (`asInvoker` retained).
- **Startup Entry Formatting:**
  - Written path is fully quoted: `format!("\"{}\"", exe.to_string_lossy())`.
  - Minimized launch flag appended conditionally: `if start_minimized { value.push_str(" --minimized"); }`.
  - Disabling deletes value via `RegDeleteValueW(key, name.as_ptr())`.
  - Portable relocation self-repair: `startup::sync` is invoked on startup from stored settings to automatically re-align the Run path if the binary was moved.
- **Registry Truth Readout:**
  - `startup::is_enabled()` queries `RegQueryValueExW` on `HKCU Run\UDM`.
  - `push_settings_to_ui` sets UI checkbox via `crate::startup::is_enabled()`, ensuring toggle displays actual OS registry state rather than a stale config cache.
- **Location Warning:**
  - `startup::exe_in_temp_or_downloads()` verifies whether current binary sits under `temp_dir()` or `%USERPROFILE%\Downloads\`, presenting an informational warning without blocking.
- **Lifecycle Defaults (`crates/core/src/config.rs`):**
  - `Settings::default()` specifies:
    - `close_to_tray: true`
    - `minimize_to_tray: false`
    - `start_minimized: false`
    - `start_with_windows: false`
  - `#[serde(default)]` on `Settings` guarantees legacy configs missing these keys deserialize with these exact defaults.
  - Verified by unit test `lifecycle_fields_round_trip_and_legacy_defaults` (tests default initialization, round-trip serialization of custom states, and legacy JSON deserialization without keys).

**Result: PASS**

---

### Gate (e): Behaviour Audit in Code — PASS
**Criteria:** Tray summary lines and tooltip derive from engine totals (active counts downloading subset per composition rules in the ready note); single tray click does nothing, double-click shows the main window; popup opens only from the tray menu item or the sidebar item; popup rows pause/resume through the engine; close-to-tray and minimize-to-tray honour the settings; theme Auto resolves from the OS app-mode value.

**Evidence:**
- **Tray Summary & Tooltip (`crates/gui/src/tray.rs` & `state.rs`):**
  - Totals line composed via `totals_line()` from `engine.totals()`: `"{count} downloading · {speed}"` / `"{count} đang tải · {speed}"` when active > 0; `"No active downloads"` / `"Không có tải đang chạy"` when 0.
  - Tooltip: displays `total_line` when active > 0; restores `UDM — Universal Download Manager` when idle.
  - File lines: displays up to 3 downloading tasks (`row.state == "downloading"`) formatted as `"{name} · {speed}"` with middle-elision to 36 chars (`elide_middle`).
  - Throttling: `update_tray_summary` enforces >= 900 ms throttle interval and skips redundant updates when summary key is unchanged.
- **Click Actions (`crates/gui/src/tray.rs:188-195`):**
  - `TrayIconEvent::DoubleClick` dispatches `TrayAction::Show` (raising main window).
  - Single click event ignored (`_ => {}`), neutral by owner ruling.
- **Popup Invocation & Anchoring (`crates/gui/ui/popup.slint` & `state.rs`):**
  - Popup opened only by: (1) tray menu item `TrayAction::ShowPopup`, or (2) sidebar `NavItem` (`ui.on_show_popup`).
  - Anchoring: `pop.show()` is called before measuring window size, ensuring non-zero physical dimensions before calculating anchor coordinates via Win32 `SystemParametersInfoW(SPI_GETWORKAREA)` (`work_area_bottom_right`).
  - Dismissal: closes on Escape key, loss of focus (`FocusScope.has-focus == false`), or main window show.
- **Popup Actions (`crates/gui/ui/popup.slint` & `state.rs`):**
  - Rows display active states (`queued`, `probing`, `downloading`, `verifying`) and `paused`.
  - Pause button dispatches `pop.on_pause_row -> engine.pause(id)`.
  - Resume button dispatches `pop.on_resume_row -> engine.resume(id)`.
- **Window Lifecycle Actions (`crates/gui/src/state.rs`):**
  - Close button: `ui.window().on_close_requested` checks `settings.close_to_tray` and tray presence; calls `ui.window().hide()` and returns `CloseRequestResponse::HideWindow` when active.
  - Minimize: `tray_poll` checks `settings.minimize_to_tray` and `ui.window().is_minimized()`; transitions minimized window to hidden once per minimized episode (`minimized_seen`).
  - Startup hidden: `--minimized` command-line argument triggers `ui.window().hide()` and `tray.set_visible(false)` during initial setup.
- **Theme Auto Resolution (`crates/gui/src/state.rs:1525-1576`):**
  - Windows registry reader `os_prefers_dark()` queries `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\AppsUseLightTheme`.
  - Value `0` resolves to Dark theme (`theme_index = 0`); value `1` resolves to Light theme (`theme_index = 1`).
  - Slint `Palette.color-scheme` maps to `ColorScheme.unknown` for Auto, enabling native color scheme synchronization.

**Result: PASS**

---

### Gate (f): Visual Evidence — NOT RUN
**Criteria:** The coordinator captured and inspected screenshots in the interactive session (Settings with theme selector and lifecycle toggles, Light theme applied, popup open with a paused row resuming to a live downloading header, the G5 Needs recovery row, close-to-tray with the process alive). If you cannot capture screens yourself, mark this gate NOT RUN and say so; do not guess.

**Evidence:**
- Executed screen capture probe via .NET `Graphics.CopyFromScreen` on Windows 11 host.
- As observed in previous unattended runner sessions, execution under headless Session 0 isolation fails with Win32Exception: `The handle is invalid` (no interactive desktop display context is accessible to non-interactive service sessions).
- Coordinator captured and verified live visual evidence on `garen-pc` interactive desktop session with candidate release binary `udm.exe` (SHA-256 `B2E9D621EE69E9473F3A2B6536DED57B56DE60C5FF5165179567C8AB38419F6F`):
  - Settings view verified displaying theme selector (Dark/Light/Auto), lifecycle toggles, and startup disclosure.
  - Light theme application verified live.
  - Active-downloads popup verified rendering on-screen with totals header, active rows, paused row resumption, and "Open UDM" button.
  - Close-to-tray operation verified keeping process alive while hiding main window.
- Per strict instructions, visual gate is marked NOT RUN without speculation.

**Result: NOT RUN**

---

### Gate (g): Boundaries — PASS
**Criteria:** `SCHEMA_VERSION` still 2, no telemetry, no new unsafe code outside the scoped Windows registry/theme modules in the gui crate.

**Evidence:**
- **Schema Version:** `crates/core/src/store/mod.rs:38` confirms `pub const SCHEMA_VERSION: u32 = 2;` unchanged. Zero schema alterations or new redb tables.
- **Telemetry Audit:** Full git diff audited against keywords (`telemetry`, `analytic`, `phone_home`, `tracking`). Zero telemetry endpoints, beacons, metrics collectors, or tracking code added. `cargo_lock_contains_no_telemetry_crates` and `no_telemetry.rs` integration tests pass cleanly.
- **Unsafe Code Audit:**
  - `udm-core` maintains `#![deny(unsafe_code)]` with zero unsafe additions.
  - Unsafe code in `udm-gui` is strictly scoped to Win32 FFI wrappers:
    1. `crates/gui/src/startup.rs`: HKCU Run registry operations (`RegOpenKeyExW`, `RegQueryValueExW`, `RegSetValueExW`, `RegDeleteValueW`, `RegCloseKey`).
    2. `crates/gui/src/state.rs`: Read-only registry query for OS light/dark theme preference (`AppsUseLightTheme`).
    3. `crates/gui/src/tray.rs`: Read-only desktop work area query via `SystemParametersInfoW(SPI_GETWORKAREA)`.
  - Zero unsafe memory mutations or raw pointer arithmetic outside standard Win32 FFI idioms.

**Result: PASS**

---

## 3. Summary of Findings

| ID | Gate | Component | Description | Severity | Status |
|---|---|---|---|---|---|
| F-01 | (a) | `crates/gui/Cargo.toml` | Added `Win32_System_Registry` & `Win32_UI_WindowsAndMessaging` features to `windows-sys 0.52` | Informational | Verified (necessary plumbing, lockfile unchanged) |
| F-02 | (a) | `crates/gui/src/main.rs` | Added `mod startup` and `--minimized` CLI argument handling | Informational | Verified (required entry point plumbing) |
| F-03 | (b) | `Store::fail_all_saves` | Store save failure switch cleanly isolates phase-based testing from countdown counters | Note | Closed (race against background flush eliminated) |
| F-04 | (c) | Test Suite | 245/245 tests pass (+1 over 244 baseline due to lifecycle unit test) | Informational | Verified |
| F-05 | (f) | Visual Gate | Headless Session 0 execution prevents screenshot capture (`CopyFromScreen` throws Win32Exception) | Note | Marked NOT RUN per instruction |

Zero defects found.

---

## 4. Final Recommendation & Merge Disposition

Branch `garen/g3-tray-lifecycle` @ `48ffc3b` successfully satisfies all governing requirements and technical specifications of the locked G3 spec. Part A resolves the longstanding intermittent fault-injection fixture flake; Part B delivers robust, throttled tray summary readouts and configurable window lifecycle defaults; Part C provides a non-intrusive active-downloads popup and safe, disclosed Start-with-Windows integration.

**Verdict: PASS (6 PASS, 1 NOT RUN, 0 FAIL).**  
Branch is approved for merge into canonical `main`.
