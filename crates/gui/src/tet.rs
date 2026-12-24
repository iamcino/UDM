//! Tết, in lacquer (sơn mài). Coat lies over coat: black, cinnabar, amber,
//! gold leaf and crushed eggshell. A touch polishes the upper ones away and
//! what lies below shows, ring after ring; let go, and the coat closes.
//!
//! The stuffs are drawn once as small tiles that repeat without a seam. The
//! landscape, the things that stand on it and the bars are cut out of them.

use std::cell::RefCell;
use std::f32::consts::TAU;
use std::rc::Rc;

use tiny_skia::{
    Color, FillRule, FilterQuality, LineCap, LineJoin, Paint, Path, PathBuilder, Pattern, Pixmap,
    Rect, SpreadMode, Stroke, Transform,
};

use crate::props::Prop;

type Rgb = [u8; 3];
type V = [f32; 3];

/// The coats in the order bands get them. The last is for all other files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stuff {
    Cinnabar,
    Gold,
    Eggshell,
    Amber,
    Black,
}

impl Stuff {
    const ALL: [Self; 5] = [
        Self::Cinnabar,
        Self::Gold,
        Self::Eggshell,
        Self::Amber,
        Self::Black,
    ];

    pub fn of_slot(slot: usize) -> Self {
        Self::ALL[slot.min(4)]
    }

    /// What it looks like from afar.
    pub const fn colour(self, dark: bool) -> Rgb {
        match (self, dark) {
            (Self::Cinnabar, false) => [0xb4, 0x28, 0x1b],
            (Self::Cinnabar, true) => [0xb8, 0x2c, 0x1d],
            (Self::Gold, false) => [0xd8, 0xa3, 0x42],
            (Self::Gold, true) => [0xd4, 0x9e, 0x3e],
            (Self::Eggshell, false) => [0xe9, 0xdb, 0xbd],
            (Self::Eggshell, true) => [0xdf, 0xcf, 0xae],
            (Self::Amber, false) => [0x8a, 0x44, 0x1a],
            (Self::Amber, true) => [0x86, 0x44, 0x1c],
            (Self::Black, false) => [0x3b, 0x18, 0x11],
            (Self::Black, true) => [0x46, 0x1c, 0x13],
        }
    }

    /// What a polish brings out from under it.
    const fn below(self) -> [Self; 2] {
        match self {
            Self::Cinnabar => [Self::Amber, Self::Gold],
            Self::Gold => [Self::Black, Self::Cinnabar],
            Self::Eggshell => [Self::Gold, Self::Cinnabar],
            Self::Amber | Self::Black => [Self::Cinnabar, Self::Gold],
        }
    }
}

const GOLD: Rgb = [0xe6, 0xb6, 0x57];
const LEAF: Rgb = [0x4f, 0x63, 0x1f];
const BARK: Rgb = [0x34, 0x16, 0x0d];
const PEACH: Rgb = [0xef, 0x86, 0x78];
const PALE: Rgb = [0xfb, 0xd3, 0xc4];

fn unit([r, g, b]: Rgb) -> V {
    [r, g, b].map(|v| f32::from(v) / 255.0)
}

fn mix(a: V, b: V, t: f32) -> V {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn blend(a: Rgb, b: Rgb, t: f32) -> Rgb {
    mix(unit(a), unit(b), t).map(|v| (v * 255.0).round() as u8)
}

fn ease(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x27d4_eb2d)
        ^ (y as u32).wrapping_mul(0x1656_67b1)
        ^ seed.wrapping_mul(0x9e37_79b9);
    h ^= h >> 15;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    h as f32 / u32::MAX as f32
}

/// Side of a tile in logical pixels.
const TILE: f32 = 192.0;

