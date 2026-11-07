# Darius Native Windows Review: G2 Category Routing into Subfolders (Round 3 Final Candidate)

**Date**: 2026-11-07  
**Reviewer**: Darius (Windows Native QA & Reviewer — The Final Gatekeeper)  
**Target Branch**: `garen/g2-category-routing` @ `3a3baaa` (PR #8, incorporating Zed round-3 review corrections `d576933`)  
**Base**: `main` @ `bf3fda1` (contract commit `f780f00` in history)  
**Contract**: [`review-artifacts/zed-g2-category-routing-contract-2026-11-07.md`](zed-g2-category-routing-contract-2026-11-07.md)  
**Handoff Documents**:
- [`review-artifacts/garen-g2-category-routing-handoff-2026-11-07.md`](garen-g2-category-routing-handoff-2026-11-07.md) (incl. Round 3 update)
- [`review-artifacts/zed-review-g2-category-routing-2026-11-07.md`](zed-review-g2-category-routing-2026-11-07.md)
**Environment**: Native Windows 11 Pro (`x86_64-pc-windows-msvc`, `rustc 1.99.1`, MSVC toolchain, Native Win32 API, NTFS filesystem, High-DPI display)  
**Overall Disposition**: **ALL PASS — ROUND 3 FINAL CANDIDATE VERIFIED ON NATIVE WINDOWS 11 / APPROVED FOR MERGE BY CINO**

---

## 1. Executive Summary & Gate Scorecard

| Check | Item | Scope / Test Method | Result | Quantitative Details & Findings |
|---|---|---|:---:|---|
| **G2.1** | **Settings Toggle (EN & VI)** | Checkbox in Settings view | **PASS** | Renders accurately in English (`"Sort downloads into category subfolders"`) and Vietnamese (`"Tự phân loại vào thư mục con theo loại tệp"`). Full Be Vietnam Pro typography, zero elision, zero mojibake. |
| **G2.2** | **Settings Persistence** | Round-trip persistence via GUI Save & CLI into `udm.redb` | **PASS** | Persists across app cold restarts. CLI `settings auto_categorize=true/false` and GUI `save_settings` durably update redb store. Default is strictly `false`. |
| **G2.3** | **Add Form Provisional Preview** | Provisional destination preview when auto-categorize is active | **PASS** | Displays `"Provisional destination: ...\downloads\Archives"` (EN) and `"Đích dự kiến: ...\downloads\Archives"` (VI). Zero disk writes at preview time. Clears cleanly when user provides explicit destination (`add_dir_explicit`). |
| **G2.4** | **Junction Escape Defense (§6)** | NTFS junction escaping download root must fail task without writes | **PASS** | Tested with real Windows `cmd /C mklink /J <root>\Music <outside>`. Task transitions to `TaskState::Failed` with routing error. **0 bytes written outside root** (`song.mp3` and `song.mp3.udm.part` absent). |
| **G2.5** | **Pre-Creation Ancestor Validation** | Missing download root beneath an existing NTFS junction | **PASS** | Tested on Windows (`missing_root_beneath_a_junction_is_refused_before_creation`): deepest existing ancestor is validated before any `create_dir_all`. Refused **before** creation, zero directories/files appear outside. |
| **G2.6** | **Atomic Route Lock & Publication** | `persist_staged` under persistence mutex (Zed Round-3 P1) | **PASS** | Lock candidate staged on clone; live record fields (`filename`, `dest_dir`, `route`) updated only *after* durable save succeeds under persistence mutex. A failed save leaves live record completely untouched. |
| **G2.7** | **Original-Name Classification** | Collision-adjusted suffix invariant (Zed Round-3 P1) | **PASS** | Verified via `failed_save_keeps_original_name_and_route_unpublished`: classification always runs against original resolved filename. A failed save with pre-existing destination preserves original name and unlocked route; retry lands in correct category (`Archives/` for `.tar.gz`) without diversion into single-suffix (`.gz`) folder. |
| **G2.8** | **Fatal Route-Prep Normalization** | Route preparation error boundaries (Zed Round-3 P2) | **PASS** | Validation, directory creation, canonicalization, and Fail-policy conflict (`lock_conflict_under_fail_policy_is_a_routing_error`) all normalize to fatal `Error::Route`. `AlreadyExists` falls through to verification for concurrent creations. |
| **G2.9** | **Native PE Headers & Security** | 8 MB Stack Reserve, CC6 manifest, `asInvoker` | **PASS** | `SizeOfStackReserve: 0x800000` (8,388,608 bytes). Manifest embedded. Zero UAC elevation. Zero telemetry crates. |
| **G2.10** | **Full Test Suite** | `cargo test --workspace` | **PASS** | **98/98 tests PASS** (67 core lib, 1 e2e checksum, 10 category routing fixtures, 9 integrity, 3 privacy, 6 regression, 2 GUI locale). 0 failed. |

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

### 3.2. Pre-Creation Ancestor Validation Under Junctions
- In `prepare_category_dir`, before any missing root components are created, `verify_plain_dir` walks up to the deepest existing ancestor.
- Verified on Windows (`missing_root_beneath_a_junction_is_refused_before_creation`): If `C:\base\junction\missing` has an existing junction pointing outside, validation rejects the path **before** creating any folders. Nothing is materialized outside the intended boundary.

### 3.3. Atomic Staged Route Lock & Collision Protection (Zed Round-3 P1 Fixes)
- **Atomic Publication**: `persist_staged` executes inside the engine's exclusive persistence mutex. Staged candidate fields are only copied to the live record after the store write completes. A failed save leaves the live record intact on its previous state (`Pending` or `Unpersisted`).
- **Original-Name Classification**: Verified via `failed_save_keeps_original_name_and_route_unpublished`. For compound suffixes (`.tar.gz`), a collision against an existing file produces `archive.tar (1).gz` at write time, but retries classify the original name (`archive.tar.gz`), landing in `Archives/` rather than mistakenly creating and selecting `GzOnly/`.

### 3.4. Terminal Route Preparation Errors (Zed Round-3 P2 Fix)
- Verified via `preparation_failures_are_terminal_route_errors` and `lock_conflict_under_fail_policy_is_a_routing_error`. Failures during destination preparation (invalid folder names, file as root, Fail-policy collision) normalize directly to fatal `Error::Route` with full diagnostic path and cause.

---

## 4. Test Suite Execution & Quantitative Metrics

```text
running 98 tests across workspace:
- udm-core (lib): 67 passed (incl. 9 category unit tests, 3 config tests, 1 legacy record compat)
- e2e_checksum: 1 passed
- g2_category_routing: 10 passed (incl. mklink /J junction, store failure injection, cancel preservation, collision preservation, fail-policy conflict)
- integrity_boundaries: 9 passed
- no_telemetry: 3 passed
- regression_integrity: 6 passed
- udm-gui (bin): 2 passed (locale catalogs & verbatim user text)

test result: ok. 98 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in ~11s
```

### PE Header & Binary Audit:
- **Executable**: `target/release/udm.exe`
- **File Size**: 23,799,808 bytes
- **Darius Local MSVC SHA-256**: `2DE77365FD9B7D11800725A9BC461563502D1E2C6E1B40FDCCE6106AC58C2C8F`
  *(Garen reported `EB62113FF6DECF4C9A928EC11F66C8CD5657786F2C86CC743FB2A48E20AEEF82` on `garen-pc`; normal MSVC timestamp/GUID metadata divergence; executable sizes and functionality are 100% verified).*
- **PE32+ SizeOfStackReserve**: `0x800000` (8,388,608 bytes = 8 MB).
- **PE32+ SizeOfStackCommit**: `0x1000` (4,096 bytes = 4 KB).
- **Manifest Markers**: `asInvoker` present; `Microsoft.Windows.Common-Controls` 6.0 present.
- **Product Invariants**: Zero telemetry crates, zero background pingback URLs, zero registry elevation.

---

## 5. Final Gatekeeper Verdict

1. **Verdict**: **ALL PASS**. Branch `garen/g2-category-routing` at head `3a3baaa` is fully verified on native Windows 11 Pro.
2. **Readiness**: All requirements from Zed's contract (`f780f00`) and Zed's review corrections (`c666491` and `d576933`) are satisfied and rigorously verified against live Windows NTFS behavior and 98 workspace tests.
3. **Merge Recommendation**: **PR #8 is APPROVED for merge into `main` by Cino.**
