# Pack sources added by the kit (gallery-defects package, 2026-12-08)

Genuine Fluent System Icons geometry, pinned at the same revision as the UDM
pack (so the kit and UDM packs stay one visual language):

- repository: microsoft/fluentui-system-icons
- revision: a3de63245b4fa49c30e20d9838593a105affe774

| kit glyph | Fluent source (at that revision) | sha256 of the SVG | style | hue |
|---|---|---|---|---|
| lists.png | assets/List/SVG/ic_fluent_list_24_filled.svg | da3c2f0b97044befaf2f0f698af0af97ea73652e67a92fe6a3062daf641d45a9 | filled | violet |
| dialogs.png | assets/Chat/SVG/ic_fluent_chat_24_filled.svg | cf3884ce8b0457bf8f8415502bad8bf1b4a5260a2b8c036e5c74c8831af6 | filled | amber |
| shapes.png | assets/Shapes/SVG/ic_fluent_shapes_24_filled.svg | 16964c05ca16ad3f784142c3caf3bcb324735ca7dcb4e1551041be8940a4 | filled | orange |
| theme.png | assets/Dark Theme/SVG/ic_fluent_dark_theme_24_filled.svg | eef00b619fc5e880af2a7f100f0ae8c059b6b7d5cc186db8edec057278 | filled | pink |

Full raw URLs are `https://raw.githubusercontent.com/microsoft/fluentui-system-icons/<revision>/<path>`
(the transport was verified against the UDM manifest pin: the Settings SVG
fetched in the same session hashes exactly to the manifest's udm-sliders
sha256 c19ff922...f23c83).

Filled style keeps genuine Fluent geometry and adds the two-ink glass
gradient (same substitution as the UDM pack: `fill="#212121"` becomes the
`udm-ink` linear gradient). Raster: `docs/pkg/gallery-defects/render-pack.py`
(headless Edge screenshot at 96px with white/black difference-matte recovery
in Pillow, then the shared edge-matte clean rule). Output: 96x96 RGBA PNGs
with zero-RGBA transparent texels, like every entry in this folder.

## Navigation pack added for 0.3.1 (feat/pack-nav-icons, 2026-12-09)

Three asset-backed nav entries at the same pinned revision. Qualified names
(`pack-shield`, `pack-bolt`, `pack-globe`): the stroke utilities `shield`,
`bolt` and `globe` already own the bare names, so the stroke entries stay
untouched and no `IconData` member is duplicated.

| kit glyph | Fluent source (at that revision) | sha256 of the SVG | style | hue |
|---|---|---|---|---|
| pack-shield.png | assets/Shield/SVG/ic_fluent_shield_24_filled.svg | 5fd6245c1c2f26f980b374026e0857bab2efad73b7768285a8a99df191ea53dc | filled | green |
| pack-bolt.png | assets/Flash/SVG/ic_fluent_flash_24_filled.svg | 156770c8a3ee840b7a5a1dd447dee15245d263a39727ba1966b3abe73524de36 | filled | amber |
| pack-globe.png | assets/Globe/SVG/ic_fluent_globe_24_filled.svg | 96336c8708ce83e1b1c14d49fa4ec345cd925d7f76d1602aeadc9a68dc8d0097 | filled | blue |

Ink choice: each gradient uses the two hexes the `icons.slint` `IconPalette`
declares for that hue - green (`#4ade80` dark / `#15803d` light), amber
(`#fbbf24` / `#a16207`), blue (`#60a5fa` / `#2563eb`) - so the nav pack draws
only palette inks, no new hue.

Raster for these three: `docs/pkg/gallery-defects/render-nav-pack.py`
(Playwright driving headless Edge with `omit_background`, true 96px RGBA).
Edge 158 no longer writes a file from `--headless --screenshot` on this box,
so the difference-matte recovery in `render-pack.py` is not used here; the
geometry, two-ink gradient and 96px size are identical to the settings/theme
entries.

License: the Fluent icons are MIT, Microsoft Corporation; the notice sits in
LICENSE-Fluent.txt next to these sources (same file as the UDM pack's).
Browser marks are not involved here (no chrome/firefox equivalents added).
