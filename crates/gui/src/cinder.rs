//! The speed landscape and the progress of a file in Cinder: coal banked under
//! its own ash, as the kit draws it for its keys and cards.
//!
//! Coal takes light in: no rim, no gloss, no cracks. Its light is heat, and
//! heat is one smooth field: dark red, red, orange, nearly white, in that
//! order. By day the coal lies under white ash. Nothing here moves by itself:
//! every picture depends only on what it is asked for.
//!
//! Lengths are logical pixels unless a name says otherwise.

use std::cell::RefCell;
use std::rc::Rc;

use tiny_skia::Pixmap;

type Rgb = [u8; 3];
type V = [f32; 3];

const fn hex(v: u32) -> V {
    [
        (v >> 16 & 255) as f32 / 255.0,
        (v >> 8 & 255) as f32 / 255.0,
        (v & 255) as f32 / 255.0,
    ]
}

/// What burns: coal, strontium, copper, gas, potassium, in four steps of heat.
/// The same numbers as the kit's themes/cinder/theme.json.
const FLAMES: [[V; 4]; 5] = [
    [hex(0x4a1206), hex(0xb8380a), hex(0xf0802a), hex(0xffd8a0)],
    [hex(0x450a0c), hex(0xa8141a), hex(0xef6052), hex(0xffcbbb)],
    [hex(0x06301f), hex(0x0d7048), hex(0x35b880), hex(0xc8f5da)],
    [hex(0x0a1c4c), hex(0x1c48b8), hex(0x649df6), hex(0xd6e7ff)],
    [hex(0x2a1048), hex(0x6a35a8), hex(0xb590ec), hex(0xeedfff)],
];

