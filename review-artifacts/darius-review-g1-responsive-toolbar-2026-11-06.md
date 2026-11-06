# Darius Native Windows Review: G1 Responsive Toolbar (Resize & Clear finished)

**Date**: 2026-11-06  
**Reviewer**: Darius (Windows Native QA & Reviewer — The Final Gatekeeper)  
**Target Branch**: `garen/g1-responsive-toolbar` @ `73bef6e` (PR #7)  
**Base**: `main` @ `e047861` / `9092e24`  
**Handoff Document**: [`review-artifacts/garen-g1-responsive-toolbar-handoff-2026-11-06.md`](garen-g1-responsive-toolbar-handoff-2026-11-06.md)  
**Environment**: Native Windows 11 Pro (`x86_64-pc-windows-msvc`, `rustc 1.99.1`, MSVC toolchain, Native Win32 API, High-DPI display)  
**Overall Disposition**: **CONDITIONAL PASS — LAYOUT & FUNCTIONAL QA PASS / ACTION REQUIRED ON BRANCH ENCODING BEFORE MERGE**

---

## 1. Executive Summary & Gate Scorecard

| Check | Item | Target / Scope | Result | Details & Quantitative Findings |
|---|---|---|:---:|---|
| **G1.1** | **Pixel QA at 800×460 (EN + VI)** | Minimum window bounds (800×460), bulk selection active | **PASS** | Dynamic font probes (`pause-m`, `resume-m`, `remove-m`, `clear-measure`) budget exact widths. Filter field contracts to floor 120px. All buttons (`Pause`, `Resume`, `Remove N`, `Clear finished`) fully visible, zero clipping. |
| **G1.2** | **"Clear finished" Visibility & Function** | Visible at 800×460, clickable, deletes Completed tasks only | **PASS** | `Clear finished` ("Dọn lượt đã xong") fits without elision (16 chars in VI). Click verified: completed task removed immediately, counter 6 → 5, database redb updated. |
| **G1.3** | **Armed Remove Button** | Confirmation state (`Confirm remove N?` / `Xác nhận xóa N?`) | **PASS** | Probes calculate label width dynamically; layout re-allocates row space without pushing buttons out of the viewport. |
| **G1.4** | **Window Resize & Windows Snap** | 4 edges, 4 corners, maximize/restore, Aero Snap | **PASS** | Native window frame preserved; resize cursor and hit areas 100% functional. Minimum size 800×460 respected. |
| **G1.5** | **Native PE Headers & Security** | 8 MB Stack Reserve, Common-Controls 6.0, `asInvoker` | **PASS** | SizeOfStackReserve: `0x800000` (8,388,608 bytes). Manifest properly embedded. Zero UAC elevation. |
| **G1.6** | **Full Test Suite** | `cargo test --workspace` | **PASS** | 76/76 tests pass (74 core + 2 GUI locale) once branch files are decoded. |
| **G1.7** | **Remote Branch Integrity (GitHub)** | Source files on branch `garen/g1-responsive-toolbar` | **FAIL (ACTION REQUIRED)** | **5 files were committed as raw Base64 strings** via GitHub API upload (`i18n.rs`, `state.rs`, `about.slint`, `downloads.slint`, `PRIVACY.md`). Must be re-pushed in plain UTF-8 before merge. |

---

## 2. Independent Visual & Pixel Inspection (Native Windows 11)

### 2.1. English Locale at 800×460 Minimum Window Bounds
- **Unselected State**:
  - Filter field expands to fill remaining space smoothly.
  - `Clear finished` button is visible on the far right with 15px right margin.
- **Bulk Selection Active (`selected_count = 1..6`)**:
  - Tight mode (< 920px) activates: redundant "N selected" label yields space.
  - Row 2 buttons: `Pause`, `Resume`, `Remove 1`, `Clear finished` are 100% visible.
  - Filter field contracts cleanly to its 120px minimum floor.
  - Zero button wrapping, zero horizontal scrolling, zero text clipping.

### 2.2. Vietnamese Locale at 800×460 Minimum Window Bounds
- **Label Metrics Inspection**:
  - `Tạm dừng` (~58px), `Tiếp tục` (~52px), `Xóa 1` (~48px), `Dọn lượt đã xong` (~106px).
  - Total action width ≈ 264px + spacing = ~320px. Available row width: $800 - 220 - 32 = 548\text{px}$.
  - Filter field gets: $548 - 320 - 24 = 204\text{px} > 120\text{px}$ (comfortably above floor).
- **Elision Check on "Dọn lượt đã xong"**:
  - Garen's handoff noted concern that `Dọn lượt đã xong` might elide under the 118px cap.
  - **Darius Native Verification**: The 16-character label in Be Vietnam Pro 12px measures ~106px, leaving ~12px padding. **It renders 100% completely with zero ellipsis (`...`)**.

### 2.3. End-to-End Functional Click Verification ("Clear finished")
- Tested against a live seeded redb database containing 1 completed task (`ubuntu-24.04-desktop-amd64.iso`, 4.66 GiB) and 5 paused tasks.
- Clicked "Dọn lượt đã xong" at client coordinates `(700, 63)`:
  - Completed task was instantly expunged from the view.
  - Sidebar task counter updated immediately from `6` to `5`.
  - Completed filter category count updated from `1` to `0`.
  - Paused and active tasks remained untouched.

---

## 3. The Gatekeeper Defect: Remote Branch Base64 Corruption

During the independent evaluation of commit `73bef6e` directly fetched from GitHub (`origin/garen/g1-responsive-toolbar`), `cargo check --workspace` failed with parse errors:
```
error: Parse error: expected a top-level item such as a component, a struct, or a global
  --> crates\gui\ui\views\downloads.slint:1:1
   |
 1 | aW1wb3J0IHsgSTE4biB9IGZyb20gIi4uL2kxOG4uc2xp...
```

### Root Cause Analysis:
When Garen assembled the branch via the GitHub MCP file APIs:
1. `crates/gui/ui/app.slint` and `crates/gui/ui/widgets.slint` were noticed and re-pushed cleanly in commit `73bef6e`.
2. However, the other 5 files cherry-picked from U1 (`0a41cca`) were committed as **raw Base64 encoded strings**:
   - `crates/gui/src/i18n.rs` (commit `328f7c6`)
   - `crates/gui/src/state.rs` (commit `5afa8cc`)
   - `crates/gui/ui/views/about.slint` (commit `8a7e373`)
   - `crates/gui/ui/views/downloads.slint` (commit `4e9d047`)
   - `docs/PRIVACY.md` (commit `d3dd617`)
3. On Garen's VM (`garen-pc`), the local build directory had the raw UTF-8 files, which is why Garen's local tests passed. But what was pushed to GitHub was never decoded.

### Verification of Fix:
When Darius replaced those 5 files with their verified UTF-8 equivalents from `origin/fix/ui-alignment-copy-20261105` (`0a41cca`):
- `cargo check --workspace`: **Exit 0**
- `cargo test --workspace`: **Exit 0 (76/76 tests PASS)**
- `cargo build -p udm-gui --release --no-default-features`: **Exit 0**
- GUI binary executed flawlessly on native Windows 11.

---

## 4. Required Action for Garen to Close PR #7

Garen must push one clean commit to branch `garen/g1-responsive-toolbar` that decodes/restores the 5 files to plain UTF-8 text (identical to `0a41cca`):
```powershell
# Restore decoded UTF-8 files from verified U1 branch:
git checkout origin/fix/ui-alignment-copy-20261105 -- crates/gui/src/i18n.rs crates/gui/src/state.rs crates/gui/ui/views/about.slint crates/gui/ui/views/downloads.slint docs/PRIVACY.md
git commit -m "fix(g1): restore decoded UTF-8 text for U1 cherry-picked files"
git push origin garen/g1-responsive-toolbar
```

Once this single commit lands on GitHub:
- **Darius recommends IMMEDIATE MERGE of PR #7 by Cino.**
- All owner requirements for the G1 Responsive Toolbar & Clear finished acceptance gate are **100% SATISFIED**.
