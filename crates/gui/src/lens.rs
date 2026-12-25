//! How the Glass theme bends light. A drop is a dome of glass lying on the
//! landscape: what is under it is looked up where Snell's law sends the ray,
//! a little further for blue than for red. Drops that come close run into
//! each other. A press sends a ripple, which bends the picture as it passes.
//!
//! Pixels are premultiplied and the sky is clear, so a drop also works where
//! only the window is behind it.

use tiny_skia::Pixmap;

/// Red, green and blue bend by different amounts. Wider apart than in real
/// crown glass, or the colours would be thinner than a pixel.
const BENDS: [f32; 3] = [1.44, 1.52, 1.62];
/// Steps from the rim of a dome to its middle.
const STEPS: usize = 96;

/// A drop, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drop {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    /// How far it is drawn out, and along which way. It gets as much thinner
    /// across: the glass in it stays the same.
    pub pull: (f32, f32),
}

impl Drop {
    /// From the rim to the middle, the short way.
    fn depth(&self) -> f32 {
        self.radius / (1.0 + self.pull.0.hypot(self.pull.1))
    }

    /// Distance to the outline, negative inside.
    #[inline(always)]
    fn reach(&self, x: f32, y: f32) -> f32 {
        let (dx, dy) = (x - self.x, y - self.y);
        let pull = self.pull.0.hypot(self.pull.1);
        if pull < 0.01 {
            return dx.hypot(dy) - self.radius;
        }
        let (ux, uy) = (self.pull.0 / pull, self.pull.1 / pull);
        let long = 1.0 + pull;
        let (a, b) = (self.radius * long, self.radius / long);
        let (p, q) = ((dx * ux + dy * uy) / a, (dy * ux - dx * uy) / b);
        let k = p.hypot(q);
        let slope = (p / a).hypot(q / b);
        if slope < 1e-6 {
            return -b;
        }
        k * (k - 1.0) / slope
    }
}

