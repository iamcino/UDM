# UDM UI 2027 implementation evidence

Assigned worktree C:/projects/UDM-UIW, branch zed/ui-2027, clean base 7a1432a.
Gateway task 20261205T072610-5eda1d claimed by Zed. Eight ordered units;
no merge, version bump, release, updater or engine behavior change authorized.
Approved inputs: C:/projects/udm-ui2027/ui2027-spec.md and adoption-plan.md;
implementation authority: C:/projects/udm-050/zed-ui2027-spec.md.

Evidence below is actual Windows software-renderer output. Native taskbar,
tray, Firefox toolbar/context menu, Chrome toolbar, maximized/physical DPI
interaction remain Garen's gate; screenshots alone do not mark those PASS.
Local binaries, screenshots and raw logs live in ignored udm-artifacts/ui2027/.
The public-cleanup manifest covers this private report.

## Unit 1/8 - adopt Obsidian tokens and fixed-advance numeric route

- Regeneration: packaging/regenerate-slint.ps1 PASS (pinned Slint 1.18.1).
- GUI suite: test result: ok. 207 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 23.42s; test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.28s
- Evidence: udm-artifacts/ui2027/unit1/ (regen.log, gui-tests.log, PNGs).
- Substitutions/notes: Fixed-advance font substitute: system Consolas, not redistributed. Original light branches, two cino inputs and five saved accent fills retained.
- Callback and model contracts retained. Review the structural audit and the
  final keep-list disposition before claiming complete functional parity.

## Unit 2/8 - restyle sidebar pills and pinned storage card

- Regeneration: packaging/regenerate-slint.ps1 PASS (pinned Slint 1.18.1).
- GUI suite: test result: ok. 207 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 33.68s; test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.57s
- Evidence: udm-artifacts/ui2027/unit2/ (regen.log, gui-tests.log, PNGs).
- Substitutions/notes: Layered-fill glass and inset-edge substitutes; no backdrop blur or desktop sampling. Storage remains used-space data with warning above 90 percent.
- Callback and model contracts retained. Review the structural audit and the
  final keep-list disposition before claiming complete functional parity.

## Unit 2/8 - align sidebar counts and clip the storage wash

- Regeneration: packaging/regenerate-slint.ps1 PASS (pinned Slint 1.18.1).
- GUI suite: test result: ok. 207 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 38.87s; test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.81s
- Evidence: udm-artifacts/ui2027/unit2/ (regen.log, gui-tests.log, PNGs).
- Substitutions/notes: Layered-fill glass and inset-edge substitutes; no backdrop blur or desktop sampling. Storage remains used-space data with warning above 90 percent. Corrective unit 2 follow-up after screenshot review: explicit badge geometry and rounded storage clipping. The initial column-restore failure was 78 live disk-readout pixels; the fixture now freezes that unrelated value and retains full-frame equality.
- Callback and model contracts retained. Review the structural audit and the
  final keep-list disposition before claiming complete functional parity.

## Unit 3/8 - group commands in a floating card and refine menus

- Regeneration: packaging/regenerate-slint.ps1 PASS (pinned Slint 1.18.1).
- GUI suite: test result: ok. 207 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 40.85s; test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.50s
- Evidence: udm-artifacts/ui2027/unit3/ (regen.log, gui-tests.log, PNGs).
- Substitutions/notes: Layered-fill glass and inset-edge substitutes; border-only depth on the command card. Existing menu popup isolation, measured wrapping and command guards retained.
- Callback and model contracts retained. Review the structural audit and the
  final keep-list disposition before claiming complete functional parity.

## Unit 4/8 - add luminous row primitives and numeric table sizing

- Regeneration: packaging/regenerate-slint.ps1 PASS (pinned Slint 1.18.1).
- GUI suite: test result: ok. 208 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 57.35s; test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.55s
- Evidence: udm-artifacts/ui2027/unit4/ (regen.log, gui-tests.log, PNGs).
- Substitutions/notes: Clipped gradient progress and inset row surfaces; row pitch replaces list spacing. Numeric font and auto-fit probes share fixed advances. Existing scrollbar-visible width and horizontal clamp retained. Windows software cap substitute: solid semicircular ends around an inset gradient center because gradient Rectangle radii render square. Capture helpers settle the real 120/180ms transitions before byte-exact comparisons. Card washes use a 6px inset to stay inside rounded frames.
- Callback and model contracts retained. Review the structural audit and the
  final keep-list disposition before claiming complete functional parity.

## Unit 5/8 - refine the status strip with a static activity dot

- Regeneration: packaging/regenerate-slint.ps1 PASS (pinned Slint 1.18.1).
- GUI suite: test result: ok. 208 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 37.55s; test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.50s
- Evidence: udm-artifacts/ui2027/unit5/ (regen.log, gui-tests.log, PNGs).
- Substitutions/notes: Static activity-dot fallback because no existing reduced-motion host signal is available. No timer, invented sparkline or synthetic speed samples.
- Callback and model contracts retained. Review the structural audit and the
  final keep-list disposition before claiming complete functional parity.

## Unit 6/8 - restyle embedded and separate download detail cards

- Regeneration: packaging/regenerate-slint.ps1 PASS (pinned Slint 1.18.1).
- GUI suite: test result: ok. 209 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 52.62s; test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.46s
- Evidence: udm-artifacts/ui2027/unit6/ (regen.log, gui-tests.log, PNGs).
- Substitutions/notes: Inset cards with scrollable metadata and fixed separate-window footer. Fixed-advance font substitute on numeric values; normal label font and semantic value colors retained. Below 600px, separate-detail statistics use one column inside the existing scroll body so numeric values remain readable; 600px default and 720px retain two columns. Five footer controls remain fixed at every tested size.
- Callback and model contracts retained. Review the structural audit and the
  final keep-list disposition before claiming complete functional parity.

## Unit 7/8 - adopt vivid standard glyph assets across the UI

- Regeneration: packaging/regenerate-slint.ps1 PASS (pinned Slint 1.18.1).
- GUI suite: test result: ok. 209 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 47.91s; test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.48s
- Evidence: udm-artifacts/ui2027/unit7/ (regen.log, gui-tests.log, PNGs).
- Substitutions/notes: Reproducible standard glyph assets, real browser marks and existing Icon.enabled fade. See asset provenance and license files.
- Callback and model contracts retained. Review the structural audit and the
  final keep-list disposition before claiming complete functional parity.

