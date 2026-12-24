//! Charcoal with a fire in it: the material of the Than theme (Cinder).
//!
//! The coal is matt and gives no light back. Its light comes from inside,
//! through the cracks, and the colour of that light says how hot it is there.
//! By day the coal is covered in pale ash. The accent of the person is the
//! colour of the flame.
//!
//! Lengths are logical pixels unless a name says otherwise. Nothing here
//! moves by itself: every picture depends only on what it is asked for.

use std::cell::RefCell;
use std::rc::Rc;

use tiny_skia::Pixmap;

type Rgb = [u8; 3];
type V = [f32; 3];

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x27d4_eb2d)
        ^ (y as u32).wrapping_mul(0x1656_67b1)
        ^ seed.wrapping_mul(0x9e37_79b9);
    h = (h ^ (h >> 15)).wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 13)).wrapping_mul(0xc2b2_ae35);
    (h ^ (h >> 16)) as f32 / u32::MAX as f32
}

/// Smooth noise that repeats after `wrap` steps.
fn noise(x: f32, y: f32, wrap: i32, seed: u32) -> f32 {
    let (i, j) = (x.floor(), y.floor());
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v) = (ease(x - i), ease(y - j));
    let at = |a: i32, b: i32| {
        hash(
            (i as i32 + a).rem_euclid(wrap),
            (j as i32 + b).rem_euclid(wrap),
            seed,
        )
    };
    let up = at(0, 0) + (at(1, 0) - at(0, 0)) * u;
    let down = at(0, 1) + (at(1, 1) - at(0, 1)) * u;
    up + (down - up) * v
}

