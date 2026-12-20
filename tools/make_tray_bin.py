#!/usr/bin/env python3
"""Build UDM's tray.bin and logo masters for Cino-UI's theme-aware tile (0.11).

The colour Usagi rabbit keeps its colours everywhere; only the tile behind it
follows the theme. This script:

  1. Lifts the rabbit off the approved icon (crates/gui/assets/icon-source.png,
     lavender glass tile) into a tile-less PNG. The tile is lavender and the
     rabbit's outline is dark navy, so every bluish pixel brighter than the
     outline is tile; the anti-aliased outer edge gets an alpha from how far it
     sits between the local tile colour and the outline, and the outline colour.
     The navy outline is lifted to a lighter indigo (OUTLINE) so it reads on
     the graphite tile.
  2. Puts that rabbit on the exact Cinder-dark tile of Cino-UI's AccentLogo
     (graphite ramp #1b1e24 -> #121418, border #2e323a of width/160, corner
     radius 0.22 * width): logo/udm-graphite-1024.png.
  3. Writes tray.bin for cino_ui::tray::TrayArt: per tray size the graphite
     icon reduced from 1024 px, the rim mask (same method as Cino-UI's
     tools/make_icons.py rim()) and the logo mask (the rabbit's alpha).

The static icons (exe, window, installer, toast, extension) come from the
graphite master through packaging/generate-usagi-icons.py and
packaging/windows/make-installer-art.py; run those after this.

Outputs (under crates/gui/assets):
  logo/udm-rabbit.png (1024), logo/udm-rabbit-256.png, logo/udm-rabbit-64.png
  logo/udm-graphite-1024.png
  icons/tray.bin

Run from anywhere: python3 tools/make_tray_bin.py
Needs Pillow and numpy. The outputs are committed; CI does not run this.
"""
import argparse
import struct
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
ASSETS = ROOT / "crates/gui/assets"
SIZE = 1024
TRAY_SIZES = [16, 20, 24, 32, 40, 48, 64]
ICO_SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]
# The source outline, and the lighter tone it is lifted to so the rabbit
# stays clear of the graphite tile (Cino 2026-12-20); still dark enough on
# the light tile.
SOURCE_OUTLINE = (0x25, 0x2B, 0x51)
OUTLINE = (0x4A, 0x56, 0x9C)
# AccentLogo's Cinder-dark tile (cino-ui ui/logo.slint).
TILE_TOP, TILE_BOTTOM, TILE_BORDER = (0x1B, 0x1E, 0x24), (0x12, 0x14, 0x18), (0x2E, 0x32, 0x3A)


def luma(rgb):
    return rgb[..., 0] * 0.299 + rgb[..., 1] * 0.587 + rgb[..., 2] * 0.114


def blur(a, radius):
    """Box blur of a float array (summed-area table; Pillow cannot blur mode F)."""
    a = np.pad(a.astype(np.float64), radius + 1, mode="edge")
    s = a.cumsum(0).cumsum(1)
    k = 2 * radius + 1
    out = s[k:, k:] - s[:-k, k:] - s[k:, :-k] + s[:-k, :-k]
    return (out / (k * k)).astype(np.float32)[: a.shape[0] - 2 * radius - 2, : a.shape[1] - 2 * radius - 2]


def grow(mask, px):
    img = Image.fromarray((mask * 255).astype(np.uint8), "L")
    return np.array(img.filter(ImageFilter.MaxFilter(2 * px + 1))) > 127


