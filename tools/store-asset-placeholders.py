#!/usr/bin/env python3
"""Create and verify labelled SVG planning canvases; never store-upload assets."""
import argparse
import json
import struct
from pathlib import Path
from xml.etree import ElementTree as ET


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    sizes = {'screenshot': (1280, 800), 'chrome-fallback': (640, 400),
             'edge-fallback': (640, 480), 'small-promo': (440, 280),
             'marquee': (1400, 560), 'edge-logo': (300, 300),
             'store-icon': (128, 128), 'amo-icon': (64, 64)}
    results = {}
    for name, (width, height) in sizes.items():
        path = args.out / (name + '.svg')
        path.write_text(
            f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" '
            f'viewBox="0 0 {width} {height}"><rect width="100%" height="100%" fill="#eee"/>'
            f'<text x="8" y="24" font-size="12">PLACEHOLDER {width}x{height}</text></svg>\n',
            encoding='utf-8', newline='\n')
        element = ET.parse(path).getroot()
        if (int(element.attrib['width']), int(element.attrib['height'])) != (width, height):
            raise ValueError('placeholder dimensions wrong: ' + str(path))
        if element.attrib['viewBox'] != f'0 0 {width} {height}':
            raise ValueError('placeholder viewBox wrong')
        results[path.name] = [width, height]
    icons = Path(__file__).resolve().parents[1] / 'extension' / 'icons'
    for size in (16, 32, 48, 64, 128, 300):
        path = icons / f'icon{size}.png'
        if not path.exists():
            results[str(path.relative_to(icons.parent))] = 'MISSING'
            continue
        data = path.read_bytes()
        if data[:8] != b'\x89PNG\r\n\x1a\n' or data[12:16] != b'IHDR':
            raise ValueError('invalid PNG header: ' + str(path))
        dimensions = struct.unpack('>II', data[16:24])
        if dimensions != (size, size):
            raise ValueError('icon dimensions wrong: ' + str(path))
        results[str(path.relative_to(icons.parent))] = list(dimensions)
    print(json.dumps(results, indent=2))


if __name__ == '__main__':
    main()
