//! Moves the scene of the setup window: it follows the work, never runs ahead of
//! it, and holds the words back until the picture has come to the same point.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use cino_ui::scene::stage::State;
use cino_ui::sound::Cue;
use slint::{ComponentHandle as _, Image, Rgba8Pixel, SharedPixelBuffer, Timer, TimerMode};
use tiny_skia::Pixmap;

use super::scene::{self, Pose, Scene};
use crate::logo::Look;
use crate::{SetupStage, SetupWindow};

/// What the window asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Wish {
    /// The kit's number of the theme.
    kind: i32,
    dark: bool,
    state: State,
    /// From 0 to 1, or below 0 when the work cannot say.
    progress: f32,
    /// Less motion: every change is there at once.
    reduced: bool,
}

/// The kit's themes in its order.
const LOOKS: [Look; 7] = [
    Look::Porcelain,
    Look::Glass,
    Look::Paper,
    Look::Ink,
    Look::Wool,
    Look::Lacquer,
    Look::Cinder,
];
const PAPER: i32 = 2;
const CHRISTMAS: i32 = 4;
const TET: i32 = 5;

/// Moves a pose towards what is asked.
#[derive(Clone, Debug)]
struct Director {
    pose: Pose,
    /// What the words may say by now.
    shown: State,
}

/// How much of the rabbit is finished in a second, at most: while files are
/// copied, once they all are, and backwards.
const PACE: f32 = 0.6;
const HURRY: f32 = 1.1;
const BACK: f32 = 1.4;
/// Without a number from the work the scene slows down towards this point.
const WAITS: f32 = 0.9;
/// Seconds for the last thing to fall into place, and for the rabbit to leave.
const END: f32 = 0.45;
const LEAVE: f32 = 0.4;

impl Director {
    fn new(state: State) -> Self {
        let whole = matches!(state, State::Done | State::Remove);
        let rest = if whole { 1.0 } else { 0.0 };
        Self {
            pose: Pose {
                fill: rest,
                end: rest,
                gone: if state == State::Removed { 1.0 } else { 0.0 },
            },
            shown: state,
        }
    }

    /// `dt` is in seconds. Says whether anything changed.
    fn step(&mut self, dt: f32, wish: &Wish, mut sound: impl FnMut(Cue)) -> bool {
        let before = (self.pose, self.shown);
        let dt = if wish.reduced { 1e3 } else { dt };
        let p = &mut self.pose;
        match wish.state {
            State::Start | State::Upgrade => {
                *p = Pose::default();
                self.shown = wish.state;
            }
            State::Working => {
                *p = Pose {
                    fill: p.fill,
                    ..Pose::default()
                };
                let goal = if wish.progress < 0.0 {
                    WAITS
                } else {
                    wish.progress
                };
                // Closer to the goal it goes slower, and it never goes back.
                let by = ((goal - p.fill) * dt * 1.5).min(PACE * dt);
                p.fill = (p.fill + by.max(0.0)).min(goal.max(p.fill));
                self.shown = wish.state;
            }
            State::Done => {
                p.gone = 0.0;
                p.fill = (p.fill + dt * HURRY).min(1.0);
                if p.fill >= 1.0 {
                    p.end = (p.end + dt / END).min(1.0);
                }
                if self.shown != State::Done {
                    // The work may have ended before there was a scene to show it.
                    self.shown = State::Working;
                    if p.end >= 1.0 {
                        self.shown = State::Done;
                        sound(Cue::Success);
                    }
                }
            }
            State::Failed => {
                if self.shown != State::Failed {
                    sound(Cue::Error);
                }
                self.shown = wish.state;
                p.end = 0.0;
                p.fill = (p.fill - dt * BACK).max(0.0);
            }
            State::Remove => *self = Self::new(State::Remove),
            State::Removing | State::Removed => {
                if self.shown == State::Remove {
                    sound(Cue::Lift);
                    self.shown = State::Removing;
                }
                p.end = 0.0;
                p.fill = (p.fill - dt * BACK).max(0.0);
                if p.fill <= 0.0 && wish.state == State::Removed {
                    p.gone = (p.gone + dt / LEAVE).min(1.0);
                    if p.gone >= 1.0 && self.shown != State::Removed {
                        self.shown = State::Removed;
                        sound(Cue::Close);
                    }
                }
            }
        }
        before != (self.pose, self.shown)
    }
}