/// Clouds that go on over the edge of the tile, `cells` of them across.
fn cloud(x: f32, y: f32, cells: i32, seed: u32) -> f32 {
    let mut sum = 0.0;
    let (mut part, mut cells) = (0.5, cells);
    for octave in 0..3 {
        let (u, v) = (x / TILE * cells as f32, y / TILE * cells as f32);
        let (i, j) = (u.floor(), v.floor());
        let (fu, fv) = (ease(0.0, 1.0, u - i), ease(0.0, 1.0, v - j));
        let at = |a: i32, b: i32| {
            hash(
                (i as i32 + a).rem_euclid(cells),
                (j as i32 + b).rem_euclid(cells),
                seed + octave,
            )
        };
        let top = at(0, 0) + (at(1, 0) - at(0, 0)) * fu;
        let low = at(0, 1) + (at(1, 1) - at(0, 1)) * fu;
        sum += part * (top + (low - top) * fv);
        part *= 0.5;
        cells *= 2;
    }
    sum / 0.875
}

/// Eggshell pressed into wet lacquer: `cells` pieces across, the coat below in
/// the cracks. Gives the piece's own tone and how much of a crack is here.
fn shell(x: f32, y: f32, cells: i32) -> (f32, f32) {
    let z = TILE / cells as f32;
    let (x, y) = (x / z, y / z);
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let (mut near, mut next, mut own) = (9f32, 9f32, 0.0);
    for b in j - 1..=j + 1 {
        for a in i - 1..=i + 1 {
            let (ca, cb) = (a.rem_euclid(cells), b.rem_euclid(cells));
            let dx = a as f32 + 0.08 + 0.84 * hash(ca, cb, 91) - x;
            let dy = b as f32 + 0.08 + 0.84 * hash(ca, cb, 92) - y;
            let far = dx * dx + dy * dy;
            if far < near {
                (next, near, own) = (near, far, hash(ca, cb, 93));
            } else if far < next {
                next = far;
            }
        }
    }
    (own, 1.0 - ease(0.04, 0.15, next.sqrt() - near.sqrt()))
}

/// Gold leaf comes in squares that overlap a little and tear.
fn leaf(x: f32, y: f32) -> V {
    let (gold, below) = (unit([0xdc, 0xa6, 0x43]), unit([0x9c, 0x3a, 0x17]));
    let (u, v) = (x / 32.0, y / 32.0);
    let own = hash(u.floor() as i32 % 6, v.floor() as i32 % 6, 94);
    let brushed = cloud(x, y * 6.0 % TILE, 24, 95) - 0.5;
    let c = gold.map(|c| c * (0.92 + 0.14 * own + 0.10 * brushed));
    let seam = ease(0.05, 0.0, (u - u.floor()).min(v - v.floor()));
    let c = mix(c, [1.0, 0.86, 0.52], seam * 0.55);
    mix(c, below, ease(0.77, 0.86, cloud(x, y, 11, 96)) * 0.40)
}

/// Gold dust: at most one grain in each square of 6.
fn dust(x: f32, y: f32, share: f32) -> f32 {
    let (i, j) = ((x / 6.0).floor() as i32, (y / 6.0).floor() as i32);
    if hash(i, j, 102) >= share {
        return 0.0;
    }
    let size = 0.4 + 0.6 * hash(i, j, 103).powi(2);
    let at = |k: i32, seed: u32| k as f32 * 6.0 + 1.5 + 3.0 * hash(i, j, seed);
    ease(
        size + 0.45,
        size - 0.25,
        (x - at(i, 117)).hypot(y - at(j, 118)),
    )
}

fn stuff_at(stuff: Stuff, dark: bool, x: f32, y: f32) -> V {
    let own = unit(stuff.colour(dark));
    // Thick coats are deep, thin ones let the light through.
    let coat = |deep: f32, thin: f32| {
        let t = ease(0.25, 0.75, cloud(x, y, 4, 98));
        own.map(|c| c * (deep + (thin - deep) * t))
    };
    match stuff {
        Stuff::Cinnabar => mix(coat(0.86, 1.10), unit(GOLD), dust(x, y, 0.05) * 0.7),
        Stuff::Amber => mix(coat(0.78, 1.18), unit(GOLD), dust(x, y, 0.09) * 0.6),
        Stuff::Black => mix(coat(0.70, 1.20), unit(GOLD), dust(x, y, 0.16) * 0.8),
        Stuff::Gold => leaf(x, y),
        Stuff::Eggshell => {
            let (tone, crack) = shell(x, y, 24);
            let c = own.map(|c| (c * (0.95 + 0.10 * tone)).min(1.0));
            mix(c, unit([0x6d, 0x3a, 0x22]), crack * 0.62)
        }
    }
}

