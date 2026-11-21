# Sona substitute QA gate — UDM 0.3.1 window/UI completion

- Date: 2026-11-21
- Gate: Sona, substitute independent QA gate (Darius quota-blocked until
  ~2026-11-25). I did not author this package.
- Object: worktree `C:\projects\UDM-031W`, branch
  `garen/0.3.1-ui-completion`, tip `3c64b28`, base `cbe69b2` (0.3.0).
- Contract: spec v4 (`C:\projects\udm-031\spec.md`), amendments 1-2, Zed
  rounds 1-4. Author stage reports are claims; every suite below was re-run
  on this machine.
- No merge, no version bump, no push were performed.
- Gateway: claim `20261121T031810-c520dd`, progress `20261121T035137-d83bfc`.
  Mirrors: `C:\projects\udm-031\sona-gate-*.txt`, `sona-step*.log`,
  `sona-shots\*.png`, `sona-suite-*.txt`, `icon-gallery\*.png`.
- Rig: console session 2, one 1280x800 monitor, 96 DPI (system scale 1.0).
  Chrome for Testing `157.0.8103.78`, Firefox `160.0.1`. Interactive steps
  ran through the `UDM031STEP` scheduled task as Garen; the task's own
  console was hidden before foreground observations.

## Verdict summary

| Unit | Verdict | Basis |
| --- | --- | --- |
| U1 handoff dialog | **PASS (Chrome) / NOT RUN (Firefox leg)** | Live Chrome handoff: 560x460 client, centred outer 352,126 576x499; real foreground; real typing; one raise per head; no re-raise on focus move; successor reuses the window. Firefox handoff did not fire in the rig (finding 5). |
| U2 detail window | **PASS** | Download-only open, exact `(caller,tx)` then u64 bind, 600x360, cascade 24 px, no resurrection after close, state actions act on the engine. |
| U2.6 regression | **PASS** | Controls exist and act: live Pause and Resume changed engine state; Cancel/Retry/Open Folder follow the shared predicate (source + 13 assoc tests). |
| U3 sidebar collapse | **PASS** | Two Settings fields, acknowledged save with revert, conditional children, keyboard button, no filter change; round-trip + save-failure tests. |
| U4 tray | **PASS** | `with_menu_on_left_click(false)`, left Up/DoubleClick -> idempotent Show; live left-click restored a minimised window and a second click kept it visible. |
| U5 Settings layout | **PASS** | UA width clamp 180..420, Extension ID monospace cap 360, browser groups at left edge with icon/dot/separator, destination the only other stretch, exact U8.3 EN text present. |
| U6 top toolbar | **PASS** | Add Download primary opens AddView; strip order Resume/Pause/Cancel/Remove/Open File/Open Folder/Copy URL; selection rules; widths; Clear-finished adjudication below. |
| U7 extension popup | **PASS** | Live Chrome 157 and live Firefox 160 popups: successes not stored/shown, attention + live pending only, log key kept, settings/pending untouched. |
| U8 handoff seamlessness | **PASS** | Garen's measurement accepted: Ask ON shows a persistent Save As (platform limit), Ask OFF none observed; U8.3 guidance shipped and translated. |
| Icons (amendment 2) | **PASS** | Vivid parts + palette, 14 baseline glyphs unchanged, disabled 0.45, 4 gallery captures inspected, contrast >=3:1 on all four surfaces, no `udm-close`. |
| Stage-1 known limit | **ACCEPTED LIMIT** | Stale `No` instead of `Unknown` after a crash until the next probe; a real observed bit is a schema change out of scope. |
| Stage-6 regression | **PASS** | Boot with a live Prepared row: app stays up, no PANIC, dialog presents; live prepare, commit and discard all work; extension intercepts again. |
| Suites | **PASS** | usagi 334/0/4; udm-gui 69/0 both modes; node 26/16/3. |

**Overall: PASS for the gated scope.** One hard interactive cell remains
**NOT RUN**: the Firefox browser-handoff leg (native host registered and the
Firefox popup verified live, but the real download handoff to UDM was not
observed). The other NOT RUN cells are rig limits, listed in finding 5. No
FAIL was found, no product code was changed by this gate.

## Independent suite evidence at 3c64b28

