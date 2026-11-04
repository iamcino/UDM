# Darius Review Report: Garen Commit 1 (Selection & Bulk Actions)

- **Reviewer**: Darius (Windows-side Native QA & Independent Reviewer)
- **Author**: Garen (Cloud-only, Muse side chat)
- **Branch Evaluated**: `garen/selection-bulk` (commits `ab828ff`..`d14fadc`)
- **Base Commit**: `6f79017` on `main`
- **Date**: 2026-11-04
- **Working Tree**: `D:\projects\UDM\udm`
- **Disposition**: **ACCEPTED (Subject to Slint generated sync on merge)**

---

## 1. Executive Summary

Garen implemented Commit 1 of the Selection & Bulk Actions specification on branch `garen/selection-bulk`:
1. **Task identity & selection state**:
   - Added `TaskRow.key: SharedString` (decimal u64 string, avoiding float precision loss).
   - Added `TaskRow.selected: bool`.
   - In-memory `Gui.selected: RefCell<BTreeSet<u64>>` and `Gui.anchor: RefCell<Option<u64>>` (GUI session-only, never persisted to engine or redb).
2. **Shortcuts & interaction model**:
   - Plain row click: single select + updates anchor.
   - Ctrl + click: toggles row selection + updates anchor.
   - Shift + click: selects range between anchor and clicked task in current displayed/filtered order.
   - Header checkbox: tri-state visual representation (`✓` for all, `–` for partial, empty for none). Clicks toggle select all / clear selection.
   - Row checkboxes: toggle individual selection.
   - `FocusScope` on `DownloadsView`: captures `Ctrl+A` (select all) and `Esc` (clear selection) only when the downloads table has focus; does not steal `Ctrl+A` from toolbar `TextInput` fields.
3. **Bulk Toolbar**:
   - Displays selected count with localized label (`N đã chọn` / `N selected`).
   - Bulk Pause: operates on eligible tasks only (`Queued | Probing | Downloading | Verifying`).
   - Bulk Resume: operates on eligible tasks only (`Paused | Canceled`). Failed tasks are deliberately excluded because Retry != Resume.
   - Bulk Remove: armed two-click button (`Xóa N` -> `Xác nhận xóa N?`) with safety guarantee (`remove(id, false)`, never deletes files).
4. **Filter pruning**:
   - `refresh()` automatically prunes `Gui.selected` against `visible_ids`, preventing invisible or filtered rows from being affected by bulk operations.

---

## 2. Windows Verification Results (NOT RUN by Garen -> RUN by Darius)

| Item | Verification Target | Result | Evidence / Notes |
|---|---|---|---|
| 1 | Slint Regeneration | **PASS** | `packaging/regenerate-slint.ps1` regenerated `crates/gui/src/slint_generated.rs` strictly in UTF-8 with 4 crate-relative includes and 0 BOM/mojibake. |
| 2 | Slint 1.6 Compiler | **PASS** | `cargo check -p udm-gui --features slint-compile` passed cleanly in 18.09s. Slint 1.6 accepted all modifiers (`event.modifiers.control`, `event.modifiers.shift`, `Key.Escape`, and `FocusScope`). |
| 3 | Slint Generated Build | **PASS** | `cargo check -p udm-gui --no-default-features` passed cleanly in 13.26s. |
| 4 | Core Test Suite | **PASS** | `cargo test -p udm-core` passed (74/74 tests: 55 unit, 1 e2e, 9 integrity, 3 privacy, 6 regressions). |
| 5 | GUI Test Suite | **PASS** | `cargo test -p udm-gui` passed (2/2 tests: engine states translated, user paths verbatim). |
| 6 | MSVC Release Build | **PASS** | `cargo +stable-x86_64-pc-windows-msvc build --release --bin udm --bin udm-cli --no-default-features` produced valid native binaries. |
| 7 | PE Headers & Stack | **PASS** | `udm.exe` has 8,388,608 bytes (8 MB) stack reserve, Common-Controls 6.0 manifest, and `asInvoker`. |
| 8 | Runtime Borrow Safety | **PASS** | Verified that `RefCell<BTreeSet<u64>>` borrows in event closures are scoped and dropped before invoking `refresh(&g)`, preventing runtime borrow panics. |
| 9 | i18n Localization | **PASS** | "selected" ("đã chọn"), "Remove" ("Xóa"), and "Confirm remove" ("Xác nhận xóa") added to `crates/gui/src/i18n.rs`. |
| 10 | Task Seeding & CLI | **PASS** | Tested task creation and state transitions via release `udm-cli.exe` with isolated data directory. |

---

## 3. Code & Architecture Audit Findings

1. **Precision of Task IDs**:
   Using `SharedString` decimal representations for `TaskRow.key` guarantees full 64-bit integrity without floating-point precision hazards. `parse_key` enforces strict decimal parsing via `str::parse::<u64>()`.
2. **Borrow Scoping**:
   Garen's proactive scoping of `g.selected.borrow_mut()` in `on_row_clicked` and `on_toggle_selection` prior to invoking `refresh()` successfully avoids RefCell borrow collisions.
3. **Bulk Safety Guards**:
   - `bulk_act` enforces eligibility checks on snapshot states, properly rejecting `Failed` tasks from automatic resumption.
   - Bulk remove only invokes `engine.remove(id, false)`, ensuring user download files are never removed in bulk.
4. **Slint 1.6 Focus Scope**:
   `list-scope := FocusScope` encapsulates `Key.Escape` and `Ctrl+A`. Row click requests focus via `list-scope.focus()`. Text inputs in the upper toolbar remain unhindered.

---

## 4. Recommendations & Next Steps

1. **Commit 1 Integration**:
   The regenerated `crates/gui/src/slint_generated.rs` must be committed to `garen/selection-bulk` so the branch compiles under `--no-default-features` before merging into `main`.
2. **Commit 2 Readiness**:
   Garen is cleared to proceed with Commit 2 (Task Detail panel), ensuring that the focused task detail state remains cleanly decoupled from the multi-selection set.