fn tile(stuff: Stuff, dark: bool, scale: f32) -> Option<Pixmap> {
    let side = (TILE * scale).round().max(1.0) as u32;
    let mut out = Pixmap::new(side, side)?;
    let step = TILE / side as f32;
    for (k, pixel) in out.data_mut().chunks_exact_mut(4).enumerate() {
        let (i, j) = (k as u32 % side, k as u32 / side);
        let c = stuff_at(stuff, dark, i as f32 * step, j as f32 * step);
        let [r, g, b] = c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
        pixel.copy_from_slice(&[r, g, b, 255]);
    }
    Some(out)
}

/// The five stuffs for one scale. About 3 MB on a 200% screen.
pub struct Stuffs {
    key: (u32, bool),
    tiles: Vec<Pixmap>,
}

thread_local! {
    /// The sets in use: one for the landscape and one for what stands on it.
    static LAST: RefCell<Vec<Rc<Stuffs>>> = const { RefCell::new(Vec::new()) };
}

impl Stuffs {
    pub fn get(scale: f32, dark: bool) -> Option<Rc<Self>> {
        let key = (scale.to_bits(), dark);
        LAST.with(|last| {
            let mut last = last.borrow_mut();
            if let Some(ready) = last.iter().find(|s| s.key == key) {
                return Some(ready.clone());
            }
            let tiles = Stuff::ALL
                .iter()
                .map(|stuff| tile(*stuff, dark, scale))
                .collect::<Option<Vec<_>>>()?;
            let ready = Rc::new(Self { key, tiles });
            if last.len() > 1 {
                last.remove(0);
            }
            last.push(ready.clone());
            Some(ready)
        })
    }

    /// A paint for shapes whose units are `unit` pixels large.
    pub fn paint(&self, stuff: Stuff, alpha: f32, unit: f32) -> Paint<'_> {
        Paint {
            anti_alias: true,
            shader: Pattern::new(
                self.tiles[stuff as usize].as_ref(),
                SpreadMode::Repeat,
                // Drawn pixel for pixel in the landscape, which has to be quick.
                if unit.to_bits() == self.key.0 {
                    FilterQuality::Nearest
                } else {
                    FilterQuality::Bilinear
                },
                alpha.clamp(0.0, 1.0),
                Transform::from_scale(1.0 / unit, 1.0 / unit),
            ),
            ..Default::default()
        }
    }
}

/// A rubbed spot has no even edge.
pub fn spot(x: f32, y: f32, reach: f32, seed: u32) -> Option<Path> {
    const STEPS: i32 = 72;
    let points: Vec<(f32, f32)> = (0..STEPS)
        .map(|k| {
            let turn = k as f32 / STEPS as f32 * TAU;
            let rough = 0.90
                + 0.10 * (turn * 3.0 + seed as f32).sin()
                + 0.05 * (turn * 7.0 + seed as f32 * 1.7).sin();
            (
                x + turn.cos() * reach * rough,
                y + turn.sin() * reach * rough,
            )
        })
        .collect();
    shape(&points)
}

/// The rings a polish leaves, widest first: the reach of each as a share of
/// the whole, and what shows there.
pub fn rings(stuff: Stuff) -> [(f32, Stuff); 2] {
    let [first, second] = stuff.below();
    [(1.0, first), (0.66, second)]
}

fn flat(colour: Rgb, alpha: f32) -> Paint<'static> {
    let [r, g, b] = colour;
    let mut paint = Paint {
        anti_alias: true,
        ..Default::default()
    };
    paint.set_color(Color::from_rgba8(r, g, b, (alpha * 255.0) as u8));
    paint
}

