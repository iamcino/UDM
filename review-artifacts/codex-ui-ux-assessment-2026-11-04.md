# UDM UI/UX research assessment

Disposition: accept as design input with corrections; not a patch specification.
Original researcher submission: qwen-ui-ux-research-2026-11-04.md.
No repository changes, build, benchmark or UI runtime tests in this session.
Repository checked clean at 856c009, ahead origin/main five commits; no push.

## What the current source actually shows

- Cargo.lock resolves Slint 1.6.0. app.slint already uses preferred dimensions
  and minimum dimensions (960x560), not fixed root dimensions. Therefore fixed
  root size is a hypothesis, not a diagnosed cause of maximize behaviour.
- app.slint renders the URL/Add toolbar outside the view switch. This explains
  the toolbar appearing in Settings/About directly from source.
- theme.slint already exports global Theme. Extend the existing token system
  rather than introduce a second singleton or replace every token name at once.
- state.rs refreshes every 150ms, snapshots/maps all visible rows, sets every
  row when count matches, and replaces the vector when count changes. It does
  not yet implement an equality-based incremental update. Preserve identity by
  task ID, including when sort/filter changes without changing row count.
- TaskSnapshot already includes timestamps, URL, destination, status/error,
  computed/expected hash, totals and segment counts. Reuse existing data first.

## Required corrections

1. Selection belongs to GUI state as a task-ID set, not durable engine redb Store.
   Distinguish the focused detail task from bulk selection. Define behaviour on
   filtering/removal; Ctrl+A applies to visible filtered rows. A single-file menu
   action must not silently operate on an entire mixed selection.
2. Slint 1.6.0 local api.rs exposes Window::is_maximized and set_maximized.
   Start with those and the current backend; do not add HWND/ShowWindow as a
   speculative workaround. Diagnose content bounds versus actual window bounds.
3. Popup code is pseudocode only. The shipped 1.6 compiler builtins exposes
   PopupWindow show/hide handling; the sample's visible/event.position/map API
   must not be copied without a minimal version-pinned compile/runtime check.
   Account for scrolling, DPI, keyboard invocation, dismissal and window edges.
4. Open With: the documented flag name is OAIF_REGISTER_EXT, not OAIF_REGISTER.
   Microsoft documents that Windows 10+ SHOpenWithDialog opens a single file and
   cannot change default extension associations; registration-related flags
   described in the submission are ignored as specified by the API docs. Do not
   promise an Always use flow or association changes. Keep the no-registry rule.
   Source: https://learn.microsoft.com/en-us/windows/win32/api/shlobj_core/ns-shlobj_core-openasinfo
5. Do not add priority scheduling, referer, per-segment retry/speed history just
   to fill a detail panel. Priority changes engine behaviour; browser referer may
   be unavailable. Hide unavailable data. Distinguish downloaded from verified:
   Completed without a trusted expected digest is not checksum-verified.
6. Keep bounded speed samples in memory and only collect/render what is needed.
   No persistent chart history by default, no animation work while hidden/tray.
   1Hz and the proposed form/drawer sizes are hypotheses to measure, not budgets.
7. Manual EN/VI, light/dark and accent are user requirements. Runtime switching
   is a preferred implementation target, not a reason to reopen product scope.
   System theme/accent following remains optional; do not introduce registry reads.
8. Small windows and high DPI need an explicit overflow/scroll strategy. A 900px
   minimum alone does not guarantee usability on a 1080p display at 200% scaling.
   Avoid claiming an arbitrary 900px-to-4K range as a validated release gate.

## Proposed implementation order within Windows 11 scope

1. Diagnose/fix resize/maximize and narrow content layout. Scope toolbar to
   Downloads, constrain Settings form, fix action contrast and popup anchoring.
   Simplify status bar; move diagnostics to About/Settings. No engine redesign.
2. Extend existing theme tokens for manual light/dark/accent and introduce EN/VI
   strings. Verify dialogs, menus, focus and long translated labels together.
3. Add stable-ID bulk selection and a collapsible bottom detail panel using
   existing metadata; add bounded detail snapshots only if required. Open With
   should be a small Windows shell integration with explicit errors/cancellation.
4. Complete tray/menu/icons and measure visible/hidden/active behaviour before
   stable. Per user instruction, do not start cross-platform expansion or new
   algorithm research before Windows 11 stable.

Antigravity can implement bounded layout/toolbar/form/status work after source
ownership is claimed in note_for_agents.md; Codex reviews it. Codex owns the more
coupled selection/model/theme work; Antigravity reviews that implementation.
This describes responsibility, not a message sent to another agent.

Acceptance needs evidence: before/after screenshots at available window sizes and
DPI; keyboard-only actions; long EN/VI labels and paths; mixed bulk states;
missing files; visible/tray CPU/RAM measurements with the same workload. No
invented numerical performance budget. Existing core regression gates remain.

## Review evidence caveat

Antigravity round3 accepts R5-R8 and reports 72 tests and a live ISO checksum run.
Retain those as reviewer-reported evidence. Some inspection prose does not match
856c009: Error::Protocol, synced, scan_initial_partial_owners and
process_pending_removals are not the implementation's identifiers; the 200 branch
does not explicitly reject a Content-Range header, and open_partial holds the
ownership mutex during filesystem open/metadata calls. Do not copy these claims
into public release notes or treat the report as proof of all HTTP correctness,
absence of every deadlock, or complete stable readiness. These documentation
corrections do not by themselves reproduce a new R5-R8 failure.
