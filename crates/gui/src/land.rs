//! The speed of the last minute as a landscape: one band for every file that
//! is downloading, as thick as the file is fast. The main window shows it
//! edge to edge under the total speed.
//!
//! This file keeps the figures and the state of the picture (what is under
//! the pointer, what was pressed, which file just finished). `land_paint`
//! draws it.

use std::collections::VecDeque;
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::ComponentHandle as _;
use usagi::engine::TaskSnapshot;
use usagi::store::records::TaskState;

use crate::glyphs::Look;
use crate::land_paint::{self, Scene};
use crate::state::Gui;
use crate::{lens, noel, props, tet};

/// Points across the picture, one a second.
const POINTS: usize = 61;
/// Files with a band of their own. The rest share the last one.
const OWN: usize = 4;
/// The band of all other files.
const OTHERS: u64 = 0;
/// How long a finished file keeps the light on its band.
const FINISH: f32 = 1.4;
/// Between two pictures while something moves.
const FRAME: Duration = Duration::from_millis(33);

struct Band {
    id: u64,
    name: String,
    /// Which colour; it stays with the file.
    slot: usize,
    speeds: VecDeque<f32>,
    /// 0 to 1: how much the pointer picks this band out.
    hot: f32,
    finished: Option<Instant>,
}

/// What the picture is made of, and its colours.
#[derive(Clone, Copy)]
struct Style {
    look: Look,
    dark: bool,
    accent: [u8; 3],
}

impl Style {
    fn of(ui: &crate::AppWindow) -> Self {
        let theme = ui.global::<crate::Theme>();
        Self {
            look: Look::of(&ui.global::<crate::UdmState>()),
            dark: theme.get_dark(),
            accent: rgb(ui.global::<crate::Material>().get_words()),
        }
    }

    fn colour(&self, slot: usize) -> slint::Color {
        let [r, g, b] = land_paint::mark(slot as i32, self.look, self.dark, self.accent);
        slint::Color::from_rgb_u8(r, g, b)
    }
}

fn rgb(c: slint::Color) -> [u8; 3] {
    [c.red(), c.green(), c.blue()]
}

pub fn image(pixmap: tiny_skia::Pixmap) -> slint::Image {
    slint::Image::from_rgba8_premultiplied(slint::SharedPixelBuffer::clone_from_slice(
        pixmap.data(),
        pixmap.width(),
        pixmap.height(),
    ))
}

pub struct Hit {
    pub x: f32,
    pub y: f32,
    pub band: usize,
    at: Instant,
}

/// A drop hangs on the pointer by a spring, so it lags, is drawn out by its
/// own speed and swings a little when it stops. Its size is on a spring too.
#[derive(Clone, Copy, Default)]
struct Lens {
    at: (f32, f32),
    speed: (f32, f32),
    size: f32,
    swell: f32,
}

impl Lens {
    /// True while it still moves. Lengths are in pixels.
    fn advance(&mut self, dt: f32, pointer: Option<(f32, f32)>, scale: f32) -> bool {
        let want = if pointer.is_some() { 1.0 } else { 0.0 };
        if let (Some(to), true) = (pointer, self.size <= 0.0) {
            // It comes out of the glass where the pointer is.
            (self.at, self.speed) = (to, (0.0, 0.0));
        }
        let to = pointer.unwrap_or(self.at);
        const STEPS: usize = 8;
        let dt = dt / STEPS as f32;
        for _ in 0..STEPS {
            self.speed.0 += ((to.0 - self.at.0) * 420.0 - self.speed.0 * 28.0) * dt;
            self.speed.1 += ((to.1 - self.at.1) * 420.0 - self.speed.1 * 28.0) * dt;
            self.at.0 += self.speed.0 * dt;
            self.at.1 += self.speed.1 * dt;
            self.swell += ((want - self.size) * 380.0 - self.swell * 19.0) * dt;
            self.size += self.swell * dt;
        }
        let off = (to.0 - self.at.0).abs() + (to.1 - self.at.1).abs();
        let still = off < 0.3 * scale && self.speed.0.hypot(self.speed.1) < 4.0 * scale;
        let full = (want - self.size).abs() < 0.004 && self.swell.abs() < 0.1;
        if (still && full) || (want == 0.0 && self.size <= 0.02) {
            self.rest(pointer);
            return false;
        }
        true
    }

    /// The last state at once.
    fn rest(&mut self, pointer: Option<(f32, f32)>) {
        *self = Self {
            at: pointer.unwrap_or(self.at),
            size: if pointer.is_some() { 1.0 } else { 0.0 },
            ..Default::default()
        };
    }

    fn drop(&self, scale: f32) -> lens::Drop {
        let speed = self.speed.0.hypot(self.speed.1) / scale;
        let pull = (speed / 3600.0).min(0.35) / speed.max(1.0) / scale;
        lens::Drop {
            x: self.at.0,
            y: self.at.1,
            radius: 42.0 * scale * self.size.clamp(0.0, 1.3),
            pull: (self.speed.0 * pull, self.speed.1 * pull),
        }
    }
}