fn shape(points: &[(f32, f32)]) -> Option<Path> {
    let mut path = PathBuilder::new();
    path.move_to(points[0].0, points[0].1);
    for (x, y) in &points[1..] {
        path.line_to(*x, *y);
    }
    path.close();
    path.finish()
}

fn block(x: f32, y: f32, w: f32, h: f32) -> Option<Path> {
    Some(PathBuilder::from_rect(Rect::from_xywh(x, y, w, h)?))
}

fn oval(x: f32, y: f32, rx: f32, ry: f32) -> Option<Path> {
    PathBuilder::from_oval(Rect::from_xywh(x - rx, y - ry, rx * 2.0, ry * 2.0)?)
}

/// Inlay: a piece is cut, laid in and ground flat, with gold in its outline.
struct Inlay<'a> {
    out: &'a mut Pixmap,
    stuffs: &'a Stuffs,
    view: Transform,
    /// Pixels for one unit of the drawing.
    unit: f32,
}

impl Inlay<'_> {
    fn fill(&mut self, path: &Path, colour: Rgb) {
        let paint = flat(colour, 1.0);
        self.out
            .fill_path(path, &paint, FillRule::Winding, self.view, None);
    }

    fn lay(&mut self, path: &Path, stuff: Stuff) {
        let paint = self.stuffs.paint(stuff, 1.0, self.unit);
        self.out
            .fill_path(path, &paint, FillRule::Winding, self.view, None);
    }

    fn line(&mut self, path: &Path, colour: Rgb, width: f32) {
        let stroke = Stroke {
            // Thinner than a pixel, a line would come and go.
            width: width.max(0.8 / self.unit),
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        self.out
            .stroke_path(path, &flat(colour, 1.0), &stroke, self.view, None);
    }

    /// A piece with its gold outline.
    fn piece(&mut self, path: &Path, stuff: Stuff) {
        self.lay(path, stuff);
        self.line(path, GOLD, 0.7);
    }

    /// Five petals, `open` from 0, a bud, to 1.
    fn blossom(&mut self, x: f32, y: f32, r: f32, turn: f32, petal: Rgb, open: f32) -> Option<()> {
        if open < 0.35 {
            let bud = oval(x, y, r * 0.42, r * 0.5)?;
            self.fill(&bud, petal);
            return Some(());
        }
        for k in 0..5 {
            let (s, c) = (turn + k as f32 * TAU / 5.0).sin_cos();
            let away = r * 0.56 * open;
            let leaf = PathBuilder::from_circle(x + c * away, y + s * away, r * 0.46)?;
            self.fill(
                &leaf,
                if k % 2 == 0 {
                    petal
                } else {
                    blend(petal, [255; 3], 0.16)
                },
            );
        }
        self.fill(&PathBuilder::from_circle(x, y, r * 0.24)?, GOLD);
        for k in 0..5 {
            let (s, c) = (turn + (k as f32 + 0.5) * TAU / 5.0).sin_cos();
            let dot = PathBuilder::from_circle(x + c * r * 0.42, y + s * r * 0.42, r * 0.08)?;
            self.fill(&dot, [0xa8, 0x3a, 0x1c]);
        }
        Some(())
    }
}

/// Draws a thing of Tết with its foot at (`x`, `y`) in pixels, `scale` pixels
/// for each of its own units.
pub fn thing(out: &mut Pixmap, prop: Prop, x: f32, y: f32, scale: f32, dark: bool) -> Option<()> {
    let stuffs = Stuffs::get(1.0, dark)?;
    let mut b = Inlay {
        out,
        stuffs: &stuffs,
        view: Transform::from_row(scale, 0.0, 0.0, -scale, x, y),
        // The grain of a small thing is as fine as the thing.
        unit: 2.0,
    };
    match prop {
        Prop::Peach => peach(&mut b),
        Prop::Cake(n) => cake(&mut b, n),
        Prop::Drum => drum(&mut b),
        Prop::Pole => pole(&mut b),
        _ => None,
    }
}

