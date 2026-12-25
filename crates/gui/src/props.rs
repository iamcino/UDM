//! Christmas things made of felt: cut out, sewn along the edge and stuffed a
//! little. They stand on the knitted snow (`land_paint`), on the page with
//! nothing on it, and a hat hangs on the speed.
//!
//! Each is drawn on its own grid of logical pixels with its foot in the middle
//! of the lower edge at (0, 0); `y` goes up.

use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Rect, Stroke, StrokeDash,
    Transform,
};

type Rgb = [u8; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prop {
    Tree,
    Snowman,
    /// A present with its number, which picks the paper.
    Gift(u8),
    Cane,
    Hat,
    // Tết, drawn by `tet`.
    /// A peach tree in its pot.
    Peach,
    /// Bánh chưng, with its number.
    Cake(u8),
    Drum,
    /// The bamboo pole of the new year.
    Pole,
}

const RED: Rgb = [0xcf, 0x2f, 0x28];
const GREEN: Rgb = [0x2c, 0x7a, 0x57];
const CREAM: Rgb = [0xfb, 0xf6, 0xea];
const GOLD: Rgb = [0xf0, 0xb4, 0x3a];
const BLUE: Rgb = [0x4b, 0x8f, 0xc4];
const COAL: Rgb = [0x3a, 0x30, 0x32];
const TOP_HAT: Rgb = [0x5b, 0x4c, 0x54];
const CARROT: Rgb = [0xee, 0x7a, 0x2b];
const BROWN: Rgb = [0x7a, 0x4a, 0x2c];

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t) as u8)
}

fn ink(colour: Rgb, alpha: f32) -> Paint<'static> {
    let mut paint = Paint {
        anti_alias: true,
        ..Default::default()
    };
    let [r, g, b] = colour;
    paint.set_color(Color::from_rgba8(r, g, b, (alpha * 255.0) as u8));
    paint
}

struct Bench<'a> {
    out: &'a mut Pixmap,
    view: Transform,
}

impl Bench<'_> {
    fn fill(&mut self, path: &Path, colour: Rgb, alpha: f32) {
        self.out.fill_path(
            path,
            &ink(colour, alpha),
            FillRule::Winding,
            self.view,
            None,
        );
    }

    fn line(&mut self, path: &Path, colour: Rgb, width: f32, dash: Option<[f32; 2]>) {
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            dash: dash.and_then(|d| StrokeDash::new(d.to_vec(), 0.0)),
            ..Default::default()
        };
        self.out
            .stroke_path(path, &ink(colour, 1.0), &stroke, self.view, None);
    }

    /// A piece of felt: thick at the lower right, light at the upper left,
    /// with a seam just inside the edge.
    fn felt(&mut self, path: &Path, colour: Rgb, seam: bool) {
        let still = self.view;
        let bounds = path.bounds();
        let thick = (bounds.width().min(bounds.height()) / 7.0).min(0.9);
        self.view = still.pre_translate(thick * 0.55, -thick);
        self.fill(path, mix(colour, [0; 3], 0.38), 1.0);
        self.view = still;
        self.fill(path, colour, 1.0);
        let small = 1.0 - 4.4 / bounds.width().max(bounds.height()).max(12.0);
        let (cx, cy) = (
            (bounds.left() + bounds.right()) / 2.0,
            (bounds.top() + bounds.bottom()) / 2.0,
        );
        if seam {
            self.view = still
                .pre_translate(cx, cy)
                .pre_scale(small, small)
                .pre_translate(-cx, -cy);
            self.line(path, mix(colour, [255; 3], 0.45), 0.7, Some([1.7, 1.7]));
            self.view = still;
        }
    }

    fn ball(&mut self, x: f32, y: f32, r: f32, colour: Rgb) {
        if let Some(ball) = PathBuilder::from_circle(x, y, r) {
            self.felt(&ball, colour, false);
        }
        if let Some(shine) = PathBuilder::from_circle(x - r * 0.32, y + r * 0.34, r * 0.26) {
            self.fill(&shine, [255; 3], 0.6);
        }
    }
}