pub struct Land {
    bands: Vec<Band>,
    sampled: Option<Instant>,
    /// Pixels, and pixels per logical pixel.
    size: (u32, u32),
    scale: f32,
    pointer: Option<(f32, f32)>,
    /// The last place of the pointer, and how much of it is left: 1 on the
    /// picture, fading to 0 after it leaves.
    lamp: (f32, f32, f32),
    row: Option<u64>,
    /// The drop of glass that follows the pointer in the Glass theme.
    drop: Lens,
    hits: Vec<Hit>,
    painted: Option<Style>,
    /// Finished files, which are presents at Christmas.
    gifts: usize,
    /// Only the landscape, for the small picture of a theme.
    bare: bool,
    /// How much the pointer is stirring the picture, 0 to 1, and a clock that
    /// only runs while it does.
    stir: f32,
    time: f32,
    moved: Instant,
    timer: slint::Timer,
}

impl Default for Land {
    fn default() -> Self {
        Self {
            bands: Vec::new(),
            sampled: None,
            size: (0, 0),
            scale: 1.0,
            pointer: None,
            lamp: (0.0, 0.0, 0.0),
            row: None,
            drop: Lens::default(),
            hits: Vec::new(),
            painted: None,
            gifts: 0,
            bare: false,
            stir: 0.0,
            time: 0.0,
            moved: Instant::now(),
            timer: slint::Timer::default(),
        }
    }
}

impl Land {
    /// Takes one sample a second. `files` are the running ones, in the order
    /// of the list; `finished` tells whether a file that left them is done.
    fn sample(
        &mut self,
        now: Instant,
        files: &[(u64, &str, f64)],
        finished: impl Fn(u64) -> bool,
    ) -> bool {
        for band in &mut self.bands {
            if band.finished.is_none() && band.id != OTHERS && finished(band.id) {
                band.finished = Some(now);
            }
        }
        if self
            .sampled
            .is_some_and(|at| now.duration_since(at) < Duration::from_secs(1))
        {
            return false;
        }
        // After a sleep the old minute is gone, not one second ago.
        let steps = self.sampled.map_or(1, |at| {
            (now.duration_since(at).as_secs() as usize).clamp(1, POINTS)
        });
        self.sampled = Some(now);

        let mut others = 0.0;
        for (id, name, speed) in files {
            let own = self.bands.iter().filter(|b| b.id != OTHERS).count();
            if !self.bands.iter().any(|b| b.id == *id) {
                if own >= OWN {
                    others += speed;
                    continue;
                }
                self.add(*id, name);
            }
        }
        if others > 0.0 && !self.bands.iter().any(|b| b.id == OTHERS) {
            self.add(OTHERS, "");
        }
        for band in &mut self.bands {
            let speed = if band.id == OTHERS {
                others
            } else {
                files
                    .iter()
                    .find(|(id, ..)| *id == band.id)
                    .map_or(0.0, |f| f.2)
            };
            for step in 0..steps {
                band.speeds.pop_front();
                // The seconds in between are not known.
                band.speeds
                    .push_back(if step + 1 == steps { speed as f32 } else { 0.0 });
            }
        }
        let runs = |id: u64| files.iter().any(|f| f.0 == id);
        self.bands
            .retain(|b| runs(b.id) || b.speeds.iter().any(|s| *s > 0.0));
        true
    }

    fn add(&mut self, id: u64, name: &str) {
        let slot = if id == OTHERS {
            OWN
        } else {
            (0..OWN)
                .find(|slot| !self.bands.iter().any(|b| b.slot == *slot))
                .unwrap_or(0)
        };
        self.bands.push(Band {
            id,
            name: name.to_string(),
            slot,
            speeds: VecDeque::from(vec![0.0; POINTS]),
            hot: 0.0,
            finished: None,
        });
        self.bands.sort_by_key(|b| b.slot);
    }

    fn empty(&self) -> bool {
        self.bands.is_empty()
    }

    pub fn colour_of(&self, id: u64) -> Option<usize> {
        self.bands.iter().find(|b| b.id == id).map(|b| b.slot)
    }

    /// Upper edge of every band for every pixel column, the lowest band first.
    fn tops(&self) -> Vec<Vec<f32>> {
        let (w, h) = (self.size.0 as usize, self.size.1 as f32);
        let smooth = |speeds: &VecDeque<f32>, i: usize| {
            let at = |i: usize| speeds[i.min(POINTS - 1)];
            (at(i.saturating_sub(1)) + 2.0 * at(i) + at(i + 1)) / 4.0
        };
        let mut sums = vec![[0f32; POINTS]; self.bands.len()];
        let mut total = [0f32; POINTS];
        for (band, sums) in self.bands.iter().zip(&mut sums) {
            for i in 0..POINTS {
                total[i] += smooth(&band.speeds, i);
                sums[i] = total[i];
            }
        }
        let peak = total.iter().copied().fold(1.0, f32::max);
        // The figures stand above the highest crest.
        let room = h * 0.56;
        sums.iter()
            .map(|sums| {
                (0..=w)
                    .map(|x| {
                        let t = x as f32 / w.max(1) as f32 * (POINTS - 1) as f32;
                        h - curve(sums, t) / peak * room
                    })
                    .collect()
            })
            .collect()
    }

