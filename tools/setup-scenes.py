#!/usr/bin/env python3
"""Draws the scenes of the setup window: crates/gui/assets/setup/*.svg.

Each picture is the bench of a maker. The rabbit is what is being made; UDM
draws it itself (crates/gui/src/setup/scene.rs) and colours it from the feet up
while files are copied. The one thing beside it is smaller, stands clear of it
and takes part in the work.

A file holds layers, from back to front, each after a line `<!--layer NAME ...-->`:

  back            always there
  stand           the rabbit's shadow; leaves with it
  tie             there until all is done
  warm            behind the rabbit, comes with the work
  front           always there, before the rabbit
  heat            before the rabbit, comes with the work
  bloom up A B    comes from height B up to height A with the work
  bloom right A B the same, from A on the left to B on the right
  shrink X Y S    gets smaller towards the point X, Y, down to the size S
  end N           appears when all is done, falling N pixels

Run it after a change here and check the result in the pictures of the setup
tests (`UDM_SETUP_RENDER_DIR`).
"""

import math
import random
import re
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "crates/gui/assets/setup"
W, H = 760, 500
# The middle of the rabbit and the ground under its feet, as in scene.rs.
CX, FEET = 524, 414


def mix(a, b, t):
    pair = zip(*([int(h[i:i + 2], 16) for i in (1, 3, 5)] for h in (a, b)))
    return "#%02x%02x%02x" % tuple(int(x + (y - x) * t) for x, y in pair)


def el(x, y, rx, ry, fill, extra=""):
    return f'<ellipse cx="{x}" cy="{y}" rx="{rx}" ry="{ry}" fill="{fill}" {extra}/>'


def path(d, fill="none", stroke="none", width=0, extra=""):
    line = f'stroke="{stroke}" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round"'
    return f'<path d="{d}" fill="{fill}" {line if width else ""} {extra}/>'


def line(d, colour, width, extra=""):
    return path(d, "none", colour, width, extra)


def linear(name, *colours, to=(1, 1)):
    stops = "".join(f'<stop offset="{i / (len(colours) - 1)}" stop-color="{c}"/>'
                    for i, c in enumerate(colours))
    return f'<linearGradient id="{name}" x1="0" y1="0" x2="{to[0]}" y2="{to[1]}">{stops}</linearGradient>'


def radial(name, stops, cx=0.5, cy=0.5, r=0.5):
    inner = "".join(f'<stop offset="{o}" stop-color="{c}" stop-opacity="{a}"/>' for o, c, a in stops)
    return f'<radialGradient id="{name}" cx="{cx}" cy="{cy}" r="{r}">{inner}</radialGradient>'


def shadow(x, y, rx, ry, dark, alpha=None, colour="#000"):
    alpha = alpha if alpha is not None else (0.55 if dark else 0.26)
    return (el(x, y, rx, ry, colour, f'opacity="{alpha}" filter="url(#wide)"')
            + el(x - 2, y - 3, rx * 0.72, ry * 0.45, colour, f'opacity="{alpha}" filter="url(#near)"'))


def bench(extra=""):
    return f'<rect y="352" width="{W}" height="148" fill="url(#top)"/>' + extra


# Behind the words: the wall from its top to its foot, then the bench from its
# far edge to the near one. The words come from the kit (`SetupLayout`).
GROUND = {
    "cinder": (("#f4f2ee", "#eceae5", "#dedad3", "#cfcac2"), ("#211f1d", "#1a1817", "#2a2725", "#1d1b19")),
    "porcelain": (("#f7faff", "#e9f0fb", "#fdfefe", "#dfe8f5"), ("#0c1330", "#101a3e", "#1c2958", "#121b40")),
    "glass": (("#f4f8ff", "#e9f1fd", "#fbfdff", "#dfeafb"), ("#0b1022", "#10172f", "#1a2342", "#0e152c")),
    "paper": (("#fbf3e4", "#f6e9d2", "#f0e2c8", "#ecdcc0"), ("#24150e", "#2c1a11", "#2a1810", "#241309")),
    "ink": (("#f6f4ef", "#f3f0ea", "#e2dcd0", "#dad3c5"), ("#141417", "#17171a", "#232327", "#1c1c20")),
    "christmas": (("#e3eef3", "#f0f3ee", "#fbfaf5", "#e6e6dd"), ("#0f1f27", "#152a31", "#d5dbdb", "#a3b1b5")),
    "tet": (("#fff4e6", "#fbe6cf", "#8c1f16", "#5e120d"), ("#1c0906", "#260c08", "#4a120c", "#280906")),
}


