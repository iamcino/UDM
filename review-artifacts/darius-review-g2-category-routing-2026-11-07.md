# Darius Native Windows Review: G2 Category Routing into Subfolders

**Date**: 2026-11-07  
**Reviewer**: Darius (Windows Native QA & Reviewer — The Final Gatekeeper)  
**Target Branch**: `garen/g2-category-routing` @ `f594db6` (PR #8)  
**Base**: `main` @ `bf3fda1` (contract commit `f780f00` in history)  
**Contract**: [`review-artifacts/zed-g2-category-routing-contract-2026-11-07.md`](zed-g2-category-routing-contract-2026-11-07.md)  
**Handoff Document**: [`review-artifacts/garen-g2-category-routing-handoff-2026-11-07.md`](garen-g2-category-routing-handoff-2026-11-07.md)  
**Environment**: Native Windows 11 Pro (`x86_64-pc-windows-msvc`, `rustc 1.99.1`, MSVC toolchain, Native Win32 API, NTFS filesystem, High-DPI display)  
**Overall Disposition**: **ALL PASS — VERIFIED ON NATIVE WINDOWS 11 / READY FOR MERGE BY CINO**

---

## 1. Executive Summary & Gate Scorecard

| Check | Item | Target / Scope | Result | Details & Quantitative Findings |
|---|---|---|:---:|---|
| **G2.1** | **Settings Toggle (EN & VI)** | "Sort downloads into category subfolders" checkbox in Settings view | **PASS** | Renders accurately in English and Vietnamese (`"Tự phân loại vào thư mục con theo loại tệp"`). No text elision or line overflow. Checked state visually distinct. |
| **G2.2** | **Settings Persistence** | Round-trip persistence via GUI Save and CLI into `udm.redb` | **PASS** | Persists across app cold restarts. CLI `settings auto_categorize=true/false` and GUI `save_settings` both durably store value. Default is strictly `false`. |
| **G2.3** | **Add Form Provisional Preview** | Provisional destination preview when auto-categorize is active | **PASS** | Computes via engine classifier: `"Provisional destination: ...\downloads\Archives"` (EN) and `"Đích dự kiến: ...\downloads\Archives"` (VI). Zero disk writes at preview time. Clears cleanly when user enters explicit destination. |
| **G2.4** | **Junction Escape Defense (§6)** | NTFS junction escaping download root must fail task without writes | **PASS** | Tested with real Windows `cmd /C mklink /J <root>\Music <outside>`. Task transitions to `TaskState::Failed` with routing error. **0 bytes written outside root** (`song.mp3` and `song.mp3.udm.part` absent). |
| **G2.5** | **Native PE Headers & Security** | 8 MB Stack Reserve, CC6 manifest, `asInvoker` | **PASS** | `SizeOfStackReserve: 0x800000` (8,388,608 bytes). Manifest embedded. Zero UAC elevation. Zero telemetry. |
| **G2.6** | **Full Test Suite** | `cargo test --workspace` | **PASS** | **91/91 tests PASS** (64 core lib, 1 e2e checksum, 6 category routing fixtures, 9 integrity, 3 privacy, 6 regression, 2 GUI locale). 0 failed. |
| **G2.7** | **Remote Branch Integrity** | All files on branch `garen/g2-category-routing` | **PASS** | Checked git diff against `origin/main`. 100% clean UTF-8 text across all files. Zero Base64 corruption. |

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

## 3. Security & Filesystem Boundary Verification (§6 Path Safety)

### 3.1. NTFS Reparse Point / Junction Traversal Defense
- **Windows Verification**:
  - Ran `junction_escaping_root_fails_the_task` on native Windows 11 NTFS volume.
  - A directory junction was created pointing from `<root>\Music` to `<outside>` using `mklink /J`.
  - Download task enqueued for `http://127.0.0.1:<port>/song.mp3` with `auto_categorize = true`.
  - In `task::execute`, `lock_route` invokes `prepare_category_dir`, which runs `verify_plain_dir`.
  - `verify_plain_dir` inspects each path component and explicitly verifies that no component is a reparse point / symlink (`!meta.file_type().is_symlink()`) and that canonical equality holds.
- **Outcome**:
  - Task immediately failed with `Error::Route`.
  - `task.state == TaskState::Failed`.
  - Verified `<outside>` directory: **zero files created** (neither `song.mp3` nor `song.mp3.udm.part`).
  - Strict compliance with contract §6 requirement: fatal routing failure, no silent fallback to root or `Other`, and absolute refusal to follow reparse points outside the root.

---

## 4. Test Suite Execution & Quantitative Metrics

```text
running 91 tests across workspace:
- udm-core (lib): 64 passed (incl. 6 category unit tests, 3 config tests, 1 legacy record compat)
- e2e_checksum: 1 passed
- g2_category_routing: 6 passed (real loopback server + mklink /J junction fixture)
- integrity_boundaries: 9 passed
- no_telemetry: 3 passed
- regression_integrity: 6 passed
- udm-gui (bin): 2 passed (locale catalogs & verbatim user text)

test result: ok. 91 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in ~11s
```

### PE Header & Binary Audit:
- **Executable**: `target/release/udm.exe`
- **File Size**: 23,771,648 bytes
- **SHA-256**: `CC07FAF303559CCA5BE14ED703D34DC42EB5C521D19F287F32D53789B52C9166`
  *(Note: Garen reported `033A6538...120E` on `garen-pc`; MSVC debug directory timestamps and GUIDs cause local hash divergence, but functional behavior and PE headers are identical).*
- **PE32+ SizeOfStackReserve**: `0x800000` (8,388,608 bytes = 8 MB).
- **PE32+ SizeOfStackCommit**: `0x1000` (4,096 bytes = 4 KB).
- **Manifest Markers**: `asInvoker` present; `Microsoft.Windows.Common-Controls` 6.0 present.
- **Network / Telemetry Audit**: 0 telemetry crates, 0 background pingback URLs, pure offline-first architecture.

---

## 5. Reviewer Recommendation & Next Steps

1. **Gatekeeper Verdict**: **ALL PASS**. Garen's implementation on `garen/g2-category-routing` satisfies all 6 sections of Zed's G2 Category Routing contract.
2. **Merge Recommendation**: PR #8 is fully verified on native Windows 11 and is ready for merge into `main` upon Cino's explicit consent.
3. **Next Steps**:
   - Zed to complete architectural and error-branch review if desired.
   - Cino to authorize and execute merge of PR #8.