    /// Which band is at a point, and how many seconds ago that was.
    fn under(&self, tops: &[Vec<f32>], x: f32, y: f32) -> Option<(usize, usize)> {
        let column = (x.max(0.0) as usize).min(self.size.0 as usize);
        let band = tops.iter().position(|top| y >= top[column])?;
        let ago = (1.0 - x / self.size.0.max(1) as f32) * (POINTS - 1) as f32;
        Some((band, ago.round().clamp(0.0, (POINTS - 1) as f32) as usize))
    }

    /// Moves everything that is on its way; true while something still is.
    fn advance(&mut self, now: Instant, over: Option<usize>, look: Look) -> bool {
        let dt = now.duration_since(self.moved).as_secs_f32().min(0.1);
        self.moved = now;
        let mut busy = false;
        let row = self.row;
        for (i, band) in self.bands.iter_mut().enumerate() {
            let want = if over == Some(i) || (over.is_none() && row == Some(band.id)) {
                1.0
            } else {
                0.0
            };
            band.hot += (want - band.hot) * (1.0 - (-dt * 14.0).exp());
            if (want - band.hot).abs() < 0.01 {
                band.hot = want;
            } else {
                busy = true;
            }
            if band
                .finished
                .is_some_and(|at| now.duration_since(at).as_secs_f32() < FINISH)
            {
                busy = true;
            }
        }
        let want = if self.pointer.is_some() { 1.0 } else { 0.0 };
        if let Some((x, y)) = self.pointer {
            (self.lamp.0, self.lamp.1) = (x, y);
        }
        self.lamp.2 += (want - self.lamp.2) * (1.0 - (-dt * 10.0).exp());
        if (want - self.lamp.2).abs() < 0.01 {
            self.lamp.2 = want;
        } else {
            busy = true;
        }
        if look == Look::Glass {
            busy |= self.drop.advance(dt, self.pointer, self.scale);
        }
        // What was stirred settles; it does not swell on by itself.
        self.stir *= (-dt * 1.6).exp();
        if self.stir < 0.02 {
            self.stir = 0.0;
        } else {
            self.time += dt;
            busy = true;
        }
        self.hits
            .retain(|hit| now.duration_since(hit.at).as_secs_f32() < land_paint::hit_life(look));
        busy || !self.hits.is_empty()
    }
}

/// A smooth line through the samples that never swings past them (monotone
/// cubic), so no band gets a negative thickness.
fn curve(points: &[f32; POINTS], t: f32) -> f32 {
    let i = (t.floor() as usize).min(POINTS - 2);
    let u = t - i as f32;
    let at = |i: isize| points[i.clamp(0, POINTS as isize - 1) as usize];
    let i = i as isize;
    let slope = |i: isize| {
        let (a, b) = (at(i) - at(i - 1), at(i + 1) - at(i));
        if a * b <= 0.0 {
            0.0
        } else {
            2.0 * a * b / (a + b)
        }
    };
    let (a, b) = (at(i), at(i + 1));
    let (u2, u3) = (u * u, u * u * u);
    (2.0 * u3 - 3.0 * u2 + 1.0) * a
        + (u3 - 2.0 * u2 + u) * slope(i)
        + (3.0 * u2 - 2.0 * u3) * b
        + (u3 - u2) * slope(i + 1)
}

/// The figures above the picture, and a new sample when a second has gone by.
/// Called from the refresh of the main window.
pub fn publish(g: &Rc<Gui>, ui: &crate::AppWindow, tasks: &[TaskSnapshot]) {
    let page = ui.global::<crate::LandPage>();
    let files: Vec<(u64, &str, f64)> = tasks
        .iter()
        .filter(|t| t.state == TaskState::Downloading)
        .map(|t| (t.id, t.filename.as_str(), t.speed_bps.max(0.0)))
        .collect();
    let (stepped, open) = {
        let mut land = g.land.borrow_mut();
        land.gifts = tasks
            .iter()
            .filter(|t| t.state == TaskState::Completed)
            .count();
        let stepped = land.sample(Instant::now(), &files, |id| {
            tasks
                .iter()
                .any(|t| t.id == id && t.state == TaskState::Completed)
        });
        (stepped, !files.is_empty() || !land.empty())
    };
    page.set_open(open);
    page.set_share(share(tasks));
    page.set_gifts(g.land.borrow().gifts.min(9) as i32);
    // Classic has no landscape.
    if !open || ui.get_theme_family() == crate::classic::FAMILY {
        return;
    }
    let vi = ui.get_language_index() == 1;
    let speed: f64 = files.iter().map(|f| f.2).sum();
    let (whole, part, unit) = split(&crate::num::human_speed(speed));
    page.set_speed(whole.into());
    page.set_tenths(part.into());
    page.set_unit(unit.into());
    page.set_summary(summary(tasks, speed, vi).into());
    if stepped {
        paint(g, ui);
    }
}

/// How far the running files are together, in steps of a fiftieth so the
/// lights are not drawn again for nothing. One when nothing runs.
fn share(tasks: &[TaskSnapshot]) -> f32 {
    let (done, all) = tasks
        .iter()
        .filter(|t| t.state == TaskState::Downloading)
        .filter_map(|t| Some((t.received, t.total_size?)))
        .fold((0.0, 0.0), |sum, (done, all)| {
            (sum.0 + done as f64, sum.1 + all as f64)
        });
    if all <= 0.0 {
        return 1.0;
    }
    ((done / all * 50.0).floor() / 50.0).clamp(0.0, 1.0) as f32
}

