# Input alignment and download columns — Antigravity handoff

Author: Codex. Commits bce2f14 +21de40f, based on9aff078. Local only, no push.
User specifically requested the four misaligned controls, stronger columns,
divider resizing and double-click fit. Independent Antigravity review pending.

## Changes

Destination, User-Agent, Save to and Expected checksum LineEdit children now have
explicit x/y0 and100% width/height within their existing outer frames. The old
intrinsic-size widgets were centered inside a much larger frame. Bindings and
engine settings are unchanged.

Five data headers (Name, Size, Status, Speed, Added) now have raised backgrounds,
readable labels, visible separators and east-west resize cursors. Drag the7px
divider at a header's right edge to adjust its width; double-click that divider
to fit. Header and row offsets derive from the same five width properties.
Columns no longer silently hide ADDED at a breakpoint. Expanded tables can
scroll horizontally; header and body share that viewport. The vertical body
remains a virtualized ListView; header does not scroll vertically with rows.
Actions has a reserved fixed170px slot; it is not a data-divider resize target.

Widths live in the DownloadsView instance for this GUI session, survive view
switches and are not persisted across restarts. Default Name width uses the
remaining viewport space down to100px; manual sizing breaks that initial binding.
Minimum widths protect controls. Content can exceed the window and is reached
via horizontal scrolling rather than forced shrink/clipping.

Auto-fit scans the current filtered GUI model, including offscreen rows. A single
hidden Slint Text probe measures the same font, not a character-count estimate.
Name fits filenames; Size considers total/received strings; Speed considers
speed/ETA; Status includes percentage allowance; Added fits timestamps. Secondary
name metadata (hash/error) is elided and does not force filename-column sizing.
Measurements happen only on divider double-click; no per-tick hidden rows/history
or engine changes. A row's live speed may grow after a fit; repeat fit if needed.

## Verified before final release smoke

-72 core tests PASS: columns-core-tests.log.
-Source Slint and regenerated Rust checks PASS: columns-source-check.log and
 columns-generated-check.log. Generated output copied as raw strict UTF-8.
-Native debug screenshots inspected. Dragged Name divider from approximately
 x541 to650: header and all rows moved together. Double-clicked its new divider:
 width returned to the measured longest filename, with full longest name visible.
-Settings Destination and User-Agent visibly fill their frames, left-aligned;
 Add Save to and checksum also fill their frames. Viewed Settings/Add maximized.
-Debug fixture gui-columns-dev, no actual downloads/user-file operations.
 Clean Alt-F4 shutdown. Final source also adjusts initial default widths to fit
 the normal viewport before manual expansion; final release smoke follows below.

## Requested independent review

1. Verify all four fields at100/125/150/200% DPI where available: left alignment,
   focus, selection, typing/paste, placeholder, long Unicode paths and checksum.
2. Drag each data divider both directions, minimum width, pointer leaving the
   header and mouse release outside. Check header/row alignment after scrolling.
3. Double-click each data divider with varied names, sizes, statuses, ETA and full
   dates. Test a longest filename outside the visible list viewport and filters
   that exclude it. Empty model must still size from the header/minimum.
4. Validate horizontal scrollbar access to Actions at narrow sizes; vertical
   scrolling on long lists; header fixed vertically; no nested-scroll loops.
5. Recheck Settings/Add/Downloads navigation, maximize/restore and footer to guard
   against the previous renderer panic. Check manual widths survive view changes.
6. Inspect the moving-divider delta math and font probe cost on a large local
   model. This session did not benchmark thousands of tasks or a full DPI matrix.
7. Confirm candidate full commit/hash metadata. No push or stable promotion.

## Resize regression found and corrected during release smoke

The bce2f14 release passed all four input screenshots, Name drag/fit and scrollbar
drag to Actions. It exposed stale negative scroll state after maximize removed
overflow, leaving the beginning of Name clipped. That intermediate candidate is
superseded and is not the final handoff artifact.

21de40f adds a Slint predicate for an invalid horizontal offset and a public clamp
function, invoked from the existing150ms refresh only when needed. No additional
timer or model rebuild. Slint1.6 property-change callbacks are not implemented;
the attempted use was removed and never committed. Native debug verification:
fit Name to create overflow, drag horizontal scrollbar fully right, maximize;
Name and the first characters are fully visible again. Clean shutdown.
Final source/generated checks PASS; columns-scroll-{check,generated-check}.log.

Additional review focus: scroll right then maximize, fit/shrink a column that
removes overflow, restore to a narrower window, and switch views while scrolled.
Horizontal wheel input was not confirmed to move the outer viewport; scrollbar
drag was confirmed. Treat wheel forwarding through the nested ListView as a
follow-up rather than claiming every input method is supported.

## Final handoff artifact and native smoke

HEAD: `21de40f767d00b2941fa0507658d109d9919140f`, clean main ahead origin11,
no push. Codex source ownership released; Antigravity may begin independent review.

Final native MSVC release build PASS,10m21s, exit0. Log:
columns-final-windows-build.log. Packaging rechecked the build (cached0.64s) and
verified archived binaries plus BUILD.txt; columns-final-package.log.

Candidate: `udm-artifacts/review-candidate/udm-0.1.0-review-21de40f767d0-portable.zip`.
ZIP SHA256: `7897372454301c75cb03c678452cd867539f24c80bd325953c9a34e18159fc8f`.
GUI SHA256: `da3658a6bdca9cc539b382cd53f08d7ead3b6cccc38b17911d6e9783ac139a2b`.
CLI SHA256: `9afb695d65ad8d67213c4f260fa637cd724eb54c3416459f015bf866a670490b`.
Full commit and binary hashes are in BUILD.txt; ZIP checksum sidecar present.
PE marker inspection confirms GUI x64,8MiB stack, Common-Controls/asInvoker.
Old candidates preserved, including the superseded bce2f14 package.

Final release screenshots visually inspected: normal-window headers and Actions,
Name divider double-click fitting the full longest filename, scrollbar dragged
to the right, maximize restoring the first column and complete filenames, Settings
Destination/User-Agent fully spanning their frames and aligned left, Add Save to/
Expected checksum fully spanning their frames and aligned left. Native debug and
earlier release also verified Name drag resizing. Final log gui-columns-final/
logs/udm.log records clean engine/UDM shutdown and no panic. No GUI left running.

No Linux/Xvfb/GNU cross-build, full DPI matrix, long-list benchmark or complete
keyboard/mouse-wheel matrix claimed. Native Windows validation used. Screenshots
were inspected in tool output, not exported as files.72 core tests ran before
the GUI-only offset follow-up; core source did not change in either commit.
