# Codex independent GUI Pass 1 review

Target: f2fb346, ee55ae2, 0937393 on top of 856c009.
Disposition: CHANGES REQUESTED. No application source edits in this review.
Tree clean at 0937393, ahead origin/main eight commits, no push.

## G1 — P1: Opening Settings terminates the release GUI

Trigger: launch the reviewed release with isolated seeded DB, raise the normal
window, click Settings in the sidebar. Reproduced twice, in separate processes
(7072 and 66708). Both exited; the application panic hook recorded:

`i-slint-core-1.6.0/software_renderer.rs:533:33: range end index 1400 out of range for slice of length 0`.

Evidence: `gui-pass1-codex/logs/udm.log`, first panic line 9, second line 73.
Native UI click caused loss of the app window, not merely an accessibility error.
The two failures occurred on the new release SHA256
`078b798765b55f24465105f8608539904421eebd0c72eef3578b823497986db1`.

Investigate view switching and software-renderer surface/layout invalidation;
app.slint:357 conditionally destroys the toolbar when switching to view 2.
This is the trigger boundary, not a proven root cause. Do not hide the panic
with catch_unwind or assume changing renderer is an acceptable fix. Require
normal/maximized Settings, About and Add switching repeatedly without crash,
including returning to Downloads, before acceptance.

## G2 — P2: Main content takes the status bar's space

app.slint:185 sets the main HorizontalLayout to `height: 100%` inside the
full-height root VerticalLayout, despite bottom divider/status siblings and an
optional toast bar. Thus content consumes the full parent height before those
siblings are laid out. Observed: no bottom status bar in either normal-window
or maximized release screenshots; it is outside the visible client area.

Keep the root full-size; allocate the main area remaining height with stretch
rather than 100% of the whole root. Review nested fixed-percent heights too.
Verify bottom speed/count status and non-Downloads toast remain visible at
minimum height, restored and maximized. Sidebar counts are not the bottom bar.

## G3 — P2: NAME/SIZE overlap remains at the ADDED breakpoint

downloads.slint:141-146 and :195, duplicated in header :376-378.
Let W be row width. For 580 <= W < 630, NAME uses its 90px minimum and ends at
48 + 90 = 138. SIZE starts at W - 475. At W=580, SIZE starts at105, overlapping
NAME by33px; overlap persists until W=613. The claimed 17px gap assumes the
minimum-width branch is inactive. Without ADDED the same overlap exists below
W=533. These are geometry deductions, not a live resize sweep.

Choose the breakpoint from actual minimum column requirements, reduce/hide
another column, or use a single shared column geometry. Test W=579,580,600,612,
613,630 and minimum window size with long filenames, including header alignment.
Do not assert no overlap at every width based only on the linear formula.

## G4 — P2: Narrow window clips Filter in Downloads toolbar

app.slint:119 permits an 800px window, leaving 580px after the 220px sidebar.
Toolbar fields alone reserve320px (:367) +190px (:395), plus padding, Add,
Clear finished and gaps. The native normal-window screenshot shows Filter
cut off at the right edge. The minimum size and toolbar requirements conflict.

Allow URL/filter fields to shrink appropriately or move secondary actions into
an overflow/reflow layout. Check both minimum width and long toast text. Do not
solve this by silently making common window sizes unusable.

## G5 — P2: Portable candidate metadata does not match its GUI

The supplied ZIP hash independently matches
`6d96a4cdfcc10606e8e8b6c986f6534a8b48e5628a21d580d3a8f778e15118ad`.
The GUI extracted as a stream from that ZIP hashes to `078b7987...986db1`,
matching the reviewed release. However bundled BUILD.txt claims GUI hash
`ccb6236d...882cac1`, from ee55ae2, and does not identify0937393. The archive
also keeps the old856c009 filename, replacing a previously reviewed candidate.

Generate BUILD.txt from the exact packaged binaries after final build; include
the full source commit. Use a new commit-specific candidate filename rather
than replacing a reviewed artifact. Independently verify archive contents,
binary hashes and manifest together. Do not promote this ZIP to stable.

## Verification and limits

- Independent `cargo check -p udm-gui --no-default-features --locked --offline`
  PASS, and `--features slint-compile` PASS. Cache hardlink warnings only.
- Independent core suite PASS72 (53+1+9+3+6), output
  `gui-pass1-core-tests.log`. The small core TaskCell completed-byte initialization
  change was inspected; no additional engine failure reproduced.
- Viewed native normal/maximized screenshots. Maximize enlarged the client area;
  full monitor work-area bounds were not measured, so no complete maximize proof.
- Used isolated fixture DB copied from earlier review. No real downloads or
  user-file actions. First test process was explicitly stopped after a computer
  tool minimize/restore recovery issue; the two later processes crashed on
  Settings and are not running. This distinguishes teardown from the crash.
- Settings form, About/Add transitions, popup edges, full DPI matrix and keyboard
  workflow remain unverified because Settings crashes. No new release build was
  run; reviewed author-provided native release by matching its hash.
- Source of supplied handoff archived as
  `antigravity-gui-pass1-handoff-2026-11-04.md`.

Antigravity should claim source ownership, address G1 first, then G2-G5 in focused
local commits, regenerate Slint by raw UTF-8-safe copy and repeat native scenarios.
Codex will review the corrected implementation. Do not start the next coupled
theme/selection batch until these regressions are resolved.
