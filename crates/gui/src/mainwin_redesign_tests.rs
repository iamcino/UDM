//! Main-window redesign contracts (claude-udm-ui-ux-redesign-20261215).
//!
//! Every assertion reads the real AppWindow: rendered pixels, measured text
//! or the callbacks a real pointer/key event reaches. Nothing here stubs the
//! layout it judges. Set UDM_REDESIGN_RENDER_DIR to keep the frames.
use crate::{AppWindow, I18n, StatusInfo, TaskRow, Theme};
use slint::platform::software_renderer::MinimalSoftwareWindow;
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, ModelRc, Rgb8Pixel, VecModel};
use std::{cell::RefCell, collections::BTreeSet, path::PathBuf, rc::Rc};

const CAPTION: u32 = 44;
/// The strip over the list while nothing runs: the link field and a line of
/// small print.
const HERO: u32 = 88;
/// The strip with the categories on the Completed page.
const CHIPS: u32 = 52;
const PAD: u32 = 16;
const GUTTER: u32 = 12;
// Column contract, right to left, from the right edge of the table.
const ACTIONS: u32 = 88;
const ADDED: u32 = 135;
const STATUS: u32 = 150;
const SIZE: u32 = 136;
// UdmState.accents in settings order: blue, green, orange, red (saved as pink), violet.
pub(crate) const ACCENTS: [(u8, u8, u8); 5] = [
    (0x1c, 0x48, 0xb8),
    (0x0d, 0x70, 0x48),
    (0xb8, 0x38, 0x0a),
    (0xa8, 0x14, 0x1a),
    (0x6a, 0x35, 0xa8),
];

struct Rig {
    ui: AppWindow,
    window: Rc<MinimalSoftwareWindow>,
    log: Rc<RefCell<Vec<&'static str>>>,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = self.ui.hide();
    }
}

struct Frame {
    px: Vec<Rgb8Pixel>,
    w: u32,
    h: u32,
}

impl Frame {
    fn at(&self, x: u32, y: u32) -> Rgb8Pixel {
        self.px[(y * self.w + x) as usize]
    }
}

fn rgb(p: Rgb8Pixel) -> (u8, u8, u8) {
    (p.r, p.g, p.b)
}

fn delta(a: Rgb8Pixel, b: Rgb8Pixel) -> u32 {
    (a.r.abs_diff(b.r) as u32)
        .max(a.g.abs_diff(b.g) as u32)
        .max(a.b.abs_diff(b.b) as u32)
}