fn shape(points: &[(f32, f32)]) -> Option<Path> {
    let mut path = PathBuilder::new();
    for (i, (x, y)) in points.iter().enumerate() {
        match i {
            0 => path.move_to(*x, *y),
            _ => path.line_to(*x, *y),
        }
    }
    path.close();
    path.finish()
}

fn curve(from: (f32, f32), curves: &[[f32; 6]], close: bool) -> Option<Path> {
    let mut path = PathBuilder::new();
    path.move_to(from.0, from.1);
    for c in curves {
        path.cubic_to(c[0], c[1], c[2], c[3], c[4], c[5]);
    }
    if close {
        path.close();
    }
    path.finish()
}

fn block(x: f32, y: f32, w: f32, h: f32) -> Option<Path> {
    Some(PathBuilder::from_rect(Rect::from_xywh(x, y, w, h)?))
}

fn star(x: f32, y: f32, r: f32) -> Option<Path> {
    let points: Vec<(f32, f32)> = (0..10)
        .map(|k| {
            let far = if k % 2 == 0 { r } else { r * 0.46 };
            let turn = k as f32 * std::f32::consts::PI / 5.0;
            (x + far * turn.sin(), y + far * turn.cos())
        })
        .collect();
    shape(&points)
}

/// How wide a thing is.
pub fn width(prop: Prop) -> f32 {
    match prop {
        Prop::Tree => 52.0,
        Prop::Snowman => 40.0,
        Prop::Gift(_) => 28.0,
        Prop::Cane => 18.0,
        Prop::Hat => 40.0,
        Prop::Peach => 54.0,
        Prop::Cake(_) => 28.0,
        Prop::Drum => 38.0,
        Prop::Pole => 26.0,
    }
}

/// A thing on the ground: which, where its middle is and how large, in logical
/// pixels.
#[derive(Clone, Copy, Debug)]
pub struct Stands {
    pub prop: Prop,
    pub x: f32,
    pub size: f32,
}

const fn stands(prop: Prop, x: f32, size: f32) -> Stands {
    Stands { prop, x, size }
}

/// The things of one season, by the part they play.
#[derive(Clone, Copy)]
pub struct Cast {
    pub tree: Prop,
    pub figure: Prop,
    pub post: Prop,
    /// One for every finished file, by its number.
    pub gift: fn(u8) -> Prop,
}

pub const CHRISTMAS: Cast = Cast {
    tree: Prop::Tree,
    figure: Prop::Snowman,
    post: Prop::Cane,
    gift: Prop::Gift,
};
pub const TET: Cast = Cast {
    tree: Prop::Peach,
    figure: Prop::Drum,
    post: Prop::Pole,
    gift: Prop::Cake,
};

/// Presents that fit under the tree.
const GIFTS: usize = 5;

/// On the landscape: between the speed and the link field. Every finished
/// file is a present under the tree.
pub fn on_the_landscape(cast: Cast, width: f32, height: f32, gifts: usize) -> Vec<Stands> {
    let size = (height / 264.0).clamp(0.5, 1.0);
    let right = width - 34.0 - (width * 0.42).clamp(380.0, 520.0);
    let left = 236.0;
    if right - left < 60.0 {
        return Vec::new();
    }
    let tree = right - 30.0 * size;
    let mut out = Vec::new();
    if right - left > 330.0 {
        out.push(stands(cast.figure, left + 34.0, size));
        out.push(stands(cast.post, left + 74.0, size * 0.85));
    }
    out.push(stands(cast.tree, tree, size));
    under(&mut out, cast, tree - 34.0 * size, size * 0.8, gifts, left);
    out
}

/// In the small picture a theme is chosen by.
pub fn in_a_small_picture(cast: Cast, width: f32) -> Vec<Stands> {
    vec![
        stands(cast.tree, width * 0.40, 0.75),
        stands((cast.gift)(0), width * 0.27, 0.7),
        stands(cast.figure, width * 0.15, 0.75),
    ]
}