- `cargo build -p udm-gui -p udm-cli -p udm-host --offline --locked`: exit 0.
  The three rig executables were refreshed; `udm.exe` sha256
  `4995683f2cb5573b531dc12f1a829a7f156f424543d1af202a040ab28663de35`
  equals `target\debug\udm.exe`.
- `cargo test -p usagi --offline --locked --no-fail-fast`: exit 0,
  **334 passed / 0 failed / 4 ignored** (23 per-target summaries).
- `cargo test -p udm-gui --offline --locked --no-fail-fast`: exit 0,
  **69 passed / 0 failed / 0 ignored**.
- `cargo test -p udm-gui --offline --locked --no-default-features
  --no-fail-fast`: exit 0, **69 passed / 0 failed / 0 ignored**.
- Extension (node v24.22.1): `handoff.test.js` **26 passed**,
  `background-load.test.js` **16 passed**, `popup-log.test.js` **3 passed**.
- No load-flake fired. The engine suite ran with all rig `udm/udm-host/
  chrome/firefox` processes stopped.

## Evidence by unit

### U1 — handoff dialog presentation

- Source: `handoff.slint` 560/460 default, min 460/360, max 100000, body in
  a ScrollView with the action row outside; `handoff_dialog.rs` computes the
  foreground monitor (fallback cursor, then primary), outer-frame centring,
  one-shot `decide_first_show` / `decide_continuation`, `decide_refresh`
  always `NotNow`.
- Live Chrome handoff (slow localhost payload, extension warmed):
  first presentation at outer `352,126 576x499`, client origin `360,157`,
  client `560x460`; log line
  `handoff: first presentation focused the dialog monitor=Foreground
  x=352 y=126 inner_w=560 inner_h=460 scale=1.0`.
- Foreground: with the harness console hidden, `ForceForeground(Chrome)`
  put Chrome at the foreground (`fg=5439982`); after 4 s the foreground was
  still Chrome and the dialog rect was unchanged (`352,126,576x499`). A real
  click/typing round then restored the dialog and typed `QA` into the lowest
  wide input, changing `slow.bin` to `slow.binQA` (the committed task and
  detail title both show `slow.binQA`).
- Second queue head: while detail 1 was open, a second Chrome handoff
  presented at the same `352,126 576x499`, was foreground, and did not move
  detail 1; the commit re-used the same native window.
- UIA: the window exposes 6 window-chrome elements (title bar, system menu,
  minimize/maximize/close) and **zero content elements**. Interaction used
  pixel-detected rectangles plus real `SendInput`/mouse input, not hand-
  estimated coordinates.
- NOT RUN (rig limits): Vietnamese and light/Auto live matrix, secondary
  monitor and mixed DPI (single 1280x800 @ 96 DPI), and a separate
  "main minimised + UDM in tray" presentation variant. The main window was
  present behind the browser; the app was tray-resident throughout.
- NOT RUN (Firefox): see finding 5.

### U2 — per-download detail window

- Source: `detail_assoc.rs` opens only for `DetailSource::HandoffDownload`;
  `Phase::Waiting { materialize_error }` then `Phase::Bound { task_id: u64 }`;
  mismatched tx, duplicate replies, later different ids and replies with no
  slot are ignored; `closed_by_user` is a tombstone; `observe_present` marks
  `TaskGone` and never replaces the task.
- Live: Download on tx `8bbe...` produced record `committed` with
  `engine_task_id=1`; detail opened at outer `332,176 616x399`
  (client `600x360`), log `waiting for recovery ... cascade=0 focus=true`,
  then `bound to the handoff task ... task_id=1` and `placed once ... focus=true`.
- Cascade: detail 2 at `356,200` (+24,+24) and detail 3 at `380,224`
  (+24 from detail 2); each `cascade=1/2` in the log, all inside the work
  area. Refresh did not move an open detail window.
- Close: Escape on detail 1 removed it, log `detail window closed by the
  user`; it was still absent 3 s later (no resurrection).
- Geometry/min/max, unknown size/ETA and the exact u64 are covered by the
  13 `detail_assoc` tests (both GUI modes).
- U2.6: the action row shows Resume/Pause/Cancel/Open Folder/Close with the
  shared `caps_for_state` predicate. Live pause changed the engine
  (`#3 Paused (320.0 KiB kept for resume)`), the window showed `Paused`,
  `Resume` blue, `Open Folder` enabled; live resume restarted the transfer
  (`#3 slow (1).bin ... 9.54 MiB`). Cancel/Retry/Open Folder decisions are
  unit-tested; Cancel is enabled only while active, Retry only on Failed.

