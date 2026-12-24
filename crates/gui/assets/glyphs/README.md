# UDM icons

`set.tsv` holds UDM's own icons, one per row on a 20 unit grid: the name, the
main line, the piece that completes it as a line, the piece as a shape, and a
tone (`red`, `amber`, `green`, or the dye of a kind of file; empty follows the
accent). `src/glyphs.rs` draws
them for the theme. The files in `svg/` are the default look, written from the
same table:

    UDM_WRITE_GLYPHS=1 cargo test -p udm-gui --bin UDM glyphs::

Add a row, then a line with the same place in `ui/glyphs.slint`; a test checks
that the two agree.

## Older PNG set

Standard Fluent System Icons geometry from Microsoft, pinned by revision and
per-file SHA-256 in sources/manifest.json. The original SVGs and complete MIT
license are retained in sources/. Native Color variants keep their original
colors. Filled variants use the UDM final-set two-ink glass gradient while
preserving standard geometry. These are genuine standard glyphs, not traced
near-misses. The cino Icon component renders the checked-in 96px PNGs without
tinting; its existing enabled fade remains 0.45.

Chrome and Firefox marks come from the official Google and Mozilla sites listed
in the manifest. They identify those browsers and remain their owners' marks;
the Fluent MIT license does not apply to browser trademarks. Their original
SVG sources are retained and their shapes/colors are unchanged.

Offline regeneration: python packaging/generate-ui2027-glyphs.py (Pillow,
Playwright and local Microsoft Edge). No network is used by regeneration or
runtime builds. Every transparent texel is normalized to zero RGBA. Partial
outer white mattes are neutralized without changing opaque white content.
The icon_matte suite covers every generated PNG.
