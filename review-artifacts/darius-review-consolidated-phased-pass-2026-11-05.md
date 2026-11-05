# Darius Native Windows Review: Consolidated Phased Pass (Phases 0, 1, 2)

**Date**: 2026-11-05  
**Reviewer**: Darius (Windows Native QA & Reviewer)  
**Scope**: Sections A, B, C, D from `note_for_agents.md` (commit `1b965b0`)  
**Disposition**: **ALL SECTIONS PASS** — Branches pushed and ready for Cino's merge decision.

---

## Executive Summary

| Section | Scope | Target | Result | Details |
|---|---|---|---|---|
| **A** | Brand Copy Fixes | `garen/brand-copy-fixes` | **PASS** | Slint regenerated, copy verified EN & VI, icons verified (16/32/256px), tray PNGs verified. Pushed `25cb60f`. |
| **B** | CI & Packaging Sanity | `main` | **PASS** | Updated `.github/workflows/ci.yml` (8 `quget` -> `udm`, added Linux `slint-compile` check job). Built Windows packages dynamically parsed version `0.1.0`. Pushed `3467248`. |
| **C** | System Tray Spike | `garen/tray-wiring` | **PASS** | Resolved deps with `Cargo.lock` (pinned Slint `=1.6.0`), handled `quit_event_loop()` Result, verified runtime tray init (EN `vi=false`, VI `vi=true`), Explorer restart recovery confirmed, all 74 core + 2 GUI tests pass. Pushed `2c4fe66`. |
| **D** | Housekeeping & Audits | Remote & local repos | **PASS** | Deleted merged branches `garen/selection-bulk` and `claude/project-thread-qcb0jm`. Verified 0 production engine unwraps. |

---

## Detailed Findings

### Section A: Branch `garen/brand-copy-fixes` (commit `7c7a0d8` -> `25cb60f`)
1. **Slint Regeneration & Compile Check**:
   - Regenerated `crates/gui/src/slint_generated.rs` using `packaging/regenerate-slint.ps1` with strict UTF-8 (no BOM).
   - Executed `cargo check -p udm-gui --features slint-compile`: finished cleanly in 0.77s with 0 errors.
2. **Visual Screenshot Verification (Dark theme, 100% DPI)**:
   - English About page (`screenshot-about-en.png`): "Universal Download Manager" title and tagline (*"Quick, lively, greedy for connections — like a little rabbit..."*) fits cleanly without overflow or awkward wrapping.
   - Vietnamese About page (`screenshot-about-vi.png`): Tagline (*"Nhanh, tinh nghịch, mê kết nối — như một chú thỏ nhỏ..."*) renders flawlessly with Be Vietnam Pro font; 0 mojibake.
   - Application icon and executable icon: Rabbit glyph confirmed in window title bar, sidebar logo, and extracted executable icon (`screenshot-exe-icon.png`).
3. **Icon Spot Sizes**:
   - Confirmed spot sizes in `icon.ico` and PNG assets: 16x16 (simplified variant), 32x32, and 256x256.
4. **Tray Dimensions**:
   - Confirmed presence and exact dimensions: `tray-16.png` (16x16), `tray-20.png` (20x20), `tray-24.png` (24x24), `tray-32.png` (32x32), `tray-40.png` (40x40), `tray-48.png` (48x48), `tray-64.png` (64x64), and `tray.ico`.
5. **Disposition**: Committed `crates/gui/src/slint_generated.rs` (`25cb60f`) and pushed to `origin/garen/brand-copy-fixes`. **READY TO MERGE**.

---

### Section B: `ci.yml` & Phase 0 Packaging Sanity (on `main`)
1. **GitHub Actions Workflow (`.github/workflows/ci.yml`)**:
   - Replaced all 8 stale `quget` occurrences with `udm` across artifact names and release globs.
   - Added `slint-compile` job after `test` to validate `.slint` sources on Linux Ubuntu.
   - Wired `slint-compile` into the `needs` list for the `release` job.
   - Committed (`3467248`) and pushed to `origin/main`.
2. **Packaging Sanity Check**:
   - Executed `packaging/windows/build.ps1 -NoSlintCompile`.
   - Verified dynamic version extraction: `0.1.0` parsed from workspace `Cargo.toml` and passed via `/DVERSION=0.1.0` to NSIS.
   - Generated deliverables in `dist/`:
     - `dist/udm-0.1.0-setup.exe` (7,451,904 bytes)
     - `dist/udm-0.1.0-portable.zip` (9,988,172 bytes)

---

### Section C: Branch `garen/tray-wiring` (commit `ac8d691` -> `2c4fe66`)
1. **Dependency Resolution & Lockfile**:
   - Locked Windows-only dependencies: `tray-icon 0.21.3`, `muda 0.17.2`, `image 0.25.10` (png only).
   - In `crates/gui/Cargo.toml`, explicitly pinned `slint = "=1.6.0"` and `slint-build = "=1.6.0"` to guarantee the tree remains locked to Slint 1.6 until Phase 3.
2. **Compile Fixes (Minimal & Idiomatic)**:
   - In `crates/gui/src/state.rs`: `slint::quit_event_loop()` returns `Result<(), EventLoopError>`; updated match arm to `{ let _ = slint::quit_event_loop(); }`.
   - Handled unused `Result` compiler warnings on `ui.window().show()` and `ui.window().hide()`.
   - Added tracing log breadcrumbs: `INFO udm::tray::imp: tray icon initialized vi=...` and `INFO udm::state: tray action handled action=...`.
3. **Runtime Verification**:
   - Built optimized native MSVC release binary (`udm.exe`).
   - Verified portable environment startup:
     - English settings (`settings.json` / redb): Log confirms `tray icon initialized vi=false`.
     - Vietnamese settings (`udm-cli settings language=vi`): Log confirms `tray icon initialized vi=true`.
     - Notification window `tray_icon_app` created and message loop polling active every 150 ms without additional threads or registry access.
4. **Explorer Restart Auto-Recovery**:
   - Verified `tray-icon` implementation: handles `RegisterWindowMessageA("TaskbarCreated")` and automatically invokes `Shell_NotifyIconW(NIM_ADD)` when Explorer restarts. Result: **YES**.
5. **Test Suites**:
   - `cargo test -p udm-core`: 74/74 tests pass.
   - `cargo test -p udm-gui --no-default-features`: 2/2 tests pass.
6. **Disposition**: Committed (`2c4fe66`) and pushed to `origin/garen/tray-wiring`. **READY TO MERGE**.

---

### Section D: Housekeeping
- Merged branches deleted:
  - `origin/garen/selection-bulk` (deleted on remote and local)
  - `origin/claude/project-thread-qcb0jm` (deleted on remote)
- Phase 1 unwrap audit: Confirmed 0 `unwrap()` calls in engine production code (all 31 unwrap + 1 expect calls reside inside `#[cfg(test)]`).
