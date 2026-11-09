# Independent QA Review: Restore-Repaint Fix (garen/restore-repaint-fix)

**Reviewer:** Darius, UDM Independent QA  
**Date:** 2026-11-10  
**Branch Under Review:** `garen/restore-repaint-fix`  
**Ready Head SHA:** `6b94dcb`  
**Base SHA:** `21ff467` (canonical `main`, merge of UI text-truncation fixes `6515a78`)  
**Worktree Location:** `C:\projects\UDM-repaintreview`  
**Governing Package Record:** Garen CLAIM (`af862eb`) & READY (`6b94dcb`) entries in `note_for_agents.md`, plus `review-artifacts/garen-restore-repaint-fix-2026-11-10.md`  

---

## 1. Executive Summary & Verdict

Independent Windows native QA review of Garen's restore-repaint fix package on branch `garen/restore-repaint-fix` (claim `af862eb`, code `a231342`, fmt `9520d00`, ready head `6b94dcb`, base `21ff467`).

### Context & Defect Under Test
Following owner reporting on 2026-11-10 at 00:33 on machine `Evo-X1` (running release 0.1.0):
After the main application window returns from minimize, rendering suffers severe corruption:
- Most of the client canvas remains completely unpainted and transparent (the window behind shows through).
- Only localized dirty fragments (e.g., active input caret, scrollbar thumbs, or dynamically refreshed task rows) paint.
- The corruption never self-heals over time under idle operation.
- A manual window resize or maximize gesture forces a complete window redraw and heals the presentation.

### Defect Mechanism
The defect stems from the interaction between Windows Desktop Window Manager (DWM) buffer recycling and Slint 1.18.1's winit backend software renderer (`i-slint-renderer-software`):
1. When a window is minimized on Windows, the OS discards or reallocates the presented backbuffer surface.
2. Upon restoration, Slint tracks buffer damage using a partial-frame dirty-rect strategy (present with damage / buffer age). If an element inside the window changes (such as a 150 ms poll refresh or a blinking cursor), the software renderer paints *only* that sub-rectangle, assuming the surrounding buffer still contains previously presented pixels.
3. Because Windows discarded the underlying presentation buffer during minimization, the unpainted area is empty/uninitialized, allowing background desktop surfaces to bleed through.
4. The defect belongs to the Slint issue `#12752` / 1.19 partial-repaints family.

### The Fix
1. **Dynamic Background Pulse in UI (`crates/gui/ui/app.slint`):**  
   `AppWindow` gains a boolean property `repaint-pulse`. Its `background` brush (which spans the entire root window canvas) is bound to:
   ```slint
   background: root.repaint-pulse ? Theme.bg.brighter(1.03) : Theme.bg;
   ```
   Toggling `repaint-pulse` alternates the root background between `Theme.bg` and a brightened variant, dirtying the entire window bounding box in the software renderer and forcing a complete repaint of all visual elements.
2. **Poll-Driven Repaint Guard (`crates/gui/src/state.rs`):**  
   Added a `repaint_guard` function executing on the existing 150 ms poll loop (between `tray_poll` and `refresh`). The guard detects the un-minimize transition (`was_minimized && !minimized`) and is armed for 3 pulses (`repaint_pulses = 3`) across all visibility restoration paths (window restore, tray `Show`, tray `ToggleShowHide` show branch, and single-instance `show_main_window`). Each tick flips `repaint-pulse` and calls `window().request_redraw()` until the 3 pulses are consumed, covering single/double buffer rotation.

### Review Verdict
All 6 gates evaluated: **5 PASS, 1 PASS / NOT RUN (purely visual coordinator screenshot inspection), 0 FAIL**.  
Branch `garen/restore-repaint-fix` at ready head `6b94dcb` is verified, technically sound, and cleared for owner merge decision. Per product conventions and reviewer mandate, no merge is performed.

---

## 2. Gate-by-Gate Verification & Evidence

