# Sona QA gate — UDM 0.3.2 field fixes

- Date: 2026-11-21
- Worktree: `C:\projects\UDM-032W`
- Branch: `garen/0.3.2-field-fixes`
- Tip at gate: `5ab1793` (`chore(gui): regenerate slint output`)
- Base: `1dae207` (private main)
- Diff: exactly 6 files, working tree clean before and after the gate
- Verdict: **FAIL** — one acceptance item fails (F6 restore path); no merge,
  no version bump, no push performed.

## Summary

| Item | Verdict | Short evidence |
| --- | --- | --- |
| F1 Sidebar alignment | **PASS** (with note) | Every LIBRARY/CATEGORIES row now has its icon ink at x=26..39; both headers collapse/expand and persist. Note: the header's section mark sits one 16px disclosure column right of the row icon column (x=42..53); the header's leading chevron is at x=23..32. The reported "staggered toward the middle" defect is gone. |
| F2 Browser icons | **PASS** (one evidence gap) | Chrome/Firefox redrawn as fill-only marks; recognizable at 18px and at 27px in the dark and light gallery; 46/48 glyphs are byte-identical to base and only `chrome` + `firefox` changed; the only palette change is the `paper` token. The required real Settings-page screenshot could not be captured because the Settings ScrollView did not accept injected wheel/scrollbar input in this session (see Evidence gap). |
| F3 Detail values | **PASS** | Values render 13px/600 against faint 12px/400 labels in the per-download window, the main-window row detail panel, and the About view. |
| F4 Button icon/text alignment | **PASS** | Ink-centre delta: Add Download 0.5 px, Clear finished 0.0 px. The icon-only StripButtons remain centred. |
| F5 Detail window height | **PASS** (with note) | Default client 600x292 (outer 616x331), min client 480x280, window resizes both ways, second detail window is +24/+24 from the first. No content void. |
| F6 Minimize-to-tray | **FAIL** | Enable via Settings + Save then minimize hides the window in 136–167 ms (correct); disable + Save then minimize stays minimized (correct). With the setting enabled, a tray left-click is handled as `action=Show` but the window stays invisible for 5+ s. |
| Regressions — suites | **PASS** | usagi 334 passed / 0 failed / 4 ignored; udm-gui default 69/0; udm-gui `--no-default-features` 69/0. |
| Regressions — version resource | **PASS** | `udm.exe` FileVersion `0.3.1.0`, ProductVersion `0.3.1` (crate 0.3.1). |
| Regressions — handoff/detail smoke | **PASS** | Handoff prepare → Browser download dialog → Download commit → detail window; detail closes cleanly (`detail window closed by the user`). |
| Regressions — tray left-click | **FAIL** | Same root as F6: the tray `Show` action does not return the hidden window. |

## Method

- Build: `cargo build --offline --locked -p udm-gui -p udm-cli` (debug).
- Suites: `cargo test --offline --locked` for `usagi`; `udm-gui` with default
  features and with `--no-default-features` (`--no-fail-fast`).
- Live work ran in the interactive console session (session 2) through the
  `UDM032STEP` scheduled task, never over SSH. Captures used
  `CopyFromScreen` from the foreground window and `PrintWindow` where noted.
- Gallery: a scratch crate compiled the repo's own
  `crates/gui/ui/icon_gallery_capture.slint` against the repo
  `vendor/cino-ui/index-compat.slint`, with `Window::take_snapshot()` at
  `SLINT_SCALE_FACTOR=1` and `1.5`, dark and light.
- Scratch/evidence: `C:\projects\udm-032\` (crate `gallerycap\`,
  `shots\`, `gallery\`, step logs). Artifacts are listed per item below.

## Per-item evidence

### F1 — Sidebar alignment

- `git diff 1dae207..HEAD -- crates/gui/ui/app.slint` shows exactly the two
  `alignment: center → start` changes (NavItem line 22, SidebarSectionToggle
  line 89).
- Live dark-theme capture `shots\f1-main.png`; 3x crop
  `shots\f1-sidebar-3x.png`.
- Measured saturated-icon ink columns: All Downloads 27..38, Active 26..39,
  Completed 28..37, Failed 26..39, Active downloads 26..39, All categories
  26..39, Documents 28..37, Music 28..37, Videos 27..38. One column.
- Header rows: chevron ink 23..32, section mark ink 42..53 (library and grid),
  i.e. the mark is one 16px disclosure column right of the row icons. This is
  the pre-existing header geometry, not a centring regression; the rows no
  longer centre.
- Collapse/expand: `shots\f1-library-collapsed.png`,
  `f1-library-expanded.png`, `f1-categories-collapsed.png`,
  `f1-categories-expanded.png`; the chevrons flip and the state persists to
  the database (sidebar collapsed on the last render and was restored).

### F2 — Browser icons

- Diff: only `chrome` and `firefox` blocks plus the `IconPalette.paper`
  token (`#ffffff`, commented as theme-invariant brand white). No other
  palette entry changed.