/// On an empty page, over its whole width.
pub fn on_the_empty_page(cast: Cast, width: f32, gifts: usize) -> Vec<Stands> {
    let tree = width * 0.70;
    let mut out = vec![
        stands(cast.tree, width * 0.10, 0.9),
        stands(cast.tree, width * 0.165, 0.65),
        stands(cast.figure, width * 0.30, 1.1),
        stands(cast.post, width * 0.355, 0.95),
        stands(cast.tree, width * 0.93, 0.8),
        stands(cast.tree, tree, 1.35),
        stands(cast.post, tree + 58.0, 0.95),
    ];
    // There is always something under this one.
    under(&mut out, cast, tree - 48.0, 1.0, gifts.max(3), width * 0.42);
    out
}

fn under(out: &mut Vec<Stands>, cast: Cast, from: f32, size: f32, gifts: usize, stop: f32) {
    let mut x = from;
    for n in 0..gifts.min(GIFTS) {
        // Not all of one size.
        let size = size * [1.0, 0.8, 0.92, 0.72, 0.86][n];
        if x - 14.0 > stop {
            out.push(stands((cast.gift)(n as u8), x, size));
        }
        x -= 28.0 * size;
    }
}

/// The hat for the speed, leaning on its first figure, `side` logical pixels
/// wide and high.
pub fn hat_alone(side: f32, scale: f32) -> Option<Pixmap> {
    let pixels = (side * scale).round().max(1.0) as u32;
    let mut out = Pixmap::new(pixels, pixels)?;
    let size = side / 50.0;
    let mut bench = Bench {
        out: &mut out,
        view: Transform::from_rotate(-20.0)
            .pre_scale(1.0, -1.0)
            .post_scale(scale * size, scale * size)
            .post_translate(pixels as f32 * 0.47, pixels as f32 * 0.80),
    };
    hat(&mut bench)?;
    Some(out)
}

/// Draws a thing with its foot at (`x`, `y`) in pixels, `scale` pixels for
/// each of its own units.
pub fn draw(out: &mut Pixmap, prop: Prop, x: f32, y: f32, scale: f32) -> Option<()> {
    let mut b = Bench {
        out,
        view: Transform::from_row(scale, 0.0, 0.0, -scale, x, y),
    };
    match prop {
        Prop::Tree => tree(&mut b),
        Prop::Snowman => snowman(&mut b),
        Prop::Gift(n) => gift(&mut b, n),
        Prop::Cane => cane(&mut b),
        Prop::Hat => hat(&mut b),
        Prop::Peach | Prop::Cake(_) | Prop::Drum | Prop::Pole => None,
    }
}

fn tree(b: &mut Bench) -> Option<()> {
    b.felt(&block(-3.5, 0.0, 7.0, 11.0)?, BROWN, false);
    for (low, high, half, shade) in [
        (9.0, 38.0, 25.0, 0.10),
        (26.0, 55.0, 20.0, 0.0),
        (44.0, 70.0, 14.0, 0.0),
    ] {
        let green = mix(GREEN, [0; 3], shade);
        let tier = curve(
            (0.0, high),
            &[
                [
                    half * 0.3,
                    high - 9.0,
                    half * 0.6,
                    low + 9.0,
                    half,
                    low + 3.0,
                ],
                [
                    half * 0.7,
                    low - 2.5,
                    half * 0.45,
                    low - 0.5,
                    half * 0.34,
                    low + 1.6,
                ],
                [
                    half * 0.2,
                    low - 2.5,
                    -half * 0.2,
                    low - 2.5,
                    -half * 0.34,
                    low + 1.6,
                ],
                [
                    -half * 0.45,
                    low - 0.5,
                    -half * 0.7,
                    low - 2.5,
                    -half,
                    low + 3.0,
                ],
                [-half * 0.6, low + 9.0, -half * 0.3, high - 9.0, 0.0, high],
            ],
            true,
        )?;
        b.felt(&tier, green, true);
    }
    for (low, half, sag) in [(18.0, 18.0, 5.0), (35.0, 13.5, 4.0), (52.0, 9.0, 3.0)] {
        let chain = curve(
            (-half, low + 3.0),
            &[[
                -half * 0.4,
                low - sag,
                half * 0.4,
                low - sag,
                half,
                low + 5.0,
            ]],
            false,
        )?;
        b.line(&chain, GOLD, 1.6, None);
    }
    for (x, y, colour) in [
        (-13.0, 13.0, RED),
        (2.0, 11.6, CREAM),
        (14.5, 15.0, BLUE),
        (-7.0, 27.5, GOLD),
        (9.0, 29.0, RED),
        (-5.5, 44.0, BLUE),
        (5.5, 46.5, RED),
        (0.0, 58.0, CREAM),
    ] {
        b.ball(x, y, 2.7, colour);
    }
    b.felt(&star(0.0, 71.0, 7.4)?, GOLD, false);
    Some(())
}

