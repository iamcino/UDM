# Popup renovation - U0 spec (SUP1943 package 2, claim fe5d05)

Authority: Cino's popup rules (relayed in the SUP1943 dispatch):
the popup body carries NO Close button; closing is by window X
and Esc; the default size showed too little; the buttons were
crowded on one side; use text to icons where fitting. Theme basis:
the cino-ui kit (the same theme U4 migrated the dialog to).

Object: `crates/gui/ui/popup.slint` (`PopupWindow`, exported via
app.slint), driven from `crates/gui/src/state.rs` (toggle_popup /
open_popup / close_popup), fixtures in
`crates/gui/src/popup_tests.rs`.

## Current state (measured 2026-12-07, branch base be74f4d)

- Header row carries a gear TrayButton AND a close TrayButton
  (icon "close") - the in-body Close control Cino ruled out.
- Esc already closes: the content FocusScope maps Escape to the
  close-popup callback; state.rs routes every action callback
  through close_popup, and the tray icon toggles the popup.
- Size: width min(392, available-width); height =
  148 + max(1, rows) * 90 + more-line, capped by available-height.
  The rows area is a Flickable, so on a short work area the list
  scrolls but the header and the action row stay reachable.
- Action row: Open (horizontal-stretch 1, primary) + Update +
  Quit, all text buttons in one row - Open hogs the width, the
  other two crowd at the right. Row actions (pause / resume /
  open folder) are icon-only TrayButtons.
- Styling is local: a private TrayButton component and a raw hex
  palette (#0B0E14, #131822, #3B82F6...), not the cino-ui kit.

## Units

- **U0 - this spec.** Acceptance cases named below; U1 implemented
  in the same package (see the U1 delivery note).
- **U1 - close contract.** Remove the header close TrayButton.
  Dismissal paths, all landing on close_popup: Esc (FocusScope,
  exists), tray-icon toggle (exists), any action callback
  (exists). Focus-loss dismissal is verified on the garen-pc rig;
  if the popup survives focus loss there, U1 adds
  hide-on-deactivate at the Rust layer (state.rs) - the popup is
  frameless, so "window X" is the tray toggle and the OS close of
  the popup window, never an in-body control.
- **U2 - default size.** The default height must show at least 3
  full task rows plus header and action row without scrolling at
  an 800px work area; the height formula's fixed part is re-derived
  from the layout (padding, header, action row, more-line) instead
  of the current 148px constant, and the row pitch comes from the
  row height + spacing (82 + 8). On short work areas the Flickable
  scrolls the rows; header and actions never scroll away.
- **U3 - action layout, text over icons.** Footer: Open / Update /
  Quit share the row by content with even spacing (no single
  stretch hog); all three stay text buttons. Row actions gain
  text: pause / resume / open-folder become icon+text chips using
  the existing pause-label / resume-label / folder-label
  properties (today only accessibility descriptions). Header keeps
  the gear as the single icon-only control (settings-label is its
  description).
- **U4 - cino-ui theme migration.** TrayButton and the raw palette
  are replaced by kit components and KitTheme tokens (the U4
  dialog migration pattern); slint_generated.rs regenerated;
  EN/VI renders at 598 and 360 heights reviewed; full gui suite
  green at default parallelism.

## Acceptance cases

- P-AC1 (U1): popup.slint contains no close control - no
  TrayButton with icon "close", no close label in the body; the
  close-popup callback remains wired to Esc only.
- P-AC2 (U1): behavior test - with the popup shown and focus
  grabbed, an Escape key event fires close-popup exactly once.
- P-AC3 (U2): at an 800px work area and 5 rows, the rendered
  height fits header + 3 full rows + action row (>= 3 rows fully
  visible without scroll).
- P-AC4 (U2): at a 360px work area the action row renders inside
  the window (footer reachable, rows clip/scroll) - the existing
  constrained-viewport fixture extended with a pixel probe on the
  footer band.
- P-AC5 (U2-U4): EN and VI renders at 598 and 360 are nonblank
  (the existing blue-pixel smoke) with no clipped footer text.
- P-AC6 (U3): footer buttons carry their text labels at both
  locales; row chips show icon + text; no footer control is
  icon-only.
- P-AC7 (U4): popup.slint references no raw hex colors outside
  the kit import (grep), and the gui suite stays green.

## Out of scope

Row content and TaskRow fields (owned by the task-list work),
tray icon behavior, update flow routing in state.rs, and any
change to the integration dialog (B11.x).