/// What a scene was painted for: theme, dark, scale in percent.
type Made = (i32, bool, u32);
type Buffer = SharedPixelBuffer<Rgba8Pixel>;

/// Keep it as long as the window.
pub struct Stage(Rc<Inner>);

struct Inner {
    ui: slint::Weak<SetupWindow>,
    timer: Timer,
    live: RefCell<Live>,
}

struct Live {
    director: Option<Director>,
    last: Instant,
    painting: Option<(Made, Receiver<Option<Scene>>)>,
    scene: Option<(Made, Scene)>,
    /// Could not be painted. The words go on without a picture.
    lost: Option<Made>,
    thumbs: Option<(bool, Receiver<Vec<Buffer>>)>,
    thumbs_dark: Option<bool>,
    frame: Option<Pixmap>,
    /// The last frame of another theme, and how far the new one has replaced it.
    before: Option<(Pixmap, f32)>,
    /// What a frame costs.
    drawing: Duration,
}

/// Seconds a change of theme takes.
const CHANGE: f32 = 0.24;
/// The side of a round picture in the row of themes, in pixels of the window.
const THUMB: f32 = 52.0;

impl Stage {
    pub fn new(ui: &SetupWindow) -> Self {
        let inner = Rc::new(Inner {
            ui: ui.as_weak(),
            timer: Timer::default(),
            live: RefCell::new(Live {
                director: None,
                last: Instant::now(),
                painting: None,
                scene: None,
                lost: None,
                thumbs: None,
                thumbs_dark: None,
                frame: None,
                before: None,
                drawing: Duration::ZERO,
            }),
        });
        let stage = ui.global::<SetupStage>();
        stage.on_wake({
            let weak = Rc::downgrade(&inner);
            move || Inner::wake(&weak)
        });
        stage.set_bound(true);
        Inner::wake(&Rc::downgrade(&inner));
        Self(inner)
    }

    /// Draws at once where the scene comes to rest. For pictures and tests.
    #[cfg(test)]
    pub fn still(&self) {
        let Some((ui, wish, made)) = self.0.wish() else {
            return;
        };
        self.0.timer.stop();
        let mut director = Director::new(wish.state);
        let rest = Wish {
            reduced: true,
            ..wish
        };
        while director.step(0.0, &rest, |_| {}) {}
        tell(&ui, &wish, director.shown);
        let scene = paint(made).expect("the layers of the scene");
        let frame = scene.paint(director.pose);
        let stage = ui.global::<SetupStage>();
        stage.set_scene(Image::from_rgba8_premultiplied(scene::buffer(&frame)));
        show_thumbs(&ui, thumbs(wish.dark, made.2));
    }
}

fn paint((kind, dark, percent): Made) -> Option<Scene> {
    Scene::new(look(kind), dark, percent as f32 / 100.0)
}

fn look(kind: i32) -> Look {
    LOOKS[kind.clamp(0, 6) as usize]
}

fn thumbs(dark: bool, percent: u32) -> Vec<Buffer> {
    let size = (THUMB * percent as f32 / 100.0) as u32;
    LOOKS
        .iter()
        .filter_map(|look| Some(scene::buffer(&scene::thumb(*look, dark, size)?)))
        .collect()
}

fn show_thumbs(ui: &SetupWindow, thumbs: Vec<Buffer>) {
    let images: Vec<Image> = thumbs
        .into_iter()
        .map(Image::from_rgba8_premultiplied)
        .collect();
    ui.global::<SetupStage>()
        .set_thumbs(slint::ModelRc::from(images.as_slice()));
}

/// Hands the words and their colours over.
fn tell(ui: &SetupWindow, wish: &Wish, shown: State) {
    let stage = ui.global::<SetupStage>();
    stage.set_shown(shown as i32);
    // The kit's words for its own scenes do not fit two of ours: before the work
    // its Christmas is a present to unwrap, and its Tết is a night in both modes.
    // Paper has the brown and red that these need.
    let waits = matches!(shown, State::Start | State::Upgrade);
    let words = match wish.kind {
        CHRISTMAS if waits => PAPER,
        TET if !wish.dark => PAPER,
        kind => kind,
    };
    stage.set_seen(words);
    stage.set_seen_dark(wish.dark);
}