### U2.6 adjudication — Open Folder on Paused

**ACCEPT.** `caps_for_state` enables Open Folder for `Completed | Paused`,
the same predicate the toolbar already uses. U2.6 names Open Folder for
Completed, but on a paused task it only reveals the partial file's folder; it
is not destructive, does not resume or cancel, and keeping one predicate is
what prevents the detail window and toolbar disagreeing. This is a superset,
not a second rule.

### U3 — collapsible LIBRARY/CATEGORIES

- `Settings.sidebar_library_collapsed` / `sidebar_categories_collapsed`
  default false; old JSON loads expanded.
- The header is a focusable NavItem-style button with a kit chevron
  (`chevron-down` expanded / `udm-chevron-right` collapsed); rows are inside
  `if !collapsed`, not `visible:false`.
- `apply_sidebar_toggle` snapshots the flags, saves through
  `Engine::save_settings`, and on error restores the previous pair and toasts;
  Settings save/reset clone the live sidebar flags over any stale form
  snapshot. Tests include
  `failed_save_reverts_the_sidebar_and_leaves_disk_unchanged` and
  `reset_keeps_sidebar_flags_and_restores_other_fields`.

### U4 — tray

- `MENU_ON_LEFT_CLICK = false`; `action_for_icon_event` accepts only
  left-button `Up` and left-button `DoubleClick`; `after_show` always returns
  visible, unminimised. Tests cover right/middle/down/Enter.
- Live: UIA exposed the tray button
  `UDM - Universal Download Manager ...` at `932,752`; after minimising the
  main window, one real left click restored it (`main_visible=True`) and a
  second click kept it visible, with no menu. The native right-click menu and
  Check-for-Updates restore are source/test covered.

### U5 — Settings relayout

- `user-agent` stays under IDENTITY & LOGGING; width `min(form,
  max(180, min(420, text+24)))`, non-stretching, value not truncated.
- Chrome Extension ID: monospace Consolas, `32` cells + 24 px, capped 360 and
  the form.
- Browser groups start at the form's left edge: kit Chrome/Firefox icon,
  checkbox/name, vertically centred dot, flexible status text, Install;
  a separator between the Chrome and Firefox groups; Firefox has no fake ID.
- Destination directory is the only other intentionally stretching text
  field.
- U8.3 static guidance is present in the Chrome group with the exact EN
  wording from spec U8.3 (including `UDM does not read or change this
  setting.`); Vietnamese rendering is tested.

### U6 — top toolbar

- Add Download is primary, uses `Icons.download`, opens existing AddView; the
  duplicate sidebar entry is gone.
- Strip order is exactly Resume, Pause, Cancel, Remove from List, Open File,
  Open Folder, Copy URL; Resume becomes Retry for one Failed task; Cancel is
  a cancel, Remove stays two-step for bulk, Delete File stays context-menu.
- Widths: `url-w = max(240, min(min(600, 0.75*content), content-submit-8))`;
  `filter-w = max(120, min(320, 0.5*content))`; measured count/confirm/clear
  width is reserved; the utility row wraps when it would not fit.