/// A peach tree in its pot, trained upwards the way it is for Tết.
fn peach(b: &mut Inlay) -> Option<()> {
    let boughs: [([f32; 2], [f32; 2], [f32; 2], f32); 11] = [
        ([0.0, 13.0], [-2.5, 22.0], [1.5, 32.0], 4.2),
        ([1.5, 32.0], [4.0, 42.0], [0.0, 58.0], 2.6),
        ([-0.5, 22.0], [-9.0, 28.0], [-17.0, 27.0], 2.4),
        ([1.5, 30.0], [11.0, 33.0], [18.0, 41.0], 2.2),
        ([1.0, 34.0], [-8.0, 40.0], [-13.0, 48.0], 2.0),
        ([2.4, 42.0], [9.0, 48.0], [10.0, 57.0], 1.6),
        ([-9.0, 26.8], [-14.0, 33.0], [-21.0, 36.0], 1.4),
        ([10.5, 34.0], [18.0, 33.0], [23.0, 31.0], 1.4),
        ([-7.0, 39.5], [-6.0, 48.0], [-7.0, 55.0], 1.2),
        ([1.4, 50.0], [-2.0, 58.0], [-2.0, 65.0], 1.2),
        ([12.0, 36.0], [12.0, 42.0], [15.0, 49.0], 1.2),
    ];
    for (from, mid, to, width) in boughs {
        let mut bough = PathBuilder::new();
        bough.move_to(from[0], from[1]);
        bough.quad_to(mid[0], mid[1], to[0], to[1]);
        let bough = bough.finish()?;
        b.line(&bough, [0x9a, 0x5a, 0x22], width + 0.9);
        b.line(&bough, BARK, width);
    }
    let flowers = [
        (-17.0, 28.0, 4.6),
        (-21.5, 36.5, 4.0),
        (-10.5, 31.5, 3.6),
        (-13.0, 48.5, 4.8),
        (-6.0, 43.0, 3.8),
        (-7.5, 55.5, 4.0),
        (-2.0, 65.0, 4.2),
        (1.0, 57.0, 4.8),
        (10.5, 57.0, 4.4),
        (6.0, 47.5, 3.8),
        (15.5, 49.5, 4.4),
        (18.5, 41.5, 4.6),
        (23.0, 31.5, 4.2),
        (11.0, 38.5, 3.6),
        (0.5, 38.5, 3.4),
    ];
    for (k, (x, y, r)) in flowers.into_iter().enumerate() {
        let petal = if k % 3 == 1 { PALE } else { PEACH };
        b.blossom(x, y, r, k as f32 * 0.8, petal, 1.0)?;
    }
    for (x, y) in [
        (-16.5, 41.0),
        (4.5, 62.5),
        (20.5, 46.0),
        (-3.0, 50.0),
        (17.0, 35.0),
    ] {
        b.blossom(x, y, 3.0, 0.0, PEACH, 0.0)?;
    }
    let pot = shape(&[(-13.0, 14.0), (13.0, 14.0), (9.5, 0.0), (-9.5, 0.0)])?;
    b.piece(&pot, Stuff::Cinnabar);
    b.piece(&block(-14.5, 12.0, 29.0, 3.6)?, Stuff::Gold);
    b.blossom(0.0, 6.4, 3.2, 0.3, GOLD, 1.0)
}

