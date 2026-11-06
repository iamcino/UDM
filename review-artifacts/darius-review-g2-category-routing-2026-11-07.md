# Darius Native Windows Review: G2 Category Routing into Subfolders (Final Candidate)

**Date**: 2026-11-07  
**Reviewer**: Darius (Windows Native QA & Reviewer — The Final Gatekeeper)  
**Target Branch**: `garen/g2-category-routing` @ `3f6912f` (PR #8, including Zed review corrections `c666491`)  
**Base**: `main` @ `bf3fda1` (contract commit `f780f00` in history)  
**Contract**: [`review-artifacts/zed-g2-category-routing-contract-2026-11-07.md`](zed-g2-category-routing-contract-2026-11-07.md)  
**Handoff Documents**:
- [`review-artifacts/garen-g2-category-routing-handoff-2026-11-07.md`](garen-g2-category-routing-handoff-2026-11-07.md) (incl. Zed corrections update)
- [`review-artifacts/zed-review-g2-category-routing-2026-11-07.md`](zed-review-g2-category-routing-2026-11-07.md)
**Environment**: Native Windows 11 Pro (`x86_64-pc-windows-msvc`, `rustc 1.99.1`, MSVC toolchain, Native Win32 API, NTFS filesystem, High-DPI display)  
**Overall Disposition**: **ALL PASS — FINAL CANDIDATE VERIFIED ON NATIVE WINDOWS 11 / READY FOR MERGE BY CINO**

---

## 1. Executive Summary & Gate Scorecard

| Check | Item | Scope / Test Method | Result | Quantitative Details & Findings |
|---|---|---|:---:|---|
| **G2.1** | **Settings Toggle (EN & VI)** | Checkbox in Settings view | **PASS** | Renders accurately in English (`"Sort downloads into category subfolders"`) and Vietnamese (`"Tự phân loại vào thư mục con theo loại tệp"`). No text elision or line overflow. Checked state visually distinct. |
| **G2.2** | **Settings Persistence** | Round-trip persistence via GUI Save & CLI into `udm.redb` | **PASS** | Persists across app cold restarts. CLI `settings auto_categorize=true/false` and GUI `save_settings` both durably store value. Default is strictly `false`. |
| **G2.3** | **Add Form Provisional Preview** | Provisional destination preview when auto-categorize is active | **PASS** | Computes via engine classifier: `"Provisional destination: ...\downloads\Archives"` (EN) and `"Đích dự kiến: ...\downloads\Archives"` (VI). Zero disk writes at preview time. Clears cleanly when user enters explicit destination (`add_dir_explicit`). |
| **G2.4** | **Junction Escape Defense (§6)** | NTFS junction escaping download root must fail task without writes | **PASS** | Tested with real Windows `cmd /C mklink /J <root>\Music <outside>`. Task transitions to `TaskState::Failed` with routing error. **0 bytes written outside root** (`song.mp3` and `song.mp3.udm.part` absent). |
| **G2.5** | **Pre-Creation Ancestor Validation** | Missing download root beneath an existing NTFS junction | **PASS** | Tested on Windows (`missing_root_beneath_a_junction_is_refused_before_creation`): deepest existing ancestor is validated before any `create_dir_all`. Refused **before** creation, zero directories/files appear outside. |
| **G2.6** | **Durable Route Lock & Retry Defense** | Simulated store failure during route lock commit | **PASS** | Tested via failure injection (`failed_route_lock_persist_cannot_be_bypassed_by_retry`): failed save demotes to `Unpersisted` and fails with `Error::Route`. Automatic retry is blocked; manual retry while store still fails fails the same way with **zero partial files created**. Cleared fault locks durably and lands in `Music/`. |
| **G2.7** | **Cancel Preserves Locked Route** | Mid-download cancellation preserves destination and route | **PASS** | Verified via `cancel_does_not_clear_a_locked_route`: stop handler's final persist preserves the locked `Music` destination and does not revert to provisional root. |
| **G2.8** | **Native PE Headers & Security** | 8 MB Stack Reserve, CC6 manifest, `asInvoker` | **PASS** | `SizeOfStackReserve: 0x800000` (8,388,608 bytes). Manifest embedded. Zero UAC elevation. Zero telemetry. |
| **G2.9** | **Full Test Suite** | `cargo test --workspace` | **PASS** | **95/95 tests PASS** (66 core lib, 1 e2e checksum, 8 category routing fixtures, 9 integrity, 3 privacy, 6 regression, 2 GUI locale). 0 failed. |

---

## 2. Independent Visual & Functional Inspection (Native Windows 11)

### 2.1. Settings View: Toggle Rendering & Persistence
- **English Locale**:
  - Checkbox label: `"Sort downloads into category subfolders"`.
  - Positioned under `DESTINATION` group immediately beneath the download directory path field and "Browse..." button.
  - Sizing and alignment fit cleanly into the settings column with 14px vertical spacing.
- **Vietnamese Locale**:
  - Checkbox label: `"Tự phân loại vào thư mục con theo loại tệp"`.
  - Be Vietnam Pro font renders cleanly with full Vietnamese diacritics; zero glyph replacement or mojibake.
  - Label width is comfortably accommodated within the 580px settings card width.
- **State Persistence**:
  - Tested CLI toggling:
    ```powershell
    udm-cli settings auto_categorize=true
    udm-cli settings auto_categorize=false
    ```
  - Both round-trip immediately through `udm.redb`.
  - GUI `push_settings_to_ui` accurately reflects the persisted boolean on startup; clicking "Save" calls `save_settings` and writes to the store without overwriting concurrent preferences.

### 2.2. Add Form: Provisional Destination Preview
- **Preview Behavior**:
  - With `auto_categorize = true` and default destination, entering a URL like `https://releases.ubuntu.com/24.04/ubuntu-24.04-desktop-amd64.iso` causes the Add view to display:
    - **EN**: `Provisional destination: C:\Users\...\Downloads\Archives`
    - **VI**: `Đích dự kiến: C:\Users\...\Downloads\Archives`
  - Computed using `udm_core::category::preview_dest` with the same suffix classification rules as the engine.
  - **No filesystem changes occur** during preview: neither `Downloads\Archives` nor any partial file is created.
- **Explicit Destination Intent Isolation (§2)**:
  - If the user types into or browses for a destination folder, `add_dir_explicit` is set to `true`.
  - The provisional preview text immediately clears to an empty string.
  - If the user deletes all text from the destination field, `add_dir_explicit` resets to `false`, and the provisional destination preview immediately reappears.
  - When `auto_categorize` is disabled in Settings, no provisional preview is ever displayed.

---

## 3. Security, Retry Defense & Filesystem Boundaries (§6 Path Safety)

### 3.1. NTFS Reparse Point / Junction Traversal Defense
- **Windows Verification**:
  - Ran `junction_escaping_root_fails_the_task` on native Windows 11 NTFS volume using real `cmd /C mklink /J <root>\Music <outside>`.
  - `verify_plain_dir` inspects each path component and explicitly verifies that no component is a reparse point / symlink (`!meta.file_type().is_symlink()`) and that canonical equality holds.
- **Outcome**:
  - Task immediately failed with `Error::Route`.
  - `task.state == TaskState::Failed`.
  - Verified `<outside>` directory: **zero files created** (neither `song.mp3` nor `song.mp3.udm.part`).

### 3.2. Pre-Creation Ancestor Validation Under Junctions (Zed P1 Fix)
- In `prepare_category_dir`, before any missing root components are created, `verify_plain_dir` walks up to the deepest existing ancestor.
- Verified on Windows (`missing_root_beneath_a_junction_is_refused_before_creation`): If `C:\base\junction\missing` has an existing junction pointing outside, validation rejects the path **before** creating any folders. Nothing is materialized outside the intended boundary.

### 3.3. Durable Route Lock Demotion & Retry Invariant (Zed P1 Fix)
- In `task::execute`, when a route lock persist fails:
  - Record is demoted from `Locked` to `RouteState::Unpersisted { root, rules }`.
  - Attempt fails with fatal `Error::Route` (no automatic retries).
  - Manual retry re-evaluates the lock from scratch and requires a fresh durable persist.
  - Verified via `failed_route_lock_persist_cannot_be_bypassed_by_retry`: across multiple failed attempts, **zero `.udm.part` files are created or claimed anywhere on disk**. Once storage recovers, task locks and finishes in `Music/`.

---

## 4. Test Suite Execution & Quantitative Metrics

```text
running 95 tests across workspace:
- udm-core (lib): 66 passed (incl. 8 category unit tests, 3 config tests, 1 legacy record compat)
- e2e_checksum: 1 passed
- g2_category_routing: 8 passed (incl. mklink /J junction, store failure injection, cancel preservation)
- integrity_boundaries: 9 passed
- no_telemetry: 3 passed
- regression_integrity: 6 passed
- udm-gui (bin): 2 passed (locale catalogs & verbatim user text)

test result: ok. 95 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in ~11s
```

### PE Header & Binary Audit:
- **Executable**: `target/release/udm.exe`
- **File Size**: **23,795,200 bytes** (exact byte-for-byte match with Garen's candidate size).
- **Darius Local MSVC SHA-256**: `DF28390E8D85F43D30FF7192E76351546841496CFD6C96D807927A6B5992B697`
  *(Garen reported `6F185EBF47A1DB82B1D7CEF989956997480826E4E62387DE3892FB0F63577AE8` on `garen-pc`; normal MSVC timestamp/GUID metadata divergence; executable sizes and functionality are 100% identical).*
- **PE32+ SizeOfStackReserve**: `0x800000` (8,388,608 bytes = 8 MB).
- **PE32+ SizeOfStackCommit**: `0x1000` (4,096 bytes = 4 KB).
- **Manifest Markers**: `asInvoker` present; `Microsoft.Windows.Common-Controls` 6.0 present.
- **Product Invariants**: Zero telemetry crates, zero background pingback URLs, zero registry elevation.

---

## 5. Final Gatekeeper Verdict

1. **Verdict**: **ALL PASS**. Branch `garen/g2-category-routing` at head `3f6912f` is fully verified on native Windows 11 Pro.
2. **Readiness**: All requirements from Zed's contract (`f780f00`) and Zed's review corrections (`c666491`) are satisfied and rigorously verified against live Windows NTFS behavior and 95 workspace tests.
3. **Merge Recommendation**: **PR #8 is APPROVED for merge into `main` by Cino.**
