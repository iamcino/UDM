# cino-ui snapshot used by UDM

Current build: Slint 1.18.1, pinned in crates/gui/Cargo.toml. build.rs maps
`@cino-ui` to `vendor/cino-ui/ui/index.slint`. `index-compat.slint` is gone.
`IconPart` and `IconPalette` resolve from that index. The vendor evidence
sheet now lives at `crates/gui/examples/cino-ui-gallery.slint`, and the
capture windows import `Gallery` from there. The original integration notes
below are historical; the UI 2027 extensions at the end describe later local
changes.

Source: user-provided `slint-ui` library, cino-ui0.1.0, copied2026-11-04.
The source folder had no Git repository, so no upstream commit is claimed.
MIT license: LICENSE. Be Vietnam Pro fonts: ui/fonts/OFL.txt.

UDM uses the real Theme, Lang, AppearanceGroup and TextField components through
`@cino-ui`. The existing UDM token names are an adapter over the shared Theme;
task UI, table geometry, persisted preferences and download strings stay in UDM.
No path to a sibling checkout is required to build or run the candidate.

The original compatibility integration targeted UDM's then-current Slint 1.6.
index-compat.slint imports only the required UI modules and retains compatible
re-export syntax that also builds on the pinned 1.18.1; original
ui/index.slint remains unchanged. This avoids pulling in a second Slint runtime,
frameless window loop, tray or Windows/registry helpers. The source library
outside this repository is untouched.

Local API extension: AppearanceGroup exposes an optional `accents` model passed
to AccentPicker. UDM supplies five contrast-safe fills (blue/green/orange/pink/
purple), maintaining the shared Theme's two inputs: dark and accent. This small
extension can be contributed upstream after independent review. TextField also
constrains its placeholder to the field width and explicitly fills the input
height, preserving UDM's aligned inputs with long EN/VI strings. Swatch uses the
theme label for its selected ring so it remains visible on the light group.

Local icon extension (UDM 0.3.1): `ui/icons.slint` is a local extension of the
snapshot, not an untouched upstream file. The 14 baseline glyphs from `sliders`
through `minus` keep their original initializers. `IconData` gains an additive
`parts: [IconPart]` field (`IconPart` is stroke, fill, and ink). When `parts` is
empty, `Icon` still draws the legacy stroke in `Icon.color` and then the
optional fill. When `parts` is nonempty, those two paths are suppressed and the
parts paint back to front in their own inks. `Icon.color` does not tint parts.
`Icon.enabled` fades the composed icon (opacity 0.45 when false); there is no
second disabled set.

`IconPalette` is a local read-only global. Its tokens follow `Theme.dark` and
introduce no new Theme input. `Theme.accent` and `ui/theme.slint` are unchanged.
Hex literals for these inks live only in that global. Colored local entries
leave the legacy stroke and fill empty.

The local set after `minus` is chevron-down, download, play, pause, stop, trash,
file, folder, link, clear, library, grid, all-downloads, unfinished,
active-downloads, failed, documents, music, videos, images, archives, programs,
disk-images, other, all-categories, custom-category, chrome, and firefox. Chrome
and Firefox are original multicolored Path pictograms in the same geometry, not
brand logos and not copied logo paths. Colored variants of borrowed baseline
slots are appended as `udm-sliders`, `udm-info`, `udm-check`, `udm-refresh`,
`udm-chevron-right`, and `udm-plus`. Call sites choose them explicitly. Finished
and Completed share `udm-check`; Unfinished keeps its own pending glyph. `close`
has no `udm-` variant: it is not on an in-scope 0.3.1 surface.

`index-compat.slint` re-exports `Icon`, `Icons`, `IconData`, `IconPart`,
`IconPalette`, and `Gallery` with the existing 1.6 syntax. `ui/gallery.slint` is
a local evidence sheet, not a shipping surface: the 14 baseline cells, the
recolored local cells, the `udm-` variants, disabled examples, and swatches of
the window, sidebar, hover, and selected surfaces. `ui/index.slint` stays off
the build path. `crates/gui/ui/icon_gallery_capture.slint` is a development-only
window that imports `Gallery` and `Theme` through `@cino-ui` and sets
`Theme.dark`; the shipping window does not show it.

`upstream-files.sha256` is unchanged. It remains the baseline inventory of the
snapshot digests at integration time. Other copied UI/font files remain upstream
originals.

Only this compatibility entry is mapped by build.rs. Future upstream updates must
be reviewed and tested against both UDM Slint compile paths; do not overwrite
the snapshot blindly or silently enable the Rust Windows helpers.