def cinder(d):
    """It sits on coals that a hand fan wakes."""
    r = random.Random(4)
    defs = [radial("fire", [(0, "#ff8a2e", 0.95), (0.45, "#ff6a1a", 0.45), (1, "#ff5a10", 0)])]
    count = [0]

    def coal(x, y, w, h, shape, heat):
        count[0] += 1
        name = f"c{count[0]}"
        outline = "M" + " L".join(f"{x + w / 2 * u:.1f} {y + h / 2 * v:.1f}" for u, v in shape) + "Z"
        top = mix("#6a635e" if not d else "#57504b", "#b9603a", heat * 0.55)
        defs.append(linear(name, top, mix("#35302d", "#e8571a", heat), mix("#1b1816", "#ffb04a", heat), to=(0.3, 1)))
        # The lit face, kept inside the outline.
        face = [shape[k] for k in (6, 7, 8, 9)]
        shine = "M" + " L".join(f"{x + w / 2 * u * 0.9:.1f} {y + h / 2 * v * 0.9:.1f}" for u, v in face) + "Z"
        return (path(outline, f"url(#{name})", mix("#1b1816", "#7a2408", heat), 1.2)
                + path(shine, "#fff", extra='opacity=".10"'))

    def row(y, places, h):
        cold = hot = ""
        for x, w in places:
            shape = []
            for k in range(11):
                t = 2 * math.pi * k / 11 + r.uniform(-0.16, 0.16)
                q = r.uniform(0.86, 1.06)
                shape.append((q * math.cos(t), q * math.sin(t)))
            at = y + r.uniform(-2, 2)
            cold += coal(CX + x, at, w, h, shape, 0)
            hot += coal(CX + x, at, w, h, shape, max(0, 1 - abs(x) / 230))
        return cold, hot

    far = row(402, [(-100, 42), (-64, 46), (64, 48), (100, 40)], 27)
    near = row(420, [(-120, 34), (118, 32), (-92, 48), (92, 48), (-48, 52), (47, 52), (-1, 54)], 29)
    ground = path("M0 366 C140 350 300 362 430 354 S660 348 760 360 V500 H0Z", "url(#top)")
    light, deep = ("#e2c592", "#b98f55") if not d else ("#957248", "#614627")
    rib = mix(deep, "#2a1a08", 0.3)
    leaf = ("M708 446 C678 446 658 432 660 414 C662 397 682 390 704 392 "
            "C730 394 746 406 744 422 C742 436 728 446 708 446Z")
    defs += [linear("fan", light, deep), f'<clipPath id="leaf"><path d="{leaf}"/></clipPath>']
    fan = shadow(704, 450, 44, 7, d) + line("M698 440 L680 474", rib, 8) + line("M696.6 440 L678.8 473", light, 2.4)
    fan += path(leaf, "url(#fan)") + '<g clip-path="url(#leaf)">'
    fan += line(" ".join(f"M{650 + i * 9} 388 l-22 62" for i in range(-1, 15)), rib, 0.9, 'opacity=".55"')
    fan += line(" ".join(f"M{640 + i * 3} {386 + i * 6.4:.1f} l116 14" for i in range(-3, 12)), rib, 0.9, 'opacity=".4"')
    fan += "</g>" + line(leaf, rib, 2.4)
    return defs, [
        ("back", ground + shadow(CX, 430, 160, 15, d) + far[0]),
        ("warm", el(CX, 418, 214, 66, "url(#fire)", 'opacity=".8"') + far[1]),
        ("front", near[0] + fan),
        ("heat", near[1]),
    ]