- Visual captures at 1040x640, 800x600 and maximised show the three bands and
  Clear finished; at 800 the toolbar controls are unobscured (the task table
  keeps its existing horizontal scroll, outside U6.5's band promise).
- Selection rules are covered by `toolbar_tests` (state/selection caps are
  published from Rust and the strip disables Cancel/Open/Folder/Copy for
  multi-select).

### U6.4 adjudication — Clear finished vs bulk Remove

**No deviation.** Spec v4 U6.2 and Zed round 1 say: keep Clear finished as a
visible labelled one-step utility, and keep the existing two-step
confirmation/count on bulk Remove. U6.4 (band layout) does not move the
confirmation onto Clear finished; the brief's premise that it did is
inaccurate. The code matches the confirmed spec: Clear finished is immediate,
Remove from List with a multi-selection arms on the first click and removes
on the second, with the selected count in the label.

### U7 — extension popup

- Source: `migrateHandoffLog` filters only `handed-off`, keeps every other
  object in order, returns null for a non-array so the key is left alone;
  `recordAttention` no-ops success; `settle` persists the terminal stage
  before `clearPending` even when record is a no-op; the popup projects
  pending read-only and reconciles by tx; `udmSettings`, exclusions and
  `udmHandoffPending` are not written by the migration.
- Chrome live (real extension, SW warm, popup document opened in a tab):
  seeded `2 x handed-off + aborted(reason) + kept-by-browser + 1 live
  prepared`; the rendered popup showed only `report.pdf / Browser
  cancellation could not be confirmed`, `page.html / Kept by browser`,
  `live.bin / In progress`. Storage after load held only the two attention
  entries in order; both successes were removed; `udmHandoffLog` was not
  deleted; `udmHandoffPending` kept `live.bin`; `udmSettings` still
  `{enabled:true, exclusions:["keepme"]}`.
- Firefox live (Firefox 160.0.1, branch add-on installed as a temporary
  add-on through Marionette, popup opened as a real `moz-extension://` tab):
  the same seed produced the same three rows and the same cleaned storage,
  with `udmSettings` untouched.
- Host registration: the rig had no Firefox host. `udm-host.exe --register
  firefox udm-handoff@cino.pw` (the same binary the Settings toggle spawns)
  wrote `host-manifest-firefox.json` and the HKCU
  `Software\Mozilla\NativeMessagingHosts\pw.cino.udm.handoff.firefox` key.
  The Settings toggle itself was not clicked (finding 5).

### U8 — handoff seamlessness

Garen's measurement is accepted: with Chrome Ask-where-to-save ON the Save As
dialog appeared only after the extension had already cancelled/erased the
download and never dismissed itself (platform modal, no extension-side
suppression); with Ask OFF no Save As window was observed. The design gate
already ruled there is no trustworthy preference/open-prompt signal, removed
the "silent with Ask OFF" guarantee, and chose the U8.3 static guidance. That
guidance is shipped in the Chrome group with a Vietnamese rendering. The
"silent with Ask OFF" sub-claim could not be demonstrated and is not required
by spec v4.

### Icons — amendment 2 / Zed round 4

- `icons.slint`: `IconPart {stroke,fill,ink}`, `IconData.parts`, legacy branch
  unchanged when `parts` is empty, parts painted back-to-front (fill then
  stroke), `enabled ? 1.0 : 0.45`, 24x24 viewbox, 1.4 px stroke, 18 px default.
- `IconPalette` is the only place with hex literals (grep confirms); the 14
  baseline initializers `sliders`..`minus` have no parts and the gallery keeps
  them as legacy cells; the 28 local glyphs + `udm-*` variants are coloured;
  `udm-close` does not exist and `Icons.close` appears on no in-scope surface.
- Four `IconGalleryCapture` frames (dark/light x 1x/1.5x, software renderer)
  were rendered, inspected, and are in `C:\projects\udm-031\icon-gallery\`.
  Baselines, 28 local cells, variants, disabled row and the four surface
  swatches are present; no clipping, all glyphs legible at 18 px.
- Contrast (WCAG ratio of palette inks against composited window, sidebar,
  hover and accent-selected surfaces): every token passes 3:1 in both themes;
  minimum dark `red` 4.20, minimum light `red` 3.56. The `custom-category`
  ink detail sits on a pink fill (2.43 dark / 2.79 light) but is still
  visible in the captures, which the round-4 contract allows for internal
  detail.

### Stage-1 known limit — ACCEPTED

A crash between `reset_progress`'s durable clear and `commit_identity` can
leave a snapshot reading `No` instead of `Unknown` until the next probe.
Spec U2.2 requires Unknown before an authoritative observation; the record
has no separate observed bit, and adding one is a storage-schema change this
package forbids. The window still labels the value as HTTP range support and
does not promise a future resume; the stale value is conservative (it never
claims resume support that is absent). **Accepted limit**, to be revisited
with a schema change if the owner wants an exact observed bit.

### Stage-6 regression — PASS

Commit `3c64b28` copies the tick action out of the `RefCell` borrow before the
match. Live evidence:
- Live prepare with the app running: dialog presented (see U1), Download
  committed task 1, then a second handoff committed task 2 and a third was
  discarded; the app stayed up throughout.
- Boot with a live Prepared row: a scratch data dir containing one Prepared
  row with a future lease, `UDM_DATA_DIR=<scratch>`; app pid 7404 stayed up,
  log had `coordinator serving`, `entering event loop`, one continuation and
  `first presentation focused the dialog ... x=352 y=126 inner_w=560
  inner_h=460`; **no PANIC line**. The dialog was the foreground window.
- Discard from the dialog (Escape) closed it, wrote `discarded`, and opened
  no detail window; a subsequent Chrome handoff was intercepted and presented
  normally.

## Findings

1. **UIA content is empty (method boundary, not a defect).** The handoff
   window exposes only title-bar/system-menu/min/max/close; the detail and
   main windows expose no Slint content either. All content interaction in
   this gate used pixel-detected rectangles on captured frames plus real
   mouse/`SendInput`, never hand-estimated coordinates. A UIA-based harness
   for these windows is not possible on this build.
2. **Open Folder on Paused — ACCEPT (see U2.6).** Superset of the spec wording,
   harmless and consistent with the shared predicate.
3. **Clear finished — NO DEVIATION (see U6.4).** Code matches spec v4 and Zed
   round 1; the brief's premise was inaccurate.
4. **Stage-1 stale `No` — ACCEPTED LIMIT (see above).**
5. **Interactive matrix cells not run (rig).** Single 1280x800/96 DPI monitor:
   no secondary monitor or mixed DPI. Live dialogue coverage is Chrome,
   EN + dark theme; Vietnamese, light/Auto, a separate minimised-main/tray
   presentation, and the Firefox handoff were not driven live. The unit tests
   cover VI/light initialization and the dialog/geometry logic.
6. **Firefox browser-handoff leg — NOT RUN, exact boundary.** Firefox 160.0.1
   with the branch add-on installed temporarily; the native host is registered
   and the Firefox popup was verified live (U7). A Marionette-initiated tab
   navigation to the attachment produced no download; `browser.downloads.
   download` created download id 2, which stayed `in_progress`, but the
   extension wrote no attention/pending entry, `host.log` got no new
   connection and the app journal got no record. The user-path Firefox
   handoff (real link click -> native host -> UDM dialog) therefore remains
   unverified. This is the only hard cell left open.
7. **U8 Ask ON is an accepted platform limit.** The Save As stays until the
   user dismisses it; UDM/extension cannot read the preference or suppress
   the prompt. U8.3 guidance is the mitigation and is present. The old
   "silent with Ask OFF" promise is gone from the governing spec.
8. **Rig note, not a product issue.** On Chrome for Testing 157,
   `--load-extension` works when passed alone; pairing it with
   `--disable-extensions-except` (and the old
   `DisableLoadExtensionCommandLineSwitch` feature flag) silently suppresses
   the extension. The gate used the plain invocation.
9. **Popup was opened as a real extension document**, not the toolbar bubble:
   `popup.html` in a Chrome tab and a `moz-extension://` Firefox tab. It is
   the same document/script that the toolbar bubble renders; the toolbar
   click itself was not exercised.
10. **Stage-6 rig note.** The scratch boot data dir was a copy of the rig
    data with one synthetic Prepared row; the live rig `data` dir was not
    modified. The pre-fix panic lines in the copied log were removed before
    the boot run, and the new log contains none.

## Evidence index

- Live scripts/logs: `C:\projects\udm-031\sona-step1..14*.log`,
  `sona-cdp.js`, `sona-ff*.js`.
- Screens: `C:\projects\udm-031\sona-shots\` — handoff typed frame, detail
  active/paused/resumed, successor dialog, boot-prepared dialog, main at
  1040/800/max, Chrome and Firefox popups.
- U7: `sona-u7-live.txt`, `sona-u7-firefox.txt`.
- Icons: `C:\projects\udm-031\icon-gallery\gallery-{dark,light}-{1x,1.5x}.png`.
- Suites: `sona-suite-usagi.txt`, `sona-suite-gui.txt`,
  `sona-suite-gui-nodefault.txt`, `sona-node-{handoff,background,popup}.txt`.

## Sign-off

No merge, no version bump, no push performed. The tree was clean at
`3c64b28` apart from this verdict file. The gated code is releasable on the
evidence above, with finding 6 (Firefox handoff) and the not-run matrix cells
as the explicit residual risk.