fn mix(a: V, b: V, t: f32) -> V {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

const fn hex(v: u32) -> V {
    [
        (v >> 16 & 255) as f32 / 255.0,
        (v >> 8 & 255) as f32 / 255.0,
        (v & 255) as f32 / 255.0,
    ]
}

fn bytes(v: V) -> Rgb {
    v.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// Side of the piece of coal that is drawn once and laid side by side.
const SIDE: f32 = 256.0;

/// A crust of charcoal, in pixels of one screen scale.
struct Crust {
    side: usize,
    /// Distance to the nearest crack, 0 to 255 for 0 to 12.
    crack: Vec<u8>,
    /// How much the lump faces the light, with its grain.
    face: Vec<u8>,
    /// How well a lump burns, and slow noise for the patches of fire.
    burns: Vec<u8>,
    patch: Vec<u8>,
}

impl Crust {
    fn new(scale: f32) -> Self {
        let side = (SIDE * scale).round().max(16.0) as usize;
        let empty = || Vec::with_capacity(side * side);
        let (mut crack, mut face) = (empty(), empty());
        let (mut burns, mut patch) = (empty(), empty());
        // Burnt wood splits in blocks that are wider than they are tall.
        let (across, down) = (11, 17);
        let (cw, ch) = (SIDE / across as f32, SIDE / down as f32);
        let grain = (SIDE / 1.6) as i32;
        for j in 0..side {
            for i in 0..side {
                let (x, y) = (i as f32 / scale, j as f32 / scale);
                // Cracks run crooked.
                let bend = 13.0 * (noise(x / 16.0, y / 16.0, 16, 5) - 0.5)
                    + 3.4 * (noise(x / 4.0, y / 4.0, 64, 6) - 0.5);
                let sway = 11.0 * (noise(x / 16.0, y / 16.0, 16, 7) - 0.5)
                    + 3.4 * (noise(x / 4.0, y / 4.0, 64, 8) - 0.5);
                let (px, py) = (x + bend, y + sway);
                let (ci, cj) = ((px / cw).floor() as i32, (py / ch).floor() as i32);
                let (mut near, mut next) = ((f32::MAX, 0.0, 0.0, 0.0, 0.0), (f32::MAX, 0.0, 0.0));
                for b in cj - 1..=cj + 1 {
                    for a in ci - 1..=ci + 1 {
                        let (wa, wb) = (a.rem_euclid(across), b.rem_euclid(down));
                        let sx = (a as f32 + 0.02 + 0.96 * hash(wa, wb, 1)) * cw;
                        let sy = (b as f32 + 0.02 + 0.96 * hash(wa, wb, 2)) * ch;
                        let far = (px - sx).powi(2) + (py - sy).powi(2);
                        if far < near.0 {
                            next = (near.0, near.1, near.2);
                            near = (far, sx, sy, hash(wa, wb, 3), hash(wa, wb, 4));
                        } else if far < next.0 {
                            next = (far, sx, sy);
                        }
                    }
                }
                let apart = (next.1 - near.1).hypot(next.2 - near.2).max(0.1);
                let edge = (next.0 - near.0) / (2.0 * apart);
                crack.push((edge * 255.0 / 12.0).clamp(0.0, 255.0) as u8);
                // The light comes from the upper left.
                let lit = -((px - near.1) * 0.5 + (py - near.2) * 0.9) / ch;
                let speck = noise(x * 0.625, y * 0.625, grain, 9) - 0.5;
                let rough = noise(x / 2.0, y / 2.0, 128, 10) - 0.5;
                let v = 0.45 + 0.26 * lit + 0.42 * (near.3 - 0.5) + 0.16 * speck + 0.20 * rough;
                face.push((v.clamp(0.0, 1.0) * 255.0) as u8);
                burns.push((near.4 * 255.0) as u8);
                let wide = 0.6 * noise(x / 25.6, y / 25.6, 10, 11)
                    + 0.4 * noise(x / 10.24, y / 10.24, 25, 12);
                patch.push((wide * 255.0) as u8);
            }
        }
        Self {
            side,
            crack,
            face,
            burns,
            patch,
        }
    }

    /// Crack distance and light at a pixel.
    fn at(&self, i: usize, j: usize) -> (f32, f32) {
        let k = (j % self.side) * self.side + i % self.side;
        (
            f32::from(self.crack[k]) * (12.0 / 255.0),
            f32::from(self.face[k]) / 255.0,
        )
    }

    /// Where the fire sits: some coals burn, their neighbours are dead. The
    /// patches go by another measure than the lumps, so nothing repeats.
    fn fire(&self, i: usize, j: usize) -> f32 {
        let lump = self.burns[(j % self.side) * self.side + i % self.side];
        let (a, b) = (i * 5 / 13 % self.side, j * 5 / 13 % self.side);
        let wide = f32::from(self.patch[b * self.side + a]) / 255.0;
        let own = f32::from(lump) / 255.0 - 0.5;
        ((wide - 0.34) / 0.36 + 0.5 * own).clamp(0.0, 1.0)
    }
}

fn crust(scale: f32) -> Rc<Crust> {
    thread_local! {
        static LAST: RefCell<Option<(u32, Rc<Crust>)>> = const { RefCell::new(None) };
    }
    LAST.with(|last| {
        let mut last = last.borrow_mut();
        if let Some((_, crust)) = last.as_ref().filter(|(kept, _)| *kept == scale.to_bits()) {
            return crust.clone();
        }
        let crust = Rc::new(Crust::new(scale));
        *last = Some((scale.to_bits(), crust.clone()));
        crust
    })
}

/// The light of the fire by its heat, 0 to 1: dark red, red, orange, amber.
/// Another flame colour goes through its own steps the same way, as a picture
/// does that is exposed for longer.
pub fn flame(accent: Rgb, heat: f32) -> Rgb {
    let part = |c: u8| f32::from(c);
    let most = accent.map(part).into_iter().fold(1.0, f32::max);
    let least = accent.map(part).into_iter().fold(255.0, f32::min) * 0.85;
    // The accent for a dark window is pale; a flame is not.
    let pure: V = accent.map(|c| {
        ((part(c) - least) / (most - least).max(1.0))
            .clamp(0.0, 1.0)
            .powf(1.12)
    });
    let heat = heat.clamp(0.0, 1.2);
    // Green is much brighter to the eye than blue or red.
    let weigh = [0.30, 0.59, 0.11];
    let bright: f32 = (0..3).map(|i| pure[i] * weigh[i]).sum();
    let gain = (0.42 + 1.25 * heat) * (0.60 / bright.max(0.1)).min(1.0);
    let pale = ((heat - 0.62) * 0.75).max(0.0);
    bytes(pure.map(|c| {
        let lit = (c * gain).min(1.0);
        lit + (1.0 - lit) * pale
    }))
}

/// `e` to the minus `x`, near enough for light and many times quicker.
fn decay(x: f32) -> f32 {
    let t = (1.0 - x * 0.125).max(0.0);
    let t = t * t;
    let t = t * t;
    t * t
}

/// Heat of the bands by the order they get their colour in.
const HEATS: [f32; 5] = [0.50, 0.86, 0.22, 0.68, 0.06];

/// The colour a file has in the list and in the landscape.
pub fn colour(slot: usize, dark: bool, accent: Rgb) -> Rgb {
    let heat = HEATS[slot.min(4)];
    // By day the brightest flames would be lost on the ash.
    flame(accent, if dark { heat + 0.08 } else { heat * 0.80 })
}

struct Coal {
    low: V,
    high: V,
}

fn coal(dark: bool) -> Coal {
    if dark {
        Coal {
            low: hex(0x0b0a0a),
            high: hex(0x45403c),
        }
    } else {
        Coal {
            low: hex(0x7d7670),
            high: hex(0xf3efe8),
        }
    }
}

/// One band of the landscape, or a bar: a layer of coal that burns at its
/// upper edge.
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
    pub flicker: f32,
    /// Place and age, 0 to 1 of its life.
    pub hits: Vec<(f32, f32, f32)>,
}

pub fn band(out: &mut Pixmap, b: &Band) {
    let (width, height) = (out.width() as usize, out.height() as usize);
    let crust = crust(b.scale);
    let slot = b.slot.min(4);
    let base = HEATS[slot];
    let coal = coal(b.dark);
    let own = colour(slot, b.dark, b.accent).map(|c| f32::from(c) / 255.0);
    let lights: Vec<V> = (0..=255)
        .map(|k| flame(b.accent, k as f32 / 170.0).map(|c| f32::from(c) / 255.0))
        .collect();
    let light = |heat: f32| lights[(heat * 170.0).clamp(0.0, 255.0) as usize];
    let shift = slot * 71 + 13;
    let px = 1.0 / b.scale;
    // The fire is youngest at the right, where time is now.
    let wide = width as f32;
    let deep = height as f32 * px;
    let quiet = 1.0 - 0.55 * b.back;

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
            if b.front
                .is_some_and(|front| y > front[i.min(front.len() - 1)] + 2.0)
            {
                continue;
            }
            let cover = (below * b.scale + 0.5).clamp(0.0, 1.0);
            let x = i as f32 + 0.5;
            let (gap, face) = crust.at(i + shift * 3, j + shift * 5);
            let fire = crust.fire(i + shift * 3, j + shift * 5);
            let fire = (fire + 0.30 * (x / wide) - 0.08).clamp(0.0, 1.0);

            // How hot it is here.
            let young = 0.50 + 0.50 * (x / wide);
            let speed = ((height as f32 - top) * px / deep).clamp(0.0, 1.0).sqrt();
            let mut heat = (0.72 + 0.35 * base) * young * (0.50 + 0.70 * speed) * quiet;
            heat *= 0.70 + 0.45 * decay(below / 30.0);
            // Breath, a press and the last flare wake dead coals too.
            let mut wake = 0.0;
            if b.lamp.2 > 0.004 && b.hot > 0.004 {
                let far = ((x - b.lamp.0).powi(2) + (y - b.lamp.1).powi(2)) * px * px;
                let waver = 0.86 + 0.14 * (b.flicker * 9.0 + face * 11.0).sin();
                wake += 0.75 * decay(far / 5200.0) * b.lamp.2 * b.hot * waver;
            }
            let mut split = 0.0;
            for (hx, hy, age) in &b.hits {
                // The crust breaks open under a press and closes as it cools.
                let far = (x - hx).hypot(y - hy) * px;
                let open = (1.0 - age) * (-age * 3.4).exp();
                let reach = 22.0 + 90.0 * (age * 1.6).min(1.0).sqrt();
                if far < reach * 2.0 {
                    let near = decay((far / reach).powi(2) * 2.2) * open;
                    wake += 1.2 * near;
                    split += 1.6 * near;
                }
            }
            if b.finished < 1.0 {
                // The last flare runs through, then ash falls on it.
                let at = x / wide - b.finished * 1.5;
                wake += 0.8 * decay(at * at * 26.0) * (1.0 - b.finished);
            }
            let heat = heat * (0.16 + 1.0 * fire) + wake * (0.45 + 0.55 * fire);

            // Light in the cracks, then what soaks through the coal.
            let glow = decay((gap - 0.25 - split).max(0.0) / (0.35 + 1.25 * heat));
            let soak = (heat - 0.22).max(0.0) * 0.95 * decay(gap / 6.5);
            // The burning edge.
            let edge = if below < 12.0 {
                decay((below - 0.5).max(0.0) / 1.1) * (0.62 + 0.38 * heat.min(1.0)) * quiet
            } else {
                0.0
            };
            let lit = (glow * (heat * 1.55).min(1.0) + soak).max(edge).min(1.0);
            let hotness = (heat * (0.42 + 0.58 * glow) * (0.70 + 0.42 * base))
                .max(edge * (0.18 + 0.72 * base));

            // Ash lies on what no longer burns.
            let ash = if b.dark {
                0.20 * (1.0 - fire)
            } else {
                0.60 * (1.0 - fire) - 0.10
            };
            let ground = mix(coal.low, coal.high, (face * 0.85 + ash).clamp(0.0, 1.0));
            // Each file keeps a cast of its own colour, also when it is cool.
            let ground = mix(ground, own, if b.dark { 0.04 } else { 0.07 });
            let shade = mix(ground, light(hotness), lit);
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

pub struct Spark {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub heat: f32,
    pub strength: f32,
}

/// The sparks one press throws up, at its age in seconds.
pub fn sparks(x: f32, y: f32, age: f32) -> impl Iterator<Item = Spark> {
    let seed = (x * 7.0 + y * 13.0) as i32;
    (0..16).filter_map(move |k| {
        let [side, up, size, life, late] = std::array::from_fn(|n| hash(k, seed, 20 + n as u32));
        let life = 0.55 + 0.75 * life;
        let t = age - 0.09 * late;
        if t <= 0.0 || t >= life {
            return None;
        }
        // Thrown up, slowed by the air, carried by the warmth.
        let slow = (1.0 - (-2.6 * t).exp()) / 2.6;
        let drift = (t * 9.0 + side * 6.0).sin() * 2.4 * t;
        let left = 1.0 - t / life;
        Some(Spark {
            x: x + (side - 0.5) * 210.0 * slow + drift,
            y: y - (90.0 + 190.0 * up) * slow + 62.0 * t * t,
            size: 0.8 + 1.1 * size,
            heat: 0.35 + 0.65 * left,
            strength: left.sqrt(),
        })
    })
}

/// Progress as a stick that burns from the left. In pixels; `colour` is the
/// colour the file has in the list.
pub fn stick(out: &mut Pixmap, scale: f32, dark: bool, colour: Rgb, done: f32, rests: bool) {
    let (width, height) = (out.width() as usize, out.height() as usize);
    let crust = crust(scale);
    let px = 1.0 / scale;
    let (w, h) = (width as f32 * px, height as f32 * px);
    let reach = w * done;
    let r = (h / 2.0).min(3.0);
    let coal = coal(dark);
    let own = colour.map(|c| f32::from(c) / 255.0);
    let raw = if dark { hex(0x3a3431) } else { hex(0xd8d1c7) };
    let hot = mix(own, if dark { [1.0, 0.97, 0.84] } else { own }, 0.55);
    for (j, row) in out
        .data_mut()
        .chunks_exact_mut(width * 4)
        .enumerate()
        .take(height)
    {
        let y = (j as f32 + 0.5) * px;
        for (i, pixel) in row.chunks_exact_mut(4).enumerate() {
            let x = (i as f32 + 0.5) * px;
            let (qx, qy) = (
                (x - w / 2.0).abs() - w / 2.0 + r,
                (y - h / 2.0).abs() - h / 2.0 + r,
            );
            let out = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
            let cover = (0.5 - out * scale).clamp(0.0, 1.0);
            if cover <= 0.0 {
                continue;
            }
            // Fire eats the wood unevenly.
            let bite = (y * 0.9 + 1.0).sin() * 0.7 * (done * 20.0).min(1.0);
            let ahead = x - reach - bite;
            let (gap, face) = crust.at(i, j + 40);
            let mut shade = mix(raw, coal.high, (face - 0.5) * 0.25);
            if ahead < 0.0 && done > 0.0 {
                let front = if rests { 0.0 } else { (ahead / 9.0).exp() };
                let dull = if gap > 2.2 { 0.24 } else { 0.0 } * (1.0 - front);
                shade = mix(own, coal.low, dull * if dark { 1.0 } else { 0.55 });
                shade = mix(shade, hot, front);
            } else if ahead < 7.0 && done > 0.0 && !rests {
                // The wood in front of the fire is warm already.
                shade = mix(shade, own, 0.5 * (-ahead / 2.4).exp());
            }
            let alpha = cover * 255.0;
            let shade = bytes(shade);
            for c in 0..3 {
                pixel[c] = (f32::from(shade[c]) * cover) as u8;
            }
            pixel[3] = alpha.ceil() as u8;
        }
    }
}

/// Room around a key for its shadow, the same as the kit leaves.
pub const PAD: f32 = 24.0;

/// A key or a card, in logical pixels.
pub struct Key {
    pub width: f32,
    pub height: f32,
    pub radius: f32,
    pub scale: f32,
    pub dark: bool,
    /// The fill of a key that is on.
    pub fill: Rgb,
    /// The key is on: a live coal.
    pub on: f32,
    /// How hot the cracks are, 0 to 1, and how far the crust is pushed in.
    pub heat: f32,
    pub press: f32,
    pub touch: (f32, f32),
    pub seed: u32,
}

pub fn key(k: &Key) -> Option<Pixmap> {
    let pixels = |v: f32| ((v + 2.0 * PAD) * k.scale).round() as u32;
    let mut out = Pixmap::new(pixels(k.width), pixels(k.height))?;
    let crust = crust(k.scale);
    let (w, h) = (k.width, k.height);
    let px = 1.0 / k.scale;
    let coal = coal(k.dark);
    let fill = k.fill.map(|c| f32::from(c) / 255.0);
    let (rest_low, rest_high) = if k.dark {
        (hex(0x201c1a), hex(0x38322e))
    } else {
        (hex(0xefeae3), hex(0xfffdfa))
    };
    let r = k.radius.min(w / 2.0).min(h / 2.0);
    let box_at = |x: f32, y: f32| {
        let (qx, qy) = (
            (x - w / 2.0).abs() - w / 2.0 + r,
            (y - h / 2.0).abs() - h / 2.0 + r,
        );
        qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
    };
    let shift = k.seed as usize * 37;
    let width = out.width() as usize;
    let lift = 1.0 - k.press;
    for (j, row) in out.data_mut().chunks_exact_mut(width * 4).enumerate() {
        let y = (j as f32 + 0.5) * px - PAD;
        for (i, pixel) in row.chunks_exact_mut(4).enumerate() {
            let x = (i as f32 + 0.5) * px - PAD;
            let edge = box_at(x, y);
            if edge > 14.0 {
                continue;
            }
            let (gap, face) = crust.at(i + shift * 5, j + shift * 11);
            // A coal has no even rim: it is chipped a little.
            let edge = edge + 0.7 * (face - 0.5);
            let inside = (0.5 - edge * k.scale).clamp(0.0, 1.0);
            // Around it: its shadow, and the light of the fire when it is on.
            let drop = box_at(x, y - 1.6 * lift);
            let shadow = if k.dark { 0.55 } else { 0.20 } * (-drop.max(0.0) / 2.6).exp();
            let halo =
                k.on * if k.dark {
                    0.20 + 0.25 * k.heat
                } else {
                    0.08 + 0.22 * k.heat
                } * (-edge.max(0.0) / 5.0).exp();
            let halo = if edge > 13.0 {
                0.0
            } else {
                halo * (1.0 - edge.max(0.0) / 14.0)
            };
            let shadow = shadow * (1.0 - edge.max(0.0) / 14.0);

            let far = ((x - k.touch.0).powi(2) + (y - k.touch.1).powi(2)).sqrt();
            // The fire is under the coal: it shows at the rim first, and under the
            // finger. The middle stays calm, letters lie there.
            let rimward = decay((-edge).max(0.0) / 5.5);
            let here = k.heat * (0.95 * rimward + 0.55 * k.press * decay(far / 13.0));
            let cold = mix(
                rest_low,
                rest_high,
                0.15 + 0.85 * (0.5 + 0.55 * (face - 0.5)),
            );
            // Cracks at rest are only a little darker than the coal.
            let seam = (-(gap - 0.25).max(0.0) / 0.6).exp();
            let cold = mix(cold, coal.low, seam * if k.dark { 0.35 } else { 0.07 });
            let warm = (-(gap - 0.3 - 0.7 * k.press).max(0.0) / (0.45 + 0.9 * here)).exp();
            let ember = flame(k.fill, 0.30 + 0.55 * here).map(|c| f32::from(c) / 255.0);
            let off = mix(cold, ember, ((0.35 + 0.75 * warm) * here).min(1.0));
            // On: the coal glows through. Letters lie on it, so the colour
            // only moves a little, and away from theirs.
            let deep = mix(fill, coal.low, 0.09 * (1.0 - face) + 0.05 * seam);
            let live = mix(deep, ember, 0.75 * here * rimward);
            let mut shade = mix(off, live, k.on);
            // The rim: ash that caught the light, or the fire behind it.
            let rim = (-(edge + 0.8).abs() / 0.55).exp();
            let side = (0.5 - 0.5 * (y / h * 2.0 - 1.0)).clamp(0.0, 1.0);
            let rim_colour = mix(
                mix(
                    shade,
                    if k.dark { hex(0x6a615b) } else { hex(0xc9c1b7) },
                    0.65 * side + 0.25,
                ),
                ember,
                (k.on * 0.75 + here * 0.8).min(1.0),
            );
            shade = mix(shade, rim_colour, rim * 0.85);
            let dim = 1.0 - 0.10 * k.press;

            let glow = flame(k.fill, 0.50).map(|c| f32::from(c) / 255.0);
            let around = 1.0 - (1.0 - shadow) * (1.0 - halo);
            let back: V = std::array::from_fn(|c| glow[c] * halo);
            let alpha = (inside + around * (1.0 - inside)).clamp(0.0, 1.0);
            for c in 0..3 {
                let v = shade[c] * dim * inside + back[c] * (1.0 - inside);
                pixel[c] = (v.clamp(0.0, alpha) * 255.0) as u8;
            }
            pixel[3] = (alpha * 255.0).ceil().min(255.0) as u8;
        }
    }
    Some(out)
}

/// A tray keys lie in: a hollow pressed into the ash. The light comes from
/// above, so its upper edge is in shadow and its lower lip catches light.
pub fn well(w: f32, h: f32, radius: f32, scale: f32, dark: bool) -> Option<Pixmap> {
    let pixels = |v: f32| ((v + 2.0 * PAD) * scale).round() as u32;
    let mut out = Pixmap::new(pixels(w), pixels(h))?;
    let crust = crust(scale);
    let (floor, shade, lip) = if dark {
        (hex(0x15110f), hex(0x070505), hex(0x4a423c))
    } else {
        (hex(0xe6e0d7), hex(0xb9b0a4), hex(0xffffff))
    };
    let r = radius.min(w / 2.0).min(h / 2.0);
    let edge_at = |x: f32, y: f32| {
        let (qx, qy) = (
            (x - w / 2.0).abs() - w / 2.0 + r,
            (y - h / 2.0).abs() - h / 2.0 + r,
        );
        qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
    };
    let width = out.width() as usize;
    for (j, row) in out.data_mut().chunks_exact_mut(width * 4).enumerate() {
        let y = (j as f32 + 0.5) / scale - PAD;
        for (i, pixel) in row.chunks_exact_mut(4).enumerate() {
            let x = (i as f32 + 0.5) / scale - PAD;
            let edge = edge_at(x, y);
            let inside = (0.5 - edge * scale).clamp(0.0, 1.0);
            if inside <= 0.0 {
                continue;
            }
            let (_, face) = crust.at(i, j);
            let grain = mix(floor, shade, 0.10 * face);
            // Shadow falls in from the upper left, light rests on the far lip.
            let under = (edge_at(x - 0.6, y - 1.6) + 1.2).max(0.0);
            let deep = mix(grain, shade, (under / 2.4).min(1.0) * 0.75);
            let low = (y / h).clamp(0.0, 1.0).powi(3);
            let lit = mix(deep, lip, (-(edge + 0.6).abs() / 0.5).exp() * low * 0.6);
            for c in 0..3 {
                pixel[c] = (lit[c].clamp(0.0, 1.0) * inside * 255.0) as u8;
            }
            pixel[3] = (inside * 255.0).ceil() as u8;
        }
    }
    Some(out)
}

/// What the window stands on: raked ash by day, soot by night.
pub fn ground(width: u32, height: u32, scale: f32, dark: bool) -> Option<Pixmap> {
    let mut out = Pixmap::new(width, height)?;
    let crust = crust(scale);
    let (low, high) = if dark {
        (hex(0x141110), hex(0x1e1a18))
    } else {
        (hex(0xf0ece6), hex(0xf9f7f3))
    };
    let tones: Vec<Rgb> = (0..=255)
        .map(|k| bytes(mix(low, high, k as f32 / 255.0)))
        .collect();
    let w = width as usize;
    for (j, row) in out.data_mut().chunks_exact_mut(w * 4).enumerate() {
        // Warmer towards the foot, where the fire is.
        let foot = j as f32 / height.max(1) as f32;
        for (i, pixel) in row.chunks_exact_mut(4).enumerate() {
            let (_, face) = crust.at(i * 2 / 3, j * 2 / 3);
            let v = 0.5 + 0.42 * (face - 0.5) - 0.28 * (foot - 0.5);
            let [r, g, b] = tones[(v * 255.0) as usize & 255];
            pixel.copy_from_slice(&[r, g, b, 255]);
        }
    }
    Some(out)
}
