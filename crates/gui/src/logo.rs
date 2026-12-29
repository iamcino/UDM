//! UDM's rabbit, made of the material of the theme.
//!
//! It is always the same animal: seen from behind, one ear up and one folded,
//! with a cloud for a tail. What changes is how it is made: cobalt under
//! glaze, a drop of tinted glass, a folded sheet, brush strokes with a seal, or
//! wool with a pompom. Cinder keeps the first, drawn rabbit in the colours of a
//! fire. Its outline is in `assets/logo/parts.tsv`, on a canvas of 1024.
//!
//! Up to 48 pixels the drawing is a bolder one: what is thinner than a pixel
//! would only turn into grey. Cinder, UDM's icon, has a pose of its own there.

use std::f32::consts::{PI, TAU};

use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap,
    Point, RadialGradient, Rect, SpreadMode, Stroke, Transform,
};

/// What the icons are made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// Flat: contrast themes, and windows that have no material yet.
    Plain,
    /// Charcoal with a fire in it.
    Cinder,
    Porcelain,
    Glass,
    Paper,
    Ink,
    Wool,
    /// Sơn mài, for Tết.
    Lacquer,
    /// No material: the kit's Classic finish. Icons are the plain ones, and
    /// the logo is a tile of its own.
    Classic,
}

type V = [f32; 3];

const PARTS: &str = include_str!("../assets/logo/parts.tsv");
/// The canvas is 1024 wide; the rabbit fills the picture.
const ZOOM: f32 = 1.27;
const CENTRE: (f32, f32) = (512.0, 484.0);

fn part(name: &str) -> Path {
    let row = PARTS.lines().find_map(|line| {
        let (own, path) = line.split_once('\t')?;
        (own == name).then_some(path)
    });
    let mut out = PathBuilder::new();
    let mut numbers: Vec<f32> = Vec::new();
    let mut verb = ' ';
    let mut word = String::new();
    // Only absolute M, C and Z, as the tracer writes them.
    for c in row.unwrap_or_default().chars().chain(['Z']) {
        if c.is_ascii_digit() || c == '.' {
            word.push(c);
            continue;
        }
        numbers.extend(word.parse::<f32>());
        word.clear();
        if c == '-' {
            word.push(c);
        }
        if c.is_ascii_alphabetic() {
            match (verb, &numbers[..]) {
                ('M', [x, y]) => out.move_to(*x, *y),
                ('C', all) => {
                    for p in all.chunks_exact(6) {
                        out.cubic_to(p[0], p[1], p[2], p[3], p[4], p[5]);
                    }
                }
                _ => {}
            }
            if c == 'Z' {
                out.close();
            }
            numbers.clear();
            verb = c;
        }
    }
    out.finish()
        .unwrap_or_else(|| PathBuilder::from_circle(512.0, 512.0, 1.0).expect("a circle"))
}

const fn hex(v: u32) -> V {
    [
        (v >> 16 & 255) as f32 / 255.0,
        (v >> 8 & 255) as f32 / 255.0,
        (v & 255) as f32 / 255.0,
    ]
}

const WHITE: V = [1.0; 3];
const BLACK: V = [0.0; 3];

fn mix(a: V, b: V, t: f32) -> V {
    let t = t.clamp(0.0, 1.0);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn ease(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x27d4_eb2d)
        ^ (y as u32).wrapping_mul(0x1656_67b1)
        ^ seed.wrapping_mul(0x9e37_79b9);
    h = (h ^ (h >> 15)).wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 13)).wrapping_mul(0xc2b2_ae35);
    (h ^ (h >> 16)) as f32 / u32::MAX as f32
}

fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let (i, j) = (x.floor(), y.floor());
    let soft = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v) = (soft(x - i), soft(y - j));
    let at = |a: i32, b: i32| hash(i as i32 + a, j as i32 + b, seed);
    let up = at(0, 0) + (at(1, 0) - at(0, 0)) * u;
    let down = at(0, 1) + (at(1, 1) - at(0, 1)) * u;
    up + (down - up) * v
}

/// Distance in pixels to the nearest pixel that is `on`.
fn distance(on: &[bool], n: usize) -> Vec<f32> {
    // Lower envelope of parabolas, one direction after the other.
    fn line(f: &[f32]) -> Vec<f32> {
        let mut foot = vec![0usize; f.len()];
        let mut from = vec![f32::MIN; f.len() + 1];
        let mut k = 0;
        from[1] = f32::MAX;
        for q in 1..f.len() {
            let meet = |p: usize| {
                let (a, b) = (q as f32, p as f32);
                ((f[q] + a * a) - (f[p] + b * b)) / (2.0 * (a - b))
            };
            while k > 0 && meet(foot[k]) <= from[k] {
                k -= 1;
            }
            let s = meet(foot[k]);
            if s > from[k] {
                k += 1;
                from[k] = s;
            }
            foot[k] = q;
            from[k + 1] = f32::MAX;
        }
        let mut k = 0;
        (0..f.len())
            .map(|q| {
                while from[k + 1] < q as f32 {
                    k += 1;
                }
                let away = q as f32 - foot[k] as f32;
                away * away + f[foot[k]]
            })
            .collect()
    }
    let mut out: Vec<f32> = on.iter().map(|on| if *on { 0.0 } else { 1e7 }).collect();
    for x in 0..n {
        let column: Vec<f32> = (0..n).map(|y| out[y * n + x]).collect();
        for (y, v) in line(&column).into_iter().enumerate() {
            out[y * n + x] = v;
        }
    }
    for row in out.chunks_exact_mut(n) {
        let next = line(row);
        row.copy_from_slice(&next);
    }
    out.iter().map(|v| v.sqrt()).collect()
}

/// Everything about a place in the picture, in units of the canvas. The
/// distances are below zero inside.
struct Spot {
    x: f32,
    y: f32,
    whole: f32,
    /// To the seam between the body and an arm or a foot.
    seam: f32,
    ears: f32,
    tail: f32,
    /// Which way the round surface faces; the light is at the upper left.
    normal: V,
}

