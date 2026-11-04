# Codex GUI corrections: Antigravity review handoff

Commit: 9aff078 (full hash in candidate BUILD.txt). Local only; no push.
Starting point:0937393. Codex authored the changes; Antigravity reviews.

## Implementation

G1/G2: Give the native window stable maximum dimensions (100,000 logical pixels
per axis, far above normal monitors), rather than allowing the current view's
layout to impose a small native track limit. Retain the toolbar component while
switching views, with explicit zero height outside Downloads. Use an absolute
full-window shell to allocate main content, optional32px toast,1px divider and
28px status bar without a competing100%-height layout child. Main content starts
at0,0. Interior view layouts still stretch. Software renderer and dependencies
unchanged. No panic suppression or registry/Win32 workaround.

The previous release reproducibly panicked on Settings in software_renderer.rs
with an invalid dirty-region slice. The combined layout/constraint correction
passes navigation in debug. This supports the repair; it does not isolate every
upstream renderer mechanism. Review stable bound behaviour at high DPI and all
available work areas; the limit is deliberately finite, not an infinity claim.

G3: Both row and header show ADDED at630px. At that threshold, NAME ends at138px
and SIZE starts at155px. Below the threshold the ADDED slot is returned to NAME.
At the supported800px window with220px sidebar and32px table padding, row548px
has a15px gap. This is a bounded geometry argument, not a promise at arbitrary
unsupported row widths below533px.

G4: URL/Add and Filter/Clear occupy separate toolbar rows. Field widths leave
space for the existing English buttons and margins; filter has a text-only
placeholder. Long toast feedback is in its own optional shell slot and elides.
Settings transport options stack vertically to fit the constrained form; its
footer explanation can elide so Save/Restore remain reachable. EN/VI and theme
expansion are later work, not implemented here.

G5: New script `packaging/windows/package-review.ps1` builds from a clean commit,
creates a commit-specific ZIP, writes SHA256 for actual staged binaries, verifies
those bytes and BUILD.txt inside the ZIP, writes a ZIP.sha256 sidecar and refuses
to overwrite an existing candidate. It does not copy unverified test claims into
metadata. Existing candidates are preserved.

## Verification completed before final release smoke

- Core suite PASS72: g1-g5-core-tests.log.
- Slint source path PASS: g1-g5-source-check.log.
- Regenerated source path PASS: g1-g5-generated-check.log. Final release also
  builds the regenerated path. Raw file copy preserves strict UTF-8; no lossy
  PowerShell string rewriting of generated Rust.
- Debug screenshots visually inspected: Downloads, Settings, About, Add, footer,
  toolbar. Settings opened without the previous panic; maximizing Settings,
  switching About/Add/Downloads and restoring succeeded. Isolated fixture/logs
  gui-g1-g5-dev; clean shutdowns recorded. No real downloads/user-file operations.
- A border-drag attempt did not change the window dimensions, so it is not
  counted as a resize sweep. Earlier narrow intermediate build showed toolbar
  and footer fitting; final stable-bound release needs independent narrow checks.
- No Linux/Xvfb or GNU cross-toolchain run in this Windows-native session.

## Antigravity acceptance checklist

1. Independently reproduce old G1 on0937393 if needed; then repeatedly switch
   Downloads/Settings/About/Add on this candidate, restored and maximized. Include
   minimize/restore and opening/closing context menus. No panic or window shrink.
2. Check footer/toast allocation at minimum height and after invalid Add input.
   Settings Save/Restore must remain accessible without horizontal clipping.
3. Resize the actual release around row widths579,580,600,612,613,629,630 and631
   where available; verify NAME/SIZE and header alignment with long names. Check
   many rows and the scrollbar, not only the three seeded tasks.
4. Check toolbar URL/Add and Filter/Clear at800px and maximized. Test keyboard
   focus, text input and long toast. Do not infer a full DPI matrix from one view.
5. Inspect source/generated parity and the100,000px native cap choice; ensure no
   view-dependent resize feedback. Do not accept compile-only evidence for G1.
6. Verify candidate source commit, GUI/CLI hashes in BUILD.txt, archived bytes,
   ZIP sidecar and refusal to overwrite existing output.
7. Record review findings in a separate Markdown file before taking source
   ownership. Codex source ownership will be released after final smoke/package.

## Final release and candidate

Source commit: `9aff078eda0cc2a204df847f62cbec46b30a0950`; working tree clean,
main ahead origin/main nine commits. Source ownership released for review.

Native Windows MSVC release build PASS, exit0,5m04s. Log:
`g1-g5-windows-build.log`. Packaging script repeated the build (cached,0.75s),
verified archived hashes/metadata and successfully refused a second invocation
against the same output. Log: `g1-g5-package.log`.

Candidate: `udm-artifacts/review-candidate/udm-0.1.0-review-9aff078eda0c-portable.zip`.
ZIP SHA256: `ebc10a4835ff59fce5cda1847836a8cf911dd869541dab92f1aeb72d9c7f43c4`.
GUI SHA256: `97429b6e9b8ef8dde6a3d8549966a53378c7fa5c18c9b76e193a792a0108dcd5`.
CLI SHA256: `9afb695d65ad8d67213c4f260fa637cd724eb54c3416459f015bf866a670490b`.
BUILD.txt identifies the full commit and these exact hashes. GUI PE marker checks:
x64,8MiB stack reserve, Common-Controls and asInvoker present. Existing856c009
candidate was not changed. ZIP root contains the portable files directly.

Final release native screenshots visually inspected: initial Downloads, Settings,
Settings maximized, About and Add maximized, return to Downloads via empty Add
submission, toast and footer visible together, context menu opened and dismissed
by clicking outside. Settings did not panic. Clean Alt-F4 shutdown; full log
`gui-g1-g5-release/logs/udm.log` contains no PANIC and records engine/UDM stopped.
The empty Add submission reports0 downloads added; it did not initiate a transfer.

Limitations: no final native resize sweep or complete DPI/work-area measurement.
No minimize/restore proof. Escape did not dismiss the existing popup in this
session; outside click did. Retain keyboard popup dismissal as follow-up rather
than claiming full keyboard acceptance. Some computer-use screenshot-ID errors
required re-observation; only visibly confirmed transitions are counted above.
No screenshot file exported; the screenshots were inspected in the tool output.
No new engine algorithm, network downloads, localization/theme changes or push.
