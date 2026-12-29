//! The pictures of the setup window: the bench of a maker, where the rabbit is
//! what is being made. It is raw at first, takes its colour from the feet up while
//! files are copied, and whatever lies beside it takes part in the work.
//!
//! The benches are drawn by tools/setup-scenes.py into layers, which says what
//! each layer does; the rabbit is UDM's logo.

use slint::{Rgba8Pixel, SharedPixelBuffer};
use tiny_skia::{FilterQuality, IntSize, Pixmap, PixmapPaint, Transform};

use crate::logo::{self, Look};

pub const WIDTH: f32 = 760.0;
pub const HEIGHT: f32 = 500.0;
/// The middle of the rabbit and the ground under it, as in tools/setup-scenes.py.
const MIDDLE: f32 = 524.0;
const FEET: f32 = 414.0;
/// The side of the square of [`logo::quick`]. The rabbit is 252 pixels high in it.
const SQUARE: f32 = 289.0;
/// Over how many pixels the raw rabbit turns into the finished one.
const EDGE: f32 = 9.0;
/// The same for lights and flowers that come one after another.
const BLOOM_EDGE: f32 = 14.0;
/// How far down a polished bench shows the rabbit.
const MIRROR: f32 = 70.0;

/// How far the work and its end have come, each from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    /// Up to where the rabbit is finished.
    pub fill: f32,
    /// The last thing that is added to it.
    pub end: f32,
    /// It leaves the bench: UDM is being removed.
    pub gone: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Still,
    Stand,
    Tie,
    /// Comes with the work.
    Warm,
    /// Comes from one side to the other, in pixels of the window.
    Up(f32, f32),
    Right(f32, f32),
    /// Gets smaller towards a point.
    Shrink([f32; 2], f32),
    /// Appears at the end and falls into place from this height.
    End(f32),
}

struct Layer {
    part: Part,
    behind: bool,
    cut: Cut,
}

/// A picture without the empty space around it.
struct Cut {
    x: i32,
    y: i32,
    pixels: Pixmap,
}

pub struct Scene {
    scale: f32,
    /// The first layer, which covers the whole window.
    ground: Pixmap,
    layers: Vec<Layer>,
    raw: Cut,
    finished: Cut,
    /// Where the rabbit stands, and its height.
    feet: f32,
    height: f32,
    mirror: f32,
}

fn bench(look: Look, dark: bool) -> &'static str {
    macro_rules! bench {
        ($name:literal) => {
            if dark {
                include_str!(concat!("../../assets/setup/", $name, "-dark.svg"))
            } else {
                include_str!(concat!("../../assets/setup/", $name, "-light.svg"))
            }
        };
    }
    match look {
        Look::Glass => bench!("glass"),
        Look::Paper => bench!("paper"),
        Look::Ink => bench!("ink"),
        Look::Wool => bench!("christmas"),
        Look::Lacquer => bench!("tet"),
        Look::Cinder => bench!("cinder"),
        Look::Porcelain | Look::Plain | Look::Classic => bench!("porcelain"),
    }
}

/// The material before it is worked, by its colour.
fn raw_colour(look: Look, dark: bool) -> [f32; 3] {
    match (look, dark) {
        (Look::Paper, false) => [0.90, 0.82, 0.71],
        (Look::Paper, true) => [0.52, 0.39, 0.30],
        (Look::Ink, false) => [0.80, 0.79, 0.77],
        (Look::Ink, true) => [0.38, 0.38, 0.40],
        (Look::Wool, false) => [0.93, 0.88, 0.79],
        (Look::Wool, true) => [0.80, 0.76, 0.69],
        (Look::Cinder, false) => [0.42, 0.39, 0.37],
        (Look::Cinder, true) => [0.36, 0.33, 0.31],
        (Look::Lacquer, false) => [0.42, 0.22, 0.15],
        (Look::Lacquer, true) => [0.50, 0.25, 0.17],
        (Look::Glass, false) => [0.62, 0.76, 0.95],
        (Look::Glass, true) => [0.55, 0.66, 0.86],
        (_, false) => [0.93, 0.91, 0.87],
        (_, true) => [0.80, 0.78, 0.76],
    }
}