struct Rabbit {
    n: usize,
    /// Canvas units per pixel.
    unit: f32,
    small: bool,
    whole: Vec<f32>,
    main: Vec<f32>,
    limbs: Vec<f32>,
    ears: Vec<f32>,
    tail: Vec<f32>,
}

impl Rabbit {
    fn new(n: usize, small: bool) -> Self {
        let unit = 1024.0 / n as f32 / ZOOM;
        let away = |name: &str| -> Vec<f32> {
            let Some(mut mask) = Mask::new(n as u32, n as u32) else {
                return vec![1e3; n * n];
            };
            mask.fill_path(&part(name), FillRule::Winding, true, view(n));
            let inside: Vec<bool> = mask.data().iter().map(|v| *v > 127).collect();
            let outside: Vec<bool> = inside.iter().map(|v| !v).collect();
            distance(&inside, n)
                .into_iter()
                .zip(distance(&outside, n))
                .map(|(out, into)| (out - into) * unit)
                .collect()
        };
        Self {
            n,
            unit,
            small,
            whole: away("whole"),
            main: away("main"),
            limbs: away("limbs"),
            ears: away("ears"),
            tail: away("tail"),
        }
    }

    fn seam(&self, k: usize) -> f32 {
        (self.main[k] - self.limbs[k]).abs()
    }

    /// Normals of a surface that is round over `round` units from its edge.
    fn relief(&self, round: f32) -> Vec<V> {
        let n = self.n;
        let height: Vec<f32> = (0..n * n)
            .map(|k| {
                let deep = (-self.whole[k]).min(self.seam(k) * 0.5).max(0.0);
                let t = (deep / round).min(1.0);
                round * (1.0 - (1.0 - t) * (1.0 - t)).sqrt()
            })
            .collect();
        let reach = (n / 70).max(1);
        let height = blur(&blur(&height, n, reach), n, reach);
        let w = (n / 200).max(2);
        (0..n * n)
            .map(|k| {
                let (i, j) = (k % n, k / n);
                if i < w || j < w || i + w >= n || j + w >= n {
                    return [0.0, 0.0, 1.0];
                }
                let run = 2.0 * w as f32 * self.unit;
                let dx = (height[k + w] - height[k - w]) / run;
                let dy = (height[k + w * n] - height[k - w * n]) / run;
                let long = (dx * dx + dy * dy + 1.0).sqrt();
                [-dx / long, -dy / long, 1.0 / long]
            })
            .collect()
    }

    /// Paints every pixel by itself: its colour and how much it covers.
    fn paint(&self, round: f32, shade: impl Fn(&Spot) -> (V, f32)) -> Option<Pixmap> {
        let n = self.n;
        let mut out = Pixmap::new(n as u32, n as u32)?;
        let normals = self.relief(round);
        for (k, pixel) in out.data_mut().chunks_exact_mut(4).enumerate() {
            let at = |v: usize, centre: f32| (v as f32 + 0.5 - n as f32 / 2.0) * self.unit + centre;
            let (colour, alpha) = shade(&Spot {
                x: at(k % n, CENTRE.0),
                y: at(k / n, CENTRE.1),
                whole: self.whole[k],
                seam: self.seam(k),
                ears: self.ears[k],
                tail: self.tail[k],
                normal: normals[k],
            });
            let alpha = alpha.clamp(0.0, 1.0);
            for (to, c) in pixel.iter_mut().zip(colour) {
                *to = (c.clamp(0.0, 1.0) * alpha * 255.0) as u8;
            }
            pixel[3] = (alpha * 255.0).ceil() as u8;
        }
        Some(out)
    }

    /// How much of a pixel lies inside, at this distance to an edge.
    fn cover(&self, away: f32) -> f32 {
        soft(away, self.unit)
    }

    /// The same distance at a place on the canvas.
    fn look_up(&self, field: &[f32], x: f32, y: f32) -> f32 {
        let at = |v: f32, centre: f32| ((v - centre) / self.unit + self.n as f32 / 2.0) as i32;
        let (i, j) = (at(x, CENTRE.0), at(y, CENTRE.1));
        let inside = 0..self.n as i32;
        if inside.contains(&i) && inside.contains(&j) {
            field[j as usize * self.n + i as usize]
        } else {
            1e3
        }
    }
}

fn soft(away: f32, wide: f32) -> f32 {
    (0.5 - away / wide).clamp(0.0, 1.0)
}

fn view(n: usize) -> Transform {
    let zoom = n as f32 / 1024.0 * ZOOM;
    Transform::from_translate(-CENTRE.0, -CENTRE.1)
        .post_scale(zoom, zoom)
        .post_translate(n as f32 / 2.0, n as f32 / 2.0)
}

fn blur(from: &[f32], n: usize, reach: usize) -> Vec<f32> {
    let pass = |from: &[f32], step: usize, lane: usize| {
        let mut out = vec![0.0; n * n];
        let reach = reach as i32;
        for a in 0..n {
            let at = |i: i32| from[a * lane + i.clamp(0, n as i32 - 1) as usize * step];
            let mut sum: f32 = (-reach..=reach).map(at).sum();
            for i in 0..n as i32 {
                out[a * lane + i as usize * step] = sum / (2 * reach + 1) as f32;
                sum += at(i + reach + 1) - at(i - reach);
            }
        }
        out
    };
    pass(&pass(from, 1, n), n, 1)
}

fn paint_of(colour: V, alpha: f32) -> Paint<'static> {
    let [r, g, b] = colour.map(|c| c.clamp(0.0, 1.0));
    let mut paint = Paint {
        anti_alias: true,
        ..Default::default()
    };
    paint.set_color(Color::from_rgba(r, g, b, alpha).unwrap_or(Color::BLACK));
    paint
}

fn round_line(width: f32) -> Stroke {
    Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    }
}