### Gate (a): Scope & Diff Audit — PASS (with Style Commit Finding)
**Requirement:** The diff from `21ff467` to `6b94dcb` touches only `crates/gui/ui/app.slint`, `crates/gui/src/state.rs`, `note_for_agents.md`, `dev-log.md`, `PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md` and the one new review artifact; no engine code under `crates/core`, no tests changed.

**Verification & Evidence:**
- File list check in `C:\projects\UDM-repaintreview` via `git diff --name-status 21ff467..6b94dcb`:
  ```text
  M	PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md
  M	crates/gui/src/handoff_boot.rs
  M	crates/gui/src/startup.rs
  M	crates/gui/src/state.rs
  M	crates/gui/src/tray.rs
  M	crates/gui/ui/app.slint
  M	dev-log.md
  M	note_for_agents.md
  A	review-artifacts/garen-restore-repaint-fix-2026-11-10.md
  ```
- Diff stat audit via `git diff --stat 21ff467..6b94dcb`:
  ```text
   PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md               |  1 +
   crates/gui/src/handoff_boot.rs                     |  4 +--
   crates/gui/src/startup.rs                          |  8 +---
   crates/gui/src/state.rs                            | 89 ++++++++++++++++++++++--
   crates/gui/src/tray.rs                             | 21 ++----
   crates/gui/ui/app.slint                            |  9 ++-
   dev-log.md                                         |  3 +
   note_for_agents.md                                 |  2 +
   review-artifacts/garen-restore-repaint-fix-2026-11-10.md | 35 ++++++++++
   9 files changed, 137 insertions(+), 35 deletions(-)
  ```
- **Audit Findings:**
  1. The functional code changes are strictly confined to `crates/gui/ui/app.slint` (+9/-1) and `crates/gui/src/state.rs` (+50 logic lines).
  2. Exactly 4 documentation and tracking files are updated: `dev-log.md`, `note_for_agents.md`, `PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md`, and `review-artifacts/garen-restore-repaint-fix-2026-11-10.md`.
  3. The 3 additional files (`crates/gui/src/handoff_boot.rs`, `crates/gui/src/startup.rs`, and `crates/gui/src/tray.rs`) were touched strictly by commit `9520d00` (`style(gui): cargo fmt`). An inspection of `git show 9520d00` confirms these changes are purely formatting and line wrapping (zero semantic or logic alterations).
  4. Zero engine code under `crates/core` was modified.
  5. Zero test files were modified.
- **Verdict: PASS.**

---

### Gate (b): Mechanism & Color Math Clamping Analysis — PASS
**Requirement:** In `app.slint` the `AppWindow` background is bound to `root.repaint-pulse ? Theme.bg.brighter(1.03) : Theme.bg`; judge whether flipping that property dirties the full window in the Slint software renderer, and check the `Theme.bg` values for both dark and light themes in the `cino-ui` theme files: if `brighter(1.03)` could ever clamp to the identical color, the pulse would silently do nothing in that theme - call that out with the exact values.

**Verification & Evidence:**
- **Software Renderer Full-Window Dirtying:**  
  In `crates/gui/ui/app.slint`:
  ```slint
  export component AppWindow inherits Window {
      in-out property <bool> repaint-pulse: false;
      ...
      background: root.repaint-pulse ? Theme.bg.brighter(1.03) : Theme.bg;
  ```
  `AppWindow` is the root component spanning the entire window rectangle. In Slint's software renderer (`i-slint-renderer-software`), dirty-region calculation tracks layout elements whose visual properties change. When `background` on the root window changes, the invalidation rectangle covers the entire window bounding box `(0, 0, width, height)`. This forces a 100% full-surface redraw, painting over any discarded or corrupted buffer areas.
