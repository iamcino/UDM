//! Draws the speed landscape and the progress bars, each in the material of
//! the theme. A picture depends only on its `Scene`, so any moment can be
//! drawn by itself.
//!
//! Lengths are logical pixels; one transform takes them to the screen. The
//! light always comes from the upper left.

use std::f32::consts::{PI, TAU};

use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Mask, Paint, Path,
    PathBuilder, Pixmap, PixmapPaint, Point, RadialGradient, Rect, Shader, SpreadMode, Stroke,
    Transform,
};

use crate::{ember, glyphs::Look, noel, props, tet};

type Rgb = [u8; 3];

pub struct Scene<'a> {
    /// Pixels, and pixels per logical pixel.
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub look: Look,
    pub dark: bool,
    pub accent: Rgb,
    /// Upper edge of each band for each pixel column, the lowest band first.
    pub tops: &'a [Vec<f32>],
    /// Things of the season that stand on the crest.
    pub props: Vec<props::Stands>,
    /// Colour number of each band.
    pub slots: Vec<usize>,
    /// How much the pointer picks a band out, 0 to 1.
    pub hot: Vec<f32>,
    /// 0 when a file has just finished, 1 when that is over or never was.
    pub finished: Vec<f32>,
    /// Where the pointer is or was, and how much of it is left. In pixels.
    pub lamp: (f32, f32, f32),
    /// How much the pointer stirs, 0 to 1, and a clock for the swell it makes.
    pub stir: f32,
    pub time: f32,
    /// Presses: place in pixels, band and age in seconds.
    pub hits: Vec<(f32, f32, usize, f32)>,
}

/// Seconds after which nothing of a press is left. Glaze and wool take their
/// time, ink dries slowest.
pub fn hit_life(look: Look) -> f32 {
    match look {
        Look::Plain => 1.0,
        Look::Ember => 1.6,
        Look::Porcelain => 1.6,
        Look::Glass | Look::Paper => 0.6,
        Look::Ink => 2.4,
        Look::Wool => 1.7,
        Look::Lacquer => 1.8,
    }
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}

const fn hex(v: u32) -> Rgb {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

const WHITE: Rgb = [255; 3];
const BLACK: Rgb = [0; 3];

/// Five colours in the order bands get them; the last is for all other files.
fn shades(look: Look, dark: bool) -> [Rgb; 5] {
    let set: [u32; 5] = match (look, dark) {
        (Look::Porcelain, false) => [0x2a58bd, 0x8eaee8, 0xdbe7fb, 0x5b84d4, 0xeaf1fd],
        (Look::Porcelain, true) => [0x2a55b8, 0x142d6b, 0x101f49, 0x1f4391, 0x0c1838],
        (Look::Glass, false) => [0x1f6bff, 0x19b9f0, 0x8f86ff, 0x27c7b4, 0x9fb4d8],
        (Look::Glass, true) => [0x1f6dff, 0x18c0ff, 0x9a7bff, 0x2fd6b8, 0x8fa6cc],
        (Look::Paper, false) => [0xcd5430, 0xe88c5c, 0xf6c498, 0xdb7046, 0xfadbba],
        (Look::Paper, true) => [0xc46832, 0x8c4826, 0x582f1e, 0xa8582c, 0x42261a],
        (Look::Wool, false) => [0xc92a24, 0x2f7d5c, 0xe0b252, 0x7c9cab, 0xd8cdb8],
        (Look::Wool, true) => [0xc8322b, 0x3c8a68, 0xd9ab4f, 0x5f8494, 0xcfc6b2],
        (Look::Plain | Look::Ember | Look::Ink | Look::Lacquer, _) => [0; 5],
    };
    set.map(hex)
}

/// How dark the ink of each band is.
fn wash(slot: usize, dark: bool) -> f32 {
    let steps = if dark {
        [0.62, 0.36, 0.20, 0.48, 0.12]
    } else {
        [0.86, 0.46, 0.24, 0.64, 0.14]
    };
    steps[slot.min(4)]
}

fn ink(dark: bool) -> (Rgb, Rgb) {
    if dark {
        (hex(0xecebe4), hex(0x1a1a1d))
    } else {
        (hex(0x16161a), hex(0xf5f3ee))
    }
}

/// Colour of a band. The list repeats it in front of the file.
pub fn colour(slot: usize, look: Look, dark: bool, accent: Rgb) -> Rgb {
    let slot = slot.min(4);
    match look {
        Look::Plain => {
            // Shades of the accent. Neighbours differ enough to be told apart.
            let paper = if dark { [32, 32, 34] } else { WHITE };
            let steps = if dark {
                [0.14, 0.50, 0.70, 0.36, 0.80]
            } else {
                [0.0, 0.46, 0.72, 0.26, 0.84]
            };
            mix(accent, paper, steps[slot])
        }
        Look::Ember => ember::colour(slot, dark, accent),
        Look::Lacquer => tet::Stuff::of_slot(slot).colour(dark),
        Look::Ink => {
            let (ink, paper) = ink(dark);
            mix(paper, ink, wash(slot, dark))
        }
        _ => shades(look, dark)[slot],
    }
}

/// The same numbers every time for one seed, so nothing jumps between two
/// pictures.
struct Dice(u32);

impl Dice {
    fn roll(&mut self) -> f32 {
        self.0 = (u64::from(self.0) * 16_807 % 2_147_483_647) as u32;
        self.0 as f32 / 2_147_483_647.0
    }
}

fn rgba([r, g, b]: Rgb, alpha: f32) -> Color {
    Color::from_rgba8(r, g, b, (alpha.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn plain_paint(colour: Color) -> Paint<'static> {
    shader_paint(Shader::SolidColor(colour))
}

fn shader_paint(shader: Shader<'static>) -> Paint<'static> {
    Paint {
        shader,
        anti_alias: true,
        ..Default::default()
    }
}

fn stops(list: &[(f32, Color)]) -> Vec<GradientStop> {
    list.iter()
        .map(|(at, colour)| GradientStop::new(*at, *colour))
        .collect()
}

fn along(from: (f32, f32), to: (f32, f32), list: &[(f32, Color)]) -> Paint<'static> {
    let still = Transform::identity();
    LinearGradient::new(
        Point::from_xy(from.0, from.1),
        Point::from_xy(to.0, to.1),
        stops(list),
        SpreadMode::Pad,
        still,
    )
    .map_or_else(|| plain_paint(list[0].1), shader_paint)
}

fn around(x: f32, y: f32, radius: f32, list: &[(f32, Color)]) -> Paint<'static> {
    let at = Point::from_xy(x, y);
    let still = Transform::identity();
    RadialGradient::new(
        at,
        0.0,
        at,
        radius.max(0.1),
        stops(list),
        SpreadMode::Pad,
        still,
    )
    .map_or_else(|| plain_paint(list[0].1), shader_paint)
}

/// A line through the points of `f` from `a` to `b`.
fn line(a: f32, b: f32, step: f32, f: impl Fn(f32) -> f32) -> Option<Path> {
    let mut path = PathBuilder::new();
    let mut x = a;
    path.move_to(x, f(x));
    while x < b {
        x = (x + step).min(b);
        path.line_to(x, f(x));
    }
    path.finish()
}

fn polygon(points: &[(f32, f32)]) -> Option<Path> {
    let mut path = PathBuilder::new();
    path.move_to(points[0].0, points[0].1);
    for (x, y) in &points[1..] {
        path.line_to(*x, *y);
    }
    path.close();
    path.finish()
}

/// The picture under work, in logical pixels.
struct Sheet<'a> {
    pixmap: &'a mut Pixmap,
    scene: &'a Scene<'a>,
    w: f32,
    h: f32,
    lamp: (f32, f32, f32),
    hits: Vec<(f32, f32, usize, f32)>,
}

impl Sheet<'_> {
    fn view(&self) -> Transform {
        Transform::from_scale(self.scene.scale, self.scene.scale)
    }

    fn top(&self, band: usize, x: f32) -> f32 {
        let top = &self.scene.tops[band];
        let column = (x * self.scene.scale).round().max(0.0) as usize;
        top[column.min(top.len() - 1)] / self.scene.scale
    }

    /// Height of a band at one place.
    fn thick(&self, band: usize, x: f32) -> f32 {
        let floor = if band == 0 {
            self.h
        } else {
            self.top(band - 1, x)
        };
        floor - self.top(band, x)
    }

    fn thin(&self, band: usize) -> bool {
        self.thick(band, self.w) < 1.0 && self.thick(band, self.w / 2.0) < 1.0
    }

    /// The band as a shape: under its own edge, down to the bottom. Lower
    /// bands are painted over it, so no seam shows between two of them.
    fn area(&self, band: usize) -> Option<Path> {
        let mut path = PathBuilder::new();
        path.move_to(0.0, self.h + 2.0);
        let mut x = 0.0;
        while x < self.w {
            path.line_to(x, self.top(band, x));
            x += 2.0;
        }
        path.line_to(self.w, self.top(band, self.w));
        path.line_to(self.w, self.h + 2.0);
        path.close();
        path.finish()
    }

    fn edge(&self, band: usize, off: f32, a: f32, b: f32) -> Option<Path> {
        let (a, b) = (a.max(0.0), b.min(self.w));
        (a < b).then(|| line(a, b, 2.0, |x| self.top(band, x) + off))?
    }

    fn mask(&self, path: &Path) -> Option<Mask> {
        let mut mask = Mask::new(self.scene.width, self.scene.height)?;
        mask.fill_path(path, FillRule::Winding, true, self.view());
        Some(mask)
    }

    fn fill(&mut self, path: Option<Path>, paint: &Paint, inside: Option<&Mask>) {
        if let Some(path) = path {
            let view = self.view();
            self.pixmap
                .fill_path(&path, paint, FillRule::Winding, view, inside);
        }
    }

    fn wash_over(&mut self, paint: &Paint, (a, b): (f32, f32), inside: Option<&Mask>) {
        let (a, b) = (a.max(0.0), b.min(self.w));
        if let Some(rect) = Rect::from_xywh(a, 0.0, b - a, self.h) {
            let view = self.view();
            self.pixmap.fill_rect(rect, paint, view, inside);
        }
    }

    fn stroke(&mut self, path: Option<Path>, paint: &Paint, width: f32, inside: Option<&Mask>) {
        if let Some(path) = path {
            let stroke = Stroke {
                width,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            };
            let view = self.view();
            self.pixmap.stroke_path(&path, paint, &stroke, view, inside);
        }
    }

    fn hits_on(&self, band: usize) -> Vec<(f32, f32, f32)> {
        self.hits
            .iter()
            .filter(|hit| hit.2 == band)
            .map(|hit| (hit.0, hit.1, hit.3))
            .collect()
    }
}