def porcelain(d):
    """Raw clay on a turning wheel, painted from a bowl of cobalt."""
    blue = "#1f4fb4" if not d else "#5f86de"
    ring = "#8f623c" if not d else "#5b3d25"
    defs = [linear("bowl", *(("#ffffff", "#b9c9e6") if not d else ("#dfe6f8", "#6f82b4"))),
            linear("cobalt", "#3f76dc", "#143a8f"), linear("wood", "#9a6a43", "#5d3b22", to=(0, 1))]
    rim = line("M0 353 H760", blue, 2.2) + line("M0 358.5 H760", blue, 0.9, 'opacity=".75"')
    wheel = shadow(CX + 4, 438, 122, 12, d, colour="#0a1c4a")
    wheel += path(f"M{CX - 114} 411 v10 a114 21 0 0 0 228 0 v-10Z", "url(#wood)")
    wheel += el(CX, 411, 114, 21, "#b98557" if not d else "#7d5737")
    wheel += "".join(el(CX, 411, k, round(21 * k / 114, 1), "none", f'stroke="{ring}" stroke-width=".9" opacity=".55"')
                     for k in (98, 78, 58))
    x, y = 684, 430
    bowl = shadow(x + 4, y + 31, 40, 6, d, colour="#0a1c4a")
    bowl += path(f"M{x - 40} {y} C{x - 38} {y + 24} {x - 20} {y + 32} {x - 15} {y + 32} H{x + 15} "
                 f"C{x + 20} {y + 32} {x + 38} {y + 24} {x + 40} {y}Z", "url(#bowl)")
    bowl += line(f"M{x - 36} {y + 12} C{x - 20} {y + 20} {x + 20} {y + 20} {x + 36} {y + 12}", "#2a5cc4", 1.8)
    bowl += el(x, y, 40, 9, "#fff" if not d else "#e4ebfb") + el(x, y + 1.2, 35, 6.8, "#c7d5ee")
    bowl += el(x, y + 2.4, 33, 5.2, "url(#cobalt)")
    bowl += line(f"M{x - 50} {y - 9} L{x + 34} {y - 3}", "#8a5a34", 4.6)
    bowl += line(f"M{x - 50} {y - 10.3} L{x + 28} {y - 4.7}", "#c99462", 1.2)
    bowl += line(f"M{x + 32} {y - 3.2} L{x + 41} {y - 2.4}", "#c9ccd4", 5.4)
    bowl += path(f"M{x + 41} {y - 5.4} C{x + 50} {y - 5} {x + 56} {y + 1} {x + 62} {y + 5} "
                 f"C{x + 53} {y + 4} {x + 46} {y + 2} {x + 41} {y + 0.6}Z", "#143a8f")
    return defs, [("back", bench(rim) + wheel), ("stand", shadow(CX, 415, 86, 8, d)), ("front", bowl)]


def glass(d):
    """One beam of light; the finished glass splits it on the bench."""
    defs = [radial("pool", [(0, "#6fb4ff", 0.75), (0.55, "#8f7bff", 0.35), (1, "#ff9ad5", 0)]),
            radial("spot", [(0, "#ffffff", 1), (0.5, "#c9f0ff", 0.5), (1, "#c9f0ff", 0)]),
            '<linearGradient id="beam" gradientUnits="userSpaceOnUse" x1="290" y1="0" x2="500" y2="330">'
            '<stop offset="0" stop-color="#fff" stop-opacity="0"/><stop offset="1" '
            f'stop-color="{"#ffffff" if not d else "#bcd4ff"}" stop-opacity="{0.9 if not d else 0.2}"/></linearGradient>']
    beam = path("M326 0 L392 0 L590 300 L452 330Z", "url(#beam)", extra='opacity=".7" filter="url(#near)"')
    rays = ""
    for i, colour in enumerate(("#ff8fb8", "#ffc978", "#fff08a", "#9af0b8", "#7fd4ff", "#a797ff")):
        y0, y1 = 406 + i * 4.2, 406 + i * 13.5
        rays += path(f"M{CX + 50} {y0:.1f} L{CX + 300} {y1 - 6} L{CX + 300} {y1 + 9} L{CX + 50} {y0 + 5:.1f}Z", colour,
                     extra=f'opacity="{0.62 if not d else 0.5}" filter="url(#near)"')
    rays += el(CX + 44, 418, 100, 15, "url(#pool)") + el(CX + 34, 416, 52, 6, "url(#spot)")
    return defs, [("back", bench() + beam),
                  ("stand", shadow(CX + 10, 415, 92, 9, d, 0.16 if not d else 0.5, "#102a66")), ("warm", rays)]