/// Bánh chưng: a square cake in leaves, tied with split bamboo. One for each
/// finished file.
fn cake(b: &mut Inlay, number: u8) -> Option<()> {
    let green = blend(LEAF, [0x76, 0x85, 0x28], f32::from(number % 3) * 0.3);
    let side = shape(&[(-12.0, 17.0), (12.0, 17.0), (12.0, 0.0), (-12.0, 0.0)])?;
    let top = shape(&[(-12.0, 17.0), (-8.0, 22.0), (15.0, 22.0), (12.0, 17.0)])?;
    let end = shape(&[(12.0, 17.0), (15.0, 22.0), (15.0, 5.0), (12.0, 0.0)])?;
    b.fill(&side, green);
    b.fill(&top, blend(green, [255; 3], 0.20));
    b.fill(&end, blend(green, [0; 3], 0.34));
    let string = [0xf0, 0xe3, 0xc4];
    for x in [-4.0, 4.0] {
        let mut tie = PathBuilder::new();
        tie.move_to(x, 0.0);
        tie.line_to(x, 17.0);
        tie.line_to(x + 3.6, 22.0);
        b.line(&tie.finish()?, string, 1.1);
    }
    for y in [5.6, 11.4] {
        let mut tie = PathBuilder::new();
        tie.move_to(-12.0, y);
        tie.line_to(12.0, y);
        tie.line_to(15.0, y + 5.0);
        b.line(&tie.finish()?, string, 1.1);
    }
    b.line(&side, GOLD, 0.6);
    // A slip of red paper for luck on every other one.
    if number % 2 == 0 {
        let slip = shape(&[(0.0, 13.6), (5.1, 8.5), (0.0, 3.4), (-5.1, 8.5)])?;
        b.piece(&slip, Stuff::Cinnabar);
    }
    Some(())
}

/// The drum of the festival on its stand.
fn drum(b: &mut Inlay) -> Option<()> {
    for side in [-1.0, 1.0] {
        let mut leg = PathBuilder::new();
        leg.move_to(side * 14.0, 0.0);
        leg.line_to(side * 10.0, 18.0);
        b.line(&leg.finish()?, GOLD, 3.4);
        let mut leg = PathBuilder::new();
        leg.move_to(side * 14.0, 0.0);
        leg.line_to(side * 10.0, 18.0);
        b.line(&leg.finish()?, BARK, 2.4);
    }
    b.piece(&block(-13.5, 5.0, 27.0, 2.4)?, Stuff::Amber);
    let mut body = PathBuilder::new();
    body.move_to(-13.0, 13.0);
    body.cubic_to(-19.0, 21.0, -19.0, 32.0, -13.0, 40.0);
    body.line_to(13.0, 40.0);
    body.cubic_to(19.0, 32.0, 19.0, 21.0, 13.0, 13.0);
    body.close();
    b.piece(&body.finish()?, Stuff::Cinnabar);
    for y in [17.0, 35.6] {
        let half = 15.0;
        b.piece(&block(-half, y - 1.1, half * 2.0, 2.2)?, Stuff::Gold);
    }
    // A small drum has a fine skin.
    b.unit = 3.4;
    b.piece(&oval(0.0, 40.0, 13.4, 4.4)?, Stuff::Eggshell);
    b.blossom(0.0, 26.4, 6.6, 0.9, GOLD, 1.0)?;
    for side in [-1.0, 1.0] {
        let mut stick = PathBuilder::new();
        stick.move_to(side * 11.0, 49.5);
        stick.line_to(side * 1.5, 42.0);
        b.line(&stick.finish()?, [0xd9, 0x9a, 0x44], 1.5);
        b.fill(
            &PathBuilder::from_circle(side * 1.8, 42.4, 1.7)?,
            [0xc2, 0x35, 0x22],
        );
    }
    Some(())
}