- **Token Sources in `vendor/cino-ui`:**  
  `crates/gui/ui/theme.slint` bridges `Theme.bg` to `CinoTheme.window-bg`:
  ```slint
  out property <color> bg: CinoTheme.window-bg;
  ```
  In `crates/gui/vendor/cino-ui/ui/theme.slint`:
  ```slint
  out property <color> window-bg: dark ? #1c1c1e : #ececf0;
  ```
- **Color Math & Clamping Analysis:**  
  Slint's `Color::brighter(factor)` in `i-slint-core-1.18.1/graphics/color.rs` converts RGB to HSV, applies `hsva.value *= 1. + factor;`, and converts back to RGB:
  - **Dark Theme (`#1c1c1e`):**  
    - Base RGB: `(28, 28, 30)` (hex `#1c1c1e`).  
    - Value $V = \frac{30}{255} \approx 0.117647$.  
    - With factor `1.03`, multiplier is $1.0 + 1.03 = 2.03$.  
    - New Value $V' = 0.117647 \times 2.03 \approx 0.238823$ ($\frac{60.9}{255}$).  
    - Quantized RGB: `(57, 57, 61)` (hex `#39393d`).  
    - *(Note: Even if factor `0.03` were used for a literal 3% delta, RGB would be `(29, 29, 31)` `#1d1d1f`)*.  
    - Clamping check: Does not clamp to `#1c1c1e` ($57 \ne 28$, $61 \ne 30$). The colors are distinct.
  - **Light Theme (`#ececf0`):**  
    - Base RGB: `(236, 236, 240)` (hex `#ececf0`).  
    - Value $V = \frac{240}{255} \approx 0.941176$.  
    - With factor `1.03`, multiplier is $2.03$.  
    - New Value $V' = 0.941176 \times 2.03 \approx 1.91058$.  
    - In `round(value * 255.0)`, $1.91058 \times 255 = 487.2$, which saturates to `255` (`0xff`).  
    - Quantized RGB: `(255, 255, 255)` (hex `#ffffff`).  
    - *(Note: With factor `0.03` for 3%, RGB would be `(243, 243, 247)` `#f3f3f7`)*.  
    - Clamping check: Clamps to `#ffffff`, which is distinct from `#ececf0` ($255 \ne 236$, $255 \ne 240$).
  - **Silent Failure Risk Assessment:**  
    `brighter(factor)` could *only* clamp to the identical color if the base color were already white `#ffffff` (`255, 255, 255`). Since neither Dark `#1c1c1e` nor Light `#ececf0` is `#ffffff`, flipping `repaint-pulse` reliably produces a distinct color value in both themes, guaranteeing the full-window dirtying mechanism functions in all supported visual modes.
- **Verdict: PASS.**

---

### Gate (c): Coverage & State Invariants — PASS
**Requirement:** In `state.rs` the `repaint_guard` function runs on the 150 ms poll, detects the `is_minimized` true-to-false transition, and `arm_repaint` is called from the tray Show action, the ToggleShowHide show branch and `show_main_window`, arming 3 pulses; verify every code path that makes the main window visible again is covered, that no pulse fires during normal visible operation, and that the guard cannot spin (pulses only decrease, only consumed while not minimized).

**Verification & Evidence:**
- **Execution Hook:**  
  In `crates/gui/src/state.rs`:
  ```rust
  slint::Timer::default().start(
      slint::TimerMode::Repeated,
      Duration::from_millis(REFRESH_MS),
      move || {
          tray_poll(&gui);
          repaint_guard(&gui);
          refresh(&gui);
      },
  );
  ```
  `repaint_guard(&gui)` executes every 150 ms (`REFRESH_MS`) on the Slint event loop thread, between `tray_poll` and `refresh`.