def paper(d):
    """It stands on a sheet that still has its creases, by a crane made earlier."""
    sheet, crease = ("#fffaf0", "#e0cba6") if not d else ("#4b2f1f", "#6d4a33")
    corners = "M388 482 L414 368 L676 368 L742 482Z"

    def at(u, v):
        return f"{414 - 26 * v + (262 + 92 * v) * u:.1f} {368 + 114 * v:.1f}"

    creases = [((0, 0), (1, 1)), ((1, 0), (0, 1)), ((0.5, 0), (0.5, 1)), ((0, 0.5), (1, 0.5)), ((0.5, 0), (0, 0.5)),
               ((0.5, 0), (1, 0.5)), ((0, 0.5), (0.5, 1)), ((1, 0.5), (0.5, 1))]
    s = bench() + path(corners, "#000", extra=f'opacity="{0.55 if d else 0.18}" filter="url(#wide)" transform="translate(5 7)"')
    s += path(corners, sheet) + line(" ".join(f"M{at(*a)} L{at(*b)}" for a, b in creases), crease, 1.1)
    x, y, k = 690, 458, 0.86
    c = ("#f7c9a8", "#e08a5c", "#c05f33", "#f0ab80") if not d else ("#ffe3b4", "#d79a58", "#a8672f", "#f0bd7c")

    def fold(colour, *points):
        return path("M" + " L".join(f"{x + u * k:.1f} {y + v * k:.1f}" for u, v in points) + "Z", colour)

    crane = shadow(x, y + 2, 40, 6, d, colour="#2a1204")
    crane += fold(c[2], (-8, -20), (8, -66), (20, -16)) + fold(c[1], (-14, -14), (-58, -46), (-4, -24))
    crane += fold(c[2], (12, -16), (46, -56), (22, -8)) + fold(c[1], (46, -56), (58, -46), (43, -49))
    crane += fold(c[3], (-18, -14), (2, -26), (24, -12), (4, 2)) + fold(c[1], (2, -26), (24, -12), (4, 2))
    crane += fold(c[0], (-16, -15), (-26, -74), (8, -20)) + fold(c[3], (-26, -74), (8, -20), (2, -14))
    return [], [("back", s), ("stand", shadow(CX + 8, 412, 96, 9, d, colour="#2a1204")), ("front", crane)]


