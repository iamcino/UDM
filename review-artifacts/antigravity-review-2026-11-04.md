# Independent review — Antigravity engine and GUI commits

Reviewer: Codex. Date: 2026-11-04.
Commits: cf281bc (engine), 42791f5 (GUI). Baseline: 2b4f9f0.
Disposition: **Changes requested. Not accepted for stable yet.**

## Findings

### R1 — P1: full response silently truncated and marked Completed

Location: `udm/crates/core/src/engine/task.rs:605`, and completion at line 671.
Test also encodes the wrong acceptance rule at
`udm/crates/core/tests/regression_integrity.rs:173`.

Reproduced: HEAD says Content-Length 8; GET returns HTTP 200 Content-Length 12
and body ABCDEFGHIJKL. The engine writes ABCDEFGH, discards IJKL and reports
Completed. Bounding writes prevents crossing segment boundaries but does not
make the truncated full representation a correct file. With no expected hash,
the user receives an incomplete download without error.

Required: validate response semantics/length before trusting planned bounds.
On a changed full representation, restart/replan safely or fail explicitly;
never declare a sliced prefix successful merely because it fits the old plan.
An oversized partial response should also be rejected, not silently sliced.
Replace the existing test with correctness assertions (full correct file after
safe replan, or explicit failure); add malformed 206 coverage.

### R2 — P1: new Delete File action can delete an unrelated existing file

Location: `udm/crates/gui/src/state.rs:67` and
`udm/crates/gui/ui/views/downloads.slint:93`.
Underlying API: `udm/crates/core/src/engine/mod.rs:1050` vicinity.

Reproduced with disposable temporary files: create existing.bin containing an
original user file; add a never-started paused task with that explicit filename;
call the same engine.remove(id, true) API used by the new GUI action. The original
file is deleted, although no download worker created or claimed it.

The deletion API pre-exists this commit; the new unconditional context-menu
action exposes it directly to ordinary users for every task state. A dialog
alone would not establish ownership. Required: enforce ownership in core,
restrict deletion to task-owned artifacts, and disable unsupported UI actions.
Test never-started, failed-before-probe, completed, renamed/conflict and running
tasks. Removing a task must not delete a preexisting unowned final file.

### R3 — P2: intended fallback retry still fails when max_retries=0

Location: `udm/crates/core/src/engine/task.rs:114-120`.

Reproduced: paused task has four valid bytes of eight; server ignores Range and
returns the whole body. With max_retries=0, fatal classification is overridden
using max(1), but the next condition `attempt > max_retries` still fails the task.
Only two HTTP requests (HEAD + GET) occur; no single-connection recovery attempt.
This contradicts the new comment/branch that intends one recovery attempt.

Required: define a bounded recovery allowance consistently and separate it from
ordinary network retries, or explicitly change the intended policy. Recommended
for the stated fallback behavior: one safe recovery even when ordinary retries
are disabled, then fail if recovery also fails. Add max_retries=0/1 coverage.

### R4 — P2: row action area clips the Remove control

Location: `udm/crates/gui/ui/views/downloads.slint:277` (fixed 95px actions),
plus ActionButton intrinsic widths and layout spacing.

Verified visually on real Windows 11 with the freshly built binary, maximized:
Completed row shows Open and Folder, while the Remove button is not visible.
The intrinsic width of shown buttons plus layout spacing exceeds the 95px area;
the row clips its children. A context menu offers an alternative path but does
not make the row action accessible as intended.

Required: reserve sufficient width for shown controls or move secondary actions
into an explicit overflow button, keeping header/row columns aligned. Check
completed/paused/failed/active states, minimum width and DPI variants. Regenerate
Slint Rust bindings after any .slint change.

## Independently verified improvements

- All 57 existing core tests pass (50 unit, 3 privacy, 3 regressions, 1 checksum e2e).
- Missing-part reset and normal Range fallback pass their existing tests.
- Added positive buffer-failure control: stream sends ABCD then disconnects;
  retry re-requests bytes 0-7, final file is ABCDEFGH. Original zero-prefix bug
  is fixed for this process-level network-error scenario.
- GUI fast tick preserves db_text; DB readout remained actual DB stats during
  inspection. Storage/progress fills visually begin at the left edge.
- Extension badges render. Some sidebar symbols remain visually absent; do not
  treat Unicode replacements as a completed vector-icon solution.
- Context menu opens on right click; selecting Copy URL closes the menu and
  displays the copy toast. No menu-stays-open finding.
- Test GUI exited normally; log contains engine stopped and udm stopped.

## Commands and evidence

- `cargo test -p udm-core --locked --offline`: PASS, 57 tests.
- `cargo check -p udm-gui --no-default-features --locked`: PASS.
- `cargo check -p udm-gui --locked --offline`: PASS, .slint source path.
- `cargo build -p udm-gui --no-default-features --locked --offline`: PASS,
  native Windows debug executable. Both compile paths pass; this does not claim
  byte-for-byte generated-binding equality.
- Supplemental harness: `review-artifacts/review_followup.rs`, temporarily
  copied into `udm/crates/core/tests/review_followup.rs` and then removed.
  5 cases: 3 assertions confirm current bugs R1/R2/R3, 1 asserts the corrected
  buffer-retry behavior, 1 seeds GUI-only data. All passed. Passing the three
  bug assertions is evidence of defects, not acceptance of correct behavior.
- First harness run had a missing temporary downloads directory in R2 setup.
  Fixed fixture setup and reran; only the corrected run is used as R2 evidence.
- GUI database/logs: `review-artifacts/gui-42791f5/`; artificial completed,
  paused and failed rows. No external downloads; no real user download files.
  Screenshots were inspected directly through computer-use in this chat.

## Remaining verification boundaries

No power-loss/OS-crash rig, release/cross-build, installer test, H3 endpoint test
or complete DPI matrix was run. BufWriter.flush is still not storage sync;
this review does not certify durable resume after OS crash/power loss.
No new application implementation or fixes are included in this review.
Shipped portable artifacts have not been refreshed to imply acceptance of the
reviewed commits. Rebuilt debug executable is only a review artifact.

## Handoff

Codex owns the difficult engine correctness follow-up (R1, core ownership in
R2, and checkpoint/lifecycle concerns). Antigravity can handle bounded GUI
layout R4 and menu-state restrictions after source ownership is handed over.
R3 is small but should follow an explicit recovery policy. Respect one writer
at a time. Codex-authored code must be reviewed by Antigravity before acceptance;
Antigravity-authored changes are reviewed by Codex. The user transfers handoffs.

Repository clean at 42791f5, main ahead origin/main 2. No new commit or push.