pub fn draw(scene: &Scene) -> Option<Pixmap> {
    let mut pixmap = Pixmap::new(scene.width, scene.height)?;
    let logical = |v: f32| v / scene.scale;
    let mut sheet = Sheet {
        pixmap: &mut pixmap,
        w: logical(scene.width as f32),
        h: logical(scene.height as f32),
        lamp: (logical(scene.lamp.0), logical(scene.lamp.1), scene.lamp.2),
        hits: scene
            .hits
            .iter()
            .map(|h| (logical(h.0), logical(h.1), h.2, h.3))
            .collect(),
        scene,
    };
    if scene.look == Look::Wool {
        // Stitches of all bands stand on one grid.
        wool(&mut sheet);
        return Some(pixmap);
    }
    if scene.look == Look::Lacquer {
        things(&mut sheet);
    }
    let any = scene.hot.iter().copied().fold(0.0, f32::max);
    for band in (0..scene.tops.len()).rev() {
        // How far the other bands step back.
        let back = any * (1.0 - scene.hot[band]);
        match scene.look {
            Look::Ember => coals(&mut sheet, band, back),
            Look::Porcelain => porcelain(&mut sheet, band),
            Look::Glass => glass(&mut sheet, band, back),
            Look::Paper => paper(&mut sheet, band),
            Look::Ink => ink_wash(&mut sheet, band, back),
            Look::Lacquer => lacquer(&mut sheet, band, back),
            Look::Plain | Look::Wool => plain(&mut sheet, band, back),
        }
    }
    if scene.look == Look::Lacquer {
        polish(&mut sheet);
    }
    Some(pixmap)
}

fn plain(s: &mut Sheet, band: usize, back: f32) {
    let scene = s.scene;
    let Some(shape) = s.area(band) else { return };
    // The band under the pointer keeps its colour, the others step back.
    let own = colour(scene.slots[band], scene.look, scene.dark, scene.accent);
    let ground = if scene.dark { [32, 32, 34] } else { WHITE };
    let shade = mix(own, ground, 0.5 * back);
    s.fill(Some(shape.clone()), &plain_paint(rgba(shade, 1.0)), None);

    let (finished, hits) = (scene.finished[band], s.hits_on(band));
    if finished >= 1.0 && hits.is_empty() {
        return;
    }
    let inside = s.mask(&shape);
    for (x, y, age) in hits {
        let t = age / hit_life(Look::Plain);
        let ring = PathBuilder::from_circle(x, y, 12.0 + 150.0 * t.sqrt());
        let paint = plain_paint(rgba(WHITE, 0.34 * (1.0 - t)));
        s.fill(ring, &paint, inside.as_ref());
    }
    if finished < 1.0 {
        // Light fills the band from the left, then goes out.
        let reach = (s.w * (finished * 2.0).min(1.0)).max(1.0);
        let light = Rect::from_xywh(0.0, 0.0, reach, s.h).map(PathBuilder::from_rect);
        let paint = plain_paint(rgba(WHITE, 0.55 * (1.0 - finished)));
        s.fill(light, &paint, inside.as_ref());
    }
}

/// Coals under a breath: they glow up around the pointer, and a press breaks
/// the crust and throws sparks.
fn coals(s: &mut Sheet, band: usize, back: f32) {
    let scene = s.scene;
    if s.thin(band) && s.hits_on(band).is_empty() {
        return;
    }
    let life = hit_life(Look::Ember);
    let hits: Vec<_> = (scene.hits.iter())
        .filter(|hit| hit.2 == band)
        .map(|hit| (hit.0, hit.1, (hit.3 / life).min(1.0)))
        .collect();
    ember::band(
        s.pixmap,
        &ember::Band {
            top: &scene.tops[band],
            front: band.checked_sub(1).map(|front| &scene.tops[front][..]),
            scale: scene.scale,
            dark: scene.dark,
            accent: scene.accent,
            slot: scene.slots[band],
            hot: scene.hot[band],
            back,
            finished: scene.finished[band],
            lamp: scene.lamp,
            flicker: scene.time * scene.stir,
            hits,
        },
    );
    // Sparks fly in front of everything.
    if band == 0 {
        for (x, y, _, age) in s.hits.clone() {
            for spark in ember::sparks(x, y, age) {
                let shade = ember::flame(scene.accent, spark.heat);
                let dot = PathBuilder::from_circle(spark.x, spark.y, spark.size);
                s.fill(dot, &plain_paint(rgba(shade, spark.strength)), None);
            }
        }
    }
}

