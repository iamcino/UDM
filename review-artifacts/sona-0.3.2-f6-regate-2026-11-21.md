# Sona F6 re-gate — UDM 0.3.2 minimize-to-tray restore (corrected method)

- Date: 2026-11-21
- Worktree: `C:\projects\UDM-032W`
- Branch: `garen/0.3.2-field-fixes`
- Tip at re-gate: `eb266dd` (docs-only verdict commit on top of build `5ab1793`)
- Scope: **F6 only** (minimize-to-tray restore). F1–F5 and the regression
  results from `sona-0.3.2-gate-2026-11-21.md` are not re-opened and stand
  as PASS.
- Verdict: **PASS** — both hidden states (minimize-to-tray and
  close-to-tray) restore from the overflow-flyout UDM icon with the Show
  action confirmed in the app log; the disabled leg still stays on the
  taskbar.
- No merge, no version bump, no push. This verdict file is the only tree
  change.

## Why this re-gate

The 2026-11-21 gate clicked the UDM **taskbar button** (the UIA button
named `UDM - Universal Download Manager (no telemetry, no admin) - N
running window` at about (927,752)), not the tray icon. Garen reproduced
F6 with a delivery oracle: a click counts only if the app log gains a
`tray action handled action=Show` line within ~2 s. With that oracle the
real icon (overflow flyout, `UDM - Universal Download Manager`, about
(950,655), 40x40) restores both hidden states. This re-gate repeats the
restore legs with the oracle.

## Build under test

- `C:\projects\gui-e2e\udm.exe` (portable rig, `udm.portable` marker),
  the same branch build Garen reproduced on (`5ab1793`); the branch tip
  `eb266dd` is the docs-only gate commit and changes no code.
- SHA-256 `eadad75a01ee638daaac5541b8a4aa538d0e52ad197e152170a2ecddcbcb2ab4`.
- FileVersion `0.3.1.0`, ProductVersion `0.3.1` (crate 0.3.1; the
  `0.3.2` is the field-fix branch, not a bumped version).
- Data dir: `C:\projects\gui-e2e\data` (`portable=true`); oracle log
  `C:\projects\gui-e2e\data\logs\udm.log`.

## Method

- Live work ran in the interactive console session (session 2) through
  the `UDM032STEP` scheduled task, never over SSH.
- Window under measurement: hwnd captured from the same running instance,
  moved to (0,0) 1280x745, visible before the hide.
- Click delivery oracle: after a click in the overflow flyout, poll the
  app log for a **new** `tray action handled` line for up to 2.2 s. If no
  line appears, the click missed and is retried; no product result is
  recorded from a missed click.
- Overflow flyout: the chevron is the UIA button `Show Hidden Icons`
  (or `Show Hidden Icons Hide` when open) at (1034,752), 32x48. The real
  icon is the flyout button `UDM - Universal Download Manager` at
  (950,655), 40x40; clicks used its centre (970,675).
- After a verified Show, the captured hwnd was sampled every 100 ms for
  4 s; PASS = `IsWindowVisible=true` and `IsIconic=false` reached within
  2 s of the logged Show and stable for the remaining samples.
- The restored surface was also checked for content (`PrintWindow`
  PW_RENDERFULLCONTENT 2.5 s after Show, plus a raised screen capture).

## Per-leg evidence

### Leg A — enable + Save, minimize-to-tray, overflow-flyout restore

Setup (same instance): Settings → WINDOW showed
`Close window to the tray` and `Minimize window to the tray` already
checked from earlier runs; both were re-asserted and **Save** was clicked
(the form showed the `settings saved` toast). Checkbox states were read
from the rendered indicator (red = on) at (254,421) and (254,453).

Minimize (`SW_MINIMIZE`):

- Main run `f6-regate-result.txt`: `vis=True ico=False`
  → `t+21ms vis=False ico=True`; hidden at 32 ms.
- Confirmation run `f6-confirm-result.txt`: `t+13ms vis=True ico=True`
  → `t+125ms vis=False ico=True`; hidden at 125 ms.
- Both are inside the required 1 s.

Delivery and restore, confirmation run (chevron-forced: flyout was
closed, `Show Hidden Icons` clicked, flyout found, icon clicked):

- chevron (1034,752) → flyout button
  `[UDM - Universal Download Manager] x=950 y=655 w=40 h=40`
  → click at (970,675).
- App log: `2026-11-21T13:25:06.228624Z  INFO udm::state: tray action
  handled action=Show` (459 ms after the click).
- First post-oracle sample, taken 299 ms after the Show line:
  `legA t+5ms vis=True ico=False`.
- Stable: `restored=60ms stable=True samples=36 final vis=True
  ico=False` (the 36 samples cover ~3.6 s).

Main run (flyout was already open and was clicked directly):

- App log: `2026-11-21T13:23:24.959051Z ... action=Show` (496 ms after
  the click).