def ink(d):
    """Painted on a hanging scroll. The seal says that it is finished."""
    wash = "#4b4e57" if not d else "#8d93a3"
    defs = [linear("stone", *(("#3c3d43", "#17181b") if not d else ("#5b5c66", "#2a2b31")))]
    s = f'<rect y="430" width="{W}" height="70" fill="url(#top)"/>'
    x0, wide = CX - 144, 288
    s += (f'<rect x="{x0}" y="58" width="{wide}" height="392" fill="#000" opacity="{0.10 if not d else 0.5}" '
          'filter="url(#wide)" transform="translate(4 7)"/>'
          f'<rect x="{x0}" y="58" width="{wide}" height="392" fill="{"#fffefa" if not d else "#1f1f23"}"/>')
    for y in (52, 446):
        s += (f'<rect x="{x0 - 10}" y="{y}" width="{wide + 20}" height="10" rx="5" fill="{"#3a2c22" if not d else "#6b5442"}"/>'
              f'<rect x="{x0 - 6}" y="{y + 1.6}" width="{wide + 12}" height="1.6" rx=".8" fill="#fff" opacity=".22"/>')
    s += f'<rect x="{x0}" y="62" width="{wide}" height="8" fill="#000" opacity=".06"/>'
    x, y = 712, 454
    stone = shadow(x, y + 12, 34, 6, d) + path(f"M{x - 32} {y} v8 a32 10 0 0 0 64 0 v-8Z", "url(#stone)")
    stone += el(x, y, 32, 10, "#4a4b52" if not d else "#666873") + el(x + 1, y + 1, 25, 6.8, "#0b0b0d")
    stone += el(x - 8, y - 1, 7, 1.4, "#fff", 'opacity=".28"')
    stone += line(f"M{x - 18} {y - 4.6} L{x + 32} {y - 22}", "#7a4d2b", 4.6)
    stone += line(f"M{x - 16} {y - 6.6} L{x + 31} {y - 23}", "#c08c5c", 1.2)
    stone += path(f"M{x - 17} {y - 7.6} L{x - 15.4} {y - 2.2} C{x - 23} {y + 1} {x - 28} {y + 1} {x - 34} {y + 4.6} "
                  f"C{x - 30} {y - 2} {x - 25} {y - 5.4} {x - 17} {y - 7.6}Z", "#0b0b0d" if not d else "#c9c5bd")
    seal = ('<g transform="translate(630 402) rotate(-2)"><rect width="26" height="26" rx="3" fill="#c22a1c"/>'
            + line("M7.5 6.5 V13.5 a5.5 5.5 0 0 0 11 0 V6.5", "#fff4ea", 2.6) + line("M7 21.6 H19", "#fff4ea", 2) + "</g>")
    return defs, [("back", s), ("stand", el(CX, 393, 74, 7, wash, 'opacity=".12" filter="url(#wide)"')),
                  ("warm", el(CX, 393, 112, 9, wash, 'opacity=".16" filter="url(#wide)"')), ("front", stone),
                  ("end 0", seal)]