impl Scene {
    /// `scale` is the number of screen pixels in one of the window. Slow: call it
    /// on a thread of its own.
    pub fn new(look: Look, dark: bool, scale: f32) -> Option<Self> {
        // The strokes reach further than the rabbit they draw, and stand higher on
        // the scroll.
        let (square, feet) = match look {
            Look::Ink => (SQUARE * 0.92, 392.0),
            _ => (SQUARE, FEET),
        };
        let drawn = logo::quick(look, dark, (square * scale).round() as u32)?;
        let (top, bottom) = solid_rows(&drawn)?;
        let x = (MIDDLE * scale - drawn.width() as f32 / 2.0) as i32;
        let y = (feet * scale) as i32 - bottom as i32;
        let raw = Cut {
            x,
            y,
            pixels: unworked(&drawn, raw_colour(look, dark), look == Look::Glass),
        };
        let mut layers = layers(bench(look, dark), scale)?;
        let ground = layers.remove(0).cut.pixels;
        Some(Self {
            scale,
            ground,
            layers,
            raw,
            finished: Cut {
                x,
                y,
                pixels: drawn,
            },
            feet,
            height: (bottom - top) as f32 / scale,
            mirror: match look {
                Look::Lacquer => 0.34,
                Look::Glass => 0.22,
                _ => 0.0,
            },
        })
    }

    pub fn paint(&self, pose: Pose) -> Pixmap {
        let mut canvas = self.ground.clone();
        for layer in self.layers.iter().filter(|layer| layer.behind) {
            self.lay(&mut canvas, layer, pose);
        }
        self.rabbit(&mut canvas, pose);
        for layer in self.layers.iter().filter(|layer| !layer.behind) {
            self.lay(&mut canvas, layer, pose);
        }
        canvas
    }

    fn lay(&self, canvas: &mut Pixmap, Layer { part, cut, .. }: &Layer, pose: Pose) {
        let come = |v: f32, from: f32, to: f32| {
            // Nothing before the start and all of it at the end, soft edge included.
            let edge = from + (to - from + BLOOM_EDGE * (to - from).signum()) * pose.fill;
            let past = (edge - v) * (to - from).signum();
            (past / BLOOM_EDGE).clamp(0.0, 1.0)
        };
        let scale = self.scale;
        match *part {
            Part::Still => blend(canvas, cut, 0, |_| 1.0, |_| 1.0),
            Part::Stand => blend(canvas, cut, 0, |_| 1.0 - pose.gone, |_| 1.0),
            Part::Tie => {
                let there = (1.0 - pose.end) * (1.0 - pose.gone);
                blend(canvas, cut, 0, |_| there, |_| 1.0);
            }
            Part::Warm => blend(canvas, cut, 0, |_| pose.fill, |_| 1.0),
            Part::Up(from, to) => {
                blend(
                    canvas,
                    cut,
                    0,
                    |y| come(y as f32 / scale, from, to),
                    |_| 1.0,
                );
            }
            Part::Right(from, to) => {
                blend(
                    canvas,
                    cut,
                    0,
                    |_| 1.0,
                    |x| come(x as f32 / scale, from, to),
                );
            }
            Part::Shrink([x, y], least) => {
                let size = 1.0 - (1.0 - least) * pose.fill;
                let (x, y) = (x * scale, y * scale);
                let paint = PixmapPaint {
                    quality: FilterQuality::Bilinear,
                    ..PixmapPaint::default()
                };
                let to = Transform::from_translate(cut.x as f32 - x, cut.y as f32 - y)
                    .post_scale(size, size)
                    .post_translate(x, y);
                canvas.draw_pixmap(0, 0, cut.pixels.as_ref(), &paint, to, None);
            }
            Part::End(fall) => {
                let up = fall * (1.0 - pose.end) * (1.0 - pose.end) * scale;
                blend(
                    canvas,
                    cut,
                    -(up as i32),
                    |_| (pose.end * 2.0).min(1.0),
                    |_| 1.0,
                );
            }
        }
    }