/// "55,23 MiB/s" as "55", ",2" and "MiB/s".
fn split(speed: &str) -> (String, String, String) {
    let (figure, unit) = speed.split_once(' ').unwrap_or((speed, ""));
    if figure.starts_with('-') {
        return ("0".into(), String::new(), unit.into());
    }
    let at = figure.find([',', '.']).unwrap_or(figure.len());
    let part: String = figure[at..].chars().take(2).collect();
    (figure[..at].into(), part, unit.into())
}

fn summary(tasks: &[TaskSnapshot], speed: f64, vi: bool) -> String {
    let running: Vec<&TaskSnapshot> = tasks
        .iter()
        .filter(|t| t.state == TaskState::Downloading)
        .collect();
    let files = match (running.len(), vi) {
        (n, true) => format!("{n} file"),
        (1, false) => "1 file".into(),
        (n, false) => format!("{n} files"),
    };
    // Without a size there is no end to name.
    let left: Option<u64> = running
        .iter()
        .map(|t| t.total_size.map(|size| size.saturating_sub(t.received)))
        .sum();
    match left {
        Some(left) if speed > 1.0 && !running.is_empty() => {
            let eta = usagi::util::human_eta(left as f64 / speed);
            if vi {
                format!("{files}, xong sau {eta}")
            } else {
                format!("{files}, done in {eta}")
            }
        }
        _ => files,
    }
}

/// Draws the picture for this moment, and keeps going while something moves.
fn paint(g: &Rc<Gui>, ui: &crate::AppWindow) {
    let page = ui.global::<crate::LandPage>();
    let style = Style::of(ui);
    let mut land = g.land.borrow_mut();
    if land.size.0 == 0 || land.size.1 == 0 || ui.get_view() != 0 || ui.get_library() == 2 {
        return;
    }
    let now = Instant::now();
    let tops = land.tops();
    let over = land.pointer.and_then(|(x, y)| land.under(&tops, x, y));
    let mut busy = land.advance(now, over.map(|(band, _)| band), style.look);
    if page.get_calm() {
        // Reduced motion: the last state at once.
        busy = false;
        let row = land.row;
        for (i, band) in land.bands.iter_mut().enumerate() {
            let hot = match over {
                Some((over, _)) => over == i,
                None => row == Some(band.id),
            };
            band.hot = if hot { 1.0 } else { 0.0 };
            band.finished = None;
        }
        land.hits.clear();
        land.stir = 0.0;
        let pointer = land.pointer;
        land.drop.rest(pointer);
    }

    land.painted = Some(style);
    if let Some(picture) = picture(&land, &tops, style, now) {
        page.set_picture(image(picture));
    }
    let cost = now.elapsed();
    describe(&page, &land, over, ui.get_language_index() == 1);

    if busy && !land.timer.running() {
        // Half of the time stays free for the rest of the window.
        let pause = FRAME.max(cost * 2);
        let weak = Rc::downgrade(g);
        land.timer
            .start(slint::TimerMode::Repeated, pause, move || {
                if let Some(g) = weak.upgrade() {
                    if let Some(ui) = g.ui.upgrade() {
                        paint(&g, &ui);
                    }
                }
            });
    } else if !busy {
        land.timer.stop();
    }
}

/// Who stands on the landscape in a theme of a season.
fn cast(look: Look) -> props::Cast {
    match look {
        Look::Lacquer => props::TET,
        _ => props::CHRISTMAS,
    }
}

fn picture(
    land: &Land,
    tops: &[Vec<f32>],
    style: Style,
    now: Instant,
) -> Option<tiny_skia::Pixmap> {
    let age = |at: Instant| now.duration_since(at).as_secs_f32();
    land_paint::draw(&Scene {
        width: land.size.0,
        height: land.size.1,
        scale: land.scale,
        look: style.look,
        dark: style.dark,
        accent: style.accent,
        tops,
        props: match style.look {
            Look::Wool | Look::Lacquer => {
                let (width, height) = (land.size.0 as f32, land.size.1 as f32);
                let (width, height) = (width / land.scale, height / land.scale);
                let cast = cast(style.look);
                match land.bare {
                    true => props::in_a_small_picture(cast, width),
                    false => props::on_the_landscape(cast, width, height, land.gifts),
                }
            }
            _ => Vec::new(),
        },
        slots: land.bands.iter().map(|b| b.slot).collect(),
        hot: land.bands.iter().map(|b| b.hot).collect(),
        finished: land
            .bands
            .iter()
            .map(|b| b.finished.map_or(1.0, |at| (age(at) / FINISH).min(1.0)))
            .collect(),
        lamp: land.lamp,
        stir: land.stir,
        time: land.time,
        hits: land
            .hits
            .iter()
            .map(|h| (h.x, h.y, h.band, age(h.at)))
            .collect(),
        drops: match style.look {
            Look::Glass if !land.bare => drops(land, tops, age),
            _ => Vec::new(),
        },
    })
}