- Glyph byte audit (`C:\projects\udm-032\glyph-audit.txt`): 48 glyphs on both
  sides; 46 identical after line-ending normalisation (all 14 baseline
  glyphs are in that set); changed = `chrome,firefox`; added/removed none.
- Gallery frames (824x1040 at 1x, 1236x1560 at 1.5x):
  `gallery\gallery-dark-1x.png`, `gallery-light-1x.png`,
  `gallery-dark-1.5x.png`, `gallery-light-1.5x.png`.
- Zoomed crops: `gallery\crop-icons-dark-1x-8x.png`,
  `crop-icons-light-1x-8x.png`, `crop-icons-dark-1.5x-6x.png`.
  Chrome reads as the three-segment mark with white ring and blue hub;
  Firefox reads as the orange fox around the blue globe with the violet
  crescent. Both are recognizable at 18px (Settings size) and at 27px.
- Contrast sanity: saturated brand inks on both `Theme.window-bg` values;
  the white ring is bounded by the coloured segments, so it does not wash
  into the light theme.
- `paper` judgement: acceptable. It is a brand colour used by a brand mark,
  is declared once in `IconPalette` with a comment, and is not a theme
  surface token. No other way was needed.
- Evidence gap: the real Settings → BROWSER INTEGRATION page could not be
  scrolled in this session. Wheel injection, track clicks, thumb drags, and
  Page Down over the Settings ScrollView all left the form at the top; a
  taller window via `PrintWindow` painted only the on-screen viewport. The
  Settings rows use the same `Icons.chrome` / `Icons.firefox` at 18px
  (`views\settings.slint:330,425`), which the gallery covers at 18px. This
  is an automation limitation, not a code finding; if the owner requires the
  page capture, rerun with a session that accepts wheel input.

### F3 — Detail window values

- `widgets.slint:168-169`: value font 13px, weight 600; label remains 12px
  faint (`text-faint`).
- `shots\f5-detail-default.png`, `f5-detail2-default.png`,
  `f5-detail-fields-2x.png`: values (`Completed`, `1.91 MiB`, `100%`, URL,
  destination) read clearly stronger than the labels.
- Shared surfaces: `shots\about.png` (About mode/data directory/database
  rows) and `shots\main-row-detail.png` (main-window row detail panel with
  Progress/URL/File/Destination/Error and the right column) both lay out
  correctly; the error value uses the red value colour and elides.

### F4 — Button icon/text alignment

- `app.slint:268-278`: the 16px Icon is inside a 16px `VerticalLayout` with
  `alignment: center`.
- `f1-main.png` measured ink boxes:
  - Add Download icon y=49..60 (centre 54.5), text y=50..58 (centre 54.0),
    delta **0.5 px**.
  - Clear finished broom y=121..131 (centre 126), text y=122..130 (centre
    126), delta **0.0 px**.
- Crops: `shots\f4-add-button-5x.png`, `f4-clear-button-5x.png`.
- Other LabeledIconButton users: only Add Download in the toolbar. The
  icon-only StripButtons in the same toolbar are visually centred
  (`final-main.png`, `main-row-detail.png`).

### F5 — Detail window height

- `detail.slint:22,24` preferred-height 292, min-height 280;
  `detail_assoc.rs:27,29` `DETAIL_DEFAULT_LOGICAL_H=292.0`,
  `DETAIL_MIN_LOGICAL_H=280.0`; tests updated (292).
- Live: `shots\f5-detail-default.png` is outer 616x331 → client 600x292.
  Content ends at the progress bar and action row; no large void.
  (`f5-detail2-default.png` is the same geometry.)