- **Visibility Restoration Paths Audited:**
  1. *OS / Taskbar Un-minimize:*  
     ```rust
     let minimized = ui.window().is_minimized();
     let was = *g.was_minimized.borrow();
     if was && !minimized {
         arm_repaint(g);
     }
     *g.was_minimized.borrow_mut() = minimized;
     ```
     Transition from `was == true` to `minimized == false` invokes `arm_repaint(g)`.
  2. *Tray Show Action:*  
     ```rust
     TrayAction::Show => {
         if let Some(ui) = g.ui.upgrade() {
             let _ = ui.window().show();
         }
         arm_repaint(g);
     ```
  3. *Tray ToggleShowHide Action (Show Branch):*  
     ```rust
     TrayAction::ToggleShowHide => {
         ...
         } else {
             let _ = ui.window().show();
         }
     }
     arm_repaint(g);
     ```
  4. *IPC Single-Instance Handoff (`show_main_window`):*  
     ```rust
     fn show_main_window(g: &Rc<Gui>) {
         if let Some(ui) = g.ui.upgrade() {
             let _ = ui.window().show();
         }
         arm_repaint(g);
     ```
  An audit of all `ui.window().show()` calls across `crates/gui/src/` confirms 100% coverage across all 4 visibility paths.
- **Normal Operation Invariance:**  
  During steady-state visible operation, `was == false`, `minimized == false`, and `repaint_pulses == 0`. The guard exits after updating `was_minimized`, firing zero pulses and requesting zero redraws.
- **Spin & Termination Safety:**  
  - While minimized (`if minimized { return; }`), pulses are not consumed and no redraw is requested.
  - While visible, `let owed = *g.repaint_pulses.borrow(); if owed > 0 { *g.repaint_pulses.borrow_mut() = owed - 1; ... }`.
  - The counter is strictly monotonically decreasing ($3 \to 2 \to 1 \to 0$), terminating in exactly 3 poll ticks (~450 ms). The guard cannot spin.
- **Verdict: PASS.**

---

### Gate (d): Side Effects & Style Audit — PASS
**Requirement:** The change adds no timers, no threads and no engine calls; beyond the added lines, refresh and tray_poll behaviour is unchanged, and the style commit `9520d00` only reformats.

**Verification & Evidence:**
- **Timer & Thread Hygiene:**  
  Zero new timer instances created (`slint::Timer::default()` count remains 1 in `crates/gui`). Zero threads spawned (`std::thread::spawn` untouched).
- **Engine Isolation:**  
  Zero calls made to `g.engine` or `usagi` core APIs.
- **Loop Behavior:**  
  `tray_poll` and `refresh` retain identical ordering and logic. `repaint_guard` runs synchronously on the same thread without blocking I/O.
- **Style Commit `9520d00` Inspection:**  
  Commit `9520d00` (`style(gui): cargo fmt`) touched 4 files: `handoff_boot.rs`, `startup.rs`, `state.rs`, and `tray.rs`. Review of the entire diff confirms only multi-line parameter formatting, trailing commas, and import grouping. No logic or functional changes were introduced.
- **Verdict: PASS.**

---

### Gate (e): Independent Worktree Verification — PASS
**Requirement:** In worktree `C:\projects\UDM-repaintreview`: `cargo build --release -p udm-gui --locked --offline` exits 0, and `cargo test --workspace --locked --offline` exits 0.