/// A bead on every running file, where it is now, as big as the file is fast.
/// It swells and is gone when the file is done. And the drop at the pointer.
fn drops(land: &Land, tops: &[Vec<f32>], age: impl Fn(Instant) -> f32) -> Vec<lens::Drop> {
    let scale = land.scale;
    let x = land.size.0 as f32 - 34.0 * scale;
    let column = x.max(0.0) as usize;
    let mut floor = land.size.1 as f32;
    let mut out = Vec::new();
    for (band, top) in land.bands.iter().zip(tops) {
        let y = top[column.min(top.len() - 1)];
        let thick = (floor - y) / scale;
        floor = y;
        let burst = band.finished.map_or(1.0, |at| (age(at) / FINISH).min(1.0));
        let grown = 1.0 + 0.5 * (burst * std::f32::consts::PI).sin();
        // A thread of a band carries nothing.
        let there = ((thick - 1.0) / 5.0).clamp(0.0, 1.0);
        let radius = (6.0 + thick * 0.09).min(13.0) * grown * there * scale;
        out.push(lens::Drop {
            x,
            // Clear of the words under the link field.
            y: y.max(80.0 * scale + radius),
            radius,
            pull: (0.0, 0.0),
        });
    }
    out.push(land.drop.drop(scale));
    out
}

/// A minute of sample figures, for the pictures of the main window.
#[cfg(test)]
pub fn show_sample(
    ui: &crate::AppWindow,
    size: (u32, u32),
    scale: f32,
    files: &[(&str, f32)],
    figures: [&str; 4],
) -> Vec<(i32, slint::Color)> {
    let mut land = Land {
        size,
        scale,
        gifts: 2,
        ..Default::default()
    };
    for (i, (name, speed)) in files.iter().enumerate() {
        land.add(i as u64 + 1, name);
        let start = [4, 18, 34, 40][i];
        for (s, sample) in land.bands[i].speeds.iter_mut().enumerate().skip(start) {
            let (t, phase) = (s as f32, i as f32 * 2.1);
            let wave =
                1.0 + 0.22 * (t * 0.21 + phase).sin() + 0.13 * (t * 0.53 + phase * 2.0).sin();
            *sample = speed * wave * ((s - start) as f32 / 6.0).min(1.0);
        }
    }
    let style = Style::of(ui);
    let page = ui.global::<crate::LandPage>();
    if let Some(picture) = picture(&land, &land.tops(), style, Instant::now()) {
        page.set_picture(image(picture));
    }
    page.set_open(true);
    page.set_share(0.61);
    page.set_speed(figures[0].into());
    page.set_tenths(figures[1].into());
    page.set_unit(figures[2].into());
    page.set_summary(figures[3].into());
    land.bands
        .iter()
        .map(|b| (b.slot as i32 + 1, style.colour(b.slot)))
        .collect()
}

/// What the pointer is on: "ubuntu.iso", "23 seconds ago: 30.4 MiB/s".
fn describe(
    page: &crate::LandPage<'_>,
    land: &Land,
    over: Option<(usize, usize)>,
    vietnamese: bool,
) {
    let Some((band, ago)) = over else {
        page.set_tip_title("".into());
        return;
    };
    let band = &land.bands[band];
    let speed = crate::num::human_speed(band.speeds[POINTS - 1 - ago] as f64);
    let when = match (ago, vietnamese) {
        (0, true) => "Bây giờ".to_string(),
        (0, false) => "Now".to_string(),
        (n, true) => format!("{n} giây trước"),
        (1, false) => "1 second ago".to_string(),
        (n, false) => format!("{n} seconds ago"),
    };
    let title = if band.id != OTHERS {
        band.name.as_str()
    } else if vietnamese {
        "Các file khác"
    } else {
        "Other files"
    };
    page.set_tip_title(title.into());
    page.set_tip_text(format!("{when}: {speed}").into());
}

/// Colour of a band, for the mark in front of the file in the list.
pub fn swatch(g: &Gui, id: u64) -> Option<(i32, slint::Color)> {
    let land = g.land.borrow();
    let slot = land.colour_of(id)?;
    Some((slot as i32 + 1, land.painted?.colour(slot)))
}

/// How far a file is, in the material of the theme.
fn bar(width: f32, height: f32, scale: f32, done: f32, slot: i32, style: Style) -> slint::Image {
    let pixels = |v: f32| (v * scale).round().max(1.0) as u32;
    land_paint::bar(&land_paint::Bar {
        width: pixels(width),
        height: pixels(height),
        scale,
        look: style.look,
        dark: style.dark,
        colour: land_paint::mark(slot, style.look, style.dark, style.accent),
        done,
        rests: slot < 0,
    })
    .map(image)
    .unwrap_or_default()
}

