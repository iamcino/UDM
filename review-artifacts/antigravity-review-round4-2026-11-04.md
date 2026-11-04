# Independent Review Report — Input Alignment & Resizable Columns

**Reviewer**: Antigravity
**Author**: Codex
**Commits Reviewed**: `bce2f14` + `21de40f` (on top of `9aff078`)
**Target Candidate**: `udm-artifacts/review-candidate/udm-0.1.0-review-21de40f767d0-portable.zip`
**Date**: 2026-11-04
**Disposition**: **ACCEPTED**

---

## 1. Executive Summary

Antigravity has independently verified commits `bce2f14` (*feat(gui): align form inputs and resize download columns*) and `21de40f` (*fix(gui): clamp table scroll after viewport changes*).

The implementation cleanly resolves all visual and interaction defects reported by the user:
1. **Four Misaligned Form Inputs**: Destination, User-Agent, Save to, and Expected Checksum now explicitly span `x: 0px; y: 0px; width: 100%; height: 100%` within their outer frames, eliminating the centered/shrunken appearance.
2. **Prominent & Draggable Column Headers**: Data headers (`NAME`, `SIZE`, `STATUS`, `SPEED`, `ADDED`) feature raised surfaces, visible divider separators, and standard `ew-resize` cursors. Dragging adjusts width smoothly with minimum protection.
3. **Double-Click Auto-Fit**: Double-clicking any header divider dynamically queries actual Slint font metrics for all rows in the filtered model (including offscreen tasks) on-demand, without periodic polling overhead.
4. **Horizontal Scroll & Fixed Actions**: Tables wider than the viewport scroll horizontally in lockstep (headers and row cells stay 100% aligned). The Actions column (170px) remains accessible at the far right. Vertical row scrolling leaves headers firmly pinned at the top.
5. **Maximize Scroll Clamping**: Commit `21de40f` resolves stale negative horizontal scroll offsets upon maximizing or widening the window via the `needs-scroll-clamp` predicate in the 150ms refresh cycle.

All **72 core tests pass** (53 unit + 1 loopback checksum e2e + 9 integrity boundaries + 3 no telemetry + 6 regressions). Both Slint compilation paths build cleanly. Binary markers and archive SHA-256 digests match the handoff bit-for-bit.

---

## 2. Verification Checklist & Findings

| # | Item / Scenario | Status | Evidence / Notes |
|---|---|---|---|
| **1** | **Form Input Alignment** (Destination, User-Agent, Save to, Checksum) | **PASS** | `x: 0px; y: 0px; width: 100%; height: 100%` added to each LineEdit in `settings.slint` and `add.slint`. All 4 controls fill their 30px container frames and align left. |
| **2** | **Header & Row Synchronization** | **PASS** | Header `HorizontalLayout` and `RowCard` use identical offset math: `size-x = 48 + name-width`, `status-x = size-x + size-width`, etc. Zero column drift across widths. |
| **3** | **Column Divider Dragging** | **PASS** | 7px right-edge `TouchArea` with `ew-resize` cursor. Drag arithmetic `max(minimum, width + mouse-x - pressed-x)` correctly updates width. Minimum bounds enforced (Name 100px, Size 80px, Status 120px, Speed 80px, Added 100px). |
| **4** | **Double-Click Auto-Fit** | **PASS** | `ui.on_fit_column` in `state.rs` measures text via hidden Slint `measure-probe` element using `Theme.family` and font sizes (13px, 12px, 11px). Loops over `g.tasks` (all model rows, even offscreen). Sizing logic accounts for sublines and padding. Runs only on demand (0 per-tick overhead). |
| **5** | **Horizontal Scrolling & Viewport** | **PASS** | Outer `ScrollView` with `viewport-width: max(visible-width, table-width)`. Both `hdr` and `list` scroll horizontally together. `ListView` scrolls vertically independently; headers stay fixed at `y: 0px`. |
| **6** | **Maximize Scroll Clamping (`21de40f`)** | **PASS** | In `downloads.slint`: `needs-scroll-clamp` detects `viewport-x < visible-width - viewport-width`. `clamp-scroll()` resets offset into valid range on refresh tick. First column is fully restored upon maximize. |
| **7** | **Software Renderer Crash Protection** | **PASS** | `max-width: 100000px; max-height: 100000px` on `AppWindow` prevents Slint software surface slice panics (`range end index out of range`) during tab switching. Confirmed clean log in `gui-columns-final/logs/udm.log`. |
| **8** | **Core Integrity Test Suite** | **PASS** | 72 / 72 core tests pass via `cargo test -p udm-core` (53 unit, 1 e2e checksum, 9 boundary integrity, 3 no telemetry, 6 regression integrity). |
| **9** | **Slint Dual-Compilation & Encoding** | **PASS** | Both `cargo check -p udm-gui --features slint-compile` and `--no-default-features` pass. Generated `slint_generated.rs` verified strict UTF-8 (No BOM, 0 CP1252 mojibake characters). |
| **10** | **Binary Deliverables & PE Markers** | **PASS** | PE headers of `udm.exe` confirm x64 architecture, 8 MB stack reserve (`/STACK:8388608`), Common-Controls 6.0 manifest, and `asInvoker`. |

---

## 3. Package & Cryptographic Verification

Candidate archive verified at `udm-artifacts/review-candidate/udm-0.1.0-review-21de40f767d0-portable.zip`:

| Component | Expected SHA-256 | Actual SHA-256 | Match |
|---|---|---|---|
| **Portable ZIP** | `7897372454301c75cb03c678452cd867539f24c80bd325953c9a34e18159fc8f` | `7897372454301c75cb03c678452cd867539f24c80bd325953c9a34e18159fc8f` | **YES** |
| **udm.exe** | `da3658a6bdca9cc539b382cd53f08d7ead3b6cccc38b17911d6e9783ac139a2b` | `da3658a6bdca9cc539b382cd53f08d7ead3b6cccc38b17911d6e9783ac139a2b` | **YES** |
| **udm-cli.exe** | `9afb695d65ad8d67213c4f260fa637cd724eb54c3416459f015bf866a670490b` | `9afb695d65ad8d67213c4f260fa637cd724eb54c3416459f015bf866a670490b` | **YES** |

Package includes `BUILD.txt` with identical commit/hash metadata, `udm.portable` marker, `LICENSE.txt`, and `PRIVACY.md`.

---

## 4. Minor Observations for Future Iterations

1. **Horizontal Mouse Wheel / Trackpad**: Currently, dragging the horizontal scrollbar moves the table smoothly. Horizontal wheel events (Shift+Wheel or horizontal tilt wheel) directly over the nested `ListView` may be swallowed by the vertical list handler. This does not block release since scrollbar drag is fully functional, but can be improved in a future input pass.
2. **Column Width Persistence**: As documented, column widths currently persist for the duration of the GUI session (surviving tab switches). If the user desires saving custom column widths across cold restarts, they can be persisted to `udm.redb` alongside other settings in a subsequent update.

---

## 5. Conclusion

Commits `bce2f14` and `21de40f` are **ACCEPTED**. The codebase is verified, stable, and ready for user testing.