/// Waves painted in cobalt under a hard glaze. The pointer pushes a swell, a
/// press throws rings and foam.
fn porcelain(s: &mut Sheet, band: usize) {
    let scene = s.scene;
    let (slot, dark, hot) = (scene.slots[band].min(4), scene.dark, scene.hot[band]);
    let body = shades(Look::Porcelain, dark)[slot];
    let foot = mix(body, hex(0x17408f), if dark { 0.0 } else { 0.35 });
    let brush = if dark {
        [0xa9c6ff, 0x7c9fe6, 0x6a8bd0, 0x9bbcf8, 0x57739f]
    } else {
        [0xe9f1ff, 0x1f4aa8, 0x5f86d3, 0xeaf1ff, 0x9db5e2]
    };
    let brush = hex(brush[slot]);
    let Some(shape) = s.area(band) else { return };
    // The glaze pools at the foot and is deeper there.
    let glaze = along(
        (0.0, s.h * 0.2),
        (0.0, s.h),
        &[(0.0, rgba(body, 1.0)), (1.0, rgba(foot, 1.0))],
    );
    s.fill(Some(shape.clone()), &glaze, None);
    if s.thin(band) {
        return;
    }
    let inside = s.mask(&shape);
    let inside = inside.as_ref();

    let (lamp, hits, time, stir) = (s.lamp, s.hits.clone(), scene.time, scene.stir);
    let swell = move |x: f32, y: f32| {
        let mut v = 0.0;
        let d = (x - lamp.0).hypot((y - lamp.1) * 1.6);
        if d < 150.0 && stir > 0.0 {
            v += (d * 0.085 - time * 7.0).sin() * 5.0 * (-d / 62.0).exp() * lamp.2 * stir;
        }
        for (hx, hy, _, age) in &hits {
            let k = (x - hx).hypot((y - hy) * 1.6) - age * 170.0;
            if k.abs() < 46.0 {
                v += (k * 0.14).sin() * 8.0 * (-age * 2.0).exp() * (-k * k / 700.0).exp();
            }
        }
        v
    };
    let mut dice = Dice(41 + slot as u32 * 9);
    let (mut row, mut deep) = (0, 7.0);
    while deep < s.h {
        let fade = (1.0 - deep / 95.0).max(0.1) * if dark { 0.8 } else { 0.75 };
        let paint = plain_paint(rgba(brush, fade * (0.75 + 0.5 * hot)));
        let mut x = -dice.roll() * 60.0;
        while x < s.w {
            let long = 60.0 + dice.roll() * 150.0;
            // One stroke of the brush: thin, full, thin.
            for (part, width) in [(0.0, 0.85), (1.0, 1.75), (2.0, 0.85)] {
                let a = (x + long * part / 3.0).max(0.0);
                let b = (x + long * (part + 1.0) / 3.0).min(s.w);
                if a >= b || covered(s, band, a, b, deep) {
                    continue;
                }
                let wave = line(a, b, 6.0, |u| {
                    let y = s.top(band, u)
                        + deep
                        + (u * 0.035 + row as f32 * 1.3 + slot as f32).sin() * 2.2;
                    y + swell(u, y)
                });
                s.stroke(wave, &paint, width, inside);
            }
            x += long + 10.0 + dice.roll() * 26.0;
        }
        row += 1;
        deep += 6.0 + row as f32 * 1.5;
    }

    // A small window reflected in the glaze, riding the crest under the
    // pointer.
    if hot > 0.02 {
        let x = lamp.0.clamp(20.0, (s.w - 20.0).max(20.0));
        let y = s.top(band, x) + 9.0;
        let paint = plain_paint(rgba(WHITE, 0.85 * hot * lamp.2));
        for pane in [0.0, 11.0] {
            let pane = Rect::from_xywh(x - 17.0 + pane, y, 9.0, 6.5).map(PathBuilder::from_rect);
            s.fill(pane, &paint, inside);
        }
    }
    let finished = scene.finished[band];
    if finished < 1.0 {
        let x = finished * (s.w + 260.0) - 160.0;
        let shine = along(
            (x, 0.0),
            (x + 160.0, 40.0),
            &[
                (0.0, rgba(WHITE, 0.0)),
                (0.5, rgba(WHITE, 0.8)),
                (0.52, rgba(WHITE, 0.33)),
                (1.0, rgba(WHITE, 0.0)),
            ],
        );
        s.wash_over(&shine, (x, x + 180.0), inside);
    }

    let (rim, outline) = if dark {
        (hex(0xe3edff), hex(0x7fa3f0))
    } else {
        (WHITE, hex(0x1b469f))
    };
    let edge = s.edge(band, 0.6, 0.0, s.w);
    s.stroke(edge, &plain_paint(rgba(rim, 1.0)), 2.4, None);
    let edge = s.edge(band, -0.8, 0.0, s.w);
    s.stroke(edge, &plain_paint(rgba(outline, 1.0)), 1.1, None);

    // Foam curls on the crests, and from under a press.
    let foam = if band == 0 || dark {
        WHITE
    } else {
        hex(0x1b469f)
    };
    let mut last = -200.0;
    let mut x = 30.0;
    while x < s.w - 40.0 {
        let y = s.top(band, x);
        if x - last > 150.0
            && s.thick(band, x) > 16.0
            && y <= s.top(band, x - 26.0) + 0.01
            && y <= s.top(band, x + 26.0) + 0.01
        {
            last = x;
            for (off, r) in [(0.0, 9.0), (15.0, 6.4), (26.0, 4.4)] {
                let y = s.top(band, x + off) + r + 3.0;
                curl(s, x + off, y, r, foam, 0.95);
            }
        }
        x += 4.0;
    }
    for (x, y, age) in s.hits_on(band) {
        if age < 0.9 {
            for k in -2i32..=2 {
                let k = k as f32;
                let up = ((age / 0.7).min(1.0) * PI).sin() * (26.0 - k.abs() * 7.0);
                let x = x + k * 17.0 * (age * 4.0).min(1.0);
                curl(s, x, y - up, 7.0 - k.abs(), foam, 1.0 - age / 0.9);
            }
        }
    }
}

/// Whatever is `deep` under the edge of a band is covered by the next one.
fn covered(s: &Sheet, band: usize, a: f32, b: f32, deep: f32) -> bool {
    [a, b].iter().all(|x| deep > s.thick(band, *x) + 14.0)
}

fn curl(s: &mut Sheet, x: f32, y: f32, radius: f32, colour: Rgb, alpha: f32) {
    let mut path = PathBuilder::new();
    let mut t = 0.0;
    while t <= 1.6 * PI {
        let r = radius * (1.0 - t / (2.1 * PI));
        let at = (x - (t + 0.2).cos() * r, y - (t + 0.2).sin() * r);
        if t == 0.0 {
            path.move_to(at.0, at.1);
        } else {
            path.line_to(at.0, at.1);
        }
        t += 0.18;
    }
    s.stroke(path.finish(), &plain_paint(rgba(colour, alpha)), 1.6, None);
}

/// An almost empty face: the light is in the cut edge and follows the lamp in
/// the hand.
fn glass(s: &mut Sheet, band: usize, back: f32) {
    let scene = s.scene;
    let (dark, hot) = (scene.dark, scene.hot[band]);
    let own = shades(Look::Glass, dark)[scene.slots[band].min(4)];
    let Some(shape) = s.area(band) else { return };
    let keep = 1.0 - 0.35 * back;
    let (full, faint) = if dark { (0.78, 0.33) } else { (0.75, 0.28) };
    let face = along(
        (0.0, s.h * 0.15),
        (s.w * 0.3, s.h),
        &[
            (0.0, rgba(own, full * keep)),
            (1.0, rgba(own, faint * keep)),
        ],
    );
    s.fill(Some(shape.clone()), &face, None);
    if s.thin(band) {
        return;
    }
    let inside = s.mask(&shape);
    let inside = inside.as_ref();
    let (x, y, on) = s.lamp;
    let inner = s.edge(band, 4.0, 0.0, s.w);
    let paint = plain_paint(rgba(WHITE, if dark { 0.13 } else { 0.4 }));
    s.stroke(inner, &paint, 9.0, inside);
    if on > 0.01 {
        let light = around(
            x,
            y,
            190.0,
            &[
                (0.0, rgba(WHITE, if dark { 0.34 } else { 0.5 } * on)),
                (1.0, rgba(WHITE, 0.0)),
            ],
        );
        s.wash_over(&light, (x - 190.0, x + 190.0), inside);
    }
    for (x, y, _, age) in s.hits.clone() {
        let t = age / 0.55;
        if t < 1.0 {
            let radius = 30.0 + t * 420.0;
            let ring = around(
                x,
                y,
                radius,
                &[
                    (((radius - 70.0) / radius).max(0.0), rgba(WHITE, 0.0)),
                    ((radius - 21.0) / radius, rgba(WHITE, 0.75 * (1.0 - t))),
                    (1.0, rgba(WHITE, 0.0)),
                ],
            );
            s.wash_over(&ring, (x - radius, x + radius), inside);
        }
    }
    // The cut edge splits light, there and nowhere else.
    let rest = s.w * 0.72;
    let at = rest + (x - rest) * on;
    let split = along(
        (at - 230.0, 0.0),
        (at + 230.0, 0.0),
        &[
            (0.0, rgba(hex(0xff9ad5), 0.0)),
            (0.3, rgba(hex(0xff9ad5), 0.75)),
            (0.5, rgba(hex(0xffe58a), 0.75)),
            (0.7, rgba(hex(0x8affd8), 0.75)),
            (1.0, rgba(hex(0x8affd8), 0.0)),
        ],
    );
    let edge = s.edge(band, 3.2, 0.0, s.w);
    s.stroke(edge, &split, 3.5, inside);

    let edge = s.edge(band, 0.7, 0.0, s.w);
    let rim = if dark { hex(0xe8fbff) } else { WHITE };
    s.stroke(edge, &plain_paint(rgba(rim, 1.0)), 1.3, None);
    if on > 0.01 {
        let glow = rgba(WHITE, on * (0.35 + 0.65 * hot));
        let none = rgba(WHITE, 0.0);
        let lit = along(
            (x - 150.0, 0.0),
            (x + 150.0, 0.0),
            &[(0.0, none), (0.5, glow), (1.0, none)],
        );
        let edge = s.edge(band, 0.5, x - 150.0, x + 150.0);
        s.stroke(edge, &lit, 3.0, None);
    }
    let finished = scene.finished[band];
    if finished < 1.0 {
        let x = finished * (s.w + 300.0) - 150.0;
        let none = rgba(WHITE, 0.0);
        let spark = along(
            (x - 150.0, 0.0),
            (x + 30.0, 0.0),
            &[(0.0, none), (0.9, rgba(WHITE, 1.0)), (1.0, none)],
        );
        let edge = s.edge(band, 0.0, x - 150.0, x + 30.0);
        s.stroke(edge, &spark, 5.0, None);
    }
    let edge = s.edge(band, -0.3, 0.0, s.w);
    s.stroke(edge, &plain_paint(rgba(own, 0.8)), 0.7, None);
}

