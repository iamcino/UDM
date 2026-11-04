# UDM logo (Usagi theme)

Original vector artwork: a cream rabbit seen from behind, with the white fluffy
tail as the accent. Layout follows the Yeager/cino-ui `AccentLogo` style
(rounded tile, single mark, 45deg ombre from 18.75% to 81.25%).

| File | Use |
|---|---|
| `udm-logo.svg` | Main app icon, dark-brown tile (source of `../icon*.png`, `../icon.ico` 40-256 px) |
| `udm-logo-small.svg` | Simplified tile for 16-32 px (bigger mark, scalloped tail, no tail strokes) |
| `udm-logo-light.svg` | Light variant: cream tile, brown outline |
| `udm-glyph.svg` | Tile-less mark with brown outline, readable on dark and light taskbars (source of `../tray/`) |
| `udm-glyph-mono.svg` | Single-colour mark (`currentColor`), tail cut out |

Palette: cream `#FBEFC0` (ombre `#F6DF94` -> `#FFFAE8`), outline/tile brown
`#3B2A20`, blush pink `#F4A7B6`, tail white `#FFFFFF`.

Mark silhouette for `AccentLogo.commands` (viewBox 0 0 512 512, nonzero fill):

```
M102 352C102 248 170 192 256 192C342 192 410 248 410 352C410 422 352 458 256 458C160 458 102 422 102 352ZM183.4 240.6L157.4 78.6A29 29 0 0 1 214.6 69.4L240.6 231.4ZM271.2 232.6L289.2 80.6A29 29 0 0 1 346.8 87.4L328.8 239.4Z
```

The PNG/ICO files were rendered from these SVGs at each target size (not
downscaled), with `udm-logo-small.svg` used for 16-32 px.
