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

## Browser marks

`sources/` keeps the Chrome and Firefox marks as Google and Mozilla publish
them. They name those browsers and stay their owners' marks; see
`sources/BROWSER-MARKS-NOTICE.txt`.

`sources/LICENSE-Fluent.txt` ships with UDM: Cino UI draws a few Fluent
System Icons.
