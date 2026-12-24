#!/usr/bin/env python3
"""Render the NSIS installer art from the app icon (light theme only).

Outputs 24-bit BMPs, the format MUI2 expects, at every Windows display scale
setup picks from (installer.nsi, UdmArtLoad):
  art/welcome.bmp      164x314  welcome and finish pages, 100%
  art/header.bmp       150x57   page header (right side), 100%
  art/welcome-NNN.bmp  and art/header-NNN.bmp for NNN in SCALES, the same
                       layout drawn natively at NNN% (never upscaled from
                       the 100% file), so the logo and text stay sharp.
and the same under art/christmas, for a setup built in December.

The installer is DPI aware (ManifestDPIAware), so Windows no longer stretches
the whole window as a 96-DPI bitmap; setup reads the display DPI and loads the
smallest variant at least as large as the image control.

Inputs: the app icon, rendered per size by tools/make_icons.py, and
Inter SemiBold (the app font) from the pinned cino-ui crate (pass --font to
point elsewhere). Needs what tools/make_icons.py needs.
Run:  python3 packaging/windows/make-installer-art.py [--font path.ttf]
"""
import argparse
import glob
import os
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
from make_icons import render  # noqa: E402
OUT = Path(__file__).resolve().parent / "art"

# Scales (percent) with their own files; 100 is welcome.bmp / header.bmp.
# installer.nsi UdmArtLoad maps the display DPI onto this list.
SCALES = (125, 150, 175, 200, 250, 300)

# App palette, light theme: Win11 neutral surface, the light logo tile, label text.
TOP = (230, 233, 238)      # Cino-UI light logo tile bottom (#e6e9ee)
BOTTOM = (249, 249, 249)   # Windows 11 light surface
LABEL = (27, 27, 27)
LABEL2 = (96, 96, 96)


def find_font():
    pattern = os.path.expanduser(
        "~/.cargo/registry/src/*/cino-ui-*/ui/fonts/Inter-SemiBold.ttf"
    )
    hits = sorted(glob.glob(pattern))
    return hits[-1] if hits else None


def px(value, scale):
    return round(value * scale / 100)


def font(font_path, size):
    if font_path:
        return ImageFont.truetype(font_path, size)
    return ImageFont.load_default()


def welcome(font_path, scale, look):
    w, h = px(164, scale), px(314, scale)
    img = Image.new("RGB", (w, h))
    draw = ImageDraw.Draw(img)
    for y in range(h):
        t = y / (h - 1)
        c = tuple(round(a + (b - a) * t) for a, b in zip(TOP, BOTTOM))
        draw.line([(0, y), (w - 1, y)], fill=c)
    size = px(88, scale)
    mark = render(size, look)
    img.paste(mark, ((w - size) // 2, px(70, scale)), mark)
    for text, pt, y, color in (
        ("UDM", 26, 172, LABEL),
        ("Universal Download Manager", 10, 206, LABEL2),
    ):
        f = font(font_path, px(pt, scale))
        tw = draw.textlength(text, font=f)
        draw.text(((w - tw) / 2, px(y, scale)), text, font=f, fill=color)
    return img


def header(scale, look):
    w, h = px(150, scale), px(57, scale)
    img = Image.new("RGB", (w, h), (255, 255, 255))
    size = px(40, scale)
    mark = render(size, look)
    img.paste(mark, (w - size - px(10, scale), (h - size) // 2), mark)
    return img


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--font", default=None)
    args = parser.parse_args()
    font_path = args.font or find_font()
    for look, out in (("paper", OUT), ("christmas", OUT / "christmas")):
        out.mkdir(exist_ok=True)
        for scale in (100,) + SCALES:
            suffix = "" if scale == 100 else f"-{scale}"
            welcome(font_path, scale, look).save(out / f"welcome{suffix}.bmp")
            header(scale, look).save(out / f"header{suffix}.bmp")
    print(f"wrote {2 * (len(SCALES) + 1)} welcome/header pairs to {OUT} (font: {font_path})")


if __name__ == "__main__":
    main()