    fn rabbit(&self, canvas: &mut Pixmap, pose: Pose) {
        let there = 1.0 - pose.gone;
        // Above its ears when all of it is finished.
        let level = self.feet + EDGE - (self.height + 3.0 * EDGE) * pose.fill;
        let scale = self.scale;
        let finished = |y: i32| ((y as f32 / scale - level) / EDGE).clamp(0.0, 1.0);
        let raw = |y: i32| if finished(y) < 1.0 { 1.0 } else { 0.0 };
        if self.mirror > 0.0 {
            let feet = (self.feet * scale) as i32;
            for (cut, share) in [
                (&self.raw, &raw as &dyn Fn(i32) -> f32),
                (&self.finished, &finished),
            ] {
                mirror(canvas, cut, feet, |down| {
                    let left = 1.0 - down as f32 / (MIRROR * scale);
                    share(feet - 1 - down) * left.max(0.0) * self.mirror * there
                });
            }
        }
        blend(canvas, &self.raw, 0, |y| raw(y) * there, |_| 1.0);
        blend(canvas, &self.finished, 0, |y| finished(y) * there, |_| 1.0);
    }
}

/// For the window.
pub fn buffer(picture: &Pixmap) -> SharedPixelBuffer<Rgba8Pixel> {
    SharedPixelBuffer::clone_from_slice(picture.data(), picture.width(), picture.height())
}

/// The rabbit on its ground, for the row of themes: a round picture.
pub fn thumb(look: Look, dark: bool, size: u32) -> Option<Pixmap> {
    let ground: [u8; 3] = match (look, dark) {
        (Look::Paper, false) => [0xf6, 0xe9, 0xd2],
        (Look::Paper, true) => [0x3a, 0x24, 0x17],
        (Look::Ink, false) => [0xf0, 0xed, 0xe6],
        (Look::Ink, true) => [0x22, 0x22, 0x27],
        (Look::Wool, false) => [0xdc, 0xe9, 0xe6],
        (Look::Wool, true) => [0x1b, 0x35, 0x3d],
        (Look::Cinder, false) => [0xe6, 0xe2, 0xdc],
        (Look::Cinder, true) => [0x2a, 0x27, 0x25],
        (Look::Lacquer, false) => [0xfb, 0xe6, 0xcf],
        (Look::Lacquer, true) => [0x3a, 0x10, 0x0a],
        (_, false) => [0xe4, 0xed, 0xfa],
        (_, true) => [0x16, 0x21, 0x4a],
    };
    let mut out = Pixmap::new(size, size)?;
    let middle = size as f32 / 2.0;
    for (i, pixel) in out.data_mut().chunks_exact_mut(4).enumerate() {
        let across = (i as u32 % size) as f32 + 0.5 - middle;
        let along = (i as u32 / size) as f32 + 0.5 - middle;
        let inside = (middle - across.hypot(along)).clamp(0.0, 1.0);
        let [r, g, b] = ground.map(|c| (f32::from(c) * inside) as u8);
        pixel.copy_from_slice(&[r, g, b, (255.0 * inside) as u8]);
    }
    let rabbit = logo::draw(look, dark, size * 72 / 100)?;
    let edge = (size - rabbit.width()) as i32 / 2;
    let cut = Cut {
        x: edge,
        y: edge,
        pixels: rabbit,
    };
    blend(&mut out, &cut, 0, |_| 1.0, |_| 1.0);
    Some(out)
}

/// From the first row that is clearly there to the one after the last.
fn solid_rows(picture: &Pixmap) -> Option<(usize, usize)> {
    let mut rows = picture
        .data()
        .chunks_exact(picture.width() as usize * 4)
        .map(|row| row.chunks_exact(4).any(|p| p[3] > 120));
    let count = rows.len();
    let top = rows.position(|solid| solid)?;
    let after = rows.rev().position(|solid| solid).unwrap_or(0);
    Some((top, count - after))
}