/// The rabbit in a square of `size` pixels, on nothing.
pub fn draw(look: Look, dark: bool, size: u32) -> Option<Pixmap> {
    if look == Look::Classic {
        return tile(size);
    }
    // Drawn larger and brought down, which is what keeps it smooth.
    let times = match size {
        0..=64 => 4,
        65..=160 => 3,
        _ => 2,
    };
    let large = plain(look, dark, size * times, size <= 48)?;
    let mut out = Pixmap::new(size, size)?;
    let row = large.width() as usize * 4;
    let times = times as usize;
    for (k, pixel) in out.data_mut().chunks_exact_mut(4).enumerate() {
        let (i, j) = (k % size as usize, k / size as usize);
        for (c, to) in pixel.iter_mut().enumerate() {
            let sum: usize = (0..times * times)
                .map(|s| {
                    let (x, y) = (i * times + s % times, j * times + s / times);
                    usize::from(large.data()[y * row + x * 4 + c])
                })
                .sum();
            *to = (sum / (times * times)) as u8;
        }
    }
    Some(out)
}

/// The same for a large picture that is wanted soon: drawn once, at its size.
pub fn quick(look: Look, dark: bool, size: u32) -> Option<Pixmap> {
    plain(look, dark, size, false)
}

fn plain(look: Look, dark: bool, size: u32, small: bool) -> Option<Pixmap> {
    let n = size as usize;
    let rabbit = || Rabbit::new(n, small);
    match look {
        Look::Plain => None,
        Look::Classic => tile(size),
        Look::Cinder => cinder(small, n, dark),
        Look::Porcelain => porcelain(&rabbit()),
        Look::Glass => glass(&rabbit(), dark),
        Look::Paper => paper(&rabbit(), dark),
        Look::Ink => ink(&rabbit(), dark),
        Look::Wool => wool(&rabbit(), dark),
        Look::Lacquer => lacquer(&rabbit(), dark),
    }
}

/// The Classic logo: the rabbit on an indigo tile, in light and dark alike.
fn tile(size: u32) -> Option<Pixmap> {
    svg(include_str!("../assets/logo/udm-classic.svg"), size, size)
}