impl Inner {
    fn wish(&self) -> Option<(SetupWindow, Wish, Made)> {
        let ui = self.ui.upgrade()?;
        let stage = ui.global::<SetupStage>();
        let wish = Wish {
            kind: stage.get_look(),
            dark: stage.get_dark(),
            state: State::from_index(stage.get_state()),
            progress: stage.get_progress(),
            reduced: stage.get_reduced(),
        };
        let scale = ui.window().scale_factor().clamp(1.0, 2.0);
        let made = (wish.kind, wish.dark, (scale * 100.0) as u32);
        Some((ui, wish, made))
    }

    fn wake(weak: &Weak<Self>) {
        let Some(inner) = weak.upgrade() else { return };
        if inner.timer.running() {
            return;
        }
        if let Ok(mut live) = inner.live.try_borrow_mut() {
            live.last = Instant::now();
        }
        let weak = weak.clone();
        inner
            .timer
            .start(TimerMode::Repeated, Duration::from_millis(16), move || {
                if let Some(inner) = weak.upgrade() {
                    inner.tick();
                }
            });
    }

    fn tick(&self) {
        let Some((ui, wish, made)) = self.wish() else {
            self.timer.stop();
            return;
        };
        let mut live = self.live.borrow_mut();
        let live = &mut *live;
        let mut dirty = live.collect(&ui, &wish, made);

        let now = Instant::now();
        let dt = now.duration_since(live.last).as_secs_f32().min(0.05);
        live.last = now;
        let mut moving = live.painting.is_some() || live.thumbs.is_some();
        // The words keep the colours of the scene on show until the next is ready.
        let on_show = live.scene.as_ref().map(|((kind, dark, _), _)| Wish {
            kind: *kind,
            dark: *dark,
            ..wish
        });
        let director = live
            .director
            .get_or_insert_with(|| Director::new(wish.state));
        // Nothing moves before there is something to see.
        if on_show.is_some() || live.lost.is_some() {
            let sounds = ui.global::<SetupStage>().get_sounds();
            let moved = director.step(dt, &wish, |cue| {
                if sounds {
                    cino_ui::sound::slint_play(wish.kind, cue as i32);
                }
            });
            dirty |= moved;
            moving |= moved;
        }
        tell(&ui, on_show.as_ref().unwrap_or(&wish), director.shown);
        if let Some((_, change)) = &mut live.before {
            *change += dt / CHANGE;
            if *change >= 1.0 || wish.reduced {
                live.before = None;
            }
            dirty = true;
            moving = true;
        }
        if dirty {
            let frame = live
                .scene
                .as_ref()
                .map(|(_, scene)| scene.paint(director.pose));
            if let Some(frame) = frame {
                let mut shown = scene::buffer(&frame);
                if let Some((before, change)) = &live.before {
                    cross(shown.make_mut_bytes(), before.data(), *change);
                }
                ui.global::<SetupStage>()
                    .set_scene(Image::from_rgba8_premultiplied(shown));
                live.frame = Some(frame);
            }
            live.drawing = now.elapsed();
        }
        if !moving {
            self.timer.stop();
            return;
        }
        // The window needs time for more than the scene.
        let pace = (live.drawing * 2).clamp(Duration::from_millis(16), Duration::from_millis(40));
        if self.timer.interval() != pace {
            self.timer.set_interval(pace);
        }
    }
}