/// Two outlines that melt together when they are closer than `k`.
#[inline(always)]
fn melt(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

/// Distance to the common outline, and the depth of the nearest drop.
#[inline(always)]
fn all(drops: &[Drop], x: f32, y: f32, k: f32) -> (f32, f32) {
    let (mut outline, mut nearest, mut depth) = (f32::MAX, f32::MAX, 1.0);
    for drop in drops {
        let reach = drop.reach(x, y);
        outline = if outline == f32::MAX {
            reach
        } else {
            melt(outline, reach, k)
        };
        if reach < nearest {
            (nearest, depth) = (reach, drop.depth());
        }
    }
    (outline, depth)
}

/// How far a ray is thrown sideways at one place of a dome, for each colour,
/// and how much of the light is mirrored there. `u` is 1 at the rim and 0 in
/// the middle; everything counts in radii.
fn dome(u: f32) -> ([f32; 3], f32) {
    // A flat cap, so the rim is steep but the middle stays easy to look into.
    let height = (1.0 - u * u).max(0.0).sqrt();
    let slope = 0.8 * u / height.max(0.12);
    let facing = 1.0 / (1.0 + slope * slope).sqrt();
    let turn = facing.acos();
    let way = 0.55 * height + 0.42;
    let bends = BENDS.map(|n| {
        let inside = (turn.sin() / n).asin();
        way * (turn - inside).tan()
    });
    let least = ((BENDS[1] - 1.0) / (BENDS[1] + 1.0)).powi(2);
    (bends, least + (1.0 - least) * (1.0 - facing).powi(5))
}

/// A part of the picture as it was, to look things up in while it is painted.
pub struct Under {
    pixels: Vec<u32>,
    left: i32,
    top: i32,
    width: i32,
    height: i32,
}

impl Under {
    pub fn of(pixmap: &Pixmap, (a, b): (f32, f32), (c, d): (f32, f32)) -> Option<Self> {
        let (w, h) = (pixmap.width() as i32, pixmap.height() as i32);
        let (left, right) = ((a.floor() as i32).max(0), (b.ceil() as i32).min(w));
        let (top, bottom) = ((c.floor() as i32).max(0), (d.ceil() as i32).min(h));
        if left >= right || top >= bottom {
            return None;
        }
        let (from, _) = pixmap.data().as_chunks();
        let mut pixels = Vec::with_capacity(((right - left) * (bottom - top)) as usize);
        for y in top..bottom {
            let row = &from[(y * w + left) as usize..(y * w + right) as usize];
            pixels.extend(row.iter().map(|pixel| u32::from_le_bytes(*pixel)));
        }
        Some(Self {
            pixels,
            left,
            top,
            width: right - left,
            height: bottom - top,
        })
    }

    /// The colour at a place between pixels, its four parts still packed.
    #[inline(always)]
    fn packed(&self, x: f32, y: f32) -> u32 {
        let x = (x - 0.5 - self.left as f32).clamp(0.0, (self.width - 1) as f32);
        let y = (y - 0.5 - self.top as f32).clamp(0.0, (self.height - 1) as f32);
        // Eight bits for the place between two pixels are plenty.
        let (x, y) = ((x * 256.0) as u32, (y * 256.0) as u32);
        let (i, j) = ((x >> 8) as usize, (y >> 8) as usize);
        let wide = self.width as usize;
        let right = usize::from(i + 1 < wide);
        let below = if j + 1 < self.height as usize {
            wide
        } else {
            0
        };
        let at = j * wide + i;
        let four = &self.pixels[at..at + below + right + 1];
        let above = between(four[0], four[right], x & 255);
        let under = between(four[below], four[below + right], x & 255);
        between(above, under, y & 255)
    }

    /// The whole colour at one place.
    #[inline(always)]
    fn at(&self, (x, y): (f32, f32)) -> [f32; 4] {
        let [r, g, b, a] = self.packed(x, y).to_le_bytes();
        [r as f32, g as f32, b as f32, a as f32]
    }

    /// Red, green and blue, each from its own place.
    #[inline(always)]
    fn split(&self, [r, g, b]: [(f32, f32); 3]) -> [f32; 4] {
        let r = self.packed(r.0, r.1);
        let g = self.packed(g.0, g.1);
        let b = self.packed(b.0, b.1);
        let cover = (r >> 24).max(g >> 24).max(b >> 24);
        let part = |v: u32| (v & 255) as f32;
        [part(r), part(g >> 8), part(b >> 16), cover as f32]
    }
}

/// A mix of two packed pixels, two parts at a time.
#[inline(always)]
fn between(a: u32, b: u32, t: u32) -> u32 {
    const HALF: u32 = 0x00ff_00ff;
    let mix = |a: u32, b: u32| (a * (256 - t) + b * t) >> 8;
    let low = mix(a & HALF, b & HALF) & HALF;
    let high = mix((a >> 8) & HALF, (b >> 8) & HALF) & HALF;
    low | (high << 8)
}

/// White or black over a pixel.
#[inline(always)]
fn over([r, g, b, a]: &mut [f32; 4], light: f32, alpha: f32) {
    let alpha = alpha.clamp(0.0, 1.0);
    let (keep, add) = (1.0 - alpha, light * alpha);
    (*r, *g, *b) = (*r * keep + add, *g * keep + add, *b * keep + add);
    *a = *a * keep + 255.0 * alpha;
}

#[inline(always)]
fn put(to: &mut [u8; 4], [r, g, b, a]: [f32; 4], cover: f32) {
    let mix = |old: u8, new: f32| (old as f32 + (new - old as f32) * cover + 0.5) as u8;
    let most = mix(to[3], a);
    *to = [
        mix(to[0], r).min(most),
        mix(to[1], g).min(most),
        mix(to[2], b).min(most),
        most,
    ];
}

/// Lays drops on the picture.
pub fn drops(pixmap: &mut Pixmap, drops: &[Drop], scale: f32, dark: bool) {
    let k = 16.0 * scale;
    let shade = 7.0 * scale;
    let list: Vec<_> = (drops.iter().copied())
        .filter(|drop| drop.radius > 1.0)
        .collect();
    // Drops far from each other are painted on their own, which leaves the
    // empty room between them alone.
    let near = |a: &Drop, b: &Drop| {
        let far = |d: &Drop| d.radius * (1.0 + d.pull.0.hypot(d.pull.1)) + k;
        (a.x - b.x).hypot(a.y - b.y) < far(a) + far(b)
    };
    let mut groups: Vec<Vec<Drop>> = Vec::new();
    for drop in list {
        let (mut mine, rest): (Vec<_>, Vec<_>) =
            (groups.into_iter()).partition(|group| group.iter().any(|other| near(&drop, other)));
        groups = rest;
        let mut joined: Vec<_> = mine.drain(..).flatten().collect();
        joined.push(drop);
        groups.push(joined);
    }
    let table: Vec<_> = (0..=STEPS)
        .map(|step| dome(1.0 - step as f32 / STEPS as f32))
        .collect();
    for group in groups {
        puddle(pixmap, &group, &table, (scale, k, shade), dark);
    }
}

type Row = ([f32; 3], f32);

fn puddle(
    pixmap: &mut Pixmap,
    drops: &[Drop],
    table: &[Row],
    (scale, k, shade): (f32, f32, f32),
    dark: bool,
) {
    let (mut a, mut b, mut c, mut d) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for drop in drops {
        let far = drop.radius * (1.0 + drop.pull.0.hypot(drop.pull.1)) + 2.0;
        (a, b) = (a.min(drop.x - far), b.max(drop.x + far));
        (c, d) = (c.min(drop.y - far), d.max(drop.y + far));
    }
    let room = shade * 1.6;
    let (a, b, c, d) = (a - room, b + room, c - room, d + room);
    let Some(under) = Under::of(pixmap, (a, b), (c, d)) else {
        return;
    };
    let width = pixmap.width() as usize;
    let to: &mut [[u8; 4]] = pixmap.data_mut().as_chunks_mut().0;
    for row in under.top..under.top + under.height {
        let y = row as f32 + 0.5;
        for column in under.left..under.left + under.width {
            let x = column as f32 + 0.5;
            let place = row as usize * width + column as usize;
            let (reach, radius) = all(drops, x, y, k);
            if reach > 0.5 {
                // The shadow falls to the lower right.
                let far = all(drops, x - shade * 0.35, y - shade * 0.5, k).0.max(0.0);
                let alpha = (1.0 - far / shade).max(0.0).powi(2) * if dark { 0.42 } else { 0.2 };
                if alpha > 0.004 {
                    let old = to[place].map(f32::from);
                    let mut new = old;
                    over(&mut new, 0.0, alpha);
                    put(&mut to[place], new, 1.0);
                }
                continue;
            }
            let gx = all(drops, x + 0.5, y, k).0 - reach;
            let gy = all(drops, x, y + 0.5, k).0 - reach;
            let long = gx.hypot(gy).max(1e-4);
            let (nx, ny) = (gx / long, gy / long);
            let deep = (-reach).max(0.0);
            let step = (deep / radius).min(1.0) * STEPS as f32;
            let i = (step as usize).min(STEPS - 1);
            let t = (step - i as f32).min(1.0);
            let (p, q) = (&table[i], &table[i + 1]);
            // The ray goes in, towards the middle.
            let bends: [f32; 3] =
                std::array::from_fn(|part| (p.0[part] * (1.0 - t) + q.0[part] * t) * radius);
            let sent = |bend: f32| (x - nx * bend, y - ny * bend);
            let mut out = if (bends[2] - bends[0]).abs() < 0.5 {
                under.at(sent(bends[1]))
            } else {
                under.split(bends.map(sent))
            };
            // The steep rim mirrors what is outside of it.
            let mirror = ((p.1 * (1.0 - t) + q.1 * t) * 0.8).min(0.6);
            let away = deep + 3.0 * scale;
            if mirror > 0.06 {
                let seen = under.at((x + nx * away * 2.0, y + ny * away * 2.0));
                for part in 0..4 {
                    out[part] = out[part] * (1.0 - mirror) + seen[part] * mirror;
                }
            }
            // Light comes from the upper left: a hard gleam where it meets the
            // rim, and a soft bright patch opposite, where the dome gathers it.
            let lit = -(nx + ny) * std::f32::consts::FRAC_1_SQRT_2;
            let inset = deep / radius;
            let rim = (1.0 - deep / (1.8 * scale)).max(0.0);
            let shade = (1.0 - inset / 0.42).max(0.0) * inset.min(0.1) * 10.0;
            over(&mut out, 0.0, shade * 0.16 * lit.max(0.0));
            let gathered = (1.0 - (inset - 0.24).abs() / 0.24).max(0.0) * (-lit).max(0.0).powi(3);
            over(&mut out, 255.0, gathered * if dark { 0.34 } else { 0.6 });
            let gleam = rim * (0.22 + 0.75 * lit.max(0.0) + 0.45 * (-lit).max(0.0).powi(2));
            over(&mut out, 255.0, gleam);
            // The window mirrored small and sharp on the dome.
            let spot = (inset - 0.3).abs() / 0.09;
            let spot = (1.0 - spot).clamp(0.0, 1.0) * ((lit - 0.93) / 0.05).clamp(0.0, 1.0);
            over(&mut out, 255.0, spot * 0.85);
            if !dark {
                // On a light ground white alone draws no outline.
                let line = (1.0 - (deep - 0.6 * scale).abs() / (0.9 * scale)).max(0.0);
                over(&mut out, 40.0, line * 0.16 * (1.0 - lit.max(0.0)));
            }
            put(&mut to[place], out, (0.5 - reach).clamp(0.0, 1.0));
        }
    }
}

/// The ring a press sends out: a low wave on the glass. `t` runs from 0 to 1.
pub fn ripple(pixmap: &mut Pixmap, (x, y): (f32, f32), t: f32, scale: f32) {
    let radius = (12.0 + 270.0 * t) * scale;
    let wide = (26.0 + 20.0 * t) * scale;
    let far = radius + wide;
    // Any more, and the picture would fold over itself.
    let push = 7.5 * scale * (1.0 - t).powf(1.5);
    let Some(under) = Under::of(pixmap, (x - far, x + far), (y - far, y + far)) else {
        return;
    };
    let width = pixmap.width() as usize;
    let to: &mut [[u8; 4]] = pixmap.data_mut().as_chunks_mut().0;
    let near = (radius - wide).max(0.0);
    for row in under.top..under.top + under.height {
        let dy = row as f32 + 0.5 - y;
        for column in under.left..under.left + under.width {
            let dx = column as f32 + 0.5 - x;
            let square = dx * dx + dy * dy;
            if square > far * far || square < near * near {
                continue;
            }
            let long = square.sqrt().max(0.01);
            // One wave: up and down again, and still at both ends.
            let u = (long - radius) / wide;
            let fade = (1.0 - u * u).powi(2);
            let slope = (u * std::f32::consts::PI).sin() * fade;
            let (nx, ny) = (dx / long, dy / long);
            let bend = slope * push;
            let mut out = under.at((x + dx - nx * bend, y + dy - ny * bend));
            // The side that faces the light shines, where there is glass.
            let lit = -(nx + ny) * std::f32::consts::FRAC_1_SQRT_2 * slope;
            let glass = out[3] / 255.0 * (1.0 - t);
            over(&mut out, 255.0, lit.max(0.0) * 0.4 * glass);
            over(&mut out, 0.0, (-lit).max(0.0) * 0.12 * glass);
            put(&mut to[row as usize * width + column as usize], out, 1.0);
        }
    }
}

/// The rounded upper edge of a slab: it mirrors what lies above it, pressed
/// flat and with its colours apart, and lets go of it further down.
pub fn edge(pixmap: &mut Pixmap, under: &Under, top: &[f32], scale: f32, floor: Option<&[f32]>) {
    let deep = 15.0 * scale;
    let width = pixmap.width() as usize;
    let height = pixmap.height() as i32;
    let to: &mut [[u8; 4]] = pixmap.data_mut().as_chunks_mut().0;
    for column in 0..width {
        let last = top.len() - 1;
        let at = |x: usize| top[x.min(last)];
        let y = at(column);
        let slope = (at(column + 3) - at(column.saturating_sub(3))) / 6.0;
        let long = (1.0 + slope * slope).sqrt();
        let (nx, ny) = (slope / long, -1.0 / long);
        let end = floor.map_or(height as f32, |floor| floor[column.min(floor.len() - 1)]);
        let end = end.min(y + deep * long);
        // A thin slab has a small rim.
        let room = ((end - y) / long).max(1.0);
        for row in (y.ceil() as i32).max(0)..(end.floor() as i32).min(height) {
            let inside = (row as f32 + 0.5 - y) / long;
            let u = (inside / room).clamp(0.0, 1.0);
            let mirror = (1.0 - u).powi(2) * 0.85;
            if mirror < 0.03 {
                break;
            }
            let out = 1.7 * inside + 4.0 * scale * u * u;
            let (x, y) = (column as f32 + 0.5 - nx * inside, y);
            let new =
                under.split([0.86, 1.0, 1.2].map(|far| (x + nx * out * far, y + ny * out * far)));
            put(&mut to[row as usize * width + column], new, mirror);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drop(x: f32, radius: f32) -> Drop {
        Drop {
            x,
            y: 60.0,
            radius,
            ..Default::default()
        }
    }

    /// The left half red, the right half clear.
    fn halves() -> Pixmap {
        let mut pixmap = Pixmap::new(200, 120).unwrap();
        for (place, pixel) in pixmap
            .data_mut()
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .enumerate()
        {
            if place % 200 < 100 {
                *pixel = [255, 0, 0, 255];
            }
        }
        pixmap
    }

    #[test]
    fn blue_bends_more_than_red_and_the_middle_not_at_all() {
        let (rim, _) = dome(0.8);
        assert!(rim[0] > 0.0 && rim[0] < rim[1] && rim[1] < rim[2]);
        assert!(dome(0.0).0.iter().all(|bend| bend.abs() < 1e-4));
        assert!(dome(1.0).1 > dome(0.5).1, "the rim mirrors the most");
    }

    #[test]
    fn a_drop_shows_what_lies_further_in_and_leaves_the_rest_alone() {
        let before = halves();
        let mut after = before.clone();
        drops(&mut after, &[drop(118.0, 30.0)], 1.0, true);
        let red = |p: &Pixmap, x: u32| p.pixel(x, 60).unwrap().red();
        // Clear before; the drop throws the look to its middle, which is clear
        // too, so the red half ends further to the left in it.
        assert_eq!(red(&before, 96), 255);
        assert!(red(&after, 96) < 200, "{}", red(&after, 96));
        assert_eq!(after.pixel(20, 60), before.pixel(20, 60));
        assert_eq!(after.pixel(190, 60), before.pixel(190, 60));
    }

    #[test]
    fn close_drops_run_into_each_other() {
        let middle = |gap: f32| {
            let two = [drop(60.0, 20.0), drop(100.0 + gap, 20.0)];
            all(&two, 80.0 + gap / 2.0, 60.0, 16.0).0
        };
        assert!(middle(4.0) < 0.0, "melted");
        assert!(middle(30.0) > 0.0, "apart");
    }

    #[test]
    fn a_drawn_out_drop_is_thinner() {
        let mut long = drop(100.0, 30.0);
        long.pull = (0.25, 0.0);
        assert!(long.reach(135.0, 60.0) < 0.0, "longer");
        assert!(long.reach(100.0, 60.0 + 26.0) > 0.0, "thinner");
    }

    #[test]
    fn a_ripple_passes_and_leaves_nothing() {
        let before = halves();
        let mut after = before.clone();
        ripple(&mut after, (100.0, 60.0), 0.05, 1.0);
        assert!(after.data() != before.data());
        let mut after = before.clone();
        ripple(&mut after, (100.0, 60.0), 1.0, 1.0);
        assert!(after.data() == before.data());
    }
}