/// Any drawing as pixels. `drawing` starts with its `<svg ` and has a view box.
pub fn svg(drawing: &str, width: u32, height: u32) -> Option<Pixmap> {
    let sized = drawing.replacen(
        "<svg ",
        &format!(r#"<svg width="{width}" height="{height}" "#),
        1,
    );
    let image = slint::Image::load_from_svg_data(sized.as_bytes()).ok()?;
    let pixels = image.to_rgba8_premultiplied()?;
    let size = tiny_skia::IntSize::from_wh(pixels.width(), pixels.height())?;
    Pixmap::from_vec(pixels.as_bytes().to_vec(), size)
}

/// UDM's first rabbit in the colours of a fire: warmest at the tail, ember red
/// at the tips, with a line of charcoal around it. It only stands for Cinder;
/// it is a flat badge, not a real coal.
fn cinder(small: bool, n: usize, dark: bool) -> Option<Pixmap> {
    if small {
        return little_cinder(n, dark);
    }
    let mut out = Pixmap::new(n as u32, n as u32)?;
    let view = view(n);
    let stop = |at: f32, [r, g, b]: V| Some(GradientStop::new(at, Color::from_rgba(r, g, b, 1.0)?));
    let tail = Point::from_xy(525.0, 650.0);
    let mut fur = paint_of(hex(0xff9f3f), 1.0);
    fur.shader = RadialGradient::new(
        tail,
        0.0,
        tail,
        560.0,
        vec![
            stop(0.0, hex(0xffcf73))?,
            stop(0.4, hex(0xff9f3f))?,
            stop(1.0, hex(0xdd4a17))?,
        ],
        SpreadMode::Pad,
        Transform::identity(),
    )?;
    // Charcoal would vanish on a dark window; there the line glows a little.
    let line = paint_of(if dark { hex(0x8a3d1a) } else { hex(0x33262a) }, 1.0);
    let ears = paint_of(hex(0xffd27a), 1.0);
    let cloud = paint_of(hex(0xfff3d6), 1.0);
    let mut fill = |name: &str, paint: &Paint, edge: f32| {
        let path = part(name);
        out.fill_path(&path, paint, FillRule::Winding, view, None);
        if edge > 0.0 {
            out.stroke_path(&path, paint, &round_line(edge), view, None);
        }
    };
    fill("whole", &line, 0.0);
    fill("limbs", &fur, 0.0);
    fill("main", &fur, 0.0);
    fill("ears", &ears, 0.0);
    fill("shine", &paint_of(hex(0xffe9b8), 1.0), 0.0);
    fill("rim", &line, 0.0);
    fill("tail", &cloud, 0.0);
    Some(out)
}

/// The same rabbit for the tray and the taskbar. At 16 pixels raised paws melt
/// into the body and make a star of it, so here it sits: a round body, two
/// ears that stand clear of it, and the tail.
fn little_cinder(n: usize, dark: bool) -> Option<Pixmap> {
    let mut out = Pixmap::new(n as u32, n as u32)?;
    let zoom = n as f32 / 840.0;
    let view = Transform::from_translate(-92.0, -100.0).post_scale(zoom, zoom);
    let stop = |at: f32, [r, g, b]: V| Some(GradientStop::new(at, Color::from_rgba(r, g, b, 1.0)?));
    let warm = Point::from_xy(512.0, 700.0);
    let mut fur = paint_of(hex(0xff9a35), 1.0);
    fur.shader = RadialGradient::new(
        warm,
        0.0,
        warm,
        620.0,
        vec![
            stop(0.0, hex(0xffc05a))?,
            stop(0.38, hex(0xff9a35))?,
            stop(1.0, hex(0xea5312))?,
        ],
        SpreadMode::Pad,
        Transform::identity(),
    )?;
    // Ears are lines; they start at `root`, inside the body or above it.
    let up = |root: f32| {
        let mut path = PathBuilder::new();
        path.move_to(412.0, root);
        path.line_to(364.0, 205.0);
        path.finish()
    };
    let folded = |root: f32| {
        let mut path = PathBuilder::new();
        path.move_to(604.0, root);
        path.cubic_to(600.0, 380.0, 632.0, 262.0, 706.0, 246.0);
        path.cubic_to(772.0, 234.0, 812.0, 270.0, 806.0, 330.0);
        path.finish()
    };
    let egg = |x: f32, y: f32, rx: f32, ry: f32| {
        PathBuilder::from_oval(Rect::from_ltrb(x - rx, y - ry, x + rx, y + ry)?)
    };
    let mut rabbit = |fur: &Paint, feet: &Paint, more: f32| {
        out.stroke_path(
            &up(500.0)?,
            fur,
            &round_line(128.0 + 2.0 * more),
            view,
            None,
        );
        out.stroke_path(
            &folded(500.0)?,
            fur,
            &round_line(118.0 + 2.0 * more),
            view,
            None,
        );
        for x in [382.0, 642.0] {
            let foot = egg(x, 862.0, 112.0 + more, 52.0 + more)?;
            out.fill_path(&foot, feet, FillRule::Winding, view, None);
        }
        let body = egg(512.0, 640.0, 285.0 + more, 238.0 + more)?;
        out.fill_path(&body, fur, FillRule::Winding, view, None);
        Some(())
    };
    if !dark {
        // A light ground swallows the edge without a line.
        let line = paint_of(hex(0x5a2410), 1.0);
        rabbit(&line, &line, 32.0)?;
    }
    rabbit(&fur, &paint_of(hex(0xee7420), 1.0), 0.0)?;
    let inner = paint_of(hex(0xffdc94), 1.0);
    out.stroke_path(&up(440.0)?, &inner, &round_line(44.0), view, None);
    out.stroke_path(&folded(440.0)?, &inner, &round_line(44.0), view, None);
    let tail = PathBuilder::from_circle(512.0, 712.0, 112.0)?;
    let cloud = paint_of(hex(0xfff6e0), 1.0);
    out.fill_path(&tail, &cloud, FillRule::Winding, view, None);
    Some(out)
}

/// White clay, cobalt under the glaze, and a window reflected in it.
fn porcelain(r: &Rabbit) -> Option<Pixmap> {
    let small = r.small;
    let wide = r.unit * 1.5;
    let cobalt = hex(0x1d49a8);
    let mut out = r.paint(130.0, |s| {
        let alpha = r.cover(s.whole);
        if alpha <= 0.0 {
            return (cobalt, 0.0);
        }
        let [nx, ny, nz] = s.normal;
        let lit = -0.50 * nx - 0.60 * ny + 0.62 * nz;
        let mut c = mix(hex(0x86a4d8), hex(0xf8faff), ease(-0.25, 0.72, lit));
        // The glaze runs down and is deeper at the foot.
        let pool = (s.whole / 16.0).exp() * ease(-0.3, 0.8, ny + 0.4 * nx + 0.35);
        c = mix(c, hex(0x7f9fdc), pool * 0.55);
        // The painter's hand is not even.
        let hand = 6.0 * noise(s.x / 70.0, s.y / 70.0, 4);
        let (deep, thick) = if small {
            (16.0, 13.0)
        } else {
            (12.0, 5.0 + hand)
        };
        c = mix(c, cobalt, soft((s.whole + deep).abs() - thick, wide) * 0.92);
        if s.whole < -20.0 {
            c = mix(c, cobalt, soft(s.seam * 0.5 - 4.0 - hand * 0.7, wide) * 0.9);
        }
        c = mix(
            c,
            cobalt,
            soft(s.ears - if small { 8.0 } else { 2.0 }, wide) * 0.92,
        );
        let deep = (-s.tail / 70.0).clamp(0.0, 1.0);
        let run = 0.25 * (noise(s.x / 30.0, s.y / 18.0, 8) - 0.5);
        c = mix(
            c,
            mix(cobalt, hex(0x3f74d4), deep + run),
            soft(s.tail, wide),
        );
        if !small {
            let (dx, dy) = (s.x - 425.0, s.y - 492.0);
            let shade = (-(dx * dx + dy * dy) / 9000.0).exp();
            c = mix(c, hex(0x9fb9e6), shade * 0.45);
            let (wx, wy) = (dx * 0.94 + dy * 0.34, dy * 0.94 - dx * 0.34);
            let wy = wy - wx * wx * 0.0022;
            let pane = |x: f32| soft(((wx - x).abs() - 20.0).max(wy.abs() - 26.0), 7.0);
            c = mix(c, WHITE, (pane(-23.0) + pane(23.0)).min(1.0) * 0.96);
        }
        (c, alpha)
    })?;
    if small {
        return Some(out);
    }
    // Curls in the cloud, left in the white of the clay.
    let clay = paint_of(hex(0xf4f8ff), 0.96);
    for (cx, cy, radius, way) in [
        (520.0, 662.0, 46.0, 1.0),
        (600.0, 622.0, 30.0, -1.0),
        (585.0, 706.0, 27.0, 1.0),
    ] {
        let mut curl = PathBuilder::new();
        let turns = 0.85 * PI;
        for k in 0..60 {
            let t = k as f32 / 59.0 * 4.1 * turns;
            let far: f32 = radius * (1.0 - t / (4.4 * turns));
            let angle: f32 = t * way + 2.6;
            let (x, y) = (cx + angle.cos() * far, cy + angle.sin() * far * 0.92);
            if k == 0 {
                curl.move_to(x, y);
            } else {
                curl.line_to(x, y);
            }
        }
        if let Some(curl) = curl.finish() {
            out.stroke_path(&curl, &clay, &round_line(9.0), view(r.n), None);
        }
    }
    Some(out)
}

/// A drop of tinted glass: the light gathers in its edge.
fn glass(r: &Rabbit, dark: bool) -> Option<Pixmap> {
    let small = r.small;
    let wide = r.unit * 1.5;
    r.paint(70.0, |s| {
        let alpha = r.cover(s.whole);
        if alpha <= 0.0 {
            let glow = ((-s.whole / 30.0).exp() - 0.03) * 0.25 * ease(300.0, 850.0, s.y);
            return (hex(0x4a8dff), glow);
        }
        let [nx, ny, _] = s.normal;
        let deep = -s.whole;
        let edge = (-deep / 13.0).exp();
        let across = (s.x + s.y) * 0.5 + 0.2 * (s.x - 512.0);
        let tint = mix(hex(0x2f8bff), hex(0x9a6bff), ease(250.0, 800.0, across));
        let mut c = mix(tint, hex(0x6fe0ff), 0.55 * (1.0 - ease(150.0, 560.0, s.y)));
        let mut full: f32 = match (dark, small) {
            (true, _) => 0.62,
            (false, true) => 0.86,
            (false, false) => 0.66,
        };
        if small && !dark {
            c = mix(c, hex(0x2a5fe0), 0.35);
        }
        let facing = (-0.62 * nx - 0.70 * ny).max(0.0);
        let away = (0.62 * nx + 0.70 * ny).max(0.0);
        c = mix(c, WHITE, edge * (0.35 + 1.1 * facing + 0.55 * away));
        full = (full + edge * 0.5).min(1.0);
        c = mix(
            c,
            WHITE,
            (-(deep - 30.0).abs() / 9.0).exp() * 0.30 * (facing + 0.25),
        );
        // Light splits where it leaves, at the lower right.
        let split = mix(
            hex(0xff9ad5),
            mix(hex(0xffe58a), hex(0x8affd8), ease(500.0, 760.0, s.y)),
            ease(330.0, 560.0, s.y),
        );
        c = mix(c, split, (s.whole / 24.0).exp() * away * 0.55);
        if deep > 12.0 {
            let joint = (-s.seam / 5.0).exp();
            c = mix(c, WHITE, joint * 0.65);
            full = (full + joint * 0.35).min(1.0);
        }
        let ear = soft(s.ears, wide);
        c = mix(
            c,
            mix(hex(0xff86c8), WHITE, (s.ears / 5.0).exp() * 0.6),
            ear * 0.85,
        );
        full += (0.92 - full).max(0.0) * ear;
        let tail = soft(s.tail, wide);
        if tail > 0.0 {
            let deep = (-s.tail / 70.0).clamp(0.0, 1.0);
            let pane = mix(hex(0xbfe6ff), hex(0xe8f8ff), deep);
            c = mix(c, mix(pane, WHITE, (s.tail / 9.0).exp()), tail * 0.92);
            full += (0.96 - full).max(0.0) * tail;
        } else {
            c = mix(c, hex(0x1c4fd0), (-s.tail / 16.0).exp() * 0.25);
        }
        let shine = soft((s.x * 0.86 + s.y * 0.5 - 606.0).abs() - 34.0, 30.0)
            * ease(0.0, 60.0, deep - 40.0)
            * (1.0 - ease(500.0, 700.0, s.y));
        (mix(c, WHITE, shine * 0.28), alpha * full)
    })
}

/// One sheet, folded: only straight edges, and every face takes the light its
/// own way.
fn paper(r: &Rabbit, dark: bool) -> Option<Pixmap> {
    let mut out = Pixmap::new(r.n as u32, r.n as u32)?;
    let view = view(r.n);
    let tones = if dark {
        [0xffd9a0, 0xf5a75c, 0xdc7c3a, 0xb95a28, 0xa75124].map(hex)
    } else {
        [0xf5a274, 0xe67c4c, 0xcf5a32, 0xa94022, 0x983a1f].map(hex)
    };
    let inner = hex(if dark { 0xfff3dc } else { 0xfffaf0 });
    let fallen = if dark { BLACK } else { hex(0x5a2210) };
    let mut face = |points: &[(f32, f32)], colour: V, alpha: f32, (dx, dy): (f32, f32)| {
        let mut path = PathBuilder::new();
        for (k, (x, y)) in points.iter().enumerate() {
            if k == 0 {
                path.move_to(x + dx, y + dy);
            } else {
                path.line_to(x + dx, y + dy);
            }
        }
        path.close();
        let Some(path) = path.finish() else { return };
        let paint = paint_of(colour, alpha);
        out.fill_path(&path, &paint, FillRule::Winding, view, None);
        if alpha == 1.0 {
            // No hairline between two faces.
            out.stroke_path(&path, &paint, &round_line(1.5), view, None);
        }
    };
    // Corners of each face, and how much light it gets.
    let faces: [(&[(f32, f32)], usize); 20] = [
        // Arms and feet, behind.
        (
            &[
                (330.0, 470.0),
                (232.0, 396.0),
                (186.0, 424.0),
                (206.0, 482.0),
            ],
            1,
        ),
        (&[(330.0, 470.0), (206.0, 482.0), (290.0, 560.0)], 3),
        (
            &[
                (694.0, 470.0),
                (792.0, 396.0),
                (838.0, 424.0),
                (818.0, 482.0),
            ],
            2,
        ),
        (&[(694.0, 470.0), (818.0, 482.0), (734.0, 560.0)], 3),
        (
            &[
                (330.0, 742.0),
                (268.0, 782.0),
                (278.0, 838.0),
                (390.0, 846.0),
            ],
            1,
        ),
        (&[(330.0, 742.0), (390.0, 846.0), (470.0, 800.0)], 3),
        (
            &[
                (694.0, 742.0),
                (756.0, 782.0),
                (746.0, 838.0),
                (634.0, 846.0),
            ],
            2,
        ),
        (&[(694.0, 742.0), (634.0, 846.0), (554.0, 800.0)], 3),
        // The left ear is creased along its length.
        (
            &[
                (356.0, 122.0),
                (330.0, 186.0),
                (376.0, 420.0),
                (424.0, 400.0),
            ],
            0,
        ),
        (
            &[
                (356.0, 122.0),
                (410.0, 118.0),
                (444.0, 176.0),
                (480.0, 400.0),
                (424.0, 408.0),
            ],
            2,
        ),
        // The right one is folded over.
        (
            &[
                (548.0, 398.0),
                (588.0, 232.0),
                (668.0, 160.0),
                (706.0, 236.0),
                (652.0, 420.0),
            ],
            1,
        ),
        (
            &[
                (668.0, 160.0),
                (764.0, 172.0),
                (814.0, 226.0),
                (706.0, 236.0),
            ],
            0,
        ),
        (
            &[
                (706.0, 236.0),
                (814.0, 226.0),
                (788.0, 288.0),
                (716.0, 292.0),
            ],
            3,
        ),
        // The body.
        (
            &[
                (512.0, 372.0),
                (392.0, 398.0),
                (300.0, 486.0),
                (512.0, 560.0),
            ],
            0,
        ),
        (&[(300.0, 486.0), (272.0, 620.0), (512.0, 560.0)], 1),
        (
            &[
                (272.0, 620.0),
                (318.0, 756.0),
                (430.0, 812.0),
                (512.0, 560.0),
            ],
            2,
        ),
        (
            &[
                (512.0, 372.0),
                (632.0, 398.0),
                (724.0, 486.0),
                (512.0, 560.0),
            ],
            1,
        ),
        (&[(724.0, 486.0), (752.0, 620.0), (512.0, 560.0)], 2),
        (&[(752.0, 620.0), (706.0, 756.0), (512.0, 560.0)], 3),
        (
            &[
                (706.0, 756.0),
                (594.0, 812.0),
                (430.0, 812.0),
                (512.0, 560.0),
            ],
            4,
        ),
    ];
    for (points, _) in &faces {
        for k in 1..=4 {
            face(points, fallen, 0.045, (k as f32 * 3.5, k as f32 * 5.0));
        }
    }
    for (points, tone) in &faces {
        face(points, tones[*tone], 1.0, (0.0, 0.0));
    }
    let ear = [
        (372.0, 178.0),
        (398.0, 168.0),
        (430.0, 372.0),
        (398.0, 378.0),
    ];
    face(&ear, inner, 1.0, (0.0, 0.0));
    // The tail is a small folded flower.
    let middle: (f32, f32) = (520.0, 664.0);
    let angle = |k: f32| k / 12.0 * TAU - 0.35;
    let petals: Vec<(f32, f32)> = (0..12)
        .map(|k| {
            let far = if k % 2 == 0 { 104.0 } else { 78.0 };
            let t = angle(k as f32);
            (middle.0 + t.cos() * far, middle.1 + t.sin() * far)
        })
        .collect();
    for k in 1..=5 {
        face(
            &petals,
            hex(0x5a2210),
            0.06,
            (k as f32 * 3.0, k as f32 * 4.5),
        );
    }
    let turned = hex(if dark { 0xe0a468 } else { 0xd9b99a });
    for k in 0..12 {
        let t = angle(k as f32 + 0.5);
        let light = 0.5 - 0.5 * (t.cos() * 0.5 + t.sin() * 0.8);
        let fold = if k % 2 == 0 { 0.10 } else { 0.0 };
        let shade = mix(inner, turned, 0.75 * (1.0 - light) + fold);
        face(
            &[middle, petals[k], petals[(k + 1) % 12]],
            shade,
            1.0,
            (0.0, 0.0),
        );
    }
    Some(out)
}

/// A stroke of the brush: places with their half width, how soon it runs
/// dry, and a seed for its hairs.
struct Stroked {
    points: Vec<(f32, f32, f32)>,
    dry: f32,
    seed: u32,
}

impl Stroked {
    /// Along a Bézier curve through any number of handles.
    fn curve(handles: &[(f32, f32)], width: impl Fn(f32) -> f32, dry: f32, seed: u32) -> Self {
        let points = (0..=30)
            .map(|k| {
                let t = k as f32 / 30.0;
                let mut left = handles.to_vec();
                while left.len() > 1 {
                    left = left
                        .windows(2)
                        .map(|p| {
                            let ((ax, ay), (bx, by)) = (p[0], p[1]);
                            (ax + (bx - ax) * t, ay + (by - ay) * t)
                        })
                        .collect();
                }
                (left[0].0, left[0].1, width(t))
            })
            .collect();
        Self { points, dry, seed }
    }

    /// Whether a place can be reached at all.
    fn near(&self, x: f32, y: f32) -> bool {
        self.points
            .iter()
            .step_by(6)
            .any(|p| (p.0 - x).powi(2) + (p.1 - y).powi(2) < 150.0 * 150.0)
    }

    fn at(&self, x: f32, y: f32, soft_by: f32, small: bool) -> f32 {
        let mut best = (f32::MAX, 0usize, 0.0);
        for (k, pair) in self.points.windows(2).enumerate() {
            let (a, b) = (pair[0], pair[1]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let along = ((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy + 1e-6);
            let along = along.clamp(0.0, 1.0);
            let (ex, ey) = (x - a.0 - dx * along, y - a.1 - dy * along);
            let far = ex.hypot(ey);
            let part = far / (a.2 + (b.2 - a.2) * along).max(1.0);
            if part < best.0 {
                best = (part, k, far * (dx * ey - dy * ex).signum());
            }
        }
        let (part, k, side) = best;
        if part > 1.3 {
            return 0.0;
        }
        let t = k as f32 / self.points.len() as f32;
        let edge = soft((part - 1.0) * 30.0, soft_by);
        // The hairs part as the brush runs dry.
        let hair = 0.75 * noise(side / 5.5 + 40.0, t * 7.0, self.seed)
            + 0.25 * noise(side / 2.6 + 90.0, t * 16.0, self.seed + 1);
        let dry = self.dry * if small { 0.3 } else { 1.0 } * ease(0.42, 1.0, t);
        let gone = ease(0.50, 0.62, hair + dry * 0.42 - 0.12) * ease(0.05, 0.35, dry);
        edge * (1.0 - gone)
    }
}

/// A few strokes and a seal. The body is the paper itself.
fn ink(r: &Rabbit, dark: bool) -> Option<Pixmap> {
    let small = r.small;
    let black = hex(if dark { 0xf0eee7 } else { 0x141417 });
    let red = hex(if dark { 0xe2513c } else { 0xc2311f });
    let ring = (0..=90)
        .map(|k| {
            let t = k as f32 / 90.0;
            let a = t * TAU * 0.955 - 1.15;
            let press = (34.0 + 22.0 * (t * 3.1).sin()) * (1.0 - 0.45 * t);
            let width = press * (t * 18.0).min(1.0);
            (512.0 + a.cos() * 222.0, 606.0 + a.sin() * 212.0, width)
        })
        .collect();
    let arm = |t: f32| 16.0 + 22.0 * (t * 1.9).sin();
    let foot = |t: f32| 15.0 + 22.0 * (t * 2.4).sin();
    let strokes = [
        Stroked {
            points: ring,
            dry: 1.0,
            seed: 3,
        },
        Stroked::curve(
            &[
                (430.0, 400.0),
                (392.0, 300.0),
                (350.0, 170.0),
                (384.0, 140.0),
            ],
            |t| 30.0 + 16.0 * (t * PI).sin(),
            0.35,
            5,
        ),
        Stroked::curve(
            &[
                (596.0, 396.0),
                (604.0, 200.0),
                (700.0, 176.0),
                (778.0, 226.0),
            ],
            |t| (20.0 + 30.0 * t) * (1.0 - 0.55 * ease(0.86, 1.0, t)),
            0.55,
            7,
        ),
        Stroked::curve(
            &[(292.0, 520.0), (236.0, 492.0), (200.0, 452.0)],
            arm,
            0.2,
            9,
        ),
        Stroked::curve(
            &[(732.0, 520.0), (788.0, 492.0), (824.0, 452.0)],
            arm,
            0.4,
            11,
        ),
        Stroked::curve(
            &[(410.0, 808.0), (350.0, 850.0), (290.0, 828.0)],
            foot,
            0.2,
            13,
        ),
        Stroked::curve(
            &[(614.0, 808.0), (674.0, 850.0), (734.0, 828.0)],
            foot,
            0.4,
            15,
        ),
    ];
    let soft_by = r.unit.max(3.0);
    r.paint(70.0, |s| {
        // The fibres pull the edge about.
        let pull = |seed: u32| {
            7.0 * (noise(s.x / 22.0, s.y / 22.0, seed) - 0.5)
                + 3.0 * (noise(s.x / 6.0, s.y / 6.0, seed + 1) - 0.5)
        };
        let (x, y) = (s.x + pull(31), s.y + pull(33));
        let wet = strokes
            .iter()
            .filter(|stroke| stroke.near(x, y))
            .map(|stroke| stroke.at(x, y, soft_by, small))
            .fold(0.0, f32::max)
            * 0.96;
        // A seal never takes its paste evenly.
        let edge = s.tail + 10.0 * (noise(s.x / 14.0, s.y / 14.0, 41) - 0.5);
        let bare = ease(0.70, 0.80, noise(s.x / 9.0, s.y / 9.0, 43));
        let (grow, bare) = if small {
            (14.0, 0.0)
        } else {
            (2.0, 0.8 * bare)
        };
        let seal = soft(edge - grow, soft_by) * (1.0 - bare);
        let alpha = wet + (1.0 - wet) * seal;
        (mix(black, red, seal / alpha.max(0.01)), alpha)
    })
}

/// Inlaid: cinnabar polished to a shine, ears of gold leaf, a tail of crushed
/// eggshell, and the coats showing along the ground edge.
fn lacquer(r: &Rabbit, dark: bool) -> Option<Pixmap> {
    let small = r.small;
    let wide = r.unit * 1.5;
    let gold = hex(0xe3ae4e);
    let black = hex(if dark { 0x5a2314 } else { 0x2c0f09 });
    r.paint(130.0, |s| {
        let alpha = r.cover(s.whole);
        if alpha <= 0.0 {
            return (black, 0.0);
        }
        // Thick coats are deep, thin ones glow.
        let depth =
            noise(s.x / 120.0, s.y / 120.0, 4) * 0.7 + noise(s.x / 44.0, s.y / 44.0, 5) * 0.3;
        let mut c = mix(hex(0x8d160d), hex(0xd63a22), ease(0.22, 0.78, depth));
        let [nx, ny, nz] = s.normal;
        let lit = -0.50 * nx - 0.60 * ny + 0.62 * nz;
        c = mix(c, hex(0x5c0d07), ease(0.35, -0.35, lit) * 0.6);
        if !small {
            // Dust of gold in the clear coat, thicker towards the feet.
            let (i, j) = ((s.x / 21.0).floor(), (s.y / 21.0).floor());
            let own = |seed: u32| hash(i as i32, j as i32, seed);
            if own(11) < 0.10 + 0.22 * ease(520.0, 860.0, s.y) {
                let (dx, dy) = (
                    s.x - (i + 0.3 + 0.4 * own(12)) * 21.0,
                    s.y - (j + 0.3 + 0.4 * own(13)) * 21.0,
                );
                c = mix(
                    c,
                    gold,
                    soft(dx.hypot(dy) - 2.0 - 2.4 * own(14), wide) * 0.85,
                );
            }
        }
        // Gold leaf in the ears, laid in squares.
        let square = 0.90 + 0.16 * hash((s.x / 46.0) as i32, (s.y / 46.0) as i32, 21);
        c = mix(
            c,
            gold.map(|v| (v * square).min(1.0)),
            soft(s.ears - if small { 8.0 } else { 2.0 }, wide),
        );
        // Eggshell in the tail, black lacquer in its cracks.
        let egg = if small {
            hex(0xf6ead0)
        } else {
            shell(s.x, s.y, hex(0xf4e7cb), hex(0x7a4326))
        };
        c = mix(c, egg, soft(s.tail, wide));
        // The seam between body and limbs, and the ground edge: gold in black.
        let (edge, line) = if small { (15.0, 13.0) } else { (9.0, 4.6) };
        if s.whole < -20.0 {
            c = mix(
                c,
                gold,
                soft(s.seam * 0.5 - if small { 5.0 } else { 3.2 }, wide) * 0.95,
            );
        }
        c = mix(c, gold, soft((s.tail - 2.0).abs() - line * 0.7, wide));
        c = mix(c, gold, soft((s.whole + edge).abs() - line, wide));
        c = mix(c, black, soft(-(s.whole + edge - line), wide));
        if !small {
            // One lamp in the polish: long, narrow and sharp.
            let (dx, dy) = (s.x - 408.0, s.y - 520.0);
            let (wx, wy) = (dx * 0.97 + dy * 0.24, dy * 0.97 - dx * 0.24);
            let bend = wx - wy * wy * 0.0016;
            c = mix(
                c,
                WHITE,
                soft((bend.abs() - 9.0).max(wy.abs() - 74.0), 9.0) * 0.62,
            );
        }
        (c, alpha)
    })
}

/// Pieces of eggshell with the coat below in the cracks between them.
fn shell(x: f32, y: f32, egg: V, crack: V) -> V {
    let (x, y) = (x / 34.0, y / 34.0);
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let (mut near, mut next, mut own) = (9.0f32, 9.0f32, 0.0);
    for b in j - 1..=j + 1 {
        for a in i - 1..=i + 1 {
            let dx = a as f32 + 0.1 + 0.8 * hash(a, b, 91) - x;
            let dy = b as f32 + 0.1 + 0.8 * hash(a, b, 92) - y;
            let far = dx.hypot(dy);
            if far < near {
                (next, near, own) = (near, far, hash(a, b, 93));
            } else if far < next {
                next = far;
            }
        }
    }
    let egg = egg.map(|v| (v * (0.95 + 0.08 * own)).min(1.0));
    mix(egg, crack, ease(0.17, 0.06, next - near) * 0.75)
}

/// Knitted, with a band around it and a pompom.
fn wool(r: &Rabbit, dark: bool) -> Option<Pixmap> {
    let n = r.n as u32;
    let mut out = Pixmap::new(n, n)?;
    let view = view(r.n);
    let (cw, ch) = if r.small { (74.0, 60.0) } else { (44.0, 36.0) };
    let red = hex(if dark { 0xd23a31 } else { 0xc42a23 });
    let green = hex(if dark { 0x3f9a72 } else { 0x2b7a58 });
    let cream = hex(0xfbf5e8);
    let whole = part("whole");
    let under = paint_of(mix(red, BLACK, 0.45), 1.0);
    out.fill_path(&whole, &under, FillRule::Winding, view, None);
    let mut inside = Mask::new(n, n)?;
    inside.fill_path(&whole, FillRule::Winding, true, view);
    for row in 0..(1024.0 / ch) as i32 + 2 {
        for column in 0..(1024.0 / cw) as i32 + 2 {
            let (x, y) = (column as f32 * cw + cw / 2.0, row as f32 * ch);
            let at = |field: &[f32]| r.look_up(field, x, y + ch * 0.5);
            if at(&r.whole) > cw * 0.7 {
                continue;
            }
            let body = at(&r.main) <= at(&r.limbs);
            let mut yarn = if body { red } else { mix(red, BLACK, 0.20) };
            if at(&r.ears) < 4.0 {
                yarn = cream;
            }
            if body && y > 400.0 {
                match (((y - 452.0) / ch).round() as i32, column % 2) {
                    (0, 0) | (2, 1) => yarn = cream,
                    (1, _) => yarn = green,
                    _ => {}
                }
            }
            for (colour, width, out_by, low) in [
                (mix(yarn, BLACK, 0.24), 0.50, 0.36, 0.98),
                (yarn, 0.36, 0.37, 0.84),
            ] {
                let mut stitch = PathBuilder::new();
                for side in [-1.0, 1.0] {
                    stitch.move_to(x + side * cw * out_by, y - 0.08 * ch);
                    stitch.line_to(x + side * 0.07 * cw, y + ch * low);
                }
                if let Some(stitch) = stitch.finish() {
                    let paint = paint_of(colour, 1.0);
                    out.stroke_path(
                        &stitch,
                        &paint,
                        &round_line(cw * width),
                        view,
                        Some(&inside),
                    );
                }
            }
        }
    }
    let (cx, cy, full) = (520.0, 664.0, 98.0);
    if let Some(shadow) = PathBuilder::from_circle(cx + 6.0, cy + 12.0, 104.0) {
        let dim = paint_of([0.2, 0.0, 0.0], 0.35);
        out.fill_path(&shadow, &dim, FillRule::Winding, view, Some(&inside));
    }
    for ring in 0..9 {
        let far = full - ring as f32 * 11.0;
        let count = (far * 0.62) as i32 + 3;
        for k in 0..count {
            let own = |seed: u32| hash(k, ring, seed);
            let t = k as f32 / count as f32 * TAU + ring as f32 * 0.7 + 0.3 * own(5);
            let end = far * (0.93 + 0.14 * own(6));
            let from = (end - 34.0).max(0.0);
            let light = 0.62 - 0.5 * (t.cos() * 0.55 + t.sin() * 0.8) * (far / full);
            let light = light + 0.25 * (own(7) - 0.5) + 0.25 * (1.0 - far / full);
            let mut thread = PathBuilder::new();
            thread.move_to(cx + t.cos() * from, cy + t.sin() * from);
            thread.line_to(cx + t.cos() * end, cy + t.sin() * end);
            if let Some(thread) = thread.finish() {
                let paint = paint_of(mix(hex(0xbfb8a8), WHITE, light), 1.0);
                out.stroke_path(&thread, &paint, &round_line(11.0), view, None);
            }
        }
    }
    Some(out)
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
    fn every_material_makes_the_same_rabbit() {
        for look in LOOKS {
            for dark in [false, true] {
                for size in [16, 28, 56, 200] {
                    let p = draw(look, dark, size).unwrap();
                    let alpha = |x: f32, y: f32| {
                        let at = |v: f32, c: f32| ((v - c) / 1024.0 * ZOOM + 0.5) * size as f32;
                        let (i, j) = (at(x, CENTRE.0) as u32, at(y, CENTRE.1) as u32);
                        p.pixel(i, j).unwrap().alpha()
                    };
                    let what = format!("{look:?} dark={dark} {size}");
                    assert!(alpha(520.0, 664.0) > 120, "{what}: no tail");
                    assert!(alpha(395.0, 250.0) > 90, "{what}: no left ear");
                    assert!(alpha(640.0, 230.0) > 90, "{what}: no right ear");
                    assert!(alpha(520.0, 200.0) < 90, "{what}: no gap between them");
                    assert_eq!(p.pixel(0, 0).unwrap().alpha(), 0, "{what}: a full corner");
                }
            }
        }
    }

    #[test]
    fn the_outline_has_all_its_parts() {
        for name in ["whole", "main", "limbs", "ears", "tail", "rim", "shine"] {
            let bounds = part(name).bounds();
            assert!(bounds.width() > 100.0 && bounds.height() > 100.0, "{name}");
        }
    }
}