UI 2027 local extension (2026-12-05): the build pins Slint 1.18.1 and maps
index-compat.slint; the historical 1.6 references above describe the original
integration only. Theme still has two inputs. Dark text/surfaces/status colors
now follow the approved Obsidian palette; original light branches and the five
UDM saved accent fills are preserved. Shared group/control radii are 16/8px.
UDM exposes derived flow/glow, spacing, row and control dimensions through its
adapter. numeric-family selects system Consolas on Windows as the fixed-advance
substitute for unsupported OpenType feature selection. No Consolas file is
redistributed. Numeric call sites and their probes are adopted in later units.
The upstream snapshot hash inventory remains unchanged.


UI 2027 glyph extension: IconData adds optional asset/uses-asset fields. Existing
stroke/fill/parts contracts and legacy baseline entries remain valid. The local
UDM glyph entries now use checked-in colored standard Fluent PNG assets and
real Chrome/Firefox marks. Icon still owns the original enabled fade (0.45),
and never tints multicolor assets. Source SVGs, pinned provenance and MIT license
are under assets/glyphs/sources. The offline generator is packaging/
generate-ui2027-glyphs.py. This supersedes the earlier browser-pictogram note.
No new Theme input, runtime dependency or runtime network access is introduced.
The upstream-files.sha256 baseline inventory is unchanged.

KIT REPIN 0.3.1 (2026-12-09, viktor/cino-ui-full): vendor tree refreshed
from 0.2.0 (23e2cd8) to 0.3.1 (ae4032a), slint stays 1.19.1. All 17 base
files and glyph PNGs are byte-identical to the 0.3.1 tag except
ui/index.slint, which keeps its one local export line for frameless.slint
(DOWNSTREAM_EDITED, same posture as at 0.2.0). The 0.3.0 rename is pulled
forward: the six udm-* PNGs and udm-* Icons entries are gone upstream, so
UDM call sites now use the canonical pack names (settings, info-filled,
check-circle, sync, chevron-right-filled, add-circle); UDM-INTEGRATION
history above that names udm-* entries describes the 0.2.0 tree only.
ui/glyphs/sources (Fluent provenance, LICENSE-Fluent.txt) is mirrored and
covered by upstream-files.sha256, now 67 entries. manifest-sha256 in
KIT-VERSION is the sha256 of the manifest bytes. cargo check stays green.
Unit 1 frameless.slint, WindowChrome wiring, and Theme tokens are unchanged
by this repin.

Drift gate (cino-ui 0.2.0 unit 2): packaging/cino-ui-drift-check.py runs
tools/drift_check.py from the cino-ui checkout (CINO_UI_ROOT, default
C:\projects\slint-ui) in UDM blocking mode against this vendor tree and
upstream-files.sha256. Exit 1 blocks. packaging/hooks/pre-push calls that
check. Installing it is a local hooks path change and is not done by this
branch. The gate classifies the manifest 3 ways and rejects untracked
non-slint files other than this note, upstream-files.sha256, and LICENSE.

Unit 2 reconcile: the accents model, the TextField placeholder and height
fix, the swatch ring, IconPart, IconPalette, and the existing glyph set are
upstream. This vendor tree matches that canonical snapshot. Glyph images are
ui/glyphs and are listed in upstream-files.sha256. Dark surfaces stay the
canonical Apple-gray tokens (decision D4); the Obsidian dark palette was not
promoted. label2 alpha is 0xC7 in light mode and 0xA6 in dark mode.
UI fix cluster local extension (2026-12-07, Lane A Units 1-3):
`ui/frameless.slint` is a local extension of the snapshot, exported
through ui/index.slint. It adds FramelessSurface (paint-only
frameless surface: fill + drop shadow; callers layer border and
clipped content as siblings - content relocated through @children
into a clip:true element renders empty in the software renderer,
measured in Unit 3), CinoScrollView (D3 fallback binding: content
width = width - gutter - reserve, vertical scrollbar always on) and
the WindowChrome caption strip (Unit 2). The Rust halves live
outside the snapshot in `crates/gui/src/win32_theme.rs` (DWM
backdrop/corner helper + AppsUseLightTheme reader + event-driven
theme refresh; no registry notify thread) and
`crates/gui/src/window_chrome.rs` (retained-style subclass
contract). upstream-files.sha256 is unchanged.

KIT REPIN 0.3.2 (2026-12-10, shen/k5b-size-profile): vendor tree refreshed
from 0.3.1 (ae4032a) to 0.3.2 (0a6f27c), slint stays 1.19.1. The 0.3.2 fix
is crate-level only (the winit feature no longer forces
slint/renderer-femtovg; renderer-femtovg and renderer-software passthrough
features added) and touches no snapshot file: drift_check against the
0.3.2 tag reads all 67 upstream-files.sha256 entries IN_SYNC except
ui/index.slint, which keeps its one local export line for frameless.slint
(DOWNSTREAM_EDITED, same posture as at 0.3.1). upstream-files.sha256 is
therefore unchanged and manifest-sha256 in KIT-VERSION stays 91e9e62c.
crates.io cino-ui 0.3.2 (published 2026-12-09) carries the same feature
set. cargo check stays green.
