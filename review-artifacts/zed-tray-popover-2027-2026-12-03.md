# Zed tray popover 2027 — 2026-12-03

Branch: `zed/tray-popover-2027`, clean assigned base `b80aa24` on `garen/0.5.0-queues-speed`. No merge, version bump, tag or release.

The source package is implemented and automated GUI gates pass. **Native interaction acceptance remains OPEN.** Do not call the headless images a physical tray-click proof.

## Changes against the grounded popup

Read `C:/projects/UDM-041W/crates/gui/ui/popup.slint` and the assigned branch's popup/tray wiring before editing. The old popup was 348×336, corner-anchored, with compact rows; left tray click raised the main window and right click opened a native menu.

- Obsidian `#0B0E14`, elevated `#131822`, `#ffffff14` hairlines, electric-blue progress gradient, 120 ms hover transitions, per-download Bento cards, aggregate speed header and monospaced speed/ETA numerals.
- Preserve pause/resume, Escape/close, empty/more states, Open UDM and live 150 ms refresh. Add folder actions, update notice and Quit. Root string properties preserve the existing Rust EN/VI funnel because the main window owns the I18n callback.
- Shared `@cino-ui` `Icon`/`Icons` paths supply glyphs and accept the separately coordinated glass asset package. This branch does not copy unapproved candidate assets or alter browser logos.
- A constrained task viewport scrolls while the footer stays reachable. Reuse the row model and update changed rows so polling does not restart hover/progress transitions.
- Preserve `PopupWindow`'s existing Rust API name. Captures are `slint::Weak<PopupWindow>`; callbacks back to `Gui` use `Rc::Weak`. No worker, extra runtime, strong cycle or blocking event receive.

## Positioning and focus

Both left and right `TrayIconEvent::Click` releases preserve the event's physical point and icon rectangle. Monitor selection uses that captured point, rather than the cursor position 150 ms later. `GetMonitorInfoW` supplies that monitor's work area, with the existing primary-work-area fallback.

Only design sizes and the 8 logical-pixel gap scale with DPI. Desktop coordinates remain physical, including negative origins. Top/left/right taskbars place on their work-area side; bottom/overflow icons place above the icon. Clamp the entire window to the captured work area. Missing icon rectangles fall back to the click point. Repeated placement accommodates first-show and asynchronous per-monitor DPI changes; window size is capped to the available area.

The native mouse menu is detached: its right-button menu would steal focus before the right-release event is drained. Both mouse buttons now open the requested popover. Bulk pause/resume and update checking remain in the main window; existing tray tooltip/update-badge refresh remains. Double-click-specific Show behavior is replaced by the click popover behavior.

Native winit `Focused(false)` queues a Weak-only closure through `slint::invoke_from_event_loop`. It invokes the existing close callback after the native dispatcher returns. A fresh native `has_focus()` check ignores stale losses from before a later activation. Slint FocusScope now handles Escape only, avoiding closes when keyboard focus moves between child controls.

## Verification

- `packaging/regenerate-slint.ps1`: PASS, generated Rust committed.
- `cargo test -p udm-gui --locked --offline --no-fail-fast`: **203 passed / 0 failed**.
- `cargo build -p udm-gui --locked --offline`: PASS, native Windows x64 MSVC, PE32+ checked. Four existing Rust dead-code warnings and pre-existing downloads.slint deprecation warnings remain; no new warnings from this package.
- `cargo check -p udm-gui --no-default-features --locked --offline`: PASS, verifies the checked-in generated source.
- `cargo test -p usagi --locked --offline --no-fail-fast`: **539 passed / 0 failed / 4 ignored**, exit 0 on the final complete rerun. First full run was 538/1/4: unchanged `b1_admission_characterization::an_explicit_resume_pumps_admission_immediately_and_jumps_the_queue` timed out waiting for lane 3 completes at line 219. Isolated whole target rerun was 8/0, then the complete suite was green. No engine source or existing test changed.
- Pure positioning tests cover all taskbar edges, 100/125/150/200% scales, monitors above/left/right of the primary, corner clamping, oversized windows and missing rectangles. Event tests fence both button releases and ignored press-downs. Model-continuity test checks real Slint model identity and updated speed/progress.
- Four headless popup screenshots (EN/VI, 598 and 360 logical-pixel heights) were rendered and visually inspected. Review caught and fixed a centered progress fill and untinted close icon. These use the existing MinimalSoftwareWindow harness; Xvfb is not available on this Windows seat.

## Native rig and outstanding proof

Final binary: `udm-artifacts/tray-popover-2027/udm.exe` (debug, unsigned, no release). SHA-256 `e0f52ca2173ccaabb6dccf8cb834a0b492d1a2e2091f7c11820caa9f69751739`.
Local evidence directory: `udm-artifacts/tray-popover-2027/` (ignored): final PNGs, native main-window capture, build/regeneration/generated-source/GUI logs and manifest. These binary artifacts are **local only**, not available merely by cloning the private branch.

Isolated portable rig is `C:/projects/udm-tray/rig/udm.exe`, using its own data/download dirs and three CLI-created paused localhost downloads. Updater checks are off in this test installation. Local varying-rate HTTP server: `127.0.0.1:18767`, script `C:/projects/udm-tray/rig/server.py`.

Native final binary started, initialized its tray and entered its event loop; screenshot captured. The Windows helper twice failed activation with **`failed to activate captured window`** (including fresh selection/recovery), and its app/window inventory does not expose the taskbar. No synthetic message injection or simulated click is labeled as a real tray click. One manual click was requested from the user and reported to Garen.

Remaining Garen/Darius acceptance: left and right tray clicks open anchored popup; resume a row and capture two live speed/progress samples while open; click outside hides; Open UDM and Quit work; second physical DPI/monitor if available. Actual second-DPI and multi-monitor native acceptance is NOT RUN. Native Windows build substitutes for the Linux cross-build protocol; no Linux/MinGW cross-build was claimed.

Gateway claim `20261203T160849-18f612`; component-compiles `20261203T161552-f67349`; rig blocker/status `20261203T162346-ab16b2`. Source landed as `1bf65fb`, pushed to `origin/zed/tray-popover-2027`; working tree was clean after push.

Both the final rig-status repost and the post-push landing report failed with SSH connection timeouts to the gateway. Earlier claim, component and blocker receipts above remain valid. The pushed branch and this committed handoff carry the final result. The isolated rig and localhost server are intentionally left running for the requested manual acceptance.