/// One folded sheet for each file. It lifts under the hand, dents under a
/// press, and folds up when the file is done.
fn paper(s: &mut Sheet, band: usize) {
    let scene = s.scene;
    let (slot, dark, hot) = (scene.slots[band].min(4), scene.dark, scene.hot[band]);
    let own = shades(Look::Paper, dark)[slot];
    let mut dice = Dice(31 + slot as u32 * 17);
    let step = 30.0 + slot as f32 * 4.0;
    let count = (s.w / step).ceil() as usize + 2;
    let hits = s.hits_on(band);
    let rows: Vec<Vec<(f32, f32, f32)>> = (0..7)
        .map(|k| {
            (0..count)
                .map(|j| {
                    let shift = if k % 2 == 1 { 0.5 } else { 0.0 };
                    let mut x = (j as f32 - shift) * step;
                    if k > 0 {
                        x += (dice.roll() - 0.5) * step * 0.5;
                    }
                    let column = x.clamp(0.0, s.w);
                    // Nothing lifts where the file had no speed.
                    let top =
                        s.top(band, column) - 5.0 * hot * (s.thick(band, column) / 14.0).min(1.0);
                    let mut y = top;
                    if k > 0 {
                        let down = (k as f32 / 6.0).powf(1.1);
                        y += (s.h - top + 30.0) * down + (dice.roll() - 0.5) * 12.0;
                    }
                    let reach = (x - s.lamp.0).powi(2) + (y - s.lamp.1).powi(2);
                    let mut z = (-reach / 12_100.0).exp() * s.lamp.2 * hot * 30.0;
                    for (hx, hy, age) in &hits {
                        if *age < 0.5 {
                            let reach = (x - hx).powi(2) + (y - hy).powi(2);
                            z -= 26.0 * (-reach / 5200.0).exp() * (PI * age / 0.5).sin();
                        }
                    }
                    (x, y, z)
                })
                .collect()
        })
        .collect();

    // The shadow falls on the sheet behind and opens when this one lifts.
    let silhouette = |dx: f32, dy: f32| {
        let mut points = vec![(-9.0 + dx, s.h + 60.0)];
        points.extend(rows[0].iter().map(|p| {
            let sheet = (s.thick(band, p.0.clamp(0.0, s.w)) / 14.0).min(1.0);
            (p.0 + dx * sheet, p.1.min(s.h + 60.0) + dy * sheet)
        }));
        points.push((s.w + 90.0, s.h + 60.0));
        polygon(&points)
    };
    let shadow = if dark {
        plain_paint(rgba(BLACK, 0.13))
    } else {
        plain_paint(rgba(hex(0x5a2210), 0.05))
    };
    let lift = 1.5 * (1.0 + 1.2 * hot);
    let shadows: Vec<_> = (1..=5)
        .rev()
        .map(|k| silhouette(k as f32 * lift, -(k as f32) * lift))
        .collect();
    let body = silhouette(0.0, 0.0);
    for path in shadows {
        s.fill(path, &shadow, None);
    }
    s.fill(body, &plain_paint(rgba(own, 1.0)), None);

    // Every facet is as bright as it faces the light.
    let crease = if dark {
        plain_paint(rgba(hex(0xffd9a8), 0.12))
    } else {
        plain_paint(rgba(hex(0xfff3e5), 0.19))
    };
    let mut creases = PathBuilder::new();
    let mut facet = |a: (f32, f32, f32), b: (f32, f32, f32), c: (f32, f32, f32)| {
        let grain = dice.roll();
        // The sheet in front covers what is lower.
        let deep = |p: (f32, f32, f32)| p.1 - s.top(band, p.0.clamp(0.0, s.w));
        if covered(
            s,
            band,
            a.0.clamp(0.0, s.w),
            c.0.clamp(0.0, s.w),
            deep(a).min(deep(b)).min(deep(c)) - 10.0,
        ) {
            return;
        }
        let slope = (b.1 - a.1) * 0.9 + (c.1 - a.1) * 0.5;
        let bent = ((b.2 - a.2) * 1.1 + (c.2 - a.2) * 1.3) / 16.0;
        let light = (-slope / 38.0 + (grain - 0.5) * 0.55 - bent * 1.5).clamp(-1.5, 1.5);
        let gain = 1.0 + light * if dark { 0.26 } else { 0.16 } + 0.05 * hot;
        let shade = own.map(|v| (v as f32 * gain).min(255.0) as u8);
        let corners = [a, b, c].map(|p| (p.0, p.1 - p.2 * 0.35));
        creases.move_to(corners[2].0, corners[2].1);
        creases.line_to(corners[0].0, corners[0].1);
        creases.line_to(corners[1].0, corners[1].1);
        triangle(
            s.pixmap,
            corners.map(|(x, y)| (x * scene.scale, y * scene.scale)),
            shade,
        );
    };
    for k in 0..6 {
        let (a, b) = (&rows[k], &rows[k + 1]);
        for j in 0..count - 1 {
            if k % 2 == 1 {
                facet(a[j], a[j + 1], b[j]);
                facet(a[j + 1], b[j], b[j + 1]);
            } else {
                facet(a[j], a[j + 1], b[j + 1]);
                facet(a[j], b[j], b[j + 1]);
            }
        }
    }
    // A hair is the thinnest line there is, and the quickest to draw.
    let hair = 1.0 / scene.scale;
    s.stroke(creases.finish(), &crease, hair, None);
    let t = scene.finished[band];
    if t < 1.0 {
        let x = s.w * 0.8;
        let at = (x + t * 150.0 - 40.0, s.top(band, x) - t * t * 190.0 - 6.0);
        let size = (t / 0.3).min(1.0) * 38.0;
        let sheet = if dark { hex(0xecb474) } else { hex(0xd6c4b0) };
        crane(
            s,
            at,
            size,
            t,
            sheet,
            1.0 - ((t - 0.8) / 0.2).clamp(0.0, 1.0),
        );
    }
}

/// One flat facet, in pixels. The creases drawn over its sides hide the steps.
fn triangle(pixmap: &mut Pixmap, corners: [(f32, f32); 3], [r, g, b]: Rgb) {
    let (w, h) = (pixmap.width() as usize, pixmap.height() as usize);
    let ys = corners.map(|p| p.1);
    let low = ys.iter().copied().fold(f32::MAX, f32::min).max(0.0) as usize;
    let high = ys.iter().copied().fold(0.0, f32::max).ceil() as usize;
    let data = pixmap.data_mut();
    for row in low..high.min(h) {
        let y = row as f32 + 0.5;
        let (mut from, mut to) = (f32::MAX, f32::MIN);
        for k in 0..3 {
            let (a, b) = (corners[k], corners[(k + 1) % 3]);
            if (a.1 <= y) != (b.1 <= y) {
                let x = a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0);
                (from, to) = (from.min(x), to.max(x));
            }
        }
        if from < to {
            let from = (from.max(0.0).round() as usize).min(w);
            let to = (to.max(0.0).round() as usize).min(w);
            for pixel in data[(row * w + from) * 4..(row * w + to) * 4].chunks_exact_mut(4) {
                pixel.copy_from_slice(&[r, g, b, 255]);
            }
        }
    }
}

/// The sheet of a finished file, folded into a crane that flies off.
fn crane(s: &mut Sheet, (x, y): (f32, f32), size: f32, t: f32, sheet: Rgb, alpha: f32) {
    let wing = 0.75 + 0.35 * (t * 26.0).cos();
    let up = -1.2 * wing;
    let faces: [(f32, [(f32, f32); 3]); 8] = [
        (0.72, [(0.05, -0.02), (0.5, -0.08), (0.62, -1.05 * wing)]),
        (0.88, [(-0.3, 0.06), (-1.35, -0.5), (-0.1, 0.2)]),
        (1.0, [(0.22, 0.2), (1.14, -0.66), (0.44, -0.06)]),
        (0.84, [(0.22, 0.2), (1.14, -0.66), (0.62, 0.02)]),
        (0.74, [(1.16, -0.68), (1.5, -0.42), (0.98, -0.42)]),
        (0.95, [(-0.35, 0.02), (0.45, -0.04), (0.05, 0.36)]),
        (1.22, [(-0.3, 0.04), (0.32, 0.02), (-0.42, up)]),
        (1.06, [(0.02, 0.03), (0.32, 0.02), (-0.42, up)]),
    ];
    for (gain, face) in faces {
        let shade = sheet.map(|v| (v as f32 * gain).min(255.0) as u8);
        let path = polygon(&face.map(|(a, b)| (x + a * size, y + b * size)));
        s.fill(path, &plain_paint(rgba(shade, alpha)), None);
    }
}

