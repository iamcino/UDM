"""Write UDM's vector glyph pack from pinned Fluent System Icons sources.

Same pack language as Cino-UI's tools/pack_svg.py: genuine Fluent filled
geometry on the 24 grid, the two-ink glass gradient from the IconPalette
hue pairs, 96px intrinsic size. The output stays vector, so Slint draws each
glyph at the size it is shown and edges stay sharp at 125% and 150% scaling.

Sources and their SHA-256 live in crates/gui/assets/glyphs/svg/sources.
No network is used.

    python3 packaging/generate-svg-glyphs.py          # write
    python3 packaging/generate-svg-glyphs.py --check  # verify only
"""
import hashlib
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent / 'crates' / 'gui' / 'assets' / 'glyphs' / 'svg'
PALETTE = {
    'green': ('#4ade80', '#15803d'),
    'amber': ('#fbbf24', '#a16207'),
    'blue': ('#60a5fa', '#2563eb'),
    'cyan': ('#22d3ee', '#0e7490'),
    'orange': ('#fb923c', '#c2410c'),
    'red': ('#f87171', '#dc2626'),
    'violet': ('#a78bfa', '#7c3aed'),
    'pink': ('#f472b6', '#be185d'),
    'slate': ('#94a3b8', '#475569'),
}


def gradient_svg(svg, hue):
    a, b = PALETTE[hue]
    defs = (f'<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1">'
            f'<stop stop-color="{a}"/><stop offset="1" stop-color="{b}"/></linearGradient></defs>')
    svg = re.sub(r'(<svg[^>]*>)', r'\1' + defs, svg, count=1)
    svg = svg.replace('width="24" height="24"', 'width="96" height="96"', 1)
    return re.sub(r'fill="(?:#212121|currentColor|black|#000000)"', 'fill="url(#g)"', svg)


def main():
    check = '--check' in sys.argv
    manifest = json.loads((ROOT / 'sources' / 'manifest.json').read_text(encoding='utf-8'))
    bad = 0
    for entry in manifest['assets']:
        src = ROOT / 'sources' / f"{entry['key']}.svg"
        raw = src.read_bytes()
        if hashlib.sha256(raw).hexdigest() != entry['sha256']:
            print(f"sha256 mismatch: {src.name}")
            bad += 1
            continue
        out = ROOT / f"{entry['key']}.svg"
        text = gradient_svg(raw.decode('utf-8'), entry['hue'])
        if check:
            if not out.exists() or out.read_text(encoding='utf-8') != text:
                print(f"stale: {out.name}")
                bad += 1
        else:
            out.write_text(text, encoding='utf-8')
    if bad:
        sys.exit(1)
    print(f"{len(manifest['assets'])} glyphs {'ok' if check else 'written'}")


if __name__ == '__main__':
    main()