/// Keeps the light and shade of the drawing and gives up its colour. Clear glass
/// also lets more through where it is dark.
fn unworked(drawn: &Pixmap, colour: [f32; 3], clear: bool) -> Pixmap {
    let light = |p: &[u8]| {
        let sum = 0.30 * f32::from(p[0]) + 0.59 * f32::from(p[1]) + 0.11 * f32::from(p[2]);
        sum / f32::from(p[3].max(1))
    };
    let mut seen: Vec<f32> = drawn
        .data()
        .chunks_exact(4)
        .filter(|p| p[3] > 200)
        .map(light)
        .collect();
    seen.sort_by(f32::total_cmp);
    // Without the few brightest and darkest spots.
    let at = |share: usize| seen.get(seen.len() * share / 100).copied().unwrap_or(0.0);
    let (dark, bright) = (at(3), at(97));
    let mut out = drawn.clone();
    for p in out.data_mut().chunks_exact_mut(4) {
        let tone = ((light(p) - dark) / (bright - dark).max(0.01)).clamp(0.0, 1.0);
        let through = if clear { 0.62 + 0.38 * tone } else { 1.0 };
        let alpha = f32::from(p[3]) * through;
        for (c, colour) in p.iter_mut().zip(colour) {
            *c = ((colour * (0.80 + 0.24 * tone)).min(1.0) * alpha) as u8;
        }
        p[3] = alpha as u8;
    }
    out
}

fn layers(svg: &str, scale: f32) -> Option<Vec<Layer>> {
    let mut parts = svg.split("<!--layer ");
    let defs = parts.next()?;
    parts
        .map(|part| {
            let (name, drawing) = part.split_once("-->")?;
            let mut words = name.split(' ');
            let kind = words.next()?;
            let way = if kind == "bloom" { words.next()? } else { "" };
            let mut number = || words.next().and_then(|word| word.parse::<f32>().ok());
            let part = match (kind, way) {
                ("back" | "front", _) => Part::Still,
                ("stand", _) => Part::Stand,
                ("tie", _) => Part::Tie,
                ("warm" | "heat", _) => Part::Warm,
                ("bloom", "up") => {
                    let to = number()?;
                    Part::Up(number()?, to)
                }
                ("bloom", "right") => Part::Right(number()?, number()?),
                ("shrink", _) => Part::Shrink([number()?, number()?], number()?),
                ("end", _) => Part::End(number()?),
                _ => return None,
            };
            Some(Layer {
                part,
                behind: matches!(kind, "back" | "stand" | "tie" | "warm"),
                cut: render(defs, drawing, scale)?,
            })
        })
        .collect()
}

fn render(defs: &str, drawing: &str, scale: f32) -> Option<Cut> {
    let [w, h] = [WIDTH, HEIGHT].map(|v| (v * scale).round() as usize);
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {WIDTH} {HEIGHT}">{defs}{drawing}</svg>"#
    );
    let image = slint::Image::load_from_svg_data(svg.as_bytes()).ok()?;
    let buffer = image.to_rgba8_premultiplied()?;
    let all = buffer.as_bytes();
    let row = w * 4;
    if all.len() != row * h {
        return None;
    }
    let used = |p: &[u8]| p[3] > 0;
    let rows = || (0..h).filter(|y| all[y * row..][..row].chunks_exact(4).any(used));
    let (top, bottom) = (rows().next()?, rows().next_back()? + 1);
    let (mut left, mut right) = (w, 0);
    for y in top..bottom {
        let line = &all[y * row..][..row];
        left = left.min(line.chunks_exact(4).position(used).unwrap_or(w));
        right = right.max(line.chunks_exact(4).rposition(used).map_or(0, |x| x + 1));
    }
    let bytes = (top..bottom)
        .flat_map(|y| &all[y * row + left * 4..y * row + right * 4])
        .copied()
        .collect();
    let size = IntSize::from_wh((right - left) as u32, (bottom - top) as u32)?;
    Some(Cut {
        x: left as i32,
        y: top as i32,
        pixels: Pixmap::from_vec(bytes, size)?,
    })
}