/// Ink on wet paper: it soaks in from a touch by the root of time, then dries.
fn ink_wash(s: &mut Sheet, band: usize, back: f32) {
    let scene = s.scene;
    let (slot, dark, hot) = (scene.slots[band].min(4), scene.dark, scene.hot[band]);
    if s.thin(band) {
        return;
    }
    let (ink, sheet) = ink(dark);
    let depth = wash(slot, dark) * (1.0 - 0.35 * back) * (1.0 + 0.12 * hot);
    let seed = slot as f32;
    let tops = &scene.tops[band];
    let scale = scene.scale;
    let ragged = |x: f32| {
        let column = (x * scale).clamp(0.0, (tops.len() - 1) as f32) as usize;
        tops[column] / scale
            + 2.4 * (x * 0.083 + seed * 2.0).sin()
            + 1.5 * (x * 0.19 + seed).sin()
            + 0.7 * (x * 0.47 + seed).sin()
    };

    // The wash: dark where the brush set down, clearing towards the foot.
    let (width, height) = (scene.width as usize, scene.height as usize);
    let edges: Vec<(f32, f32)> = (0..width)
        .map(|column| {
            let x = column as f32 / scale;
            let pool = 0.8 + 0.2 * (x * 0.045 + seed).sin() + 0.12 * (x * 0.17).sin();
            (ragged(x) * scale, depth * pool)
        })
        .collect();
    let pixels = s.pixmap.data_mut();
    for (row, line) in pixels.chunks_exact_mut(width * 4).enumerate().take(height) {
        for (pixel, (edge, full)) in line.chunks_exact_mut(4).zip(&edges) {
            let cover = (row as f32 + 1.0 - edge).clamp(0.0, 1.0);
            if cover <= 0.0 {
                continue;
            }
            let t = ((row as f32 - edge) / (height as f32 - edge).max(1.0)).max(0.0);
            let fade = if t < 0.09 {
                1.0 - 0.38 * t / 0.09
            } else if t < 0.62 {
                0.62 - 0.42 * (t - 0.09) / 0.53
            } else {
                0.20 - 0.17 * (t - 0.62) / 0.38
            };
            let wet = full * fade;
            for (c, value) in pixel.iter_mut().take(3).enumerate() {
                let shade = sheet[c] as f32 + (ink[c] as f32 - sheet[c] as f32) * wet;
                *value = (*value as f32 + (shade - *value as f32) * cover) as u8;
            }
            pixel[3] = (pixel[3] as f32 + (255.0 - pixel[3] as f32) * cover) as u8;
            for c in 0..3 {
                pixel[c] = pixel[c].min(pixel[3]);
            }
        }
    }

    // The hairs of the brush.
    let mut dice = Dice(91 + slot as u32 * 13);
    let hairs = (s.w * if band == 0 { 0.2 } else { 0.1 }) as usize;
    for _ in 0..hairs {
        let [x, long, dense, thick, low] = std::array::from_fn(|_| dice.roll());
        let x = x * s.w;
        let y = ragged(x);
        if y > s.h - 8.0 {
            continue;
        }
        let long = 10.0 + long * (s.h - y) * 0.5;
        let lean = if ragged(x + 4.0) > ragged(x - 4.0) {
            long
        } else {
            -long
        };
        let y = y + low * 14.0;
        let mut path = PathBuilder::new();
        path.move_to(x, y);
        path.quad_to(x + lean * 0.15, y + long * 0.5, x + lean * 0.5, y + long);
        let paint = plain_paint(rgba(ink, depth * (0.04 + dense * 0.13)));
        s.stroke(path.finish(), &paint, 1.0 + thick * 5.0, None);
    }

    let hits = s.hits_on(band);
    if hot > 0.02 || !hits.is_empty() {
        let inside = s.area(band).and_then(|shape| s.mask(&shape));
        let mut blot = |x: f32, y: f32, radius: f32, alpha: f32, seed: f32| {
            let points: Vec<_> = (0..90)
                .map(|k| {
                    let t = k as f32 / 90.0 * TAU;
                    let r = radius
                        * (0.88
                            + 0.05 * (t * 5.0 + seed).sin()
                            + 0.03 * (t * 11.0 + seed * 2.0).sin()
                            + 0.035 * (t * 23.0 + seed).sin());
                    (x + t.cos() * r * 1.25, y + t.sin() * r * 0.8)
                })
                .collect();
            let paint = around(
                x,
                y,
                radius * 1.25,
                &[
                    (0.1, rgba(ink, alpha * 0.75)),
                    (0.8, rgba(ink, alpha)),
                    (1.0, rgba(ink, alpha * 0.4)),
                ],
            );
            s.fill(polygon(&points), &paint, inside.as_ref());
        };
        let lamp = s_lamp(scene);
        if hot > 0.02 {
            let alpha = if dark { 0.16 } else { 0.2 } * lamp.2;
            blot(lamp.0, lamp.1, 34.0 * hot.sqrt(), alpha, 3.0);
        }
        for (x, y, age) in hits {
            let radius = (age / 0.9).sqrt().min(1.0) * 66.0;
            let alpha = if age < 0.43 {
                0.8
            } else {
                0.8 * (1.0 - (age - 0.43) / 1.97).max(0.0)
            };
            if radius > 0.5 {
                blot(x, y, radius, alpha, x.floor());
            }
        }
    }

    // The contour: one stroke that presses, thins and breaks.
    let mut x = 0.0;
    while x < s.w {
        let press = 0.5 + 0.5 * (x * 0.031 + seed * 2.0).sin() + 0.3 * (x * 0.11).sin();
        if press >= 0.12 && ragged(x) <= s.h - 3.0 {
            let part = line(x, x + 4.4, 4.4, ragged);
            let paint = plain_paint(rgba(ink, depth * 1.05));
            s.stroke(part, &paint, (0.5 + press * 2.2) * (1.0 + 0.5 * hot), None);
        }
        x += 4.0;
    }

    let t = scene.finished[band];
    if t < 1.0 {
        // One tick, written with the brush, then dry.
        let x = s.w * 0.82;
        let y = s.top(band, x) - 46.0;
        let written = (30.0 * (t / 0.45).min(1.0)) as usize;
        let at = |k: usize| {
            let u = k as f32 / 30.0;
            if u < 0.32 {
                (x + u / 0.32 * 17.0, y + u / 0.32 * 20.0, 2.0 + u * 16.0)
            } else {
                let v = (u - 0.32) / 0.68;
                let rise = v.powf(0.85) * 54.0;
                (x + 17.0 + v * 48.0, y + 20.0 - rise, 7.2 - (u - 0.32) * 8.5)
            }
        };
        let alpha = 0.93 * (1.0 - ((t - 0.75) / 0.25).clamp(0.0, 1.0));
        for k in 1..=written {
            let (a, b) = (at(k - 1), at(k));
            let part = line(a.0, b.0, b.0 - a.0, |x| if x == a.0 { a.1 } else { b.1 });
            s.stroke(part, &plain_paint(rgba(ink, alpha)), b.2, None);
        }
    }
}

fn s_lamp(scene: &Scene) -> (f32, f32, f32) {
    let (x, y, on) = scene.lamp;
    (x / scene.scale, y / scene.scale, on)
}

/// The things of Tết stand on the upper crest, a little into it: the coats in
/// front are painted later.
fn things(s: &mut Sheet) {
    let scene = s.scene;
    let Some(crest) = scene.tops.len().checked_sub(1) else {
        return;
    };
    for thing in &scene.props {
        let half = props::width(thing.prop) * thing.size * 0.4;
        let ground = [-half, -half / 2.0, 0.0, half / 2.0, half]
            .map(|off| s.top(crest, (thing.x + off).clamp(0.0, s.w)))
            .into_iter()
            .fold(0.0, f32::max);
        let at = |v: f32| v * scene.scale;
        let foot = at(ground + 2.0);
        tet::thing(
            s.pixmap,
            thing.prop,
            at(thing.x),
            foot,
            at(thing.size),
            scene.dark,
        );
    }
}

