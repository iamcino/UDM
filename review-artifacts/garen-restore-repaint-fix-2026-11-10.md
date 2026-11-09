# Restore-repaint fix - Garen verification artifact (2026-11-10)

Branch: garen/restore-repaint-fix (base 21ff467)
Commits: claim af862eb, code a231342, fmt 9520d00

## Owner report
2026-11-10 00:33, installed 0.1.0 release on Evo-X1: after the main window returns from minimize, rendering is corrupted - most of the window is unpainted (the window behind shows through), only a few fragments (URL field, list panel, scrollbar) draw. Screenshot supplied by the owner.

## Reproduction (pre-fix build, garen-pc, RDP)
Current build (ed57ea0 content = merged 21ff467 UI) on garen-pc:
- Open: complete frame.
- Minimize, restore via taskbar: +1 s frame complete; +4 s frame corrupted - window frame plus one scrollbar fragment remain, client area see-through to the desktop.
- Corruption persists (identical screenshot minutes later); no self-heal.
- Double-click titlebar (maximize) forces a full repaint: window complete again.
Screenshots (coordinator workspace): rdp-shots/repro-app-open.png, repro-restored-1s.png, repro-restored-4s.png, repro-restored-late.png, repro-after-maximize.png.

## Mechanism
Slint 1.18.1 winit backend with the software renderer paints partial frames (dirty regions only) into a buffer it believes still holds the previous frame (repaint buffer age). Windows discards a window presented content across minimize; after restore, the first frame is full (resize), but the next partial frame repaints only its dirty regions, and the presented damage includes never-repainted area - the compositor shows whatever is behind. Same family as Slint issue #12752 (present_with_damage / buffer age) and the 1.19 changelog entry about partial repaints with the software renderer after a scale change. No app code caused the trigger; the app simply owned no recovery path, and the tray/minimize lifecycle added in G3 made the trigger a daily gesture.

## Fix (crates/gui only)
- ui/app.slint: AppWindow gains repaint-pulse (bool). The window background - which spans the whole window - is root.repaint-pulse ? Theme.bg.brighter(1.03) : Theme.bg; the two states are visually identical, but a flip dirties the full window, so the renderer repaints everything.
- src/state.rs: repaint_guard runs on the existing 150 ms poll (between tray_poll and refresh). It detects the un-minimize transition (is_minimized true to false) and is armed (3 pulses) by every show path: tray Show, ToggleShowHide show branch, show_main_window. While pulses are owed and the window is not minimized, each tick flips repaint-pulse and calls window().request_redraw(). Three full repaints cover single/double buffer rotation.
No engine code. No behaviour change beyond forced repaints in the ~450 ms after the window becomes visible again.

## Verification (fixed build 9520d00, garen-pc, RDP)
- cargo build --release -p udm-gui: exit 0. cargo test -p udm-gui: 2 passed / 0 failed.
- Minimize/restore cycle 1: minimized state confirmed by screenshot; restored frame complete at +1 s and +5 s (identical, stable).
- Minimize/restore cycle 2: restored frame complete at +5 s.
Screenshots: rdp-shots/fix-open.png, fix-c1-min.png, fix-c1-r1s.png, fix-c1-r5s.png, fix-c2-r5s.png.
- Tray hide/show cycle: NOT RUN on garen-pc - the RDP session had no tray icon (Tray::new returned None, the documented tray-less mode), so the close button quit the app instead of hiding. The tray show paths are armed in code exactly like the verified minimize path; a native tray cycle remains for the owner machine or a later session.
- Popup window: same renderer, not covered by this package (it re-renders its content on open and no corruption has been reported there); noted as a follow-up observation, not a claim.

## Remaining risks
- The pulse heals the frame from the app side; the underlying Slint buffer-age issue remains upstream (a future Slint upgrade may make the guard unnecessary - harmless to keep).
- Cost: up to 3 full repaints per visibility transition; negligible for this UI.

## Errata (coordinator, post-review, 2026-11-10)
Two wording corrections to this artifact and the READY note; no code change.
1. Color semantics: Slint Color::brighter(factor) multiplies the HSV value by (1 + factor) (i-slint-core 1.18.1, graphics/color.rs). brighter(1.03) therefore scales the value by 2.03, giving dark #1c1c1e to #39393d and light #ececf0 to #ffffff per the Darius gate (b) evidence - not a 3 percent shift as the text above says. The fix depends only on the two states being distinct colors, which holds in both themes.
2. Resting state: an arm consumes exactly 3 flips, so the repaint-pulse property can rest in the flipped state until the next visibility transition. Measured effect: none - pixel-diffing the coordinator RDP screenshots of restore cycle 1 versus cycle 2 at +5 s (rdp-shots/fix-c1-r5s.png, fix-c2-r5s.png) shows 43 of 1,600,000 pixels differing (noise level), because the app layout covers the root background with child surfaces; the pulse exists to dirty the renderer damage region, not to be seen. Recorded as a known cosmetic non-issue; any tidy-up (even pulse count) would be a separate micro-package.
