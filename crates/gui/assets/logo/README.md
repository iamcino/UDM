# UDM logo (Usagi theme)

Original vector artwork for UDM (Universal Download Manager): a hyperactive
cream rabbit seen from behind, mid-bounce with arms up, one ear flopping, bounce
lines and sparkles, and the white fluffy tail as the accent. Layout follows the Yeager/cino-ui `AccentLogo` style
(rounded tile, single mark, 45deg ombre from 18.75% to 81.25%).

| File | Use |
|---|---|
| `udm-logo.svg` | Main app icon, dark-brown tile (source of `../icon*.png`, `../icon.ico` 40-256 px) |
| `udm-logo-small.svg` | Simplified tile for 16-32 px (bigger mark, scalloped tail, no sparkles/bounce lines) |
| `udm-logo-light.svg` | Light variant: cream tile, brown outline |
| `udm-glyph.svg` | Tile-less mark with brown outline, readable on dark and light taskbars (source of `../tray/`) |
| `udm-glyph-mono.svg` | Single-colour mark (`currentColor`), tail cut out |

Palette: cream `#FBEFC0` (ombre `#F6DF94` -> `#FFFAE8`), outline/tile brown
`#3B2A20`, blush pink `#F4A7B6`, tail white `#FFFFFF`.

Mark silhouette for `AccentLogo.commands` (viewBox 0 0 512 512, nonzero fill;
the SVGs draw it rotated -7deg around 256,300):

```
M109.8 312.4L57.8 236.4A22 22 0 0 1 94.2 211.6L146.2 287.6ZM365.8 287.6L417.8 211.6A22 22 0 0 1 454.2 236.4L402.2 312.4ZM146 440a44 26 -12 1 1 88 -18a44 26 -12 1 1 -88 18ZM286 446a44 26 18 1 1 86 22a44 26 18 1 1 -86 -22ZM184.8 238.9L146.8 76.9A30 30 0 0 1 205.2 63.1L243.2 225.1ZM268.6 226.1L288.6 126.1A30 30 0 0 1 347.4 137.9L327.4 237.9ZM288 132A30 30 0 1 1 348 132A30 30 0 1 1 288 132ZM306.9 106.3L380.9 74.3A28 28 0 0 1 403.1 125.7L329.1 157.7ZM104 340C104 238 172 186 256 186C340 186 408 238 408 340C408 412 350 448 256 448C162 448 104 412 104 340Z
```

The PNG/ICO files were rendered from these SVGs at each target size (not
downscaled), with `udm-logo-small.svg` used for 16-32 px.
