#!/usr/bin/env python3
"""Render every UDM icon: the paper rabbit, and the knitted one for Christmas.

crates/gui/src/logo.rs draws the rabbits; crates/gui/examples/mark.rs writes
one as a PNG at the size asked for, so no icon is reduced from a larger one.
The rabbit stands on a tile with the shape of Cino-UI's AccentLogo (border of
width/160, corner radius 0.22 x width): graphite for paper, pine green for
Christmas.

Writes, under crates/gui/assets:
  icon-256.png    notifications, README
  icon.ico        exe, taskbar, title bar, installer
  icons/tray.bin  art for cino_ui::tray::TrayArt: per size the
                  icon, the rim mask (as in Cino-UI's
                  tools/make_icons.py) and the rabbit's mask
and the same three for December: icon-christmas-256.png, icon-christmas.ico
and icons/tray-christmas.bin (crates/gui/src/season.rs).

With --extension it also writes extension/icons, with the rabbit of each theme.
That changes the extension package, so use it only when a new package goes to
the stores.

Run packaging/windows/make-installer-art.py afterwards. Needs Pillow, numpy,
rsvg-convert (librsvg2-bin) and what building UDM needs. The outputs are committed; CI does not run
this.
"""
import argparse
import functools
import io
import json
import struct
import subprocess
import tempfile
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
ASSETS = ROOT / "crates/gui/assets"
TRAY_SIZES = [16, 20, 24, 32, 40, 48, 64]
# 30, 36 and 60 are the taskbar button (24 px) at 125, 150 and 250%.
ICO_SIZES = [16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 128, 256]
EXTENSION_SIZES = [16, 32, 48, 64, 128]
# The rabbit in the extension's own pages: 48 px at 200%.
THEME_SIZE = 96
THEMES = ["cinder", "porcelain", "glass", "paper", "ink", "christmas", "tet"]

# The tile of each rabbit: top, bottom, border.
TILES = {
    "paper": ("#1b1e24", "#121418", "#2e323a"),
    "christmas": ("#1c4a39", "#10332a", "#2f6b55"),
}
# How much of the tile the rabbit's square takes.
SHARE = 0.80


@functools.cache
def painter():
    """Builds the example that writes one rabbit."""
    out = subprocess.run(
        ["cargo", "build", "--release", "-p", "udm-gui", "--example", "mark",
         "--message-format=json"],
        cwd=ROOT, stdout=subprocess.PIPE, check=True,
    ).stdout
    for line in out.splitlines():
        message = json.loads(line)
        if message.get("executable") and message["target"]["name"] == "mark":
            return message["executable"]
    raise SystemExit("cargo did not say where the example is")


def tile(size, look):
    """The empty tile."""
    top, bottom, edge = TILES[look]
    svg = (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">'
        '<linearGradient id="tile" x1="0" y1="0" x2="0" y2="1">'
        f'<stop offset="0" stop-color="{top}"/><stop offset="1" stop-color="{bottom}"/>'
        "</linearGradient>"
        '<rect x="3.2" y="3.2" width="1017.6" height="1017.6" rx="222"'
        f' fill="url(#tile)" stroke="{edge}" stroke-width="6.4"/></svg>'
    )
    png = subprocess.run(
        ["rsvg-convert", "-w", str(size * 8), "-h", str(size * 8)],
        input=svg.encode(), capture_output=True, check=True,
    ).stdout
    # Averaging premultiplied pixels keeps the edge colours clean.
    big = Image.open(io.BytesIO(png)).convert("RGBA").convert("RGBa")
    return big.resize((size, size), Image.BOX).convert("RGBA")


def rabbit(size, look, ground="dark"):
    """The rabbit alone, in the colours for a light or a dark ground."""
    with tempfile.TemporaryDirectory() as folder:
        file = Path(folder) / "mark.png"
        subprocess.run([painter(), look, ground, str(size), str(file)], check=True)
        return Image.open(file).convert("RGBA")


def render(size, look="paper", with_tile=True):
    """The icon (or the rabbit alone) at `size` px, straight alpha."""
    # An even rest puts the rabbit in the middle.
    own = size - 2 * round(size * (1 - SHARE) / 2)
    out = tile(size, look) if with_tile else Image.new("RGBA", (size, size))
    out.alpha_composite(rabbit(own, look), ((size - own) // 2,) * 2)
    return out


def odd(n):
    return max(3, 2 * int(n) + 1)


def rim(size, look):
    """A bright line along the tile edge with a soft glow falling inward."""
    shape = np.array(tile(size * 4, look).getchannel("A")).astype(np.float32)
    width = max(1.5, size / 14) * 4
    pad = int(width) + 2
    padded = Image.fromarray(np.pad(shape, pad).astype(np.uint8)).filter(ImageFilter.MinFilter(odd(width)))
    eroded = np.array(padded).astype(np.float32)[pad:-pad, pad:-pad]
    line = np.clip(shape - eroded, 0, 255)
    glow = np.array(Image.fromarray(line.astype(np.uint8)).filter(ImageFilter.GaussianBlur(width * 1.2)))
    mask = np.maximum(line, np.minimum(glow.astype(np.float32), shape) * 0.7)
    return Image.fromarray(mask.round().astype(np.uint8)).resize((size, size), Image.LANCZOS)


def write_ico(path, look):
    frames, entries, offset = [], [], 6 + 16 * len(ICO_SIZES)
    for n in ICO_SIZES:
        buf = io.BytesIO()
        render(n, look).save(buf, format="PNG", optimize=True)
        data = buf.getvalue()
        entries.append(struct.pack("<BBBBHHII", n % 256, n % 256, 0, 0, 1, 32, len(data), offset))
        frames.append(data)
        offset += len(data)
    path.write_bytes(struct.pack("<HHH", 0, 1, len(ICO_SIZES)) + b"".join(entries + frames))


def write_tray(path, look):
    with open(path, "wb") as f:
        f.write(struct.pack("<I", len(TRAY_SIZES)))
        for n in TRAY_SIZES:
            f.write(struct.pack("<I", n))
            f.write(render(n, look).tobytes())
            f.write(rim(n, look).tobytes())
            f.write(render(n, look, with_tile=False).getchannel("A").tobytes())


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--extension", action="store_true", help="also write extension/icons")
    args = ap.parse_args()

    for look, name in (("paper", ""), ("christmas", "-christmas")):
        render(256, look).save(ASSETS / f"icon{name}-256.png", optimize=True)
        write_ico(ASSETS / f"icon{name}.ico", look)
        write_tray(ASSETS / f"icons/tray{name}.bin", look)
    if args.extension:
        for n in EXTENSION_SIZES:
            render(n).save(ROOT / f"extension/icons/icon{n}.png", optimize=True)
        folder = ROOT / "extension/icons/theme"
        folder.mkdir(exist_ok=True)
        for look in THEMES:
            for ground in ("light", "dark"):
                rabbit(THEME_SIZE, look, ground).save(folder / f"{look}-{ground}.webp", quality=88, method=6)


if __name__ == "__main__":
    main()