/// Cây nêu: the bamboo pole of the new year with its streamer.
fn pole(b: &mut Inlay) -> Option<()> {
    let mut stem = PathBuilder::new();
    stem.move_to(-4.0, 0.0);
    stem.cubic_to(-4.6, 30.0, -4.0, 48.0, -1.0, 60.0);
    stem.quad_to(2.0, 70.0, 9.0, 66.0);
    b.line(&stem.finish()?, [0xc7, 0x91, 0x2f], 1.8);
    for (x, y, turn) in [
        (-3.2, 54.0, 2.5),
        (-1.0, 60.0, 2.0),
        (1.6, 65.0, 1.9),
        (4.6, 67.4, 1.2),
        (-3.8, 47.0, 0.5),
        (8.0, 66.8, 0.3),
    ] {
        // A bamboo leaf: broad near the stem, drawn out to a point.
        let (s, c) = f32::sin_cos(turn);
        let at = |along: f32, off: f32| (x + c * along - s * off, y + s * along + c * off);
        let (tip, up, low) = (at(8.6, 0.0), at(2.6, 1.7), at(2.6, -1.7));
        let mut frond = PathBuilder::new();
        frond.move_to(x, y);
        frond.quad_to(up.0, up.1, tip.0, tip.1);
        frond.quad_to(low.0, low.1, x, y);
        frond.close();
        b.fill(&frond.finish()?, [0x86, 0x8d, 0x2a]);
    }
    let flag = shape(&[
        (5.6, 61.0),
        (12.4, 61.0),
        (13.4, 34.0),
        (11.2, 30.0),
        (9.0, 33.6),
        (6.8, 30.0),
        (4.6, 34.0),
    ])?;
    let mut cord = PathBuilder::new();
    cord.move_to(9.0, 66.0);
    cord.line_to(9.0, 61.0);
    b.line(&cord.finish()?, GOLD, 0.8);
    b.piece(&flag, Stuff::Cinnabar);
    b.blossom(9.0, 53.0, 2.8, 0.3, GOLD, 1.0)?;
    b.blossom(9.0, 44.5, 2.8, 0.3, GOLD, 1.0)
}

/// Height of the bough under the tabs with its flowers.
const BOUGH: f32 = 32.0;

/// A bough of yellow apricot, `width` logical pixels long. `share` of its
/// buds are open, from the left.
pub fn bough(width: f32, scale: f32, dark: bool, share: f32) -> Option<Pixmap> {
    let px = |v: f32| (v * scale).round().max(1.0) as u32;
    let mut out = Pixmap::new(px(width), px(BOUGH))?;
    let stuffs = Stuffs::get(1.0, dark)?;
    let mut b = Inlay {
        out: &mut out,
        stuffs: &stuffs,
        view: Transform::from_scale(scale, scale),
        unit: scale,
    };
    let line = |x: f32| 15.0 + 2.6 * (x / 61.0).sin() + 1.2 * (x / 23.0 + 1.0).sin();
    let bark = if dark {
        [0x8c, 0x56, 0x2c]
    } else {
        [0x4a, 0x24, 0x14]
    };
    // Thick at the left, a twig at the right, in short lengths.
    let mut x = 0.0;
    while x < width - 4.0 {
        let to = (x + 14.0).min(width - 4.0);
        let mut part = PathBuilder::new();
        part.move_to(x, line(x));
        part.quad_to((x + to) / 2.0, line((x + to) / 2.0), to, line(to));
        b.line(&part.finish()?, bark, 3.0 - 1.9 * x / width);
        x = to;
    }
    let count = (width / 34.0).round().max(1.0) as usize;
    let step = width / count as f32;
    let open = (share.clamp(0.0, 1.0) * count as f32).round() as usize;
    for k in 0..count {
        let x = (k as f32 + 0.5) * step;
        let up = if k % 2 == 0 { 1.0 } else { -1.0 };
        let away = 3.8 + 1.0 * hash(k as i32, 1, 7);
        let (tx, ty) = (x + 5.0, line(x) + up * away);
        let mut twig = PathBuilder::new();
        twig.move_to(x - 3.0, line(x - 3.0));
        twig.quad_to(x + 1.0, line(x), tx, ty);
        b.line(&twig.finish()?, bark, 1.2);
        let on = k < open;
        let petal = match (on, dark) {
            (true, _) => [0xf6, 0xbe, 0x2e],
            (false, true) => [0x8f, 0x8a, 0x34],
            (false, false) => [0x8a, 0x94, 0x3c],
        };
        let r = if on { 6.6 } else { 5.0 };
        b.blossom(tx, ty, r, k as f32 * 0.9, petal, f32::from(u8::from(on)))?;
        // Young leaves come with the flowers.
        if on && k % 3 == 1 {
            let mut young = PathBuilder::new();
            young.move_to(x - 6.0, line(x - 6.0));
            young.line_to(x - 9.5, line(x) - up * 5.0);
            b.line(&young.finish()?, [0xa9, 0x5a, 0x2a], 1.9);
        }
    }
    Some(out)
}