fn mix(a: V, b: V, t: f32) -> V {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn bytes(v: V) -> Rgb {
    v.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn smooth(from: f32, to: f32, v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// `e` to the minus `x`, near enough for light and many times quicker.
fn decay(x: f32) -> f32 {
    let t = (1.0 - x * 0.125).max(0.0);
    let t = t * t;
    let t = t * t;
    t * t
}

/// The flame nearest to the accent, by its hue as `Material.burning` of the
/// kit. A darker or paler step of a flame stays the same flame.
fn flame(accent: Rgb) -> &'static [V; 4] {
    let [r, g, b] = accent.map(f32::from);
    let most = r.max(g).max(b);
    let span = most - r.min(g).min(b);
    // Grey has no hue: coal.
    if span < 0.15 * most.max(1.0) {
        return &FLAMES[0];
    }
    let turn = if most == r {
        ((g - b) / span).rem_euclid(6.0)
    } else if most == g {
        (b - r) / span + 2.0
    } else {
        (r - g) / span + 4.0
    };
    let at = match turn * 60.0 {
        h if h < 12.0 => 1,
        h if h < 70.0 => 0,
        h if h < 172.0 => 2,
        h if h < 235.0 => 3,
        h if h < 300.0 => 4,
        _ => 1,
    };
    &FLAMES[at]
}

/// The light of coal at a heat of 0 to 1.
fn fire(f: &[V; 4], heat: f32) -> V {
    let t = heat.clamp(0.0, 1.0);
    if t < 0.34 {
        f[0].map(|v| v * t / 0.34)
    } else if t < 0.56 {
        mix(f[0], f[1], (t - 0.34) / 0.22)
    } else if t < 0.8 {
        mix(f[1], f[2], (t - 0.56) / 0.24)
    } else {
        mix(f[2], f[3], (t - 0.8) / 0.2)
    }
}

/// What glows in an icon.
pub fn glow(accent: Rgb, dark: bool) -> Rgb {
    bytes(flame(accent)[if dark { 2 } else { 1 }])
}

/// Heat of the bands, in the order they get their colour in.
const HEATS: [f32; 5] = [0.72, 0.90, 0.52, 0.80, 0.42];

fn own(slot: usize, dark: bool, f: &[V; 4]) -> V {
    let slot = slot.min(4);
    if dark {
        return fire(f, HEATS[slot]);
    }
    // A fire is hard to see by day: embers, and ash with less and less in it.
    match slot {
        0 => f[1],
        1 => f[2],
        2 => mix(f[2], hex(0xfbf9f6), 0.50),
        3 => mix(f[1], f[2], 0.5),
        _ => mix(f[2], hex(0xf4efe9), 0.90),
    }
}

/// The colour a file has in the list and in the landscape.
pub fn colour(slot: usize, dark: bool, accent: Rgb) -> Rgb {
    bytes(own(slot, dark, flame(accent)))
}

/// Side of the piece of ash that is made once and laid side by side.
const SIDE: usize = 128;

/// Ash is a fine powder: hardly any grain at arm's length.
fn dust() -> Rc<[f32]> {
    thread_local! {
        static MADE: RefCell<Option<Rc<[f32]>>> = const { RefCell::new(None) };
    }
    MADE.with(|made| {
        made.borrow_mut()
            .get_or_insert_with(|| {
                let mut h = 0x9e37_79b9_u32;
                (0..SIDE * SIDE)
                    .map(|_| {
                        h ^= h << 13;
                        h ^= h >> 17;
                        h ^= h << 5;
                        h as f32 / u32::MAX as f32 - 0.5
                    })
                    .collect()
            })
            .clone()
    })
}

/// One band of the landscape: a layer of the fire, with the heat of its file.
pub struct Band<'a> {
    /// Upper edge for each pixel column.
    pub top: &'a [f32],
    /// The band in front hides what is under this edge.
    pub front: Option<&'a [f32]>,
    pub scale: f32,
    pub dark: bool,
    pub accent: Rgb,
    pub slot: usize,
    /// How far the other bands leave this one the stage, 0 to 1.
    pub hot: f32,
    pub back: f32,
    /// 0 when the file has just finished, 1 when that is over.
    pub finished: f32,
    /// Where the hand is, and how near. In pixels, like the presses.
    pub lamp: (f32, f32, f32),
    /// Place and age, 0 to 1 of its life.
    pub hits: Vec<(f32, f32, f32)>,
}

pub fn band(out: &mut Pixmap, b: &Band) {
    let (width, height) = (out.width() as usize, out.height() as usize);
    let dust = dust();
    let f = flame(b.accent);
    let own = own(b.slot, b.dark, f);
    let base = HEATS[b.slot.min(4)];
    let px = 1.0 / b.scale;
    let (wide, deep) = (width as f32, height as f32 * px);
    let (coal, ash) = (hex(0x171413), hex(0xf4efe9));
    // Looked up for each pixel: the light at each heat.
    let lights: Vec<V> = (0..=255).map(|k| fire(f, k as f32 / 255.0)).collect();

    for (j, row) in out
        .data_mut()
        .chunks_exact_mut(width * 4)
        .enumerate()
        .take(height)
    {
        let y = j as f32 + 0.5;
        for (i, pixel) in row.chunks_exact_mut(4).enumerate() {
            let top = b.top[i.min(b.top.len() - 1)];
            let below = (y - top) * px;
            if below < -0.5 * px || height as f32 - top < b.scale {
                continue;
            }
            // Down to the edge of the band in front.
            let over = match b.front {
                Some(front) => (front[i.min(front.len() - 1)] - y) * px,
                None => f32::MAX,
            };
            if over < -2.0 * px {
                continue;
            }
            let cover = (below * b.scale + 0.5).clamp(0.0, 1.0);
            let x = i as f32 + 0.5;
            // The fire is youngest at the right, where time is now, and
            // hottest at its top, where the air is.
            let kept = (0.86 + 0.14 * x / wide) * (1.0 - 0.20 * (below / deep).clamp(0.0, 1.0));

            // A warm hand, a press and the last flare: each one even swell.
            let mut wake = 0.0;
            if b.lamp.2 > 0.004 && b.hot > 0.004 {
                let far = ((x - b.lamp.0).powi(2) + (y - b.lamp.1).powi(2)) * px * px;
                wake += 0.55 * decay(far / 6400.0) * b.lamp.2 * b.hot;
            }
            for (hx, hy, age) in &b.hits {
                let far = ((x - hx).powi(2) + (y - hy).powi(2)) * px * px;
                let reach = 34.0 + 90.0 * age.sqrt();
                wake += 0.95 * decay(far / (reach * reach)) * (1.0 - age).powi(2);
            }
            if b.finished < 1.0 {
                let at = x / wide - b.finished * 1.3;
                wake += 0.7 * decay(at * at * 16.0) * (1.0 - b.finished);
            }
            let wake = wake.min(1.0);

            let grain = dust[j % SIDE * SIDE + i % SIDE];
            let mut shade = if b.dark {
                let heat = base * kept * (1.0 - 0.30 * b.back);
                let heat = heat + wake * (0.94 - heat).max(0.0);
                let light = lights[(heat * 255.0) as usize & 255];
                let cold = 1.0 - smooth(0.2, 0.7, heat);
                std::array::from_fn(|c| light[c] + coal[c] * cold)
            } else {
                let rest = mix(ash, own, (kept * 1.10).min(1.0) * (1.0 - 0.45 * b.back));
                mix(rest, f[1], wake * 0.62)
            };
            // The band in front stands before this one.
            let dim = 1.0 - decay(over.max(0.0) / 3.0) * if b.dark { 0.34 } else { 0.14 };
            shade = shade.map(|v| v * dim + grain * 0.016);

            for c in 0..3 {
                let had = f32::from(pixel[c]);
                pixel[c] = (had + (shade[c].clamp(0.0, 1.0) * 255.0 - had) * cover) as u8;
            }
            let had = f32::from(pixel[3]);
            pixel[3] = (had + (255.0 - had) * cover).ceil() as u8;
            for c in 0..3 {
                pixel[c] = pixel[c].min(pixel[3]);
            }
        }
    }
}

/// Progress as a bed of coal that heats from the left. In pixels; `colour` is
/// the colour the file has in the list.
pub fn bed(out: &mut Pixmap, scale: f32, dark: bool, colour: Rgb, done: f32, rests: bool) {
    let width = out.width() as usize;
    let px = 1.0 / scale;
    let (w, h) = (out.width() as f32 * px, out.height() as f32 * px);
    let reach = if done > 0.0 { (w * done).max(h) } else { 0.0 };
    let r = h / 2.0;
    let own = colour.map(|c| f32::from(c) / 255.0);
    let raw = if dark { hex(0x3a3431) } else { hex(0xd8d1c7) };
    let hot = mix(own, [1.0, 0.93, 0.80], if dark { 0.34 } else { 0.16 });
    // How far a place lies in a pill from 0 to `to`.
    let inside = |x: f32, y: f32, to: f32| {
        let q = (x - to / 2.0).abs() - to / 2.0 + r;
        (0.5 - (q.max(0.0).hypot(y - h / 2.0) - r) * scale).clamp(0.0, 1.0)
    };
    for (j, row) in out.data_mut().chunks_exact_mut(width * 4).enumerate() {
        let y = (j as f32 + 0.5) * px;
        for (i, pixel) in row.chunks_exact_mut(4).enumerate() {
            let x = (i as f32 + 0.5) * px;
            let cover = inside(x, y, w);
            if cover <= 0.0 {
                continue;
            }
            let mut shade = raw;
            if reach > 0.0 && x < reach + px {
                // Warmest where it is working now.
                let front = if rests {
                    0.0
                } else {
                    decay((reach - x).max(0.0) / 26.0)
                };
                shade = mix(raw, mix(own, hot, front), inside(x, y, reach));
            }
            let shade = bytes(shade);
            for c in 0..3 {
                pixel[c] = (f32::from(shade[c]) * cover) as u8;
            }
            pixel[3] = (cover * 255.0).ceil() as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window, its icons and the landscape ask with other steps of the
    /// same flame, and all have to burn alike.
    #[test]
    fn every_step_of_a_flame_is_that_flame() {
        for f in &FLAMES {
            for step in &f[1..3] {
                for part in [0.8, 1.0] {
                    assert_eq!(flame(bytes(step.map(|c| c * part))), f, "{step:?}");
                }
            }
        }
        assert_eq!(flame([90, 90, 92]), &FLAMES[0]);
    }

    /// Neighbours in the list and in the landscape have to be told apart.
    #[test]
    fn five_files_have_five_colours() {
        for accent in FLAMES.map(|f| bytes(f[1])) {
            for dark in [false, true] {
                for a in 0..5 {
                    for b in a + 1..5 {
                        let [a, b] = [a, b].map(|slot| colour(slot, dark, accent));
                        let far: i32 = (0..3)
                            .map(|i| (i32::from(a[i]) - i32::from(b[i])).abs())
                            .sum();
                        assert!(far > 36, "{a:?} and {b:?}, dark {dark}");
                    }
                }
            }
        }
    }
}