def christmas(d):
    """Knitted from a ball that gets smaller, under lights that come on."""
    defs = [radial("yarn", [(0, "#f0564a", 1), (0.6, "#c92824", 1), (1, "#7d1212", 1)], 0.35, 0.3, 0.75)]
    s = path("M0 372 C160 350 330 366 480 356 S690 352 760 366 V500 H0Z", "url(#top)")
    stitch = "#cfd0c6" if not d else "#8b9a9f"
    s += line(" ".join(f"M{i * 14.6:.1f} {384 + j * 14} l5.4 8.6 l5.4 -8.6" for j in range(9) for i in range(-1, 53)),
              stitch, 2.2, 'opacity=".34"')
    cord = "#2f5a4b" if not d else "#5c7f74"

    def swag(t):
        return 300 + 352 * t, -2 + 46 * math.sin(math.pi * ((t * 2) % 1))

    s += line("M" + " L".join("%.1f %.1f" % swag(i / 60) for i in range(61)), cord, 2)
    off = on = ""
    for i in range(10):
        x, y = swag((i + 0.5) / 10)
        colour = ("#e2453a", "#f3b437", "#3fa777", "#4a90d9")[i % 4]
        bulb = (f"M{x - 4.6:.1f} {y + 7:.1f} c-1 6 2.6 11 4.6 13 c2 -2 5.6 -7 4.6 -13 c-1.6 -3.4 -7.6 -3.4 -9.2 0Z")
        gleam = el(round(x - 1.8, 1), round(y + 9, 1), 1.2, 2.6, "#fff", 'opacity=".6"')
        off += f'<rect x="{x - 2.6:.1f}" y="{y - 1:.1f}" width="5.2" height="6" rx="1.4" fill="{cord}"/>'
        off += path(bulb, mix(colour, "#8a9a9a" if not d else "#2c3a3f", 0.62)) + gleam
        on += f'<circle cx="{x:.1f}" cy="{y + 11:.1f}" r="17" fill="{colour}" opacity="{0.5 if d else 0.28}" filter="url(#wide)"/>'
        on += path(bulb, colour) + gleam
    x, y, size = 694, 419, 33
    yarn = f"M{CX + 66} 409 C{CX + 90} 430 {CX + 106} 444 {CX + 126} 440 S {x - 28} 430 {x} 444"
    thread = line(yarn, "#8e1a18", 4.2) + line(yarn, "#d6332c", 2.6)
    ball = shadow(x + 3, 453, size + 6, 6, d, colour="#0b2a2a")
    for (ax, ay), (bx, by) in (((x - 34, y - 52), (x + 12, y + 8)), ((x + 34, y - 54), (x - 10, y + 8))):
        ball += line(f"M{ax} {ay} L{bx} {by}", "#a87a48", 4) + line(f"M{ax - 0.8} {ay - 0.4} L{bx - 0.8} {by - 0.4}", "#e2bd8a", 1.3)
        ball += f'<circle cx="{ax}" cy="{ay}" r="4.6" fill="#1f7a55"/><circle cx="{ax - 1.3}" cy="{ay - 1.4}" r="1.3" fill="#fff" opacity=".7"/>'
    defs.append(f'<clipPath id="ball"><circle cx="{x}" cy="{y}" r="{size}"/></clipPath>')
    ball += f'<circle cx="{x}" cy="{y}" r="{size}" fill="url(#yarn)"/><g clip-path="url(#ball)">'
    for turn, shift in ((-35, 0), (40, 1), (95, 2)):
        for i in range(-3, 4):
            h = y + i * size / 7
            ball += line(f"M{x - size} {h:.1f} Q{x} {h - size * 0.55:.1f} {x + size} {h:.1f}",
                         "#7d1212" if i % 2 else "#ff8175", 1.1,
                         f'opacity=".5" transform="rotate({turn} {x} {y}) translate(0 {shift * size * 0.35 - size * 0.2:.1f})"')
    ball += "</g>"
    hat = (f'<g transform="translate({CX - 44} 169) rotate(-14)">'
           + path("M-23 4 C-20 -24 -4 -42 20 -40 C30 -38 36 -28 34 -20 C24 -26 18 -18 22 4Z", "#c92824")
           + line("M-14 -4 C-10 -22 0 -34 14 -35", "#f0675c", 2.4)
           + '<rect x="-27" y="-2" width="53" height="13" rx="6.5" fill="#fffdf6"/>'
           '<circle cx="35" cy="-18" r="7.5" fill="#fffdf6"/></g>')
    return defs, [("back", s + off), ("stand", shadow(CX, 414, 98, 9, d, 0.3 if not d else 0.45, "#0b2a2a")), ("tie", thread),
                  (f"shrink {x} 453 0.74", ball), ("bloom right 300 652", on), ("end 26", hat)]