/// Lays a picture on the canvas, `lower` pixels below its place. How much of it is
/// there may differ from row to row and from column to column of the canvas.
fn blend(
    canvas: &mut Pixmap,
    cut: &Cut,
    lower: i32,
    row_share: impl Fn(i32) -> f32,
    column_share: impl Fn(i32) -> f32,
) {
    let (w, h) = (canvas.width() as i32, canvas.height() as i32);
    let wide = cut.pixels.width() as i32;
    let (from, to) = (cut.x.max(0), (cut.x + wide).min(w));
    if from >= to {
        return;
    }
    let columns: Vec<u32> = (from..to).map(|x| whole(column_share(x))).collect();
    for (i, line) in cut
        .pixels
        .data()
        .chunks_exact(wide as usize * 4)
        .enumerate()
    {
        let y = cut.y + lower + i as i32;
        let share = whole(row_share(y));
        if share == 0 || !(0..h).contains(&y) {
            continue;
        }
        let start = (y * w + from) as usize * 4;
        let out = &mut canvas.data_mut()[start..][..columns.len() * 4];
        let line = &line[(from - cut.x) as usize * 4..];
        for ((to, c), column) in out
            .chunks_exact_mut(4)
            .zip(line.chunks_exact(4))
            .zip(&columns)
        {
            over(to, c, share * column / 256);
        }
    }
}

/// The picture upside down under `feet`. `share` counts the rows from there.
fn mirror(canvas: &mut Pixmap, cut: &Cut, feet: i32, share: impl Fn(i32) -> f32) {
    let (w, h) = (canvas.width() as i32, canvas.height() as i32);
    let wide = cut.pixels.width() as usize;
    for down in 0..h - feet {
        let share = whole(share(down));
        let row = feet - 1 - down - cut.y;
        if share == 0 || row < 0 || row >= cut.pixels.height() as i32 {
            continue;
        }
        let line = &cut.pixels.data()[row as usize * wide * 4..][..wide * 4];
        for (x, c) in (cut.x..).zip(line.chunks_exact(4)) {
            if (0..w).contains(&x) {
                let at = ((feet + down) * w + x) as usize * 4;
                over(&mut canvas.data_mut()[at..at + 4], c, share);
            }
        }
    }
}

/// 0 to 1 in 256 steps.
fn whole(share: f32) -> u32 {
    (share.clamp(0.0, 1.0) * 256.0) as u32
}

fn over(to: &mut [u8], c: &[u8], share: u32) {
    let alpha = u32::from(c[3]) * share / 256;
    if alpha == 0 {
        return;
    }
    if alpha == 255 {
        to.copy_from_slice(c);
        return;
    }
    let left = 255 - alpha;
    for (to, c) in to.iter_mut().zip(c) {
        let sum = u32::from(*c) * share / 256 + (u32::from(*to) * left + 127) / 255;
        *to = sum.min(255) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOKS: [Look; 7] = [
        Look::Cinder,
        Look::Porcelain,
        Look::Glass,
        Look::Paper,
        Look::Ink,
        Look::Wool,
        Look::Lacquer,
    ];

    #[test]
    fn every_layer_of_every_bench_draws() {
        for look in LOOKS {
            for dark in [false, true] {
                let svg = bench(look, dark);
                let layers = layers(svg, 0.25).unwrap_or_else(|| panic!("{look:?} {dark}"));
                assert_eq!(layers.len(), svg.matches("<!--layer ").count());
                assert_eq!(layers[0].cut.pixels.width(), 190, "the ground is whole");
            }
        }
    }

    /// Whatever lies on the
    /// bench is seen whole.
    #[test]
    fn nothing_beside_the_rabbit_is_covered_by_it() {
        // Its ears and arms reach from 403 to 645, and it is widest at the arms.
        let (left, right) = (403.0, 645.0);
        for look in LOOKS {
            for layer in layers(bench(look, false), 0.5).unwrap() {
                let from = layer.cut.x as f32 * 2.0;
                let top = layer.cut.y as f32 * 2.0;
                match layer.part {
                    Part::Shrink(..) => assert!(from > right, "{look:?}: {from}"),
                    // Lights hang above it, flowers stand beside it.
                    Part::Right(..) => assert!(top < 5.0, "{look:?}: {top}"),
                    Part::Up(..) => assert!(from > right, "{look:?}: {from}"),
                    Part::Still if !layer.behind => {
                        assert!(from > right || top > 380.0, "{look:?}: {from} {top}");
                        assert!(from > left - 45.0, "{look:?}: {from}");
                    }
                    _ => {}
                }
            }
        }
    }
}