fn snowman(b: &mut Bench) -> Option<()> {
    // Blue in the shade, so it shows on snow.
    let snow = [0xf4, 0xf7, 0xfa];
    for (side, tip) in [(-1.0, 33.0), (1.0, 38.0)] {
        let mut arm = PathBuilder::new();
        arm.move_to(side * 9.0, 25.0);
        arm.line_to(side * 19.0, tip);
        arm.move_to(side * 15.6, tip - 4.0);
        arm.line_to(side * 19.5, tip - 4.2);
        b.line(&arm.finish()?, BROWN, 1.6, None);
    }
    b.felt(&PathBuilder::from_circle(0.0, 13.0, 13.5)?, snow, true);
    b.felt(&PathBuilder::from_circle(0.0, 34.0, 10.0)?, snow, true);
    for y in [9.0, 15.0, 21.0] {
        b.ball(0.0, y, 1.5, COAL);
    }
    for x in [-3.4, 3.4] {
        b.ball(x, 36.5, 1.3, COAL);
    }
    b.felt(
        &shape(&[(-0.5, 35.0), (-0.5, 32.0), (8.0, 32.6)])?,
        CARROT,
        false,
    );
    let tail = shape(&[(4.0, 26.0), (9.5, 24.5), (11.0, 13.0), (5.5, 12.5)])?;
    b.felt(&tail, RED, true);
    let scarf = curve(
        (-9.6, 28.5),
        &[
            [-4.0, 24.2, 4.0, 24.2, 9.6, 28.5],
            [10.4, 26.5, 10.0, 24.4, 8.6, 23.2],
            [4.0, 20.0, -4.0, 20.0, -8.6, 23.2],
            [-10.0, 24.4, -10.4, 26.5, -9.6, 28.5],
        ],
        true,
    )?;
    b.felt(&scarf, RED, false);
    b.felt(&block(-7.0, 42.5, 14.0, 13.0)?, TOP_HAT, false);
    b.felt(&block(-7.0, 43.5, 14.0, 3.6)?, GREEN, false);
    b.felt(&block(-11.0, 40.5, 22.0, 3.0)?, TOP_HAT, false);
    Some(())
}

fn gift(b: &mut Bench, number: u8) -> Option<()> {
    let (paper, ribbon) =
        [(RED, GOLD), (GREEN, CREAM), (GOLD, RED), (BLUE, CREAM)][usize::from(number % 4)];
    b.felt(&block(-12.0, 0.0, 24.0, 18.0)?, paper, true);
    b.felt(&block(-2.2, 0.0, 4.4, 18.0)?, ribbon, false);
    b.felt(
        &block(-14.0, 16.0, 28.0, 6.5)?,
        mix(paper, [255; 3], 0.08),
        false,
    );
    b.felt(&block(-2.4, 16.0, 4.8, 6.5)?, ribbon, false);
    for side in [-1.0, 1.0] {
        let bow = curve(
            (0.0, 22.6),
            &[
                [side * 4.0, 31.0, side * 11.0, 33.0, side * 11.0, 27.0],
                [side * 11.0, 22.0, side * 5.0, 22.0, 0.0, 22.6],
            ],
            true,
        )?;
        b.felt(&bow, ribbon, false);
        let hole = curve(
            (side * 2.6, 24.2),
            &[
                [side * 5.0, 28.4, side * 8.4, 29.4, side * 8.4, 27.0],
                [side * 8.4, 24.4, side * 5.4, 24.0, side * 2.6, 24.2],
            ],
            true,
        )?;
        b.fill(&hole, mix(ribbon, [0; 3], 0.4), 1.0);
    }
    b.ball(0.0, 23.6, 2.3, ribbon);
    Some(())
}