/// The flower beside the speed, `side` logical pixels wide and high: one
/// open, one still a bud.
pub fn flower(side: f32, scale: f32, dark: bool) -> Option<Pixmap> {
    let pixels = (side * scale).round().max(1.0) as u32;
    let mut out = Pixmap::new(pixels, pixels)?;
    let stuffs = Stuffs::get(1.0, dark)?;
    let unit = side * scale / 40.0;
    let mut b = Inlay {
        out: &mut out,
        stuffs: &stuffs,
        // Up in the corner: it leans on the first figure and covers none of it.
        view: Transform::from_row(0.8 * unit, 0.0, 0.0, 0.8 * unit, 0.0, -2.5 * unit),
        unit,
    };
    let bark = if dark {
        [0x8c, 0x56, 0x2c]
    } else {
        [0x4a, 0x24, 0x14]
    };
    let mut twig = PathBuilder::new();
    twig.move_to(3.0, 35.0);
    twig.quad_to(14.0, 30.0, 33.0, 10.0);
    twig.move_to(13.0, 29.0);
    twig.quad_to(22.0, 31.0, 31.0, 29.0);
    b.line(&twig.finish()?, bark, 1.9);
    b.blossom(33.0, 9.0, 4.4, 0.0, PEACH, 0.0)?;
    b.blossom(32.0, 28.5, 5.8, 0.4, PALE, 1.0)?;
    b.blossom(18.0, 19.5, 11.0, 0.2, PEACH, 1.0)?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tile_goes_on_over_its_own_edge() {
        for stuff in Stuff::ALL {
            let tile = tile(stuff, false, 1.0).unwrap();
            let side = tile.width();
            let step = |a: (u32, u32), b: (u32, u32)| {
                let (a, b) = (tile.pixel(a.0, a.1).unwrap(), tile.pixel(b.0, b.1).unwrap());
                (i32::from(a.red()) - i32::from(b.red())).unsigned_abs()
            };
            let across =
                |x: u32, next: u32| -> u32 { (0..side).map(|y| step((x, y), (next, y))).sum() };
            // The step over the edge is no larger than the ones inside.
            let inside = (0..side - 1).map(|x| across(x, x + 1)).max().unwrap();
            assert!(across(side - 1, 0) <= inside + inside / 4, "{stuff:?}");
        }
    }

    #[test]
    fn a_stuff_looks_like_its_colour_from_afar() {
        for dark in [false, true] {
            for stuff in Stuff::ALL {
                let tile = tile(stuff, dark, 0.5).unwrap();
                let count = tile.pixels().len() as u32;
                let sum = tile.pixels().iter().fold([0u32; 3], |s, p| {
                    [
                        s[0] + u32::from(p.red()),
                        s[1] + u32::from(p.green()),
                        s[2] + u32::from(p.blue()),
                    ]
                });
                for (have, want) in sum.iter().zip(stuff.colour(dark)) {
                    let have = (have / count) as i32;
                    assert!(
                        (have - i32::from(want)).abs() < 26,
                        "{stuff:?} {dark}: {have} {want}"
                    );
                }
            }
        }
    }

    #[test]
    fn more_flowers_open_as_the_files_go_on() {
        let yellow = |share: f32| {
            let p = bough(500.0, 1.0, true, share).unwrap();
            p.pixels()
                .iter()
                .filter(|c| c.red() > 200 && c.green() > 150 && c.blue() < 120)
                .count()
        };
        assert!(yellow(0.0) < yellow(0.5) && yellow(0.5) < yellow(1.0));
    }
}
