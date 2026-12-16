#!/usr/bin/env python3
"""Render the NSIS installer art from the app icon (light theme only).

Outputs 24-bit BMPs, the format MUI2 expects:
  art/welcome.bmp  164x314  welcome and finish pages (install and uninstall)
  art/header.bmp   150x57   page header, right side

Inputs: crates/gui/assets/icon-256.png and Inter (the app font) from the pinned
cino-ui crate (pass --font to point elsewhere). Needs Pillow.
Run:  python3 packaging/windows/make-installer-art.py [--font path.ttf]
"""
import argparse
import glob
import os
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[2]
ICON = ROOT / "crates" / "gui" / "assets" / "icon-256.png"
OUT = Path(__file__).resolve().parent / "art"

# App palette, light theme: Win11 neutral surface, logo lavender, label text.
TOP = (233, 231, 250)      # lavender from the icon tile, softened
BOTTOM = (249, 249, 249)   # Windows 11 light surface
LABEL = (27, 27, 27)
LABEL2 = (96, 96, 96)


def find_font():
    pattern = os.path.expanduser(
        "~/.cargo/registry/src/*/cino-ui-0.6.0/ui/fonts/Inter-SemiBold.ttf"
    )
    hits = sorted(glob.glob(pattern))
    return hits[-1] if hits else None


def logo(size):
    return Image.open(ICON).convert("RGBA").resize((size, size), Image.LANCZOS)


def welcome(font_path):
    w, h = 164, 314
    img = Image.new("RGB", (w, h))
    px = img.load()
    for y in range(h):
        t = y / (h - 1)
        c = tuple(round(a + (b - a) * t) for a, b in zip(TOP, BOTTOM))
        for x in range(w):
            px[x, y] = c
    mark = logo(88)
    img.paste(mark, ((w - 88) // 2, 70), mark)
    draw = ImageDraw.Draw(img)
    big = ImageFont.truetype(font_path, 26) if font_path else ImageFont.load_default()
    small = ImageFont.truetype(font_path, 10) if font_path else ImageFont.load_default()
    for text, font, y, color in (
        ("UDM", big, 172, LABEL),
        ("Universal Download Manager", small, 206, LABEL2),
    ):
        tw = draw.textlength(text, font=font)
        draw.text(((w - tw) / 2, y), text, font=font, fill=color)
    return img


def header():
    w, h = 150, 57
    img = Image.new("RGB", (w, h), (255, 255, 255))
    mark = logo(40)
    img.paste(mark, (w - 40 - 10, (h - 40) // 2), mark)
    return img


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--font", default=None)
    args = parser.parse_args()
    font_path = args.font or find_font()
    OUT.mkdir(exist_ok=True)
    welcome(font_path).save(OUT / "welcome.bmp")
    header().save(OUT / "header.bmp")
    print(f"wrote {OUT / 'welcome.bmp'} and {OUT / 'header.bmp'} (font: {font_path})")


if __name__ == "__main__":
    main()