impl Live {
    /// Asks threads for the pictures that are missing and takes those that are
    /// ready. Says whether there is a new scene to show.
    fn collect(&mut self, ui: &SetupWindow, wish: &Wish, made: Made) -> bool {
        let mut fresh = false;
        if let Some((what, ready)) = &self.painting {
            match ready.try_recv() {
                Ok(Some(scene)) => {
                    let before = self.scene.replace((*what, scene));
                    // Another size of the same scene just replaces it.
                    let other = before.is_some_and(|(old, _)| old.2 == what.2);
                    self.before = self.frame.take().filter(|_| other).map(|f| (f, 0.0));
                    fresh = true;
                    self.painting = None;
                }
                Ok(None) | Err(TryRecvError::Disconnected) => {
                    tracing::warn!(scene = ?what, "the setup scene was not painted");
                    self.lost = Some(*what);
                    self.painting = None;
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        let has = self.scene.as_ref().is_some_and(|(what, _)| *what == made);
        if !has && self.lost != Some(made) && self.painting.is_none() {
            self.painting = Some((made, on_thread(move || paint(made))));
        }
        if let Some((dark, ready)) = &self.thumbs {
            if let Ok(pictures) = ready.try_recv() {
                self.thumbs_dark = Some(*dark);
                self.thumbs = None;
                show_thumbs(ui, pictures);
            }
        } else if self.thumbs_dark != Some(wish.dark) {
            let dark = wish.dark;
            self.thumbs = Some((dark, on_thread(move || thumbs(dark, made.2))));
        }
        fresh
    }
}

fn on_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (send, ready) = channel();
    std::thread::spawn(move || {
        let _ = send.send(work());
    });
    ready
}

/// Lets `before` show through; `change` goes from 0 to 1.
fn cross(to: &mut [u8], before: &[u8], change: f32) {
    let new = (change.clamp(0.0, 1.0) * 256.0) as u32;
    for (to, old) in to.iter_mut().zip(before) {
        *to = ((u32::from(*to) * new + u32::from(*old) * (256 - new)) / 256) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wish(state: State, progress: f32) -> Wish {
        Wish {
            kind: 0,
            dark: false,
            state,
            progress,
            reduced: false,
        }
    }

    /// Runs until nothing moves, or for a minute; gives the seconds and the sounds.
    fn run(director: &mut Director, wish: &Wish) -> (f32, Vec<Cue>) {
        let (mut time, mut sounds) = (0.0, Vec::new());
        while time < 60.0 && director.step(1.0 / 60.0, wish, |cue| sounds.push(cue)) {
            time += 1.0 / 60.0;
        }
        (time, sounds)
    }

    #[test]
    fn the_rabbit_is_never_further_than_the_work() {
        let mut director = Director::new(State::Start);
        run(&mut director, &wish(State::Working, 0.4));
        assert!((director.pose.fill - 0.4).abs() < 0.01);
        // The number of the work may start again; the rabbit stays as it is.
        run(&mut director, &wish(State::Working, 0.1));
        assert!((director.pose.fill - 0.4).abs() < 0.01);
        run(&mut director, &wish(State::Working, -1.0));
        assert!(director.pose.fill < WAITS + 0.001);
        assert_eq!(director.shown, State::Working);
    }

    #[test]
    fn the_words_say_done_when_the_picture_is() {
        let mut director = Director::new(State::Start);
        // Work that ends before the first picture is never seen as such.
        director.step(0.01, &wish(State::Done, 1.0), |_| {});
        assert_eq!(director.shown, State::Working);
        let (time, sounds) = run(&mut director, &wish(State::Done, 1.0));
        assert_eq!((director.shown, sounds), (State::Done, vec![Cue::Success]));
        assert_eq!(director.pose, Director::new(State::Done).pose);
        // An update opens UDM again 3.2 seconds after its end.
        assert!(time < 2.0, "{time}");
    }

    #[test]
    fn a_failure_is_said_at_once_and_a_removal_ends_empty() {
        let mut director = Director::new(State::Start);
        run(&mut director, &wish(State::Working, 0.8));
        director.step(0.01, &wish(State::Failed, 0.8), |_| {});
        assert_eq!(director.shown, State::Failed);
        run(&mut director, &wish(State::Failed, 0.8));
        assert_eq!(director.pose, Pose::default());

        let mut director = Director::new(State::Remove);
        run(&mut director, &wish(State::Removing, -1.0));
        assert_eq!((director.shown, director.pose.gone), (State::Removing, 0.0));
        run(&mut director, &wish(State::Removed, -1.0));
        assert_eq!((director.shown, director.pose.gone), (State::Removed, 1.0));
    }

    #[test]
    fn less_motion_goes_straight_to_the_end() {
        let mut director = Director::new(State::Start);
        let calm = Wish {
            reduced: true,
            ..wish(State::Done, 1.0)
        };
        director.step(0.016, &calm, |_| {});
        assert_eq!(director.shown, State::Done);
    }
}