def lift_rabbit(src):
    """The rabbit from icon-source.png as RGBA with a transparent background."""
    px = np.array(src.convert("RGBA"), dtype=np.float32)
    rgb, alpha = px[..., :3], px[..., 3]
    lum = luma(rgb)
    bluish = (rgb[..., 2] - rgb[..., 0]) > 25
    # Tile: transparent corners, or lavender clearly brighter than the outline.
    tile = (alpha < 250) | (bluish & (lum > 100))
    # Keep only the rabbit's big connected part; specks of "rabbit" in the
    # tile (glass texture) go to the tile.
    body = ~tile
    seed_img = Image.fromarray((body * 255).astype(np.uint8), "L").copy()  # fromarray is read-only
    ImageDraw.floodfill(seed_img, (512, 600), 128, thresh=0)  # inside the body
    body = np.array(seed_img) == 128
    # Holes inside the body that the bluish test called tile (none expected,
    # but never punch holes in the rabbit): fill everything the outside
    # flood cannot reach.
    outside = Image.fromarray((~body * 255).astype(np.uint8), "L").copy()
    ImageDraw.floodfill(outside, (0, 0), 128, thresh=0)
    for seed in [(SIZE // 2, 10), (10, SIZE // 2), (SIZE - 10, SIZE // 2), (SIZE // 2, SIZE - 10)]:
        if outside.getpixel(seed) == 255:
            ImageDraw.floodfill(outside, seed, 128, thresh=0)
    outside = np.array(outside) == 128
    # Pockets of tile enclosed between arms/feet and the body are real tile.
    pockets = (~body) & (~outside) & bluish & (lum > 100)
    body = (~outside) & ~pockets

    # The tile colour around the rabbit, estimated from tile pixels away from
    # it (normalised box blur), so the edge alpha follows the glass gradient.
    far = (~grow(body, 6)) & (alpha > 250)
    w = blur(far.astype(np.float32), 24)
    tile_lum = blur(lum * far, 24) / np.maximum(w, 1e-3)
    out_lum = luma(np.array(SOURCE_OUTLINE, dtype=np.float32))
    edge = grow(body, 4) & ~body
    a = np.clip((tile_lum - lum) / np.maximum(tile_lum - out_lum, 1.0), 0.0, 1.0)

    res = np.zeros((SIZE, SIZE, 4), dtype=np.float32)
    # Lift the outline: each body pixel moves towards OUTLINE by how close
    # it is to the source navy, so the anti-aliased inner edge stays smooth.
    near = np.clip(1.0 - np.linalg.norm(rgb - np.array(SOURCE_OUTLINE, np.float32), axis=-1) / 110.0, 0.0, 1.0)
    lifted = rgb + (np.array(OUTLINE, np.float32) - np.array(SOURCE_OUTLINE, np.float32)) * near[..., None]
    res[body, :3] = lifted[body]
    res[body, 3] = 255.0
    res[edge, 0], res[edge, 1], res[edge, 2] = OUTLINE
    res[edge, 3] = a[edge] * 255.0
    res[res[..., 3] < 1.0] = 0.0
    return Image.fromarray(res.round().astype(np.uint8), "RGBA")


def graphite_tile(size=SIZE):
    """AccentLogo's Cinder-dark tile at `size`, drawn 4x and reduced."""
    ss = size * 4
    t = np.linspace(0.0, 1.0, ss, dtype=np.float32)[:, None]
    ramp = np.array(TILE_TOP, np.float32) + (np.array(TILE_BOTTOM, np.float32) - TILE_TOP) * t[..., None]
    fill = np.broadcast_to(ramp, (ss, ss, 3))
    radius = ss * 0.22
    border = max(4, round(ss / 160))
    outer = Image.new("L", (ss, ss), 0)
    ImageDraw.Draw(outer).rounded_rectangle([0, 0, ss - 1, ss - 1], radius, fill=255)
    inner = Image.new("L", (ss, ss), 0)
    ImageDraw.Draw(inner).rounded_rectangle([border, border, ss - 1 - border, ss - 1 - border],
                                            radius - border, fill=255)
    inner_a = np.array(inner, np.float32)[..., None] / 255.0
    rgb = fill * inner_a + np.array(TILE_BORDER, np.float32) * (1.0 - inner_a)
    img = np.dstack([rgb, np.array(outer, np.float32)])
    return Image.fromarray(img.round().astype(np.uint8), "RGBA").resize((size, size), Image.LANCZOS)


def odd(n):
    return max(3, 2 * int(n) + 1)


def rim(master, size):
    """Cino-UI tools/make_icons.py rim(): a bright line along the tile edge
    with a soft glow falling inward, rendered at 4x."""
    ss = size * 4
    tile = np.array(master.resize((ss, ss), Image.LANCZOS).getchannel("A")).astype(np.float32)
    width = max(1.5, size / 14) * 4
    pad = int(width) + 2
    padded = Image.fromarray(np.pad(tile, pad).astype(np.uint8)).filter(ImageFilter.MinFilter(odd(width)))
    eroded = np.array(padded).astype(np.float32)[pad:-pad, pad:-pad]
    line = np.clip(tile - eroded, 0, 255)
    glow = np.array(Image.fromarray(line.astype(np.uint8)).filter(ImageFilter.GaussianBlur(width * 1.2)))
    mask = np.maximum(line, np.minimum(glow.astype(np.float32), tile) * 0.7)
    return Image.fromarray(mask.round().astype(np.uint8), "L").resize((size, size), Image.LANCZOS)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.parse_args()

    logo_dir, icons_dir = ASSETS / "logo", ASSETS / "icons"
    icons_dir.mkdir(exist_ok=True)
    rabbit = lift_rabbit(Image.open(ASSETS / "icon-source.png"))
    rabbit.save(logo_dir / "udm-rabbit.png", optimize=True)
    for n in (256, 64):
        small = np.array(rabbit.resize((n, n), Image.LANCZOS))
        # Faint outer texels take the outline colour (Lanczos can carry the
        # cream or the tail's white into them), and transparent texels stay
        # (0, 0, 0, 0): no pale ring on a dark tile.
        faint = (small[..., 3] > 0) & (small[..., 3] < 64)
        small[faint, :3] = OUTLINE
        small[small[..., 3] == 0] = 0
        Image.fromarray(small, "RGBA").save(logo_dir / f"udm-rabbit-{n}.png", optimize=True)

    master = graphite_tile()
    master.alpha_composite(rabbit)
    master.save(logo_dir / "udm-graphite-1024.png", optimize=True)

    logo = rabbit.getchannel("A")
    with open(icons_dir / "tray.bin", "wb") as f:
        f.write(struct.pack("<I", len(TRAY_SIZES)))
        for s in TRAY_SIZES:
            f.write(struct.pack("<I", s))
            f.write(master.resize((s, s), Image.LANCZOS).tobytes())
            f.write(rim(master, s).tobytes())
            f.write(logo.resize((s, s), Image.LANCZOS).tobytes())

    print("wrote rabbit, graphite master and tray.bin")


if __name__ == "__main__":
    main()