fn cane(b: &mut Bench) -> Option<()> {
    let mut stick = PathBuilder::new();
    stick.move_to(-5.0, 2.8);
    stick.line_to(-5.0, 29.0);
    stick.cubic_to(-5.0, 39.5, 8.0, 39.5, 8.0, 28.0);
    let stick = stick.finish()?;
    let still = b.view;
    b.view = still.pre_translate(0.5, -0.9);
    b.line(&stick, mix(RED, [0; 3], 0.45), 5.6, None);
    b.view = still;
    b.line(&stick, CREAM, 5.6, None);
    // Butt ends keep the stripes apart.
    let stroke = Stroke {
        width: 5.6,
        line_cap: LineCap::Butt,
        dash: StrokeDash::new(vec![4.0, 4.0], 0.0),
        ..Default::default()
    };
    b.out
        .stroke_path(&stick, &ink(RED, 1.0), &stroke, b.view, None);
    b.felt(&star(-5.0, 17.0, 5.2)?, GREEN, false);
    Some(())
}

/// The hat leans to the right, its pompom hanging down.
fn hat(b: &mut Bench) -> Option<()> {
    let cone = curve(
        (-14.0, 5.0),
        &[
            [-13.0, 18.0, -4.0, 28.0, 6.0, 26.5],
            [13.0, 25.5, 17.5, 19.0, 18.0, 11.0],
            [14.5, 15.5, 11.5, 16.5, 9.5, 15.5],
            [11.0, 12.0, 12.0, 8.5, 12.5, 5.0],
        ],
        true,
    )?;
    b.felt(&cone, RED, true);
    let brim = curve(
        (-15.0, 0.6),
        &[
            [-18.6, 0.6, -18.6, 7.6, -15.0, 7.6],
            [-6.0, 9.2, 6.0, 9.2, 14.0, 7.6],
            [17.6, 7.6, 17.6, 0.6, 14.0, 0.6],
            [6.0, 2.0, -6.0, 2.0, -15.0, 0.6],
        ],
        true,
    )?;
    b.felt(&brim, CREAM, true);
    b.felt(&PathBuilder::from_circle(18.0, 10.0, 4.2)?, CREAM, true);
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_stands_on_the_words() {
        for width in [640.0, 760.0, 900.0, 1120.0, 1600.0, 2560.0] {
            let field = width - 24.0 - f32::clamp(width * 0.42, 380.0, 520.0);
            for gifts in [0, 2, 9] {
                for s in [CHRISTMAS, TET]
                    .into_iter()
                    .flat_map(|cast| on_the_landscape(cast, width, 264.0, gifts))
                {
                    let half = super::width(s.prop) * s.size / 2.0;
                    assert!(s.x - half > 200.0, "{width}: {s:?} on the speed");
                    assert!(s.x + half < field, "{width}: {s:?} under the field");
                }
            }
        }
    }

    #[test]
    fn a_finished_file_is_a_present() {
        let count = |gifts| {
            on_the_landscape(CHRISTMAS, 1400.0, 264.0, gifts)
                .iter()
                .filter(|s| matches!(s.prop, Prop::Gift(_)))
                .count()
        };
        assert_eq!([count(0), count(1), count(3), count(40)], [0, 1, 3, GIFTS]);
    }
}