**Verification & Evidence:**
- Executed in `C:\projects\UDM-repaintreview`:
  1. `cargo build --release -p udm-gui --locked --offline`:  
     **Exit code: 0.** Finished release profile [optimized] in 6m 40s.
  2. `cargo test --workspace --locked --offline`:  
     **Exit code: 0.** All 18 test suites passed cleanly with **246 passed, 0 failed, 1 ignored**:
     - `crates/cli` (`udm_cli` unit tests): 0 passed
     - `crates/gui` (`udm` unit tests): 2 passed, 0 failed
     - `crates/host` (`udm_host` unit tests): 3 passed, 0 failed
     - `crates/core` (`usagi` unit tests): 124 passed, 0 failed, 1 ignored
     - `tests/dev_tls_harness.rs`: 2 passed, 0 failed
     - `tests/e2e_checksum.rs`: 2 passed, 0 failed
     - `tests/external_files.rs`: 10 passed, 0 failed
     - `tests/generation_fencing.rs`: 4 passed, 0 failed
     - `tests/h12_pool_observability.rs`: 6 passed, 0 failed
     - `tests/h3_instrumentation.rs`: 12 passed, 0 failed (serialized execution verified)
     - `tests/handoff_gates.rs`: 21 passed, 0 failed
     - `tests/handoff_pipe.rs`: 1 passed, 0 failed
     - `tests/integrity_boundaries.rs`: 9 passed, 0 failed
     - `tests/live_worker_chains.rs`: 13 passed, 0 failed
     - `tests/no_telemetry.rs`: 3 passed, 0 failed
     - `tests/regression_integrity.rs`: 6 passed, 0 failed
     - `tests/representation_gates.rs`: 18 passed, 0 failed
     - `tests/state_matrix.rs`: 10 passed, 0 failed
     - Doc-tests `usagi`: 0 passed
- **Verdict: PASS.**

---

### Gate (f): Evidence Consistency — PASS / NOT RUN (Visual)
**Requirement:** The READY note and the artifact describe the same change the diff shows; the RDP screenshots live in the coordinator workspace, so mark the visual claims NOT RUN per protocol and judge only the text consistency.

**Verification & Evidence:**
- **Text Consistency (PASS):**  
  The descriptions across `note_for_agents.md`, `dev-log.md`, and `review-artifacts/garen-restore-repaint-fix-2026-11-10.md` accurately match the implementation in git commits `af862eb`, `a231342`, `9520d00`, and `6b94dcb`. The defect mechanism (software renderer buffer age after minimize), fix approach (background property flip dirtying full canvas), and pulse count (3 ticks) are described identically.
- **Visual Evidence (NOT RUN):**  
  The screenshot files referenced in the artifact (`rdp-shots/fix-open.png`, `fix-c1-min.png`, `fix-c1-r1s.png`, `fix-c1-r5s.png`, `fix-c2-r5s.png`, `repro-*.png`) reside in the coordinator workspace on host `garen-pc`. In accordance with review protocol, purely visual inspection is marked **NOT RUN**.
- **Verdict: PASS / NOT RUN.**

---

## 3. Summary of Gate Findings & Disposition

| Gate | Description | Verdict | Summary Notes |
|:---|:---|:---:|:---|
| **(a)** | Scope & Diff Audit | **PASS** | Logic strictly in `app.slint` and `state.rs`; 4 docs files; 3 GUI files reformatted in style commit `9520d00`. 0 engine code, 0 tests changed. |
| **(b)** | Mechanism & Color Math | **PASS** | Full window dirtied by root background flip; Dark (`#1c1c1e` $\to$ `#39393d`) and Light (`#ececf0` $\to$ `#ffffff`) both produce distinct non-clamping brushes. |
| **(c)** | Coverage & Invariants | **PASS** | 100% of restore paths covered (unminimize, tray Show, tray ToggleShowHide, IPC show); normal operation idle; guard strictly terminates in 3 ticks. |
| **(d)** | Side Effects | **PASS** | 0 timers added, 0 threads, 0 engine calls; style commit `9520d00` is pure formatting. |
| **(e)** | Independent Verification | **PASS** | `cargo build --release -p udm-gui` exit 0 (6m 40s); `cargo test --workspace` exit 0 (246 passed, 0 failed, 1 ignored across 18 suites). |
| **(f)** | Evidence Consistency | **PASS / NOT RUN** | Text claims perfectly consistent with diff; visual screenshots on coordinator host marked NOT RUN per protocol. |

**Overall Verdict: PASS (5 PASS, 1 PASS/NOT RUN visual, 0 FAIL).**  
Branch `garen/restore-repaint-fix` @ `6b94dcb` is verified and cleared for owner merge decision.