fn ratio(a: (u8, u8, u8), b: (u8, u8, u8)) -> f64 {
    let lum = |c: (u8, u8, u8)| {
        let f = |v: u8| {
            let v = v as f64 / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(c.0) + 0.7152 * f(c.1) + 0.0722 * f(c.2)
    };
    let (a, b) = (lum(a), lum(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn row(id: i32, state: &str, label: &str) -> TaskRow {
    TaskRow {
        id: id as f32,
        key: id.to_string().into(),
        name: format!("{state}-sample.pdf").into(),
        state: state.into(),
        state_label: label.into(),
        percent: if state == "completed" { 1.0 } else { 0.5 },
        total_text: "6.20 GiB".into(),
        received_text: "2.17 GiB".into(),
        speed_text: if state == "downloading" {
            "254.5 KiB/s".into()
        } else {
            "".into()
        },
        created_text: "2026-12-15 16:07".into(),
        glyph: "PDF".into(),
        transport: "H2".into(),
        transport_label: "HTTP/2".into(),
        can_pause: state == "downloading",
        can_cancel: state == "downloading",
        can_resume: state == "paused",
        can_retry: state == "failed",
        can_open_file: state == "completed",
        can_open_folder: state == "completed",
        can_remove: true,
        ..Default::default()
    }
}

/// Text, theme and sample state for a window, whichever platform draws it.
pub(crate) fn fill(ui: &AppWindow, language: i32, theme: i32, rows: Vec<TaskRow>) {
    ui.global::<I18n>().on_translate(|key, language| {
        if language == 1 {
            crate::i18n::vi(key.as_str()).into()
        } else {
            key
        }
    });
    ui.set_language_index(language);
    ui.set_theme_pref(theme);
    ui.set_theme_index(theme);
    ui.invoke_apply_native_theme();
    ui.set_tasks(ModelRc::new(VecModel::from(rows)));
    ui.set_status(StatusInfo {
        completed_count: 3,
        speed_text: "0 B/s".into(),
        disk_text: "517.0 GiB free of 930.4 GiB".into(),
        disk_free_text: "517.0 GiB".into(),
        disk_note_text: if language == 1 {
            "trống trên 930.4 GiB"
        } else {
            "free of 930.4 GiB"
        }
        .into(),
        disk_fraction: 0.5,
        ..Default::default()
    });
}

fn rig(language: i32, theme: i32, rows: Vec<TaskRow>) -> Rig {
    crate::state::test_platform::install();
    let ui = AppWindow::new().unwrap();
    let window = crate::state::test_platform::latest_window();
    fill(&ui, language, theme, rows);
    let log: Rc<RefCell<Vec<&'static str>>> = Rc::default();
    macro_rules! note {
        ($($hook:ident => $name:literal),* $(,)?) => {$({
            let l = log.clone();
            ui.$hook(move |_| l.borrow_mut().push($name));
        })*};
    }
    macro_rules! note0 {
        ($($hook:ident => $name:literal),* $(,)?) => {$({
            let l = log.clone();
            ui.$hook(move || l.borrow_mut().push($name));
        })*};
    }
    note!(on_delete_file => "delete-file", on_remove => "remove", on_open_file => "open",
        on_open_folder => "folder", on_pause => "pause", on_cancel => "cancel");
    note0!(on_quick_add_requested => "quick-add", on_add_submitted => "add",
        on_clear_finished => "clear-finished", on_strip_resume => "strip-resume",
        on_strip_pause => "strip-pause", on_update_apply_clicked => "update");
    ui.set_view(0);
    ui.show().unwrap();
    Rig { ui, window, log }
}

pub(crate) fn samples() -> Vec<TaskRow> {
    vec![
        row(1, "completed", "Completed"),
        row(2, "downloading", "Downloading"),
        row(3, "paused", "Paused"),
        row(4, "failed", "Failed"),
    ]
}

impl Rig {
    fn frame(&self, tag: &str, w: u32, h: u32) -> Frame {
        self.draw(tag, w, h, true)
    }

    fn draw(&self, tag: &str, w: u32, h: u32, settle: bool) -> Frame {
        self.window.set_size(slint::PhysicalSize::new(w, h));
        let mut px = vec![Rgb8Pixel::default(); (w * h) as usize];
        for pass in 0..4 {
            self.window.request_redraw();
            assert!(self.window.draw_if_needed(|r| {
                r.render(&mut px, w as usize);
            }));
            if pass == 1 && settle {
                crate::state::test_platform::settle_animations();
            }
        }
        if let Some(dir) = std::env::var_os("UDM_REDESIGN_RENDER_DIR") {
            let dir = PathBuf::from(dir);
            std::fs::create_dir_all(&dir).unwrap();
            let bytes: Vec<_> = px.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
            image::save_buffer(
                dir.join(format!("{tag}.png")),
                &bytes,
                w,
                h,
                image::ColorType::Rgb8,
            )
            .unwrap();
        }
        Frame { px, w, h }
    }

    fn hover(&self, x: u32, y: u32) {
        self.window.dispatch_event(WindowEvent::PointerMoved {
            position: LogicalPosition::new(x as f32 + 0.5, y as f32 + 0.5),
        });
    }

    fn click(&self, x: u32, y: u32) {
        let position = LogicalPosition::new(x as f32 + 0.5, y as f32 + 0.5);
        self.window
            .dispatch_event(WindowEvent::PointerMoved { position });
        for event in [
            WindowEvent::PointerPressed {
                position,
                button: PointerEventButton::Left,
            },
            WindowEvent::PointerReleased {
                position,
                button: PointerEventButton::Left,
            },
        ] {
            self.window.dispatch_event(event);
        }
    }

    /// What a click at this point reaches, and nothing left over.
    fn hit(&self, x: u32, y: u32) -> Vec<&'static str> {
        self.log.borrow_mut().clear();
        self.click(x, y);
        std::mem::take(&mut *self.log.borrow_mut())
    }

    fn key(&self, text: slint::SharedString) {
        self.window
            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        self.window
            .dispatch_event(WindowEvent::KeyReleased { text });
        slint::platform::update_timers_and_animations();
    }

    /// The icons, the logo and the material, as the app hands them over.
    fn dress(&self) {
        let ui = &self.ui;
        crate::glyphs::dress(&ui.global(), &ui.global(), &ui.global(), &ui.global());
        crate::land::wire_pictures(&ui.global());
    }

    fn accent(&self, index: i32) {
        self.ui.set_accent_index(index);
        self.ui.invoke_apply_native_theme();
    }
}

/// Columns (or rows) of `r` whose pixels differ between two frames.
fn changed(a: &Frame, b: &Frame, r: (u32, u32, u32, u32)) -> Option<(u32, u32, u32, u32)> {
    let (x0, x1, y0, y1) = r;
    let mut out: Option<(u32, u32, u32, u32)> = None;
    for y in y0..y1.min(a.h) {
        for x in x0..x1.min(a.w) {
            if delta(a.at(x, y), b.at(x, y)) > 2 {
                let o = out.get_or_insert((x, x, y, y));
                *o = (o.0.min(x), o.1.max(x), o.2.min(y), o.3.max(y));
            }
        }
    }
    out
}

/// Where a click adds a download: the Add button.
fn add_button(r: &Rig) -> (u32, u32, u32, u32) {
    let adds = |x, y| {
        let hit = r.hit(x, y);
        // The dialog is a stand-in, but the field may have the focus now.
        hit == ["quick-add"] || hit == ["add"]
    };
    let (x, y) = (700..1270)
        .step_by(12)
        .flat_map(|x| (50..110).step_by(8).map(move |y| (x, y)))
        .find(|&(x, y)| adds(x, y))
        .expect("an Add button");
    let left = (600..=x).rev().find(|&x| !adds(x, y)).unwrap() + 1;
    let right = (x..1280).find(|&x| !adds(x, y)).unwrap();
    let top = (40..=y).rev().find(|&y| !adds(x, y)).unwrap() + 1;
    let bottom = (y..200).find(|&y| !adds(x, y)).unwrap();
    (left, right, top, bottom)
}

/// Horizontal ink extent against the region's own top-left background.
fn ink(f: &Frame, x0: u32, x1: u32, y0: u32, y1: u32) -> Option<(u32, u32)> {
    let bg = f.at(x0, y0);
    let hit = |x: u32| (y0..y1).any(|y| delta(f.at(x, y), bg) > 40);
    Some((
        (x0..x1).find(|&x| hit(x))?,
        (x0..x1).rev().find(|&x| hit(x))?,
    ))
}

/// Right edge of the list, the y of its header on the Completed page, and the
/// y of the first row.
fn table(r: &Rig, f: &Frame) -> (u32, u32, u32) {
    let right = f.w - 4 - GUTTER;
    if r.ui.get_library() == 2 {
        let head = CAPTION + CHIPS + 2;
        (right, head, head + 36)
    } else {
        let first = CAPTION + HERO + 6;
        (right, first, first)
    }
}

// ------------------------------------------------------------ U1 the pages

/// Where a click in the caption strip leads, from a page none of them is.
fn caption_pages(r: &Rig, w: u32) -> Vec<(u32, (i32, i32))> {
    (4..w - 142)
        .step_by(4)
        .filter_map(|x| {
            r.ui.set_view(1);
            r.ui.set_library(9);
            r.click(x, 22);
            let page = (r.ui.get_view(), r.ui.get_library());
            (page.0 != 1).then_some((x, page))
        })
        .collect()
}

#[test]
fn u1_three_pages_lead_and_settings_sit_at_the_right() {
    for language in [0, 1] {
        for w in [1060, 1280] {
            let r = rig(language, 0, samples());
            r.frame("u1-tabs", w, 600);
            let pages = caption_pages(&r, w);
            let mut order: Vec<_> = pages.iter().map(|(_, page)| *page).collect();
            order.dedup();
            assert_eq!(order, [(0, 5), (0, 2), (4, 9), (2, 9)]);
            for page in &order[..3] {
                let wide = pages.iter().filter(|(_, p)| p == page).count() * 4;
                assert!(wide >= 60, "tab {page:?} is {wide}px wide");
            }
            let settings = pages.iter().find(|(_, p)| p.0 == 2).unwrap().0;
            assert!(settings > w - 230, "Settings at {settings} of {w}");
        }
    }
}

#[test]
fn u1_a_new_version_shows_a_button_that_installs_it() {
    // Vietnamese has the longer label.
    let r = rig(1, 0, samples());
    r.ui.set_update_version("0.16.0".into());
    // Where a click in the caption row reaches the button.
    let button = |w: u32| -> Vec<u32> {
        r.frame("u1-update", w, 600);
        (4..w - 142)
            .step_by(4)
            .filter(|x| {
                r.ui.set_view(0);
                r.hit(*x, 22) == ["update"]
            })
            .collect()
    };
    assert!(button(1060).is_empty(), "no new version, no button");
    r.ui.set_update_available(true);
    for w in [1060, 1280] {
        let hits = button(w);
        let wide = hits.len() as u32 * 4;
        assert!(wide >= 100, "the button is {wide}px wide at {w}");
        assert_eq!(hits.last().unwrap() - hits[0], wide - 4, "one button");
    }
    // Text at 225% leaves room for the icon only, clear of the tabs.
    r.ui.global::<Theme>().set_text_scale(2.25);
    let hits = button(1060);
    assert!((4..=20).contains(&hits.len()), "at 225% text: {hits:?}");
    assert_eq!(hits.last().unwrap() - hits[0], hits.len() as u32 * 4 - 4);
    r.ui.global::<Theme>().set_text_scale(1.0);
    // The page with the updates has the button in its own row.
    r.ui.set_view(2);
    r.ui.set_settings_page(6);
    r.frame("u1-update-page", 1060, 600);
    for x in (500..1060 - 142).step_by(4) {
        assert!(r.hit(x, 22).is_empty(), "a second button at {x}");
        r.ui.set_view(2);
    }
}

#[test]
fn u1_the_tab_of_the_page_stands_out_and_answers_the_pointer() {
    for theme in [0, 1] {
        let r = rig(0, theme, vec![]);
        let strip = (0, 1280, 0, CAPTION);
        let home = r.frame(&format!("u1-tab-home-t{theme}"), 1280, 760);
        r.ui.set_library(2);
        let done = r.frame(&format!("u1-tab-done-t{theme}"), 1280, 760);
        let b = changed(&home, &done, strip).expect("the current tab must show");
        assert!(b.0 > 40 && b.1 < 420, "{b:?}");
        // The tabs keep their places when the current one gets heavier.
        r.ui.set_library(5);
        r.hover(b.1 - 20, 22);
        let hot = r.frame(&format!("u1-tab-hover-t{theme}"), 1280, 760);
        let hovered = changed(&home, &hot, strip).expect("hover must show");
        assert!(hovered.0 > b.0, "only the tab under the pointer: {hovered:?}");
    }
}

#[test]
fn u1_settings_rail_reaches_its_pages_and_about() {
    let r = rig(0, 0, vec![]);
    let mut pages = BTreeSet::new();
    r.ui.set_view(2);
    r.frame("u1-rail", 1060, 600);
    for y in (60..590).step_by(6) {
        r.ui.set_view(2);
        r.ui.set_settings_page(-1);
        r.click(110, y);
        pages.insert((r.ui.get_view(), r.ui.get_settings_page()));
    }
    for page in 0..7 {
        assert!(pages.contains(&(2, page)), "page {page}: {pages:?}");
    }
    assert!(pages.contains(&(3, -1)), "About is in the rail: {pages:?}");
}

#[test]
fn u1_free_space_sits_under_the_link_field() {
    for theme in [0, 1] {
        let r = rig(0, theme, vec![]);
        let with = r.frame(&format!("u1-free-t{theme}"), 1280, 760);
        let mut status = r.ui.get_status();
        status.disk_free_text = "".into();
        r.ui.set_status(status.clone());
        let without = r.frame(&format!("u1-free-none-t{theme}"), 1280, 760);
        let all = (0, 1280, 0, 760);
        let b = changed(&with, &without, all).expect("free space must paint");
        assert!(b.2 > CAPTION + 50 && b.3 < CAPTION + HERO, "{b:?}");
        // Same words, nearly full disk: only the colour may change.
        status.disk_free_text = "517.0 GiB".into();
        status.disk_fraction = 0.95;
        r.ui.set_status(status);
        let full = r.frame(&format!("u1-free-full-t{theme}"), 1280, 760);
        let tint = changed(&with, &full, all).expect("a nearly full disk must tint the figure");
        assert!(tint.2 >= b.2 && tint.3 <= b.3, "tint lands elsewhere: {tint:?}");
    }
}

/// The landscape takes its room only while something runs, and the list
/// under it moves down with it.
#[test]
fn u1_the_landscape_opens_with_the_first_running_file() {
    for theme in [0, 1] {
        let r = rig(0, theme, samples());
        let quiet = r.frame(&format!("u1-land-none-t{theme}"), 1280, 760);
        let colours = crate::land::show_sample(
            &r.ui,
            (1280, 264),
            1.0,
            &[("a.iso", 18.0), ("b.exe", 6.0)],
            ["24", ".6", "MiB/s", "2 files"],
        );
        let live = r.frame(&format!("u1-land-t{theme}"), 1280, 760);
        assert_eq!(colours.len(), 2);
        // Which colour goes where is checked by the painters' own tests.
        let b = changed(&quiet, &live, (0, 1280, CAPTION + 100, CAPTION + 264));
        let b = b.unwrap_or_else(|| panic!("theme {theme}: no landscape"));
        assert!(b.1 - b.0 > 900 && b.3 - b.2 > 100, "theme {theme}: {b:?}");
    }
}

/// Going from one accent to the next must end in the same picture as starting
/// with it, and the button, the checkbox and the bars must follow.
#[test]
fn u1_changing_the_accent_leaves_no_surface_on_the_old_one() {
    let chosen = |theme| {
        let mut rows = samples();
        rows[1].selected = true;
        let r = rig(0, theme, rows);
        r.ui.set_selected_count(1);
        r
    };
    for theme in [0, 1] {
        let r = chosen(theme);
        let mut last: Option<Frame> = None;
        for i in 0..ACCENTS.len() {
            r.accent(i as i32);
            r.dress();
            let f = r.frame(&format!("u1-accent-t{theme}-a{i}"), 1280, 760);
            let fresh = chosen(theme);
            fresh.accent(i as i32);
            fresh.dress();
            let want = fresh.frame("u1-accent-fresh", 1280, 760);
            let left = changed(&f, &want, (0, 1280, 0, 760));
            assert_eq!(left, None, "something is left of the accent before {i}");
            if let Some(last) = last.replace(f) {
                let f = |(x0, x1, y0, y1): (u32, u32, u32, u32)| {
                    (x0..x1)
                        .flat_map(|x| (y0..y1).map(move |y| (x, y)))
                        .filter(|&(x, y)| delta(last.at(x, y), want.at(x, y)) > 24)
                        .count()
                };
                for (what, area) in [
                    ("Add button", (0, 1280, 50, 130)),
                    ("checkbox", (0, 200, 138, 600)),
                    ("progress", (500, 1280, 138, 600)),
                ] {
                    assert!(f(area) >= 60, "{what} keeps its colour at accent {i}");
                }
            }
        }
    }
}

/// A click on a tab takes the focus with it, and the shortcuts go on working.
#[test]
fn u1_shortcuts_work_right_after_a_page_change() {
    let r = rig(0, 0, vec![]);
    let asked = Rc::new(std::cell::Cell::new(0));
    let n = asked.clone();
    r.ui.on_find_requested(move || n.set(n.get() + 1));
    r.ui.set_view(2);
    r.frame("u1-shortcut", 1280, 760);
    for (i, x) in [90, 230].into_iter().enumerate() {
        r.click(x, 22);
        r.frame("u1-shortcut", 1280, 760);
        assert_eq!(r.ui.get_view(), 0);
        r.window.dispatch_event(WindowEvent::KeyPressed { text: Key::Control.into() });
        r.key("f".into());
        r.window.dispatch_event(WindowEvent::KeyReleased { text: Key::Control.into() });
        assert_eq!(asked.get(), i + 1, "Ctrl+F after the click at {x}");
        r.ui.set_view(2);
        r.frame("u1-shortcut", 1280, 760);
    }
}

// ----------------------------------------------------------- U2 control area

#[test]
fn u2_choosing_files_moves_nothing_above_them() {
    for language in [0, 1] {
        for (w, h) in [(1060, 600), (1280, 760)] {
            let r = rig(language, 0, samples());
            let none = r.frame(&format!("u2-bar-l{language}-{w}-s0"), w, h);
            r.ui.set_selected_count(3);
            r.ui.set_selected_size("12.0 GiB".into());
            let some = r.frame(&format!("u2-bar-l{language}-{w}-s3"), w, h);
            let above = (0, w, 0, CAPTION + HERO);
            assert_eq!(changed(&none, &some, above), None, "nothing above the list moves");
            // The rows show their boxes, so only the strip under them counts.
            let below = (0, w, h - 90, h);
            let b = changed(&none, &some, below).expect("the command bar must come up");
            assert!(b.0 > 40 && b.1 < w - 40, "and stays narrow: {b:?}");
        }
    }
}
#[test]
fn u2_one_dominant_add_serves_both_routes() {
    for language in [0, 1] {
        let [blue, pink] = [0, 3].map(|accent| {
            let r = rig(language, 0, vec![]);
            r.accent(accent);
            r.dress();
            r.frame(&format!("u2-add-l{language}-a{accent}"), 1280, 760)
        });
        let r = rig(language, 0, vec![]);
        r.frame("u2-add-find", 1280, 760);
        let add = add_button(&r);
        let (x, y) = (add.0 + 6, (add.2 + add.3) / 2);
        // It carries the accent, and nothing else up there is as large.
        let recoloured = |x0, x1| {
            (x0..x1)
                .flat_map(|x| (add.2..add.3).map(move |y| (x, y)))
                .filter(|&(x, y)| delta(blue.at(x, y), pink.at(x, y)) > 40)
                .count()
        };
        let own = recoloured(add.0, add.1);
        assert!(own > 1200, "the Add button is not in the accent: {own}");
        assert!(recoloured(0, add.0 - 8) + recoloured(add.1 + 8, 1280) < own / 4);
        // Empty field: the full Add Download dialog. A URL: submit it.
        assert_eq!(r.hit(x, y), ["quick-add"]);
        r.ui.set_add_urls("https://example.com/a.zip".into());
        assert_eq!(r.hit(x, y), ["add"]);
    }
}

#[test]
fn u2_clear_finished_is_at_the_end_of_the_categories() {
    for w in [1060, 1280] {
        let r = rig(0, 0, samples());
        r.ui.set_library(2);
        r.frame("u2-clear", w, 600);
        let y = CAPTION + CHIPS / 2;
        let hits: Vec<u32> = (0..w)
            .filter(|&x| r.hit(x, y) == ["clear-finished"])
            .collect();
        assert!(hits.len() >= 28 && hits[0] > w - 200, "{hits:?} at {w}");
    }
}
// ------------------------------------------------------------------ U3 table

#[test]
fn u3_header_and_rows_share_one_alignment_per_column() {
    for language in [0, 1] {
        for theme in [0, 1] {
            let r = rig(language, theme, vec![row(1, "completed", "Completed")]);
            r.ui.set_library(2);
            let f = r.frame(&format!("u3-align-l{language}-t{theme}"), 1280, 760);
            let (right, head, first) = table(&r, &f);
            let col = |from: u32, width: u32, y0: u32, y1: u32| {
                ink(&f, right - from + 1, right - from + width - 1, y0, y1)
                    .unwrap_or_else(|| panic!("no ink {from}+{width} y {y0}..{y1}"))
            };
            let mut from = ACTIONS;
            let (h, b) = (
                col(from, ACTIONS, head + 6, head + 28),
                col(from, ACTIONS, first + 8, first + 44),
            );
            // The last glyph of the cluster sits centered in its 28px slot.
            assert!(
                h.1.abs_diff(b.1) <= 8,
                "ACTIONS right edges: header {h:?} row {b:?}"
            );
            from += ADDED;
            let (h, b) = (
                col(from, ADDED, head + 6, head + 28),
                col(from, ADDED, first + 8, first + 44),
            );
            assert!(
                h.0.abs_diff(b.0) <= 2,
                "ADDED left edges: header {h:?} row {b:?}"
            );
            from += SIZE;
            let (h, b) = (
                col(from, SIZE, head + 6, head + 28),
                col(from, SIZE, first + 8, first + 44),
            );
            assert!(
                h.1.abs_diff(b.1) <= 2,
                "SIZE right edges: header {h:?} row {b:?}"
            );
        }
    }
}

#[test]
fn u3_action_cluster_is_flush_with_its_header_and_deletes_one_way() {
    for language in [0, 1] {
        let r = rig(language, 0, vec![row(1, "completed", "Completed")]);
        let f = r.frame(&format!("u3-delete-l{language}"), 1280, 760);
        let (right, _, first) = table(&r, &f);
        let y = first + 25;
        let mut hits: Vec<(u32, &str)> = Vec::new();
        for x in right - ACTIONS..right {
            hits.extend(r.hit(x, y).into_iter().map(|n| (x, n)));
        }
        let span = |name: &str| {
            // The longest unbroken run: two clicks in a gap double-click the
            // row itself, which also opens the file.
            let xs: Vec<u32> = hits
                .iter()
                .filter(|(_, n)| *n == name)
                .map(|(x, _)| *x)
                .collect();
            let run = xs
                .chunk_by(|a, b| b - a <= 1)
                .max_by_key(|run| run.len())
                .unwrap_or(&[]);
            (run.first().copied(), run.last().copied(), run.len())
        };
        assert_eq!(
            span("remove").2,
            0,
            "a second delete-like control is still in the row"
        );
        // Canvas: one state action (here the folder) and the bin, icon only.
        let (trash, folder) = (span("delete-file"), span("folder"));
        // UX-TARGET-01: 28px targets, apart, cluster ends on the 8px inset.
        for (name, s) in [("delete", trash), ("folder", folder)] {
            assert!(s.2 >= 28, "{name} target is {}px wide", s.2);
        }
        assert_eq!(
            trash.1,
            Some(right - 8 - 1),
            "cluster must end where the header ends"
        );
        assert!(trash.0.unwrap() - folder.1.unwrap() > 4);
        // A lone pixel can land as the second click of a double-click on
        // the row; a button would be a run of 28.
        assert!(span("open").2 <= 1, "no separate open button: double-click opens");
    }
}

#[test]
fn u3_icon_only_controls_name_themselves_on_hover() {
    let r = rig(0, 0, vec![row(1, "completed", "Completed")]);
    r.ui.set_selected_count(1);
    r.ui.set_can_strip_resume(true);
    let base = r.frame("u3-tip-base", 1280, 760);
    let (right, _, first) = table(&r, &base);
    // The first button of the command bar, found by its click.
    let bar = 760 - 14 - 23;
    let resume = (0..1280)
        .find(|&x| r.hit(x, bar) == ["strip-resume"])
        .expect("the command bar has Resume")
        + 16;
    for (name, x, y) in [
        ("row-trash", right - 22, first + 25),
        ("row-folder", right - 56, first + 25),
        ("strip-resume", resume, bar),
    ] {
        // Leave, then come to rest on the control and let the tip delay run.
        r.hover(700, 600);
        r.frame("u3-tip-reset", 1280, 760);
        r.hover(x, y);
        // Time moves on before the picture and not while it is drawn: on a busy
        // machine the tip would be in it already.
        crate::state::test_platform::settle_animations();
        let before = r.draw(&format!("u3-tip-{name}-0"), 1280, 760, false);
        std::thread::sleep(std::time::Duration::from_millis(900));
        slint::platform::update_timers_and_animations();
        let after = r.frame(&format!("u3-tip-{name}-1"), 1280, 760);
        let b = changed(&before, &after, (0, 1280, 40, 760));
        let b = b.unwrap_or_else(|| panic!("{name}: no tooltip appears"));
        assert!(
            b.1 - b.0 > 40 && b.3 - b.2 > 14,
            "{name}: tooltip too small to read: {b:?}"
        );
        // The tip may rest against the window edge, its text may not.
        let (_, end) = ink(&after, b.0 + 3, b.1 - 2, b.2 + 8, b.3 - 6).unwrap();
        assert!(
            end + 4 <= b.1 - 2,
            "{name}: tooltip text is cut off at the window edge: {b:?}, ink ends {end}"
        );
    }
}

#[test]
fn u3_hovered_action_brightens_against_its_hovered_row() {
    for theme in [0, 1] {
        for accent in 0..5 {
            let r = rig(0, theme, vec![row(1, "completed", "Completed")]);
            r.accent(accent);
            r.dress();
            let base = r.frame("u3-hover-base", 1280, 760);
            let (right, _, first) = table(&r, &base);
            for (name, x) in [("trash", right - 22), ("folder", right - 56)] {
                // Row hovered, pointer elsewhere on the row.
                r.hover(PAD + 300, first + 25);
                let rest = r.frame(&format!("u3-hover-row-t{theme}-a{accent}"), 1280, 760);
                r.hover(x, first + 25);
                let hot = r.frame(&format!("u3-hover-{name}-t{theme}-a{accent}"), 1280, 760);
                // Beside the glyph, inside the 28px target.
                let beside = (x - 13..x - 9)
                    .flat_map(|px| (first + 13..first + 37).map(move |py| (px, py)));
                let d = beside
                    .map(|(px, py)| delta(rest.at(px, py), hot.at(px, py)))
                    .max()
                    .unwrap();
                assert!(
                    d >= 16,
                    "theme {theme} {name}: hover moves the fill by only {d}"
                );
            }
        }
    }
}

#[test]
fn u3_status_words_are_never_cut() {
    let cases = [
        ("paused", "Paused"),
        ("failed", "Failed"),
        ("queued", "Queued"),
        ("probing", "Contacting server"),
        ("verifying", "Verifying"),
        ("canceled", "Canceled"),
        ("recovery-required", "Needs recovery"),
    ];
    for language in [0, 1] {
        for (state, label) in cases {
            // The same cell with a longer label must add ink on the right, so
            // the word under test was not already filling a clipped box.
            let r = rig(language, 0, vec![row(1, state, label)]);
            let f = r.frame(&format!("u3-status-{state}-l{language}"), 1060, 600);
            let (right, _, first) = table(&r, &f);
            let x0 = right - ACTIONS - ADDED - STATUS;
            let (_, end) = ink(&f, x0 + 1, x0 + STATUS - 1, first + 10, first + 46).unwrap();
            assert!(
                end < x0 + STATUS - 6,
                "{state} ({language}) runs to the cell edge: {end}"
            );
            let word = r.ui.invoke_translate(label.into());
            r.ui.set_measure_font_size(11.0);
            r.ui.set_measure_numeric(false);
            r.ui.set_measure_text(word.clone());
            let need = r.ui.get_measured_text_width() + if state == "paused" { 40.0 } else { 0.0 };
            assert!(need <= STATUS as f32 - 16.0, "{word} needs {need}px");
        }
    }
}

// ------------------------------------------------------------------ keyboard

#[test]
fn ux_focus_tab_reaches_every_group_with_a_visible_ring() {
    let r = rig(0, 0, samples());
    r.ui.set_selected_count(1);
    r.ui.set_can_strip_resume(true);
    r.ui.set_can_strip_pause(true);
    r.ui.invoke_focus_root();
    let mut last = r.frame("focus-0", 1280, 760);
    let mut reached = BTreeSet::new();
    let mut invisible = Vec::new();
    for step in 1..=60 {
        r.key(Key::Tab.into());
        let now = r.frame(&format!("focus-{step}"), 1280, 760);
        if changed(&last, &now, (0, 1280, 0, 760)).is_none() {
            invisible.push(step);
        }
        last = now;
        // Space in a text field types a space; only buttons answer below.
        let before = (r.ui.get_view(), r.ui.get_library());
        r.log.borrow_mut().clear();
        r.key(" ".into());
        reached.extend(r.log.borrow().iter().copied());
        let after = (r.ui.get_view(), r.ui.get_library());
        if before != after {
            reached.insert(match after {
                (2, _) => "settings",
                (4, _) => "queues",
                (_, 2) => "completed",
                _ => "library",
            });
        }
        // Space opens a menu on a menu button; Escape is the way back out.
        r.key(Key::Escape.into());
        r.ui.set_add_urls("".into());
        r.ui.set_filter("".into());
        r.ui.set_view(before.0);
        r.ui.set_library(before.1);
    }
    for want in [
        "completed",
        "queues",
        "settings",
        "quick-add",
        "strip-resume",
        "strip-pause",
        "pause",
        "folder",
        "delete-file",
    ] {
        assert!(
            reached.contains(want),
            "Tab never reaches {want}: {reached:?}"
        );
    }
    assert!(
        invisible.is_empty(),
        "focus moved with no visible change at steps {invisible:?}"
    );
}

#[test]
fn ux_focus_menus_open_and_run_from_the_keyboard() {
    // The menu bar is gone; More actions holds the selection's items first,
    // then the list-wide commands. Both kinds must run from the keyboard.
    let r = rig(0, 0, samples());
    let commands: Rc<RefCell<Vec<String>>> = Rc::default();
    let seen = commands.clone();
    r.ui.on_menu_command(move |id| seen.borrow_mut().push(id.to_string()));
    r.ui.set_menu_state(crate::MenuState {
        pause_all: true,
        ..Default::default()
    });
    let removed = Rc::new(std::cell::Cell::new(0));
    let n = removed.clone();
    r.ui.on_strip_remove(move || n.set(n.get() + 1));
    // Open whatever stop k is, take its first item, run it. Start from the
    // root each time: a page change sends focus back to the root.
    let walk = |done: &dyn Fn() -> bool| {
        for k in 0..90 {
            r.ui.set_view(0);
            r.ui.invoke_focus_root();
            for _ in 0..=k {
                r.key(Key::Tab.into());
            }
            r.key(" ".into());
            r.key(Key::Tab.into());
            r.frame(&format!("menu-keys-{k}"), 1280, 760);
            r.key(Key::Return.into());
            r.key(Key::Escape.into());
            r.ui.set_add_urls("".into());
            r.ui.set_filter("".into());
            if done() {
                return true;
            }
        }
        false
    };
    // With a selection, the first item that answers is Remove from List.
    r.ui.set_selected_count(1);
    r.ui.set_can_strip_remove(true);
    assert!(walk(&|| removed.get() > 0), "keyboard never ran Remove from List");
    // With none, the first item that answers is Pause all.
    r.ui.set_selected_count(0);
    r.ui.set_can_strip_remove(false);
    assert!(
        walk(&|| commands.borrow().iter().any(|c| c == "pause-all")),
        "keyboard never ran Pause all: {:?}",
        commands.borrow()
    );
}

#[test]
fn contrast_table_for_five_accents_both_themes() {
    let mut report = String::new();
    for theme in [0, 1] {
        let r = rig(0, theme, vec![row(2, "downloading", "Downloading")]);
        r.frame("contrast-find", 1280, 760);
        let add = add_button(&r);
        r.hover(700, 600);
        for (i, accent) in ACCENTS.iter().enumerate() {
            r.accent(i as i32);
            r.dress();
            let f = r.frame(&format!("contrast-t{theme}-a{i}"), 1280, 760);
            let mut face = Vec::new();
            for y in add.2 + 8..add.3 - 8 {
                for x in add.0 + 10..add.1 - 10 {
                    face.push(rgb(f.at(x, y)));
                }
            }
            // The label covers less than half of the face, so the middle
            // tone is the face, and the label is what stands off it most.
            face.sort_by(|a, b| ratio(*a, (0, 0, 0)).total_cmp(&ratio(*b, (0, 0, 0))));
            let middle = face[face.len() / 2];
            let ends = [face[0], face[face.len() - 1]];
            let best = ends.map(|c| ratio(c, middle));
            let best = best[0].max(best[1]);
            report += &format!("theme={theme} accent={i} {accent:?} on {middle:?} {best:.2}:1\n");
            assert!(best >= 4.5, "theme {theme} accent {i}: Add label {best:.2}");
        }
    }
    eprint!("{report}");
}

/// Ink against its ground in one region: the most contrasting pixel against
/// the most common one. Antialiasing can only lower the figure.
fn region_ratio(f: &Frame, (x0, x1, y0, y1): (u32, u32, u32, u32)) -> f64 {
    let mut count = std::collections::BTreeMap::new();
    for y in y0..y1 {
        for x in x0..x1 {
            *count.entry(rgb(f.at(x, y))).or_insert(0) += 1;
        }
    }
    let ground = *count.iter().max_by_key(|(_, n)| **n).unwrap().0;
    count.keys().map(|c| ratio(*c, ground)).fold(1.0, f64::max)
}

#[test]
fn contrast_of_tinted_text_glyphs_and_field_outlines() {
    for theme in [0, 1] {
        let r = rig(0, theme, samples());
        let f = r.frame(&format!("contrast-samples-t{theme}"), 1280, 760);
        let (right, _, first) = table(&r, &f);
        let status = right - ACTIONS - ADDED - STATUS + 8;
        for (name, need, area) in [
            (
                "failed pill",
                4.5,
                (status + 22, status + 54, first + 189, first + 203),
            ),
            (
                "paused word",
                4.5,
                (status, status + 40, first + 128, first + 142),
            ),
            (
                "speed",
                4.5,
                (right - ACTIONS - ADDED + 8, right - ACTIONS - ADDED + 78, first + 66, first + 84),
            ),
            (
                "file icon",
                4.5,
                (
                    PAD + 24,
                    PAD + 48,
                    first + 12,
                    first + 38,
                ),
            ),
            (
                "row bin",
                3.0,
                (right - 31, right - 13, first + 18, first + 38),
            ),
            (
                "row pause",
                3.0,
                (right - 65, right - 47, first + 74, first + 94),
            ),
            ("URL field outline", 3.0, (20, 32, 60, 90)),
        ] {
            let k = region_ratio(&f, area);
            assert!(k >= need, "theme {theme} {name}: {k:.2}:1, want {need}");
        }
    }
}

/// Frames for the review, not a check: `--ignored` with UDM_REDESIGN_RENDER_DIR.
#[test]
#[ignore = "writes the review frames"]
fn evidence_frames() {
    for (theme, t) in [(0, "dark"), (1, "light")] {
        for (language, l) in [(0, "en"), (1, "vi")] {
            let mut rows = samples();
            rows[1].selected = true;
            let r = rig(language, theme, rows);
            r.ui.set_selected_count(1);
            r.ui.set_selected_size("6.2 GiB".into());
            r.ui.set_can_strip_pause(true);
            r.ui.set_can_strip_cancel(true);
            r.ui.set_can_strip_copy(true);
            r.ui.set_can_strip_remove(true);
            r.ui.set_recyclable_count(1);
            for (w, h) in [(1280, 760), (1040, 640), (800, 460)] {
                r.frame(&format!("main-{t}-{l}-{w}"), w, h);
            }
            let f = r.frame("scratch", 1280, 760);
            let (right, _, first) = table(&r, &f);
            for (name, x, y) in [
                ("action-open", right - 110, first + 25),
                ("action-folder", right - 58, first + 25),
                ("action-recycle", right - 22, first + 25),
                ("action-pause", right - 110, first + 96),
                ("action-more", right - 22, first + 96),
                ("tab-completed", 230, 22),
            ] {
                r.hover(700, 600);
                r.frame("scratch", 1280, 760);
                r.hover(x, y);
                r.frame("scratch", 1280, 760);
                std::thread::sleep(std::time::Duration::from_millis(900));
                slint::platform::update_timers_and_animations();
                r.frame(&format!("hover-{name}-{t}-{l}"), 1280, 760);
            }
            r.click(right - 22, first + 96);
            r.frame(&format!("menu-more-{t}-{l}"), 1280, 760);
            r.key(Key::Escape.into());
            r.ui.set_selected_count(2);
            r.ui.set_recyclable_count(2);
            r.frame("scratch", 1280, 760);
            r.hover(700, 600);
            r.frame(&format!("confirm-{t}-{l}"), 1280, 760);
        }
    }
}

/// Canvas check for the main window's Add page (VI, both themes).
/// Set UDM_ADDPAGE_RENDER_DIR to keep the frames.
#[test]
fn add_page_canvas_render_dump() {
    let Some(dir) = std::env::var_os("UDM_ADDPAGE_RENDER_DIR").map(PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    for theme in [0, 1] {
        let th = if theme == 1 { "sang" } else { "toi" };
        let r = rig(1, theme, vec![]);
        r.ui.set_view(1);
        r.ui.set_add_urls(
            "https://releases.ubuntu.com/26.04/ubuntu-26.04-desktop-amd64.iso\nhttps://www.ietf.org/rfc/rfc9110.txt\nhttps://code.visualstudio.com/sha/download?os=win32-x64".into(),
        );
        r.ui.set_add_url_count(3);
        r.ui.set_add_segments(8);
        r.ui.set_add_preview("Đích dự kiến: C:\\Users\\Cino\\Downloads\\Chương trình".into());
        for (w, h, tag) in [(1060u32, 640u32, ""), (1280, 760, "-lon")] {
            let f = r.frame("add-page", w, h);
            let bytes: Vec<_> = f.px.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
            image::save_buffer(
                dir.join(format!("trang-them-luot-tai{tag}-{th}.png")),
                &bytes,
                w,
                h,
                image::ColorType::Rgb8,
            )
            .unwrap();
        }
    }
}

/// Canvas check for the Settings pages (VI, both themes).
/// Set UDM_SETTINGS_RENDER_DIR to keep the frames.
#[test]
fn settings_canvas_render_dump() {
    let Some(dir) = std::env::var_os("UDM_SETTINGS_RENDER_DIR").map(PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    for theme in [0, 1] {
        let th = if theme == 1 { "sang" } else { "toi" };
        let r = rig(1, theme, vec![]);
        r.ui.set_view(2);
        r.ui.set_set_download_dir("C:\\Users\\Cino\\Downloads".into());
        r.ui.set_set_max_tasks(3);
        r.ui.set_set_segments(8);
        r.ui.set_set_user_agent("UDM/0.7.1".into());
        r.ui.set_set_chromium_members("Chrome, Edge, Cốc Cốc".into());
        r.ui.set_set_chrome_status(3);
        r.ui.set_set_chrome_last_connected("14:02 16/12".into());
        r.ui.set_set_gecko_members("Firefox".into());
        r.ui.set_set_firefox_status(2);
        let rule = |id: &str, label: &str, folder: &str, suffixes: &str, removable: bool| {
            crate::CategoryRuleRow {
                id: id.into(),
                label: label.into(),
                folder: folder.into(),
                suffixes: suffixes.into(),
                removable,
                fallthrough: !removable,
            }
        };
        let rules = vec![
            rule("documents", "Tài liệu", "Tài liệu", "pdf, docx, xlsx, pptx, txt", true),
            rule("videos", "Video", "Video", "mp4, mkv, webm, mov", true),
            rule("music", "Nhạc", "Nhạc", "mp3, flac, m4a, wav", true),
            rule("archives", "Tệp nén", "Tệp nén", "zip, 7z, rar, tar.gz", true),
            rule("programs", "Chương trình", "Chương trình", "exe, msi, msix", true),
            rule("other", "Khác", "Khác", "", false),
        ];
        r.ui.set_set_category_rules(slint::ModelRc::new(slint::VecModel::from(rules)));
        let (labels, index) = crate::speed_limit::options(None, true);
        let labels: Vec<slint::SharedString> = labels.into_iter().map(Into::into).collect();
        r.ui.set_set_speed_limit_options(slint::ModelRc::new(slint::VecModel::from(labels)));
        r.ui.set_set_speed_limit_index(index);
        for page in 0..7 {
            r.ui.set_settings_page(page);
            let (w, h) = (1060u32, 640u32);
            let f = r.frame("settings", w, h);
            let bytes: Vec<_> = f.px.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
            image::save_buffer(
                dir.join(format!("cai-dat-{page}-{th}.png")),
                &bytes,
                w,
                h,
                image::ColorType::Rgb8,
            )
            .unwrap();
        }
        // Browser page scrolled to its end.
        r.ui.set_settings_page(4);
        let _ = r.frame("settings", 1040, 640);
        for _ in 0..20 {
            r.window.dispatch_event(slint::platform::WindowEvent::PointerScrolled {
                position: slint::LogicalPosition::new(500.0, 300.0),
                delta_x: 0.0,
                delta_y: -600.0,
            });
        }
        slint::platform::update_timers_and_animations();
        let f = r.frame("settings", 1040, 640);
        let bytes: Vec<_> = f.px.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
        image::save_buffer(
            dir.join(format!("cai-dat-4-cuoi-{th}.png")),
            &bytes,
            1040,
            640,
            image::ColorType::Rgb8,
        )
        .unwrap();
        // General and Downloads scrolled to their end (new rows sit low).
        for page in [0, 1] {
            r.ui.set_settings_page(page);
            let _ = r.frame("settings", 1040, 640);
            for _ in 0..20 {
                r.window.dispatch_event(slint::platform::WindowEvent::PointerScrolled {
                    position: slint::LogicalPosition::new(500.0, 300.0),
                    delta_x: 0.0,
                    delta_y: -600.0,
                });
            }
            slint::platform::update_timers_and_animations();
            let f = r.frame("settings", 1040, 640);
            let bytes: Vec<_> = f.px.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
            image::save_buffer(
                dir.join(format!("cai-dat-{page}-cuoi-{th}.png")),
                &bytes,
                1040,
                640,
                image::ColorType::Rgb8,
            )
            .unwrap();
        }
    }
}

/// Canvas check for the main window list (VI, both themes).
/// Set UDM_MAINWIN_RENDER_DIR to keep the frames.
#[test]
fn main_window_canvas_render_dump() {
    let Some(dir) = std::env::var_os("UDM_MAINWIN_RENDER_DIR").map(PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let mk = |id: i32, name: &str, state: &str, label: &str, pct: f32, recv: &str, total: &str, speed: &str| {
        let mut r = row(id, state, label);
        r.name = name.into();
        r.percent = pct;
        r.received_text = recv.into();
        r.total_text = total.into();
        r.speed_text = speed.into();
        r.glyph = crate::state::glyph_for(name).into();
        r
    };
    let rows = vec![
        mk(1, "ubuntu-26.04-desktop-amd64.iso", "downloading", "Đang tải", 0.62, "3.84 GiB", "6.20 GiB", "18.4 MiB/s"),
        mk(2, "VSCodeUserSetup-x64-1.107.0.exe", "downloading", "Đang tải", 0.31, "34.1 MiB", "110.2 MiB", "6.2 MiB/s"),
        mk(3, "rfc9110.txt", "completed", "Hoàn tất", 1.0, "512.3 KiB", "512.3 KiB", ""),
        mk(4, "Bao-cao-quy-4.pdf", "paused", "Tạm dừng", 0.48, "2.1 MiB", "4.4 MiB", ""),
        mk(5, "video-hoi-nghi.mp4", "failed", "Lỗi", 0.12, "96.0 MiB", "812.5 MiB", ""),
        mk(6, "nhac-tet-2027.flac", "queued", "Đang chờ", 0.0, "0 B", "48.0 MiB", ""),
    ];
    for theme in [0, 1] {
        let th = if theme == 1 { "sang" } else { "toi" };
        let r = rig(1, theme, rows.clone());
        // What the app publishes at start: every built-in category, then
        // Finished and Unfinished (state.rs publish_category_nav).
        let mut nav = vec![crate::CategoryNav {
            id: "".into(),
            label: crate::i18n::vi("All categories").into(),
            badge: "6".into(),
            glyph: "*".into(),
            kind: 0,
        }];
        for (id, badge) in [
            ("documents", "2"),
            ("music", "1"),
            ("videos", "1"),
            ("images", ""),
            ("archives", ""),
            ("programs", "1"),
            ("disk-images", "1"),
        ] {
            nav.push(crate::CategoryNav {
                id: id.into(),
                label: crate::state::category_item_label(id, true).into(),
                badge: badge.into(),
                glyph: "".into(),
                kind: 0,
            });
        }
        r.ui.set_category_nav(slint::ModelRc::new(slint::VecModel::from(nav)));
        r.ui.set_version_text(env!("CARGO_PKG_VERSION").into());
        r.ui.set_status(StatusInfo {
            active_count: 2,
            queued_count: 1,
            paused_count: 1,
            completed_count: 1,
            failed_count: 1,
            speed_text: "24.6 MiB/s".into(),
            disk_text: "517.0 GiB free of 930.4 GiB".into(),
            disk_free_text: "517.0 GiB".into(),
            disk_note_text: "trống trên 930.4 GiB".into(),
            disk_fraction: 0.5,
            ..Default::default()
        });
        for (w, h, tag) in [(1120u32, 680u32, ""), (1600, 900, "-lon"), (1120, 681, "-xong"), (1120, 682, "-chon"), (1120, 683, "-trong")] {
            r.ui.set_library(if tag == "-xong" { 2 } else { 5 });
            let mut shown = rows.clone();
            let colours = crate::land::show_sample(
                &r.ui,
                (w, 264),
                1.0,
                &[("ubuntu-26.04-desktop-amd64.iso", 18.4), ("VSCodeUserSetup-x64-1.107.0.exe", 6.2)],
                ["24", ",6", "MiB/s", "2 file, xong sau 02:14"],
            );
            for (row, (band, colour)) in shown.iter_mut().zip(colours) {
                (row.band, row.band_color) = (band, colour);
                row.eta_text = "còn 02:14".into();
                row.host = "releases.ubuntu.com".into();
                row.segments_text = "8 yêu cầu".into();
            }
            if tag == "-xong" {
                shown = vec![shown[2].clone(), shown[2].clone(), shown[2].clone()];
                (shown[0].section, shown[2].section) = ("Hôm nay".into(), "Hôm qua".into());
            } else {
                let done = shown.remove(2);
                shown.push(done);
                shown.last_mut().unwrap().section = "Xong hôm nay".into();
            }
            let chosen = tag == "-chon";
            shown[1].selected = chosen;
            r.ui.set_selected_count(i32::from(chosen));
            r.ui.set_selected_size("110,2 MiB".into());
            r.ui.set_can_strip_pause(chosen);
            r.ui.set_can_strip_cancel(chosen);
            r.ui.set_can_strip_copy(chosen);
            r.ui.set_can_strip_remove(chosen);
            if tag == "-trong" {
                shown.clear();
                r.ui.global::<crate::LandPage>().set_open(false);
            }
            r.ui.set_tasks(ModelRc::new(VecModel::from(shown)));
            let f = r.frame("main", w, h);
            let bytes: Vec<_> = f.px.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
            image::save_buffer(
                dir.join(format!("cua-so-chinh{tag}-{th}.png")),
                &bytes,
                w,
                h,
                image::ColorType::Rgb8,
            )
            .unwrap();
        }
        // More actions open: the menu bar's list-wide commands live here.
        r.ui.set_menu_state(crate::MenuState {
            pause_all: true,
            resume_all: true,
            import: true,
            speed_limit: true,
            scheduler: true,
            show_details: true,
            ..Default::default()
        });
        r.ui.global::<crate::LandPage>().set_open(false);
        r.frame("main", 1040, 640);
        r.click(1040 - 24 - 20, 44 + 12 + 20);
        let f = r.frame("main", 1040, 640);
        let bytes: Vec<_> = f.px.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
        image::save_buffer(
            dir.join(format!("cua-so-chinh-menu-them-{th}.png")),
            &bytes,
            1040,
            640,
            image::ColorType::Rgb8,
        )
        .unwrap();
    }
}

/// The main window and Settings in every theme, not a check: env
/// UDM_THEME_RENDER_DIR.
#[test]
fn themes_render_dump() {
    let Some(dir) = std::env::var_os("UDM_THEME_RENDER_DIR").map(PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let mk = |id: i32, name: &str, state: &str, label: &str, pct: f32, recv: &str, total: &str, speed: &str| {
        let mut r = row(id, state, label);
        r.name = name.into();
        r.percent = pct;
        r.received_text = recv.into();
        r.total_text = total.into();
        r.speed_text = speed.into();
        r.glyph = crate::state::glyph_for(name).into();
        r.host = "releases.ubuntu.com".into();
        r.created_text = "09:41".into();
        r
    };
    let rows = vec![
        mk(1, "ubuntu-26.04-desktop-amd64.iso", "downloading", "Đang tải", 0.62, "3.84 GiB", "6.20 GiB", "18.4 MiB/s"),
        mk(2, "VSCodeUserSetup-x64-1.107.0.exe", "downloading", "Đang tải", 0.31, "34.1 MiB", "110.2 MiB", "6.2 MiB/s"),
        mk(3, "video-hoi-nghi.mp4", "downloading", "Đang tải", 0.88, "715.0 MiB", "812.5 MiB", "4.1 MiB/s"),
        mk(4, "Bao-cao-quy-4.pdf", "paused", "Tạm dừng", 0.48, "2.1 MiB", "4.4 MiB", ""),
        mk(5, "rfc9110.txt", "completed", "Hoàn tất", 1.0, "512.3 KiB", "512.3 KiB", ""),
    ];
    for family in 0..usagi::config::THEME_NAMES.len() as i32 {
        for theme in [0, 1] {
            let th = if theme == 1 { "sang" } else { "toi" };
            let r = rig(1, theme, rows.clone());
            r.ui.set_library(5);
            r.ui.set_theme_family(family);
            r.ui.set_col_size_sort(2);
            r.ui.set_accent_index(2);
            r.ui.set_update_version("0.16.0".into());
            r.ui.set_update_available(true);
            r.ui.invoke_apply_native_theme();
            crate::glyphs::dress(&r.ui.global(), &r.ui.global(), &r.ui.global(), &r.ui.global());
            crate::land::wire_pictures(&r.ui.global());
            let colours = crate::land::show_sample(
                &r.ui,
                (1120, 264),
                1.0,
                &[("a", 18.4), ("b", 6.2), ("c", 4.1)],
                ["28", ",7", "MiB/s", "3 file, xong sau 02:14"],
            );
            let mut shown = rows.clone();
            for (row, (band, colour)) in shown.iter_mut().zip(colours) {
                (row.band, row.band_color) = (band, colour);
                row.eta_text = "còn 02:14".into();
            }
            shown[4].section = "Xong hôm nay".into();
            r.ui.set_tasks(ModelRc::new(VecModel::from(shown)));
            for (view, library, tag) in [(0, 5, "chinh"), (0, 2, "xong"), (2, 5, "cai-dat")] {
                r.ui.set_view(view);
                r.ui.set_library(library);
                let f = r.frame("main", 1120, 680);
                let bytes: Vec<_> = f.px.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
                let name = format!("{family}-{th}-{tag}.png");
                image::save_buffer(dir.join(name), &bytes, 1120, 680, image::ColorType::Rgb8).unwrap();
            }
        }
    }
}

/// Drop target frames for the review, not a check: env UDM_DROP_RENDER_DIR.
#[test]
fn drop_target_canvas_render_dump() {
    let Some(dir) = std::env::var_os("UDM_DROP_RENDER_DIR").map(PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    for theme in [0, 1] {
        let th = if theme == 1 { "sang" } else { "toi" };
        crate::state::test_platform::install();
        let ui = crate::DropTargetWindow::new().unwrap();
        ui.global::<crate::I18n>().on_translate(|text, language| {
            if language == 1 {
                crate::i18n::vi(text.as_str()).into()
            } else {
                text
            }
        });
        ui.set_language_index(1);
        ui.set_theme_index(theme);
        ui.set_accent_index(0);
        ui.invoke_apply_appearance();
        ui.show().unwrap();
        let window = crate::state::test_platform::latest_window();
        window.dispatch_event(WindowEvent::PointerMoved {
            position: LogicalPosition::new(5.0, 5.0),
        });
        let shot = |name: &str| {
            let (w, h) = (560u32, 400u32);
            window.set_size(slint::PhysicalSize::new(w, h));
            let mut px = vec![Rgb8Pixel::default(); (w * h) as usize];
            for pass in 0..3 {
                window.request_redraw();
                window.draw_if_needed(|r| {
                    r.render(&mut px, w as usize);
                });
                if pass == 0 {
                    crate::state::test_platform::settle_animations();
                }
            }
            let bytes: Vec<_> = px.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
            image::save_buffer(dir.join(format!("{name}-{th}.png")), &bytes, w, h, image::ColorType::Rgb8)
                .unwrap();
        };
        shot("o-tha-trong");
        ui.set_drop_text(
            "https://releases.ubuntu.com/26.04/ubuntu-26.04-desktop-amd64.iso\nhttps://www.ietf.org/rfc/rfc9110.txt".into(),
        );
        ui.set_status_text("2 đường dẫn sẵn sàng để xem lại.".into());
        ui.set_review_enabled(true);
        shot("o-tha-co-duong-dan");
        ui.set_drop_text("C:\\Users\\Cino\\setup.exe".into());
        ui.set_status_text(crate::i18n::vi("No HTTP(S) URL found. Files and programs are not accepted - paste text with http:// or https:// links.").into());
        ui.set_status_error(true);
        ui.set_review_enabled(false);
        shot("o-tha-loi");
        ui.hide().unwrap();
    }
}

/// Pictures for the README and the product page at 200%, not a check: the
/// main window, Settings > General and Queues in both themes and languages.
/// Sample data only. Set UDM_LANDING_RENDER_DIR to write them; docs/BUILD.md
/// has the command.
#[test]
fn landing_pictures() {
    let Some(dir) = std::env::var_os("UDM_LANDING_RENDER_DIR").map(PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let files = [
        ("ubuntu-26.04-desktop-amd64.iso", "downloading", "Downloading", 0.62, "3.84 GiB", "6.20 GiB", "18.4 MiB/s"),
        ("VSCodeUserSetup-x64-1.107.0.exe", "downloading", "Downloading", 0.31, "34.1 MiB", "110.2 MiB", "6.2 MiB/s"),
        ("rfc9110.txt", "completed", "Completed", 1.0, "512.3 KiB", "512.3 KiB", ""),
        ("debian-13.2.0-amd64-netinst.iso", "completed", "Completed", 1.0, "784.0 MiB", "784.0 MiB", ""),
        ("handbook-2027.pdf", "paused", "Paused", 0.48, "2.1 MiB", "4.4 MiB", ""),
        ("field-recording.flac", "queued", "Queued", 0.0, "0 B", "48.0 MiB", ""),
    ];
    let nav = [
        ("documents", "2"),
        ("music", "1"),
        ("videos", ""),
        ("images", ""),
        ("archives", ""),
        ("programs", "1"),
        ("disk-images", "2"),
    ];
    for (language, l) in [(0, "en"), (1, "vi")] {
        // As the app writes numbers in each language.
        let num = |text: &str| -> slint::SharedString {
            if language == 1 { text.replace('.', ",").into() } else { text.into() }
        };
        let say = |text: &str| -> slint::SharedString {
            if language == 1 { crate::i18n::vi(text).into() } else { text.into() }
        };
        for (theme, t) in [(0, "dark"), (1, "light")] {
            let rows = files.iter().enumerate().map(|(i, f)| {
                let mut r = row(i as i32 + 1, f.1, &say(f.2));
                r.name = f.0.into();
                r.percent = f.3;
                r.received_text = num(f.4);
                r.total_text = num(f.5);
                r.speed_text = num(f.6);
                r.glyph = crate::state::glyph_for(f.0).into();
                r
            });
            let r = rig(language, theme, rows.collect());
            // As a new installation looks.
            r.ui.set_accent_index(2);
            r.ui.invoke_apply_native_theme();
            crate::glyphs::dress(&r.ui.global(), &r.ui.global(), &r.ui.global(), &r.ui.global());
            let mut links = vec![crate::CategoryNav {
                id: "".into(),
                label: say("All categories"),
                badge: "6".into(),
                glyph: "*".into(),
                kind: 0,
            }];
            links.extend(nav.iter().map(|(id, badge)| crate::CategoryNav {
                id: (*id).into(),
                label: crate::state::category_item_label(id, language == 1).into(),
                badge: (*badge).into(),
                glyph: "".into(),
                kind: 0,
            }));
            r.ui.set_category_nav(ModelRc::new(VecModel::from(links)));
            r.ui.set_version_text(env!("CARGO_PKG_VERSION").into());
            r.ui.set_status(StatusInfo {
                active_count: 2,
                queued_count: 1,
                paused_count: 1,
                completed_count: 2,
                speed_text: num("24.6 MiB/s"),
                disk_text: "517.0 GiB free of 930.4 GiB".into(),
                disk_free_text: num("517.0 GiB"),
                disk_note_text: say("free"),
                disk_fraction: 0.5,
                ..Default::default()
            });
            // As on Windows, where Auto is on offer.
            crate::look::set_os_look(
                &r.ui,
                cino_ui::prefs::OsLook {
                    dark: Some(theme == 0),
                    english: Some(language == 0),
                    accent: Some([0, 120, 212]),
                },
            );
            let page = r.ui.global::<crate::QueuePage>();
            let two = |en: &str, vi: &str| -> slint::SharedString {
                if language == 1 { vi.into() } else { en.into() }
            };
            let tab = |id, name, count| crate::QueueTab { id, name, count, running: false };
            page.set_tabs(ModelRc::new(VecModel::from(vec![
                tab(1, two("Main queue", "Hàng đợi chính"), 3),
                tab(2, two("Movies", "Phim"), 1),
            ])));
            page.set_current(1);
            r.ui.set_queue_waiting(4);
            page.set_name(two("Main queue", "Hàng đợi chính"));
            page.set_main(true);
            page.set_headline(two("Stopped, 3 files waiting", "Đang dừng, 3 tệp chờ"));
            page.set_next_text(two(
                "Next: today 23:00, stops at 06:00",
                "Lần tới: hôm nay 23:00, dừng lúc 06:00",
            ));
            page.set_plan_on(true);
            let queued = ["fedora-43-x86_64-dvd.iso", "blender-5.0.1-windows-x64.msi", "field-recording.flac"];
            let sizes = ["2.9 GiB", "384.6 MiB", "48.0 MiB"];
            page.set_files(ModelRc::new(VecModel::from(
                queued
                    .iter()
                    .zip(sizes)
                    .enumerate()
                    .map(|(i, (name, size))| crate::QueueFile {
                        id: i as i32 + 1,
                        name: (*name).into(),
                        detail: format!("{} \u{b7} {}", two("Waiting", "Đang chờ"), num(size)).into(),
                        state: "waiting".into(),
                        first: i == 0,
                        last: i + 1 == queued.len(),
                    })
                    .collect::<Vec<_>>(),
            )));
            use slint::Model as _;
            crate::land::wire_pictures(&r.ui.global());
            r.ui.set_library(5);
            let running = |r: &Rig, size: (u32, u32), scale: f32| {
                let speeds = [(files[0].0, 18.4), (files[1].0, 6.2)];
                let summary = two("2 files, done in 02:19", "2 file, xong sau 02:19");
                let tenths = num(".6");
                let figures = ["24", tenths.as_str(), "MiB/s", summary.as_str()];
                let colours = crate::land::show_sample(&r.ui, size, scale, &speeds, figures);
                let hosts = ["releases.ubuntu.com", "code.visualstudio.com", "www.rfc-editor.org", "cdimage.debian.org", "example.com", "example.com"];
                // The finished ones close the list, under their heading.
                let mut shown: Vec<TaskRow> = [0, 1, 4, 5, 2, 3]
                    .iter()
                    .map(|i| {
                        let mut row = r.ui.get_tasks().row_data(*i).unwrap();
                        row.host = hosts[*i].into();
                        row.created_text = "09:12".into();
                        row
                    })
                    .collect();
                for (row, (band, colour)) in shown.iter_mut().zip(colours) {
                    (row.band, row.band_color) = (band, colour);
                }
                shown[0].eta_text = two("2:11 left", "còn 2:11");
                shown[1].eta_text = two("0:12 left", "còn 0:12");
                shown[4].section = say("Done today");
                shown
            };
            let rest = r.ui.get_tasks();
            r.ui.set_tasks(ModelRc::new(VecModel::from(running(&r, (2080, 528), 2.0))));
            r.window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: 2.0 });
            for (view, name) in [(0, "main"), (2, "settings"), (4, "queues")] {
                r.ui.set_view(view);
                let f = r.frame("landing", 2080, 1280);
                let bytes: Vec<_> = f.px.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
                image::save_buffer(
                    dir.join(format!("{name}-{t}-{l}.png")),
                    &bytes,
                    2080,
                    1280,
                    image::ColorType::Rgb8,
                )
                .unwrap();
            }
            r.window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: 1.0 });
            r.ui.set_view(0);
            // Classic has no landscape: `classic_tests` draws its whole window.
            for family in 1..crate::classic::FAMILY {
                r.ui.set_theme_family(family);
                r.ui.invoke_apply_native_theme();
                crate::glyphs::dress(&r.ui.global(), &r.ui.global(), &r.ui.global(), &r.ui.global());
                r.ui.set_tasks(rest.clone());
                let shown = running(&r, (1040, 264), 1.0);
                r.ui.set_tasks(ModelRc::new(VecModel::from(shown)));
                let f = r.frame("landing-theme", 1040, 640);
                // The part with the landscape and the running files.
                let bytes: Vec<_> = f.px[..1040 * 424].iter().flat_map(|p| [p.r, p.g, p.b]).collect();
                let theme = usagi::config::THEME_NAMES[family as usize];
                let path = dir.join(format!("theme-{theme}-{t}-{l}.png"));
                image::save_buffer(path, &bytes, 1040, 424, image::ColorType::Rgb8).unwrap();
            }
        }
    }
}