/// One coat of lacquer, ground flat. Under the hand the upper coats are
/// polished away; a press sends a ring of gold leaf through it.
fn lacquer(s: &mut Sheet, band: usize, back: f32) {
    let scene = s.scene;
    let (Some(shape), Some(stuffs)) = (s.area(band), tet::Stuffs::get(scene.scale, scene.dark))
    else {
        return;
    };
    let stuff = tet::Stuff::of_slot(scene.slots[band]);
    let coat = |stuff, alpha| stuffs.paint(stuff, alpha, scene.scale);
    s.fill(Some(shape.clone()), &coat(stuff, 1.0), None);
    // The other bands lie under one more coat while one is picked out.
    if back > 0.01 {
        let shade = if scene.dark {
            hex(0x170c0a)
        } else {
            hex(0xf3ecdd)
        };
        s.fill(
            Some(shape.clone()),
            &plain_paint(rgba(shade, 0.42 * back)),
            None,
        );
    }
    let (x, y, on) = s.lamp;
    let hot = on * scene.hot[band];
    let hits = s.hits_on(band);
    let finished = scene.finished[band];
    // Cutting out the band takes time, and at rest nothing needs it.
    let inside = match hot > 0.02 || !hits.is_empty() || finished < 1.0 {
        true => s.mask(&shape),
        false => None,
    };
    if hot > 0.02 {
        for (share, below) in tet::rings(stuff) {
            // The lower coat needs more rubbing than the upper one.
            let reach = 58.0 * (share - (1.0 - hot) * 0.75);
            if reach > 2.0 {
                let spot = tet::spot(x, y, reach, band as u32);
                s.fill(spot, &coat(below, (hot * 2.0).min(1.0)), inside.as_ref());
            }
        }
        let glow = around(
            x,
            y,
            90.0,
            &[(0.0, rgba(WHITE, 0.22 * hot)), (1.0, rgba(WHITE, 0.0))],
        );
        s.wash_over(&glow, (x - 90.0, x + 90.0), inside.as_ref());
    }
    for (x, y, age) in hits {
        let t = age / hit_life(Look::Lacquer);
        let left = (1.0 - t).max(0.0);
        for (late, wide, ring) in [
            (0.0, 15.0, tet::Stuff::Gold),
            (15.0, 7.0, tet::rings(stuff)[0].1),
        ] {
            let reach = 10.0 + 190.0 * t.sqrt() - late;
            if reach > wide {
                let path = tet::spot(x, y, reach, band as u32 + 3);
                s.stroke(path, &coat(ring, left), wide * left.sqrt(), inside.as_ref());
            }
        }
    }
    if finished < 1.0 {
        // Gold leaf is laid from the left, square by square, then worn off.
        let paint = coat(tet::Stuff::Gold, ((1.0 - finished) * 2.2).min(1.0));
        let laid = s.w * (finished * 2.2).min(1.0);
        let mut squares = PathBuilder::new();
        let side = 32.0;
        for i in 0..(s.w / side).ceil() as i32 {
            for j in 0..(s.h / side).ceil() as i32 {
                let (left, top) = (i as f32 * side, j as f32 * side);
                let early = ((i * 7 + j * 13) % 5) as f32 * 14.0;
                if left + early <= laid {
                    if let Some(square) = Rect::from_xywh(left, top, side, side) {
                        squares.push_rect(square);
                    }
                }
            }
        }
        s.fill(squares.finish(), &paint, inside.as_ref());
    }
    // The ground edge of a coat: gold rubbed into it, cinnabar below.
    let w = s.w;
    if !s.thin(band) {
        let low = if stuff == tet::Stuff::Cinnabar {
            hex(0x3b1811)
        } else {
            hex(0xa82a1b)
        };
        let edge = s.edge(band, 2.3, 0.0, w);
        s.stroke(edge, &plain_paint(rgba(low, 0.8)), 1.5, None);
        let edge = s.edge(band, 0.7, 0.0, w);
        let gold = if stuff == tet::Stuff::Gold {
            hex(0xfbe3a4)
        } else {
            hex(0xe9bb5c)
        };
        s.stroke(edge, &plain_paint(rgba(gold, 1.0)), 1.5, None);
    }
}

/// One lamp mirrored in the whole polished surface: a wide slanted window.
fn polish(s: &mut Sheet) {
    let (dark, far, wide) = (s.scene.dark, s.w * 0.30, s.w * 0.22);
    let crest = s.scene.tops.len().checked_sub(1);
    let Some(shape) = crest.and_then(|band| s.area(band)) else {
        return;
    };
    let light = if dark { 0.09 } else { 0.13 };
    let warm = hex(0xffe9c4);
    let window = along(
        (far, 0.0),
        (far + wide, s.h * 0.5),
        &[
            (0.0, rgba(warm, 0.0)),
            (0.30, rgba(warm, light)),
            (0.62, rgba(warm, light * 0.8)),
            (1.0, rgba(warm, 0.0)),
        ],
    );
    s.fill(Some(shape), &window, None);
}

const STITCH: (f32, f32) = (8.0, 7.2);

/// The shaded side of a yarn.
fn under(yarn: Rgb) -> Rgb {
    mix(yarn, BLACK, 0.17)
}

/// One knitted V, with the shaded yarn under the light one.
fn stitch(pixmap: &mut Pixmap, x: f32, y: f32, size: (f32, f32), yarn: Rgb, view: Transform) {
    let (cw, ch) = size;
    for (colour, width, out, low) in [(under(yarn), 0.43, 0.40, 0.95), (yarn, 0.25, 0.41, 0.80)] {
        let mut path = PathBuilder::new();
        for side in [-1.0, 1.0] {
            path.move_to(x + side * cw * out, y - 0.05 * ch);
            path.line_to(x + side * 0.05 * cw, y + ch * low);
        }
        if let Some(path) = path.finish() {
            let stroke = Stroke {
                width: cw * width,
                line_cap: LineCap::Round,
                ..Default::default()
            };
            pixmap.stroke_path(&path, &plain_paint(rgba(colour, 1.0)), &stroke, view, None);
        }
    }
}

/// Everything goes by whole stitches: a stitch is pulled towards the hand,
/// and colour runs from one to the next.
fn wool(s: &mut Sheet) {
    let scene = s.scene;
    let view = s.view();
    let (cw, ch) = STITCH;
    let yarns = shades(Look::Wool, scene.dark);
    let bands = scene.tops.len();
    // A stitch at rest is always the same picture.
    let mut still: Vec<(Rgb, Pixmap)> = Vec::new();
    let margin = (3.0, 2.0);
    let half = s.w * 0.8;

    let middle = |column: usize| column as f32 * cw + cw / 2.0;
    let end = |s: &Sheet, band: usize, column: usize| {
        ((s.h - s.top(band, middle(column).min(s.w))) / ch).round() as i32
    };
    let columns = (s.w / cw).ceil() as usize;
    let crests: Vec<i32> = match bands {
        0 => return,
        _ => (0..columns).map(|c| end(s, bands - 1, c)).collect(),
    };
    for thing in &scene.props {
        // On the lowest snow under it, and a little into it: the stitches in
        // front are drawn later.
        let half = props::width(thing.prop) * thing.size * 0.4;
        let from = ((thing.x - half) / cw).max(0.0) as usize;
        let to = (((thing.x + half) / cw).max(0.0) as usize + 1).min(columns);
        let ground = crests.get(from..to).and_then(|c| c.iter().min());
        let foot = s.h - ground.map_or(0.0, |rows| *rows as f32 * ch) + 4.0;
        let at = |v: f32| v * scene.scale;
        props::draw(s.pixmap, thing.prop, at(thing.x), at(foot), at(thing.size));
    }
    for column in 0..columns {
        let x0 = middle(column);
        let ends: Vec<i32> = (0..bands).map(|b| end(s, b, column)).collect();
        let Some(&crest) = ends.last() else { return };
        for row in 0..crest {
            let band = ends.iter().position(|end| row < *end).unwrap_or(bands - 1);
            let mut yarn = yarns[scene.slots[band].min(4)];
            if noel::pattern(column, row, &crests) {
                yarn = hex(0xfbf6ea);
            }
            let snow = if column % 4 == 1 { 2 } else { 1 };
            if crest > 1 && crest - row <= snow {
                yarn = WHITE;
            }
            let (mut x, mut y) = (x0, s.h - (row + 1) as f32 * ch);
            for (hx, hy, hit, age) in &s.hits {
                let far = ((x0 - hx).abs() / cw).floor() + ((y - hy).abs() / ch).floor();
                let run = age * 22.0;
                if *hit == band && far <= run && run < 34.0 && far > run - 9.0 && far < 22.0 {
                    yarn = hex(0xffd98a);
                }
            }
            let t = scene.finished[band];
            if t < 0.85 {
                let floor = if band == 0 { 0 } else { ends[band - 1] };
                let across = (column as i32 - (half / cw) as i32).abs();
                let up = (row - ((ends[band] + floor) >> 1)).abs();
                let flake = (across < 5 && up == 0)
                    || (across == 0 && up < 5)
                    || (across == up && across < 3);
                if flake && ((across + up) as f32) < t * 24.0 {
                    yarn = hex(0xffe9a8);
                }
            }
            let (dx, dy) = (x - s.lamp.0, y - s.lamp.1);
            let far = dx * dx + dy * dy;
            let pull = if s.lamp.2 > 0.01 && far < 8100.0 {
                (-far / 2600.0).exp() * s.lamp.2 * scene.hot[band] * 0.22
            } else {
                0.0
            };
            if pull > 0.002 {
                x -= dx * pull;
                y -= dy * pull;
                stitch(s.pixmap, x, y, STITCH, yarn, view);
                continue;
            }
            let ready = still.iter().position(|(c, _)| *c == yarn).or_else(|| {
                let size = |v: f32| (v * scene.scale).ceil() as u32 + 1;
                let mut one =
                    Pixmap::new(size(cw + 2.0 * margin.0), size(ch + 2.0 * margin.1 + 3.0))?;
                stitch(&mut one, margin.0 + cw / 2.0, margin.1, STITCH, yarn, view);
                still.push((yarn, one));
                Some(still.len() - 1)
            });
            if let Some(ready) = ready {
                let px = |v: f32| (v * scene.scale).round() as i32;
                s.pixmap.draw_pixmap(
                    px(x - cw / 2.0 - margin.0),
                    px(y - margin.1),
                    still[ready].1.as_ref(),
                    &PixmapPaint::default(),
                    Transform::identity(),
                    None,
                );
            }
        }
    }
}

