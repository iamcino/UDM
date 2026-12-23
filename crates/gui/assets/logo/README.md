# UDM logo

The colour Usagi rabbit (cream body, pink ears, cloud tail, indigo outline #4a569c
at large sizes)
keeps its colours everywhere. Only the tile behind it follows the theme:
in the app it is drawn live by Cino-UI's `AccentLogo` (graphite in Cinder
dark, light in Cinder light, the glass icon tile in Liquid Glass, the system
window colour in a Windows contrast theme); in the tray `cino_ui::tray`
swaps the graphite tile for a light one on a light taskbar and lights its rim
in the accent while downloads run.

| File | Use |
|---|---|
| `../icon-source.png` | The approved icon (04/12/2026) the vectors were traced from. |
| `udm-mark.svg` | The rabbit with its outline and highlight, for 49 px and up. |
| `udm-mark-small.svg` | The same rabbit as one bold shape, for 48 px and below. A thin outline is under a pixel wide there and turns into grey steps. |
| `../icon.ico` | Exe, title bar, taskbar and installer icon, one frame per display scale. |
| `../icon-256.png` | Notifications and the README. |
| `../icons/tray.bin` | Tray art for `cino_ui::tray::TrayArt`: 16 to 64 px with rim and logo masks. |
| `legacy/*.svg` | The older brown-tile Usagi vector set, kept for reference; nothing is rendered from it. |

`UdmMark` (`ui/brand.slint`) draws the two SVGs directly. Windows get their
title bar and taskbar icon from `icon.ico` at the exact size
(`kit_frame::exe_icon`); do not set `icon:` on a Slint window, because Windows
would then shrink one large picture itself.

After changing an SVG (Pillow, numpy and rsvg-convert):

```
python3 tools/make_icons.py                       # icon.ico, icon-256.png, tray.bin
python3 packaging/windows/make-installer-art.py   # installer BMPs
```

`tools/make_icons.py --extension` also writes the extension icons. That makes
a new extension package, so run it only together with a store submission.

## Silhouette for a contrast theme

When `Theme.high-contrast` is on, `UdmMark` hides the picture and gives
`AccentLogo.commands` this one-colour silhouette (viewBox 0 0 512 512,
nonzero fill). Every piece runs the same way as the body; the cloud tail runs
the other way so it is a hole. The legacy SVGs' -6 degree turn and 0.84 scale
are baked into the coordinates. Keep it in step with `ui/brand.slint`.

```
M148.2 297.2C123.7 289.6 101.4 270 102.8 251.3C104.2 232.6 126.3 233.6 143.3 250.4C154.5 261.1 161.1 275.6 162.4 287.3C162.4 287.3 148.2 297.2 148.2 297.2ZM362.1 274.7C362.1 274.7 346.1 268 346.1 268C344.9 256.3 348.3 240.7 357.1 227.9C370.2 208 391.6 202.4 396.9 220.4C402.2 238.4 384.4 262.2 362.1 274.7ZM186.9 408C185.3 393 202.8 382.7 223 382.3C244.9 381.6 257.8 392.1 255.9 405.8C254 419.5 234.4 426.7 215.7 425.2C198.6 423.7 188.1 419.7 186.9 408ZM347.3 391.2C348.5 402.8 339 408.9 322.6 414C304.6 419.3 284 416.4 279.3 403.4C274.5 390.3 285 377.4 306.6 373.5C326.4 369.7 345.7 376.1 347.3 391.2ZM201.8 229.1C186.6 196.9 168.2 149.8 167 122.9C165.7 94.3 198.3 82.5 212.8 108C225.2 130.3 233.5 176.7 239 213.3C239 213.3 201.8 229.1 201.8 229.1ZM260.8 211C260.4 175.6 263.8 143.2 275.2 123.4C288 100.1 318.5 85 338.3 96.5C356.4 108.1 347 131 325.8 138.3C307.9 145.3 300.3 169.7 300.1 215.4C300.1 215.4 260.8 211 260.8 211ZM244.6 185.7C313.1 178.5 368.1 220 381.8 286.2C395.5 352.3 348 397.8 267.8 406.3C187.6 414.7 131.6 380 131.2 312.5C130.9 245 176.1 192.9 244.6 185.7ZM269.4 293.8C255 283.2 244.7 286.4 238.7 303.2C221 305.9 216 315.4 223.6 331.6C213.1 346 216.2 356.2 233 362.3C235.7 380 245.2 385 261.4 377.4C275.8 387.9 286.1 384.8 292.1 368C309.8 365.2 314.8 355.7 307.2 339.5C317.7 325.1 314.6 314.9 297.8 308.8C295.1 291.2 285.6 286.1 269.4 293.8Z
```