/// A theme as a small picture: its ground, and three files on it.
fn sample(theme: i32, size: (f32, f32), scale: f32, dark: bool, accent: [u8; 3]) -> slint::Image {
    let look = Look::of_theme(theme);
    let pixels = |v: f32| (v * scale).round().max(1.0) as u32;
    if look == Look::Classic {
        return crate::classic::sample(pixels(size.0), pixels(size.1), scale, dark, accent);
    }
    let mut land = Land {
        size: (pixels(size.0), pixels(size.1)),
        scale: scale * 0.6,
        bare: true,
        ..Default::default()
    };
    let speeds: [(f32, fn(f32) -> f32); 3] = [
        (0.0, |t| 1.0 + 0.3 * (t * 0.16).sin()),
        (14.0, |t| 0.8 + 0.3 * (t * 0.2 + 2.0).sin()),
        (30.0, |t| 0.6 + 0.2 * (t * 0.24 + 4.0).sin()),
    ];
    for (i, (start, speed)) in speeds.into_iter().enumerate() {
        land.add(i as u64 + 1, "");
        for (s, sample) in land.bands[i].speeds.iter_mut().enumerate() {
            let t = s as f32;
            *sample = speed(t) * ((t - start) / 10.0).clamp(0.0, 1.0);
        }
    }
    let style = Style { look, dark, accent };
    let Some(picture) = picture(&land, &land.tops(), style, Instant::now()) else {
        return slint::Image::default();
    };
    let ground: [u32; 2] = match theme {
        1 => [0xeef2f7, 0x161b25],
        2 => [0xe6eefc, 0x141a2a],
        3 => [0xf3e9d6, 0x261c12],
        4 => [0xf5f2ea, 0x18181b],
        5 => [0xf6efe4, 0x10261f],
        6 => [0xf3ecdd, 0x170c0a],
        _ => [0xf5f2ed, 0x191614],
    };
    let [_, r, g, b] = ground[usize::from(dark)].to_be_bytes();
    let Some(mut out) = tiny_skia::Pixmap::new(picture.width(), picture.height()) else {
        return slint::Image::default();
    };
    out.fill(tiny_skia::Color::from_rgba8(r, g, b, 255));
    out.draw_pixmap(
        0,
        0,
        picture.as_ref(),
        &Default::default(),
        Default::default(),
        None,
    );
    image(out)
}

/// An evening of the season, for a page with nothing on it.
fn evening(
    look: Look,
    size: (f32, f32),
    scale: f32,
    dark: bool,
    gifts: usize,
) -> Option<slint::Image> {
    let pixels = |v: f32| (v * scale).round().max(1.0) as u32;
    let (width, height) = (pixels(size.0), pixels(size.1));
    let tops = noel::hills(width, height, scale);
    let scene = land_paint::Scene {
        width,
        height,
        scale,
        look,
        dark,
        accent: [0; 3],
        tops: &tops,
        props: props::on_the_empty_page(cast(look), size.0, gifts),
        slots: vec![0, 1],
        hot: vec![0.0; 2],
        finished: vec![1.0; 2],
        lamp: (0.0, 0.0, 0.0),
        stir: 0.0,
        time: 0.0,
        hits: Vec::new(),
        drops: Vec::new(),
    };
    land_paint::draw(&scene).map(image)
}

/// Steps in the width of a file; finer ones cannot be seen.
const PARTS_WIDTH: u64 = 2000;
/// Neighbours are taken together beyond this many parts.
const PARTS_MOST: usize = 48;