/// The colour of a band where it stands alone in the list, as a swatch or a
/// bar: lifted off a dark card if need be. A file that rests (below 0) is grey.
pub fn mark(slot: i32, look: Look, dark: bool, accent: Rgb) -> Rgb {
    let mut c = colour(slot.max(0) as usize, look, dark, accent);
    if slot < 0 {
        let grey = if dark { hex(0x9a9aa0) } else { hex(0x8a8a90) };
        return mix(c, grey, 0.7);
    }
    let light = |c: Rgb| 0.3 * c[0] as f32 + 0.59 * c[1] as f32 + 0.11 * c[2] as f32;
    while dark && light(c) < 105.0 {
        c = mix(c, WHITE, 0.08);
    }
    c
}

/// The progress of one file, in pixels: `done` of the width, 0 to 1.
pub struct Bar {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub look: Look,
    pub dark: bool,
    pub colour: Rgb,
    pub done: f32,
    /// The file rests: paused, or waiting.
    pub rests: bool,
}

pub fn bar(b: &Bar) -> Option<Pixmap> {
    let mut pixmap = Pixmap::new(b.width, b.height)?;
    if b.look == Look::Ember {
        ember::stick(&mut pixmap, b.scale, b.dark, b.colour, b.done, b.rests);
        return Some(pixmap);
    }
    let (w, h) = (b.width as f32 / b.scale, b.height as f32 / b.scale);
    let view = Transform::from_scale(b.scale, b.scale);
    let done = b.done.clamp(0.0, 1.0);
    let reach = w * done;
    let mid = h / 2.0;
    let pill = |x: f32, y: f32, w: f32, h: f32| {
        let r = (h / 2.0).min(w / 2.0).min(5.0);
        let mut path = PathBuilder::new();
        path.move_to(x + r, y);
        path.line_to(x + w - r, y);
        path.quad_to(x + w, y, x + w, y + r);
        path.line_to(x + w, y + h - r);
        path.quad_to(x + w, y + h, x + w - r, y + h);
        path.line_to(x + r, y + h);
        path.quad_to(x, y + h, x, y + h - r);
        path.line_to(x, y + r);
        path.quad_to(x, y, x + r, y);
        path.close();
        path.finish()
    };
    let mut fill = |path: Option<Path>, paint: Paint| {
        if let Some(path) = path {
            pixmap.fill_path(&path, &paint, FillRule::Winding, view, None);
        }
    };
    let quiet = |alpha: f32| plain_paint(rgba(if b.dark { WHITE } else { BLACK }, alpha));
    match b.look {
        Look::Wool => {
            // Rows of stitches lying down: loose loops wait, then colour is
            // knitted in from the left, one at a time.
            let size = (h * 0.62, h * 0.62);
            let count = (w / size.1).floor() as usize;
            let ready = (count as f32 * done).round() as usize;
            let loose = if b.dark { hex(0x3d5a50) } else { hex(0xd9d6c8) };
            for k in 0..count {
                let yarn = if k < ready { b.colour } else { loose };
                // Turned a quarter, so the V points along the bar.
                let turn = view.pre_concat(Transform::from_row(
                    0.0,
                    1.0,
                    1.0,
                    0.0,
                    k as f32 * size.1 + 1.0,
                    mid,
                ));
                stitch(&mut pixmap, 0.0, 0.0, (h * 0.9, size.1), yarn, turn);
            }
        }
        Look::Ink => {
            // A dry line, and over it one stroke of a loaded brush.
            fill(pill(0.0, mid - 0.5, w, 1.0), quiet(0.22));
            if reach > 1.0 {
                let half = |x: f32| {
                    let start = (x / 5.0).min(1.0).sqrt();
                    let tail = ((reach - x) / (reach * 0.35 + 2.0)).clamp(0.12, 1.0);
                    mid * 0.78 * start * tail * (0.92 + 0.08 * (x * 0.31).sin())
                };
                let mut points = Vec::new();
                let steps = (reach / 2.0).ceil() as usize;
                let at = |k: usize| k as f32 / steps as f32 * reach;
                points.extend((0..=steps).map(|k| (at(k), mid - half(at(k)))));
                points.extend((0..=steps).rev().map(|k| (at(k), mid + half(at(k)))));
                fill(polygon(&points), plain_paint(rgba(b.colour, 1.0)));
            }
        }
        Look::Paper => {
            // A strip folded as it grows, cut at a slant.
            fill(
                polygon(&[(0.0, 1.0), (w, 1.0), (w, h - 1.0), (0.0, h - 1.0)]),
                quiet(0.10),
            );
            let fold = h * 1.6;
            let mut x = 0.0;
            let mut turn = false;
            while x < reach {
                let end = (x + fold).min(reach);
                let gain = if turn { 0.88 } else { 1.06 };
                let shade = b.colour.map(|v| (v as f32 * gain).min(255.0) as u8);
                let slant = (h * 0.45).min(end - x);
                let path = polygon(&[
                    (x, 0.5),
                    (end, 0.5),
                    ((end - slant).max(0.0), h - 0.5),
                    ((x - slant).max(0.0), h - 0.5),
                ]);
                fill(path, plain_paint(rgba(shade, 1.0)));
                x = end;
                turn = !turn;
            }
        }
        Look::Glass => {
            // A tube: clear where it is empty, lit along its upper edge.
            fill(
                pill(0.0, 0.0, w, h),
                quiet(if b.dark { 0.16 } else { 0.10 }),
            );
            if reach > 0.5 {
                let light = along(
                    (0.0, 0.0),
                    (0.0, h),
                    &[
                        (0.0, rgba(mix(b.colour, WHITE, 0.55), 1.0)),
                        (0.35, rgba(b.colour, 0.85)),
                        (1.0, rgba(mix(b.colour, WHITE, 0.25), 0.9)),
                    ],
                );
                fill(pill(0.0, 0.0, reach.max(h.min(w).min(10.0)), h), light);
            }
            fill(
                pill(1.5, 0.6, (w - 3.0).max(1.0), 0.9),
                plain_paint(rgba(WHITE, 0.55)),
            );
        }
        Look::Lacquer => {
            // A groove in black lacquer; the coat in it is polished as far as
            // the file has come, and its edge still shows the rings.
            let groove = if b.dark { hex(0x3a1a12) } else { hex(0xc6b18c) };
            fill(pill(0.0, 0.0, w, h), plain_paint(rgba(groove, 1.0)));
            if reach > 0.5 {
                let full = reach.max(h.min(w).min(10.0));
                fill(
                    pill(0.0, 0.0, full, h),
                    plain_paint(rgba(hex(0xe6b657), 1.0)),
                );
                let ring = (h * 0.8).min(6.0);
                if full > ring * 2.0 && done < 1.0 {
                    fill(
                        pill(0.0, 0.0, full - ring * 0.5, h),
                        plain_paint(rgba(hex(0x7d2014), 1.0)),
                    );
                    fill(
                        pill(0.0, 0.0, full - ring, h),
                        plain_paint(rgba(b.colour, 1.0)),
                    );
                } else {
                    fill(pill(0.0, 0.0, full, h), plain_paint(rgba(b.colour, 1.0)));
                }
                fill(
                    pill(
                        1.5,
                        h * 0.16,
                        (full - ring - 3.0).max(1.0),
                        (h * 0.16).max(0.7),
                    ),
                    plain_paint(rgba(WHITE, 0.45)),
                );
            }
        }
        Look::Porcelain => {
            // Cobalt under the glaze of a round rod, with one sharp highlight.
            let clay = if b.dark { hex(0x2b3140) } else { hex(0xe6ebf4) };
            fill(pill(0.0, 0.0, w, h), plain_paint(rgba(clay, 1.0)));
            if reach > 0.5 {
                let pooled = along(
                    (0.0, 0.0),
                    (0.0, h),
                    &[
                        (0.0, rgba(mix(b.colour, WHITE, 0.18), 1.0)),
                        (1.0, rgba(mix(b.colour, BLACK, 0.22), 1.0)),
                    ],
                );
                fill(pill(0.0, 0.0, reach.max(h.min(w).min(10.0)), h), pooled);
                if reach > h * 2.0 {
                    fill(
                        pill(5.0, h * 0.18, h.min(12.0) * 1.1, (h * 0.24).min(3.0)),
                        plain_paint(rgba(WHITE, 0.9)),
                    );
                }
            }
        }
        Look::Plain | Look::Ember => {
            fill(pill(0.0, 0.0, w, h), quiet(0.12));
            if reach > 0.5 {
                fill(
                    pill(0.0, 0.0, reach.max(h.min(w).min(10.0)), h),
                    plain_paint(rgba(b.colour, 1.0)),
                );
            }
        }
    }
    Some(pixmap)
}

