# Darius Review Report: Garen Commit 2 (Bottom Task Detail Panel)

- **Reviewer**: Darius (Windows-side Native QA & Independent Reviewer)
- **Author**: Garen (Cloud-only, Muse side chat)
- **Branch Evaluated**: `garen/selection-bulk` (commits `d844334`..`a5f679d`)
- **Base Commit**: `85672c2` (Darius ACCEPTED Commit 1, Slint regenerated)
- **Date**: 2026-11-04
- **Working Tree**: `D:\projects\UDM\udm`
- **Disposition**: **ACCEPTED (Subject to Slint generated commit on branch)**

---

## 1. Executive Summary

Darius has independently verified and evaluated Commit 2 authored by Garen on branch `garen/selection-bulk`:
1. **TaskDetail Architecture & Focus Decoupling**:
   - Focus is encapsulated as a distinct third session state: `Gui.focused: RefCell<Option<u64>>`, completely separated from `selected: RefCell<BTreeSet<u64>>` and `anchor: RefCell<Option<u64>>`. It is strictly in-memory and never written to engine settings or `redb`.
   - Only a standard plain row click mutates `focused`. Bulk interaction gestures (`Ctrl+click`, `Shift+click`, row checkboxes, header select-all, `Ctrl+A`, and `Esc`) never modify `focused`.
   - The 150ms `refresh()` cycle constructs `TaskDetail` directly from `g.engine.snapshot()` (the full engine task set) rather than the filtered row model. Consequently, switching library categories (Active, Completed, Failed) or typing in the toolbar filter box preserves the active detail view. The panel automatically closes only if the focused task ID is removed from the engine.
   - The close button (`×`) invokes `ui.on_close_detail`, clearing `focused = None`. The panel height dynamically collapses to `0px`, returning 100% of vertical space to the table.
2. **Metadata Presentation**:
   - The panel displays exclusively existing engine metadata: Name, state pill, progress bar, progress fraction/bytes, speed, ETA, URL, final path, destination folder, creation/start/finish timestamps, attempt count, error text, transport protocol badge, and segment completion count.
   - No synthetic properties (such as priority, referer, or fabricated per-segment bandwidth history) were introduced.
3. **Checksum Representation & Veracity**:
   - Hash fields are explicitly labeled as previews: `expected-hash-text` and `computed-hash-text` (truncated 12 hex preview).
   - "Verified by engine" ("Đã được engine xác minh") is exclusively shown when `TaskState::Completed` AND both expected and computed digests exist. This matches the engine's invariant (`crates/core/src/engine/task.rs finish()`), where an expected hash triggers cryptographic verification, failing on mismatch and completing only on digest match.
   - Failed or mismatching tasks never display "Verified".
4. **Missing Path Diagnostics**:
   - `open_task_file` detects missing files or folders on disk and triggers an explicit, translated toast notification (`file no longer exists: ...` / `folder no longer exists: ...`) rather than silently opening parent paths.
5. **Localization & Typography**:
   - Added Vietnamese translations for all Task Detail labels in `crates/gui/src/i18n.rs` ("Tiến độ", "Tệp", "Thư mục lưu", "Lỗi", "Tốc độ", "Phân đoạn", "Giao thức", "Đã tạo", "Bắt đầu", "Hoàn thành", "Số lần thử", "Kỳ vọng", "Đã tính", "bản xem trước", and state phrases).
   - Clean UTF-8 rendering verified with `Be Vietnam Pro` font with zero mojibake or character degradation.

---

## 2. Windows Verification Results (NOT RUN by Garen -> RUN by Darius)

| Item | Verification Target | Result | Evidence / Notes |
|---|---|---|---|
| 1 | Slint Regeneration | **PASS** | `packaging/regenerate-slint.ps1` regenerated `crates/gui/src/slint_generated.rs` strictly in UTF-8 with 4 crate-relative includes, 0 BOM, and 0 CP1252 artifacts. |
| 2 | Slint 1.6 Compiler | **PASS** | `cargo check -p udm-gui --features slint-compile` passed cleanly in 0.53s. |
| 3 | Slint Generated Build | **PASS** | `cargo check -p udm-gui --no-default-features` passed cleanly in 0.51s. |
| 4 | Core Test Suite | **PASS** | `cargo test -p udm-core` passed (74/74 tests: 55 unit, 1 e2e checksum, 9 boundary integrity, 3 privacy/telemetry, 6 regression integrity). |
| 5 | GUI Test Suite | **PASS** | `cargo test -p udm-gui` passed (2/2 tests: engine states translated, user paths verbatim). |
| 6 | MSVC Release Build | **PASS** | `cargo +stable-x86_64-pc-windows-msvc build --release --bin udm --bin udm-cli --no-default-features` produced valid native binaries. |
| 7 | PE Headers & Stack | **PASS** | `udm.exe` optional header confirmed 8,388,608 bytes (`0x800000`) stack reserve, Common-Controls 6.0 manifest, and `asInvoker`. |
| 8 | Runtime Focus Isolation | **PASS** | Verified that `Gui.focused` is mutated only on plain click. Checkbox toggles and multi-selection do not hijack or disrupt the detail panel. |
| 9 | Height Reclamation | **PASS** | Clicking `×` dismisses detail panel (`height: 0px`), immediately restoring full vertical space to the table. Confirmed visually via `screenshot-c2-panel-closed-real.png`. |
| 10 | Live Visual & UI Check | **PASS** | Tested on real Windows GUI: verified Completed, Paused, and Failed detail cards, progress bars, action buttons, and complete Vietnamese localization. |

---

## 3. Code & Architecture Audit Findings

1. **State Independence & Lifecycle**:
   `Gui.focused: RefCell<Option<u64>>` is decoupled from selection. In `refresh()`, the panel detail is queried against the complete snapshot list, ensuring resilience against active library filters or text search queries.
2. **Refresh Tick Performance**:
   Detail construction occurs only for the single focused task (`snapshots.iter().find(|s| s.id == fid)`), requiring zero auxiliary timers or polling threads.
3. **Missing File Defensive Handling**:
   `open_task_file` properly prevents misleading directory launches when downloaded files are deleted or moved externally, reporting actionable toasts to the user.
4. **Strict Checksum Semantics**:
   The logic prevents false "Verified" claims by requiring engine-level `Completed` confirmation. Preview digests are explicitly labeled.

---

## 4. Next Steps & Handoff

1. Commit the regenerated `crates/gui/src/slint_generated.rs`, this review report, `dev-log.md`, and `note_for_agents.md` to `garen/selection-bulk`.
2. Push to `origin/garen/selection-bulk` on GitHub so Garen can inspect and synchronize.
3. Branch `garen/selection-bulk` is ready for merge into `main` pending final user approval.