- Resize: request 496x319 → outer 496x319 / client 480x280
  (`f5d3-min-clean.png`); request 760x520 → 760x520 (`f5-detail-large.png`).
- Cascade: first detail outer origin (332,210); second (356,234) —
  exactly +24/+24 (`step-detail2.log`).
- Long-content at minimum height: a handoff to a 420-character 404 path
  produced a long wrapped error. At 480x280 the body overflows horizontally
  because the URL token is unbreakable; a horizontal wheel changed 1542
  sampled pixels (`f5d3-min-clean.png` → `f5d3-min-hscroll.png`). There is
  no vertical overflow at 280 for the normal field stack; the min height
  still fits it. The long-token horizontal overflow and the resulting field
  shift are identical at the default size, so they are not introduced by
  the height change. Not a regression against the 0.3.1 base.

### F6 — Minimize-to-tray (FAIL)

Real user path, `shots\f6c-settings-disabled.png` / `f6final`:
1. Settings → `Minimize window to the tray` checked → Save.
2. Minimize the main window (`SW_MINIMIZE`): `IsWindowVisible=false`,
   `IsIconic=true` at **167 ms** (first run) and **136 ms** (repeat); the
   window is absent from the visible-window list. Correct.
3. Tray left-click: the app log records
   `2026-11-21T11:16:39.143324Z INFO udm::state: tray action handled action=Show`
   (`gate-data\logs\udm.log`), but `IsWindowVisible` stayed **false** for
   the next 5 s (`step-f6restore3.log`: visible=false at the 5 s check).
   No capture of a returned window exists. The restore path fails.
4. Disable the setting → Save → minimize: the window stays minimized
   (`visible=true, iconic=true`), i.e. the disabled branch is correct.

Environment note: the UDM icon was not present in the notification area or
the overflow flyout on this machine until the per-user Windows tray
preference was promoted (`HKCU\Control Panel\NotifyIconSettings\1226102709982764946`,
`IsPromoted=1`). Before that, Windows had registered the icon
(`InitialTooltip`) but hidden it. This is a per-user Windows setting, not a
UDM change; it is recorded so the restore result is not misread. After
promotion the icon is visible and the click reaches the app (the `Show`
log line proves delivery). The failure is after the action is handled.

Likely area for the owner (not fixed by this gate): `show_main_window`
(`state.rs:1019`) calls `ui.window().show()` / `set_minimized(false)` after
the minimize-to-tray hide, but the native window stays hidden; the poll
watcher (`state.rs:929-947`) runs before the tray actions and may re-hide
on the next tick. The exact interaction needs a targeted fix and a re-gate.

### Regressions

- Version resource: `target\debug\udm.exe` FileVersion `0.3.1.0`,
  ProductVersion `0.3.1`; workspace/crate version `0.3.1`.
- Suites (exit 0 each; logs `gate-suite-*.out.txt`):
  usagi 334 passed / 0 failed / 4 ignored; udm-gui default 69/0;
  udm-gui no-default-features 69/0.
- Handoff: `handoff-prepare.ps1` (`prepare`, browser_cancelled=true) →
  `Browser download` dialog (`shots\handoff-dialog.png`) → Download commit
  → engine task completed, detail window opened. The first attempt used
  `browser_cancelled=false`, which the dialog correctly rejected with
  "commit requires a prepare-time browser-cancelled attestation" — harness
  error, not a product defect.
- Detail open/close: closed via WM_CLOSE; log
  `detail window closed by the user` for all three windows.
- Tray left-click: fails with the same `action=Show` → still hidden result
  as F6.

## Conclusion

The package is **not merge-ready**. F1, F2 (glyph work), F3, F4 and F5 are
verified; the build, suites and version resource are green. F6 fails the
required restore-via-tray path: the setting correctly hides the window on
minimize and the disabled branch correctly stays minimized, but the tray
Show action does not bring the window back. The tray left-click regression
smoke fails for the same reason. No merge, no version bump, no push was
performed; this verdict file is the only tree change.

Evidence root: `C:\projects\udm-032\` (logs, `shots\`, `gallery\`,
`glyph-audit.txt`, `gate-suite-*.out.txt`).