/// A whole file as the parts it is fetched in, `(size, done)` each: every
/// part is a bar of its own that fills from its start. `b.done` is not used.
pub fn parts(b: &Bar, parts: &[(u32, u32)]) -> Option<Pixmap> {
    let mut out = Pixmap::new(b.width, b.height)?;
    let total: u64 = parts.iter().map(|p| u64::from(p.0)).sum();
    // Wool is knitted in rows, small stitches rather than a few large ones.
    let rows = match b.look {
        Look::Wool => (b.height as f32 / b.scale / 8.0).round().max(1.0) as u32,
        _ => 1,
    };
    let gap = (2.0 * b.scale).round() as u32;
    let mut before = 0u64;
    let place = |at: u64| (at * u64::from(b.width + gap) / total.max(1)) as u32;
    for (size, done) in parts {
        let (from, to) = (place(before), place(before + u64::from(*size)));
        before += u64::from(*size);
        let one = Bar {
            width: to.saturating_sub(from + gap).max(1),
            height: b.height / rows,
            done: *done as f32 / (*size).max(1) as f32,
            ..*b
        };
        let one = bar(&one)?;
        for row in 0..rows {
            out.draw_pixmap(
                from as i32,
                (row * b.height / rows) as i32,
                one.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOKS: [Look; 8] = [
        Look::Plain,
        Look::Ember,
        Look::Porcelain,
        Look::Glass,
        Look::Paper,
        Look::Ink,
        Look::Wool,
        Look::Lacquer,
    ];

    fn scene(look: Look, dark: bool, tops: &[Vec<f32>]) -> Scene<'_> {
        Scene {
            width: 240,
            height: 120,
            scale: 1.0,
            look,
            dark,
            accent: [0xae, 0x4c, 0],
            tops,
            props: Vec::new(),
            slots: (0..tops.len()).collect(),
            hot: vec![0.0; tops.len()],
            finished: vec![1.0; tops.len()],
            lamp: (0.0, 0.0, 0.0),
            stir: 0.0,
            time: 0.0,
            hits: Vec::new(),
        }
    }

    fn two_bands() -> Vec<Vec<f32>> {
        vec![vec![90.0; 241], vec![60.0; 241]]
    }

    fn at(p: &Pixmap, x: u32, y: u32) -> [u8; 4] {
        let c = p.pixel(x, y).unwrap();
        [c.red(), c.green(), c.blue(), c.alpha()]
    }

    #[test]
    fn every_material_leaves_the_sky_clear_and_covers_its_bands() {
        let tops = two_bands();
        for look in LOOKS {
            for dark in [false, true] {
                let p = draw(&scene(look, dark, &tops)).unwrap();
                assert_eq!(at(&p, 120, 4)[3], 0, "{look:?} paints the sky");
                // Over a whole stitch: knitting has holes between its yarns.
                let cover = |y: u32| -> u32 {
                    let cell = (116..124).flat_map(|x| (y..y + 7).map(move |y| (x, y)));
                    cell.map(|(x, y)| u32::from(at(&p, x, y)[3])).sum::<u32>() / 56
                };
                assert!(cover(72) > 60, "{look:?} upper band");
                assert!(cover(106) > 60, "{look:?} lower band");
            }
        }
    }

    #[test]
    fn at_rest_the_same_moment_gives_the_same_picture() {
        let tops = two_bands();
        for look in LOOKS {
            let mut later = scene(look, false, &tops);
            later.time = 7.0;
            let first = draw(&scene(look, false, &tops)).unwrap();
            let again = draw(&later).unwrap();
            assert!(first.data() == again.data(), "{look:?} moves by itself");
        }
    }

    #[test]
    fn every_material_answers_a_press_and_forgets_it() {
        let tops = two_bands();
        for look in LOOKS {
            let rest = draw(&scene(look, false, &tops)).unwrap();
            let pressed = |age: f32| {
                let mut s = scene(look, false, &tops);
                s.hits = vec![(120.0, 80.0, 1, age)];
                draw(&s).unwrap()
            };
            let life = hit_life(look);
            assert!(pressed(life * 0.3).data() != rest.data(), "{look:?}");
            let gone = pressed(life);
            let far = gone
                .data()
                .iter()
                .zip(rest.data())
                .map(|(a, b)| a.abs_diff(*b))
                .max();
            assert!(far <= Some(24), "{look:?} jumps by {far:?} at the end");
        }
    }

    #[test]
    fn a_bar_fills_with_the_file() {
        let part = |p: &Pixmap, from: u32, to: u32| -> Vec<[u8; 4]> {
            (0..p.height())
                .flat_map(|y| (from..to).map(move |x| (x, y)))
                .map(|(x, y)| at(p, x, y))
                .collect()
        };
        for look in LOOKS {
            let bar_at = |done: f32| {
                bar(&Bar {
                    width: 200,
                    height: 8,
                    scale: 1.0,
                    look,
                    dark: false,
                    colour: colour(0, look, false, [0xae, 0x4c, 0]),
                    done,
                    rests: false,
                })
                .unwrap()
            };
            let (empty, half) = (bar_at(0.0), bar_at(0.5));
            assert!(
                part(&half, 10, 90) != part(&empty, 10, 90),
                "{look:?}: done"
            );
            assert!(
                part(&half, 130, 190) == part(&empty, 130, 190),
                "{look:?}: to come"
            );
            assert!(bar_at(1.0).data() != half.data(), "{look:?}");
        }
    }

    #[test]
    fn a_swatch_shows_on_a_dark_card() {
        for look in LOOKS {
            for slot in -1..5 {
                let c = mark(slot, look, true, [0x7c, 0xc0, 0xff]);
                assert!(
                    c.iter().map(|v| u32::from(*v)).sum::<u32>() > 240,
                    "{look:?} {slot}: {c:?}"
                );
            }
        }
    }

    #[test]
    fn neighbours_can_be_told_apart() {
        for look in LOOKS {
            for dark in [false, true] {
                for slot in 0..3 {
                    let accent = if dark {
                        [0xff, 0xb3, 0x7a]
                    } else {
                        [0xae, 0x4c, 0]
                    };
                    let (a, b) = (
                        colour(slot, look, dark, accent),
                        colour(slot + 1, look, dark, accent),
                    );
                    let far: u32 = a.iter().zip(b).map(|(a, b)| u32::from(a.abs_diff(b))).sum();
                    assert!(far >= 40, "{look:?} dark={dark} {slot}: {a:?} {b:?}");
                }
            }
        }
    }

    #[test]
    fn a_file_shows_every_part_on_its_own() {
        for look in LOOKS {
            let b = Bar {
                width: 400,
                height: 24,
                scale: 1.0,
                look,
                dark: false,
                colour: colour(0, look, false, [0xae, 0x4c, 0]),
                done: 0.0,
                rests: false,
            };
            let p = parts(&b, &[(100, 100), (100, 0), (100, 100), (100, 0)]).unwrap();
            assert!(at(&p, 50, 12) != at(&p, 150, 12), "{look:?}");
            assert!(at(&p, 250, 12) != at(&p, 350, 12), "{look:?}");
            assert!(
                (99..=101).any(|x| at(&p, x, 12)[3] == 0),
                "{look:?}: no gap"
            );
        }
    }
}