- First post-oracle sample, taken 341 ms after Show:
  `legA t+0ms vis=True ico=False`; `restored=7ms stable=True
  samples=37`.

Screenshots: `C:\projects\udm-032\shots\f6regate-legA-hidden.png`
(hidden; only the taskbar/console visible),
`f6regate-confirm-legA-hidden.png`,
`f6regate-confirm-legA-restored.png`.

### Leg B — close-to-tray (WM_CLOSE) restore

- `WM_CLOSE` (0x0010) sent to the visible main hwnd with
  `close_to_tray=true`: `alive=True vis=False ico=False` after 900 ms —
  the app stayed alive and hidden without minimizing.
- The overflow flyout was open after Leg A; it was closed with the
  chevron (`Show Hidden Icons Hide`), confirmed `flyout found=False`,
  then reopened with the chevron (`Show Hidden Icons`) and the UDM icon
  at (950,655) was clicked at (970,675).
- App log: `2026-11-21T13:25:19.120541Z  INFO udm::state: tray action
  handled action=Show` (385 ms after the click).
- First post-oracle sample, taken 163 ms after Show:
  `legB t+0ms vis=True ico=False`.
- Stable: `restored=3ms stable=True samples=37 final vis=True
  ico=False`.

Main run: WM_CLOSE → `alive=True vis=False ico=False`; Show logged at
`13:23:32.530568Z` (399 ms after the click); first post-oracle sample
`legB t+0ms vis=True ico=False`; `restored=1ms stable=True samples=37`.

Screenshots: `f6regate-legB-hidden.png`,
`f6regate-confirm-legB-hidden.png`,
`f6regate-confirm-legB-restored.png`.

### Leg C — disabled leg (minimize stays on the taskbar)

- `Minimize window to the tray` unchecked at (254,453) (verified
  off), `Close window to the tray` still on, **Save** clicked
  (`f6regate-legC-saved.png` shows the unchecked box and the
  `settings saved` toast).
- `SW_MINIMIZE` then sampled for 2.5 s: `t+0ms vis=True ico=True`
  unchanged to the end; `hiddenWhileDisabled=False`. The window stayed
  minimized on the taskbar, never hidden.
- Rig state was restored afterwards (`Minimize window to the tray`
  checked and saved) so the e2e data dir is back to
  `minimize_to_tray=true`, `close_to_tray=true`.

### Restored surface content

- `f6regate-content-result.txt`: after a chevron-driven restore
  (`Show` logged `13:27:07.756315Z`), `2.5s after Show vis=True
  ico=False`; `PrintWindow` succeeded at 1280x745.
- `shots\f6regate-content-restored-print.png` and
  `f6regate-content-restored-raised.png` show the full populated
  download list (5 completed rows, sidebar and footer), not a black or
  stale frame.
- Note: the debug build is a console-subsystem binary
  (`debug_assertions`), so its black console window can sit over the GUI
  after a hide/show until the GUI is raised. This is a debug-only build
  artifact: `main.rs` sets `windows_subsystem = "windows"` for release,
  and the release GUI has no console. It does not affect the measured
  `visible/iconic` state. The release-facing behaviour is the window
  content shown by `PrintWindow`.

## What failed before, and why it is not a product failure

The earlier FAIL came from clicking the taskbar button at (927,752),
which produced no `tray action handled` line for that click. The taskbar
button is not the tray icon; the real icon is in the overflow flyout.
With the flyout icon and the log oracle, both restore legs pass on the
first delivered click (and again on the chevron-forced confirmation).

## Verdict

**F6: PASS.**

- Enable + Save then minimize hides the window in 32–125 ms (correct;
  the previous gate measured 136–167 ms).
- Overflow-flyout UDM icon → `action=Show` logged in 385–496 ms → the
  captured hwnd is `visible=true, iconic=false` on the first sample after
  the log line (≤ 341 ms after Show) and stable for ~3.6 s.
- The same holds from the close-to-tray hidden state
  (`visible=false, iconic=false`, app alive).
- Disabled leg: minimize stays on the taskbar (visible+iconic, not
  hidden).

No merge, no version bump, no push. F1–F5 and the regression results from
`sona-0.3.2-gate-2026-11-21.md` stand as recorded.

## Evidence root

`C:\projects\udm-032\`:

- `f6-regate-result.txt` — main run (enable/Save, Leg A, Leg B, Leg C)
- `f6-confirm-result.txt` — chevron-forced Leg A and Leg B confirmation
- `f6-content-result.txt` — restored-surface PrintWindow check
- `f6-probe-result.txt`, `f6-probe2-result.txt`,
  `f6-probe3-result.txt`, `f6-probe4-result.txt`,
  `f6-probe5-result.txt` — harness/probe steps
- `shots\f6regate-*.png` — nav, settings, hidden/restored states,
  Leg C, content captures
- app log lines quoted above from
  `C:\projects\gui-e2e\data\logs\udm.log`