def tet(d):
    """Lacquer polished on a lacquer table while a branch of peach opens."""
    r = random.Random(9)
    defs = [linear("vase", "#fbf6ea", "#b9a98c")]
    s = bench(line("M0 353 H760", "#d9a441", 2.4))
    for bright in (0.35, 0.7):
        dust = " ".join(f"M{r.uniform(0, W):.0f} {r.uniform(364, 498):.0f}h.01" for _ in range(70))
        s += line(dust, "#f0c56a", 1.4 + bright, f'opacity="{bright}"')
    x, y = 702, 442
    wood = "#4a2c1c" if not d else "#7a5238"
    vase = shadow(x + 3, y + 2, 30, 6, d, 0.5)
    for d_, w in ((f"M{x} {y - 66} C{x - 4} {y - 110} {x + 14} {y - 140} {x + 4} {y - 190} C{x} {y - 220} {x + 14} {y - 250} {x + 8} {y - 282}", 4.4),
                  (f"M{x + 4} {y - 118} C{x - 10} {y - 146} {x - 24} {y - 152} {x - 30} {y - 176}", 3),
                  (f"M{x + 6} {y - 168} C{x + 22} {y - 186} {x + 28} {y - 206} {x + 36} {y - 222}", 2.6),
                  (f"M{x + 2} {y - 214} C{x - 10} {y - 236} {x - 26} {y - 244} {x - 32} {y - 262}", 2.2)):
        vase += line(d_, wood, w)
    buds = flowers = ""
    for i, (u, v, q) in enumerate(((8, -284, 8), (-31, -178, 9), (36, -224, 9), (-32, -264, 8), (6, -238, 8), (-20, -154, 8),
                                   (24, -190, 8), (2, -196, 7), (-6, -134, 7), (12, -138, 7), (-18, -246, 6), (30, -206, 6),
                                   (12, -262, 6))):
        fx, fy = x + u, y + v
        buds += el(fx, fy, 3, 3.8, "#d95a7e") + line(f"M{fx - 2.6} {fy + 2} Q{fx} {fy + 5} {fx + 2.6} {fy + 2}", "#6b7a3a", 1.4)
        for a in range(5):
            t = a * 2 * math.pi / 5 + i
            flowers += (f'<circle cx="{fx + q * 0.62 * math.cos(t):.1f}" cy="{fy + q * 0.62 * math.sin(t):.1f}" '
                        f'r="{q * 0.56:.1f}" fill="{"#f58aa6" if a % 2 else "#f9a4ba"}"/>')
        flowers += (f'<circle cx="{fx}" cy="{fy}" r="{q * 0.3:.1f}" fill="#c9325c"/>'
                    f'<circle cx="{fx}" cy="{fy}" r="{q * 0.14:.1f}" fill="#ffd97a"/>')
    vase += buds
    vase += path(f"M{x - 9} {y - 70} C{x - 8} {y - 54} {x - 26} {y - 48} {x - 26} {y - 26} C{x - 26} {y - 10} {x - 15} {y} {x - 13} {y} "
                 f"H{x + 13} C{x + 15} {y} {x + 26} {y - 10} {x + 26} {y - 26} C{x + 26} {y - 48} {x + 8} {y - 54} {x + 9} {y - 70}Z",
                 "url(#vase)") + el(x, y - 70, 9, 2.6, "#8d7c60")
    vase += line(f"M{x - 25.6} {y - 30} H{x + 25.6} M{x - 24} {y - 16} H{x + 24} "
                 + " ".join(f"M{x + i * 12 - 5} {y - 21} q5 -7 10 0" for i in (-1, 0, 1)), "#2a5cc4", 1.5)
    return defs, [("back", s), ("stand", shadow(CX, 415, 90, 8, d, 0.5)), ("front", vase),
                  (f"bloom up {y - 296} {y - 122}", flowers)]


def main():
    OUT.mkdir(exist_ok=True)
    for scene in (cinder, porcelain, glass, paper, ink, christmas, tet):
        name = scene.__name__
        for d, shade in enumerate(("light", "dark")):
            wall = GROUND[name][d]
            defs, layers = scene(d)
            head = [linear("wall", *wall[:2], to=(0, 1)), linear("top", *wall[2:], to=(0, 1))] + defs
            for f, size in (("wide", 7), ("near", 2.4)):
                head.append(f'<filter id="{f}" x="-50%" y="-150%" width="200%" height="400%">'
                            f'<feGaussianBlur stdDeviation="{size}"/></filter>')
            assert layers[0][0] == "back"
            layers[0] = ("back", f'<rect width="{W}" height="{H}" fill="url(#wall)"/>' + layers[0][1])
            text = "<defs>" + "".join(head) + "</defs>\n"
            text += "".join(f"<!--layer {layer}-->\n{drawing}\n" for layer, drawing in layers)
            text = re.sub(r" +/>", "/>", text).replace('fill="none"  ', 'fill="none" ')
            (OUT / f"{name}-{shade}.svg").write_text(text, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
