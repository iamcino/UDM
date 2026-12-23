#!/usr/bin/env python3
"""Render every UDM icon from the two vector rabbits.

  crates/gui/assets/logo/udm-mark.svg        49 px and up: outline, highlight
  crates/gui/assets/logo/udm-mark-small.svg  48 px and below: one bold shape

A thin outline is under one pixel wide on a taskbar icon and turns into grey
steps, so the small sizes have their own drawing. The rabbit is set on the
dark tile of Cino-UI's AccentLogo (#1b1e24 to #121418, border #2e323a of
width/160, corner radius 0.22 x width). Each size is rendered from the vector
at 8x and averaged, never reduced from a larger icon.

Writes, under crates/gui/assets:
  icon-256.png    notifications, README
  icon.ico        exe, taskbar, title bar, installer
  icons/tray.bin  art for cino_ui::tray::TrayArt: per size the
                  icon, the rim mask (as in Cino-UI's
                  tools/make_icons.py) and the rabbit's mask

With --extension it also writes extension/icons. That changes the extension
package, so use it only when a new package goes to the stores.

Run packaging/windows/make-installer-art.py afterwards. Needs Pillow, numpy
and rsvg-convert (librsvg2-bin). The outputs are committed; CI does not run
this.
"""
import argparse
import io
import re
import struct
import subprocess
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
ASSETS = ROOT / "crates/gui/assets"
SMALL_MAX = 48
TRAY_SIZES = [16, 20, 24, 32, 40, 48, 64]
# 30, 36 and 60 are the taskbar button (24 px) at 125, 150 and 250%.
ICO_SIZES = [16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 128, 256]
EXTENSION_SIZES = [16, 32, 48, 64, 128]

TILE = (
    '<linearGradient id="tile" x1="0" y1="0" x2="0" y2="1">'
    '<stop offset="0" stop-color="#1b1e24"/><stop offset="1" stop-color="#121418"/>'
    "</linearGradient>"
    '<rect x="3.2" y="3.2" width="1017.6" height="1017.6" rx="222"'
    ' fill="url(#tile)" stroke="#2e323a" stroke-width="6.4"/>'
)


def render(size, tile=True):
    """The icon (or the rabbit alone) at `size` px, straight alpha."""
    name = "udm-mark-small.svg" if size <= SMALL_MAX else "udm-mark.svg"
    svg = (ASSETS / "logo" / name).read_text(encoding="utf-8")
    if tile:
        svg = re.sub(r"(<svg[^>]*>)", lambda m: m.group(1) + TILE, svg, count=1)
    png = subprocess.run(
        ["rsvg-convert", "-w", str(size * 8), "-h", str(size * 8)],
        input=svg.encode(), capture_output=True, check=True,
    ).stdout
    # Averaging premultiplied pixels keeps the edge colours clean.
    big = Image.open(io.BytesIO(png)).convert("RGBA").convert("RGBa")
    return big.resize((size, size), Image.BOX).convert("RGBA")


def odd(n):
    return max(3, 2 * int(n) + 1)


def rim(size):
    """A bright line along the tile edge with a soft glow falling inward."""
    tile = np.array(render(size * 4).getchannel("A")).astype(np.float32)
    width = max(1.5, size / 14) * 4
    pad = int(width) + 2
    padded = Image.fromarray(np.pad(tile, pad).astype(np.uint8)).filter(ImageFilter.MinFilter(odd(width)))
    eroded = np.array(padded).astype(np.float32)[pad:-pad, pad:-pad]
    line = np.clip(tile - eroded, 0, 255)
    glow = np.array(Image.fromarray(line.astype(np.uint8)).filter(ImageFilter.GaussianBlur(width * 1.2)))
    mask = np.maximum(line, np.minimum(glow.astype(np.float32), tile) * 0.7)
    return Image.fromarray(mask.round().astype(np.uint8)).resize((size, size), Image.LANCZOS)


def write_ico(path):
    frames, entries, offset = [], [], 6 + 16 * len(ICO_SIZES)
    for n in ICO_SIZES:
        buf = io.BytesIO()
        render(n).save(buf, format="PNG", optimize=True)
        data = buf.getvalue()
        entries.append(struct.pack("<BBBBHHII", n % 256, n % 256, 0, 0, 1, 32, len(data), offset))
        frames.append(data)
        offset += len(data)
    path.write_bytes(struct.pack("<HHH", 0, 1, len(ICO_SIZES)) + b"".join(entries + frames))


def write_tray(path):
    with open(path, "wb") as f:
        f.write(struct.pack("<I", len(TRAY_SIZES)))
        for n in TRAY_SIZES:
            f.write(struct.pack("<I", n))
            f.write(render(n).tobytes())
            f.write(rim(n).tobytes())
            f.write(render(n, tile=False).getchannel("A").tobytes())


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--extension", action="store_true", help="also write extension/icons")
    args = ap.parse_args()

    render(256).save(ASSETS / "icon-256.png", optimize=True)
    write_ico(ASSETS / "icon.ico")
    write_tray(ASSETS / "icons/tray.bin")
    if args.extension:
        for n in EXTENSION_SIZES:
            render(n).save(ROOT / f"extension/icons/icon{n}.png", optimize=True)


if __name__ == "__main__":
    main()