/// The parts of a file for the page: "size,done" of each. It only changes
/// when the picture would.
pub fn parts_text(parts: &[(u64, u64)]) -> String {
    let total: u64 = parts.iter().map(|p| p.0).sum();
    if total == 0 {
        return String::new();
    }
    let steps = |v: u64| (u128::from(v) * u128::from(PARTS_WIDTH) / u128::from(total)) as u64;
    parts
        .chunks(parts.len().div_ceil(PARTS_MOST))
        .map(|some| {
            let size: u64 = some.iter().map(|p| p.0).sum();
            let done: u64 = some.iter().map(|p| p.1).sum();
            format!("{},{}", steps(size).max(1), steps(done))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn read_parts(text: &str) -> Vec<(u32, u32)> {
    text.split(' ')
        .filter_map(|part| {
            let (size, done) = part.split_once(',')?;
            Some((size.parse().ok()?, done.parse().ok()?))
        })
        .collect()
}

/// Pictures that only depend on what they are asked for.
pub fn wire_pictures(page: &crate::LandPage<'_>) {
    page.on_bar(|width, height, scale, done, slot, theme, dark, ink| {
        let look = Look::of_theme(theme);
        let accent = rgb(ink);
        bar(
            width,
            height,
            scale,
            done,
            slot,
            Style { look, dark, accent },
        )
    });
    page.on_parts(|spec, width, height, scale, theme, dark, ink, accent| {
        let look = Look::of_theme(theme);
        let colour = match look {
            Look::Plain => rgb(ink),
            _ => land_paint::colour(0, look, dark, rgb(accent)),
        };
        let pixels = |v: f32| (v * scale).round().max(1.0) as u32;
        let bar = land_paint::Bar {
            width: pixels(width),
            height: pixels(height),
            scale,
            look,
            dark,
            colour,
            done: 0.0,
            rests: false,
        };
        land_paint::parts(&bar, &read_parts(&spec))
            .map(image)
            .unwrap_or_default()
    });
    page.on_sample(|theme, width, height, scale, dark, accent| {
        sample(theme, (width, height), scale, dark, rgb(accent))
    });
    page.on_lights(|theme, width, scale, dark, share| {
        let picture = match Look::of_theme(theme) {
            Look::Lacquer => tet::bough(width, scale, dark, share),
            _ => noel::lights(width, scale, dark, share),
        };
        picture.map(image).unwrap_or_default()
    });
    page.on_evening(|theme, width, height, scale, dark, gifts| {
        let gifts = usize::try_from(gifts).unwrap_or(0);
        evening(Look::of_theme(theme), (width, height), scale, dark, gifts).unwrap_or_default()
    });
    page.on_hat(|theme, side, scale, dark| {
        let picture = match Look::of_theme(theme) {
            Look::Lacquer => tet::flower(side, scale, dark),
            _ => props::hat_alone(side, scale),
        };
        picture.map(image).unwrap_or_default()
    });
}

pub fn wire(ui: &crate::AppWindow, gui: &Rc<Gui>) {
    let page = ui.global::<crate::LandPage>();
    let again = |g: &Rc<Gui>| {
        if let Some(ui) = g.ui.upgrade() {
            paint(g, &ui);
        }
    };
    wire_pictures(&page);
    let g = gui.clone();
    page.on_sized(move |width, height, scale| {
        {
            let mut land = g.land.borrow_mut();
            let pixels = |v: f32| (v * scale).round().max(0.0) as u32;
            let size = (pixels(width), pixels(height));
            land.size = size;
            land.scale = scale;
        }
        again(&g);
    });
    let g = gui.clone();
    page.on_pointed(move |x, y| {
        {
            let mut land = g.land.borrow_mut();
            let scale = land.scale;
            if land.pointer.is_none() && land.lamp.2 == 0.0 {
                land.moved = Instant::now();
            }
            let to = (x * scale, y * scale);
            if let Some(from) = land.pointer {
                let way = ((to.0 - from.0).abs() + (to.1 - from.1).abs()) / scale;
                land.stir = (land.stir + way / 60.0).min(1.0);
            }
            land.pointer = Some(to);
            // The running timer draws the next picture.
            if land.timer.running() {
                return;
            }
        }
        again(&g);
    });
    let g = gui.clone();
    page.on_pressed(move |x, y| {
        {
            let mut land = g.land.borrow_mut();
            let (x, y) = (x * land.scale, y * land.scale);
            let tops = land.tops();
            let Some((band, _)) = land.under(&tops, x, y) else {
                return;
            };
            // Pressed flat, the drop springs back.
            land.drop.swell -= 9.0;
            land.hits.push(Hit {
                x,
                y,
                band,
                at: Instant::now(),
            });
        }
        again(&g);
    });
    let g = gui.clone();
    page.on_left(move || {
        g.land.borrow_mut().pointer = None;
        again(&g);
    });
    let g = gui.clone();
    page.on_row_hovered(move |key, on| {
        {
            let id = key.parse::<u64>().ok();
            let mut land = g.land.borrow_mut();
            if on {
                land.row = id;
            } else if land.row == id {
                land.row = None;
            } else {
                return;
            }
        }
        again(&g);
    });
    let g = gui.clone();
    page.on_repaint(move || again(&g));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn land(width: u32, height: u32) -> Land {
        Land {
            size: (width, height),
            ..Default::default()
        }
    }

    fn run(land: &mut Land, start: Instant, seconds: u64, files: &[(u64, &str, f64)]) {
        for s in 0..seconds {
            land.sample(start + Duration::from_secs(s), files, |_| false);
        }
    }

    #[test]
    fn one_sample_a_second_and_a_band_for_each_file() {
        let t = Instant::now();
        let mut land = land(120, 100);
        let files = [(1, "a.iso", 30.0), (2, "b.mp4", 10.0)];
        assert!(land.sample(t, &files, |_| false));
        assert!(!land.sample(t + Duration::from_millis(400), &files, |_| false));
        assert!(land.sample(t + Duration::from_millis(1000), &files, |_| false));
        assert_eq!(land.bands.len(), 2);
        assert_eq!(land.bands[0].speeds[POINTS - 1], 30.0);
        assert_eq!(land.bands[0].speeds[POINTS - 2], 30.0);
        assert_eq!(land.bands[0].speeds[POINTS - 3], 0.0);
    }

    #[test]
    fn a_paused_file_thins_out_and_leaves_after_a_minute() {
        let t = Instant::now();
        let mut land = land(120, 100);
        run(&mut land, t, 10, &[(1, "a", 30.0)]);
        run(&mut land, t + Duration::from_secs(10), 50, &[]);
        assert!(!land.empty(), "its last seconds are still on screen");
        run(&mut land, t + Duration::from_secs(60), 12, &[]);
        assert!(land.empty());
    }

    #[test]
    fn a_colour_stays_with_its_file_and_a_free_one_is_used_again() {
        let t = Instant::now();
        let mut land = land(120, 100);
        run(
            &mut land,
            t,
            2,
            &[(1, "a", 1.0), (2, "b", 1.0), (3, "c", 1.0)],
        );
        let third = land.colour_of(3);
        run(&mut land, t + Duration::from_secs(2), 62, &[(3, "c", 1.0)]);
        assert_eq!(land.colour_of(3), third);
        assert_eq!(land.colour_of(1), None);
        run(
            &mut land,
            t + Duration::from_secs(64),
            1,
            &[(3, "c", 1.0), (9, "z", 1.0)],
        );
        assert_eq!(land.colour_of(9), Some(0));
    }

    #[test]
    fn many_files_share_the_last_band() {
        let t = Instant::now();
        let mut land = land(120, 100);
        let files: Vec<(u64, &str, f64)> = (1..=9).map(|id| (id, "f", 10.0)).collect();
        run(&mut land, t, 3, &files);
        assert_eq!(land.bands.len(), OWN + 1);
        let others = land.bands.last().unwrap();
        assert_eq!(others.id, OTHERS);
        assert_eq!(others.speeds[POINTS - 1], 50.0);
    }

    #[test]
    fn bands_never_cross_and_stay_under_the_figures() {
        let t = Instant::now();
        let mut land = land(300, 200);
        for s in 0..POINTS as u64 {
            let wave = if s % 7 < 3 { 0.0 } else { 40.0 };
            let files = [(1, "a", wave), (2, "b", 25.0), (3, "c", 40.0 - wave)];
            land.sample(t + Duration::from_secs(s), &files, |_| false);
        }
        let tops = land.tops();
        for x in 0..=300 {
            assert!(tops[0][x] <= 200.0);
            assert!(tops[1][x] <= tops[0][x] + 0.01, "column {x}");
            assert!(tops[2][x] <= tops[1][x] + 0.01, "column {x}");
            assert!(tops[2][x] >= 200.0 * 0.43, "column {x} reaches the figures");
        }
    }

    #[test]
    fn the_pointer_finds_the_file_and_the_second() {
        let t = Instant::now();
        let mut land = land(600, 100);
        run(&mut land, t, 70, &[(1, "a", 30.0), (2, "b", 30.0)]);
        let tops = land.tops();
        assert_eq!(land.under(&tops, 599.0, 99.0), Some((0, 0)));
        assert_eq!(land.under(&tops, 300.0, 50.0), Some((1, 30)));
        assert_eq!(land.under(&tops, 300.0, 5.0), None, "the sky is nobody's");
    }

    #[test]
    fn it_comes_to_rest() {
        let mut land = land(100, 100);
        run(&mut land, Instant::now(), 3, &[(1, "a", 1.0)]);
        land.pointer = Some((50.0, 90.0));
        let mut now = Instant::now();
        let mut frames = 0;
        while land.advance(now, Some(0), Look::Plain) {
            now += FRAME;
            frames += 1;
            assert!(frames < 90, "never rests");
        }
        assert_eq!((land.bands[0].hot, land.lamp.2), (1.0, 1.0));
    }

    #[test]
    fn the_drop_lags_stretches_and_comes_to_rest() {
        let mut lens = Lens::default();
        let frame = |lens: &mut Lens, to| lens.advance(0.016, to, 1.0);
        while frame(&mut lens, Some((100.0, 60.0))) {}
        assert_eq!((lens.at, lens.size), ((100.0, 60.0), 1.0));

        for _ in 0..4 {
            assert!(frame(&mut lens, Some((400.0, 60.0))));
        }
        assert!(lens.at.0 > 100.0 && lens.at.0 < 400.0, "{:?}", lens.at);
        let drop = lens.drop(1.0);
        assert!(drop.pull.0 > 0.05 && drop.pull.1 == 0.0, "{drop:?}");

        lens.swell -= 9.0;
        let mut frames = 0;
        while frame(&mut lens, Some((400.0, 60.0))) {
            frames += 1;
            assert!(frames < 120, "never rests");
        }
        while frame(&mut lens, None) {
            frames += 1;
            assert!(frames < 200, "never leaves");
        }
        assert_eq!(lens.drop(1.0).radius, 0.0);
    }

    #[test]
    fn a_bead_stays_off_the_words_above() {
        let mut land = land(1000, 264);
        run(
            &mut land,
            Instant::now(),
            60,
            &[(1, "a", 9.0), (2, "b", 9.0)],
        );
        let beads = drops(&land, &land.tops(), |_| 1.0);
        assert!(beads[1].radius > 5.0);
        assert!(beads
            .iter()
            .all(|b| b.radius == 0.0 || b.y - b.radius >= 80.0));
    }

    #[test]
    fn a_time_away_is_not_drawn_as_one_second() {
        let t = Instant::now();
        let mut land = land(100, 100);
        run(&mut land, t, 5, &[(1, "a", 9.0)]);
        land.sample(t + Duration::from_secs(4000), &[(1, "a", 7.0)], |_| false);
        let speeds = &land.bands[0].speeds;
        assert_eq!(speeds[POINTS - 1], 7.0);
        assert!(speeds.iter().take(POINTS - 1).all(|s| *s == 0.0));
    }

    #[test]
    fn the_parts_of_a_file_survive_the_trip_to_the_page() {
        let gib = 1 << 30;
        let text = parts_text(&[(gib, gib), (gib, gib / 2), (2 * gib, 0)]);
        assert_eq!(read_parts(&text), [(500, 500), (500, 250), (1000, 0)]);
        let many = vec![(gib, gib / 4); 500];
        let few = read_parts(&parts_text(&many));
        assert!(few.len() <= PARTS_MOST);
        assert!(few.iter().all(|(size, done)| done * 4 <= *size));
        assert_eq!(parts_text(&[]), "");
    }

    #[test]
    fn the_figure_comes_apart_in_both_languages() {
        let parts = |text| split(text);
        assert_eq!(
            parts("55,23 MiB/s"),
            ("55".into(), ",2".into(), "MiB/s".into())
        );
        assert_eq!(parts("7.90 KiB/s").1, ".9");
        assert_eq!(parts("-- B/s").0, "0");
        assert_eq!(parts("812 B/s"), ("812".into(), "".into(), "B/s".into()));
    }
}
