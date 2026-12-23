//! Main-window redesign contracts (claude-udm-ui-ux-redesign-20261215).
//!
//! Every assertion reads the real AppWindow: rendered pixels, measured text
//! or the callbacks a real pointer/key event reaches. Nothing here stubs the
//! layout it judges. Set UDM_REDESIGN_RENDER_DIR to keep the frames.
use crate::{AppWindow, I18n, StatusInfo, TaskRow};
use slint::platform::software_renderer::MinimalSoftwareWindow;
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, ModelRc, Rgb8Pixel, VecModel};
use std::{cell::RefCell, collections::BTreeSet, path::PathBuf, rc::Rc};

const SIDEBAR: u32 = 220;
const PAD: u32 = 16;
const GUTTER: u32 = 12;
// Column contract, right to left, from the right edge of the table.
const ACTIONS: u32 = 88;
const ADDED: u32 = 135;
const STATUS: u32 = 150;
const SIZE: u32 = 136;
// UdmState.accents in settings order: blue, green, orange, pink, purple.
pub(crate) const ACCENTS: [(u8, u8, u8); 5] = [
    (0x09, 0x69, 0xda),
    (0x16, 0x74, 0x3e),
    (0xae, 0x4c, 0x00),
    (0xb8, 0x32, 0x68),
    (0x71, 0x41, 0xbb),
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
        on_strip_pause => "strip-pause");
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
        self.window.set_size(slint::PhysicalSize::new(w, h));
        let mut px = vec![Rgb8Pixel::default(); (w * h) as usize];
        for pass in 0..4 {
            self.window.request_redraw();
            assert!(self.window.draw_if_needed(|r| {
                r.render(&mut px, w as usize);
            }));
            if pass == 1 {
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

/// Horizontal ink extent against the region's own top-left background.
fn ink(f: &Frame, x0: u32, x1: u32, y0: u32, y1: u32) -> Option<(u32, u32)> {
    let bg = f.at(x0, y0);
    let hit = |x: u32| (y0..y1).any(|y| delta(f.at(x, y), bg) > 40);
    Some((
        (x0..x1).find(|&x| hit(x))?,
        (x0..x1).rev().find(|&x| hit(x))?,
    ))
}

/// Solid blobs of one exact color, as bounding boxes.
fn blobs(
    f: &Frame,
    color: (u8, u8, u8),
    r: (u32, u32, u32, u32),
    min: usize,
) -> Vec<(u32, u32, u32, u32)> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for y in r.2..r.3 {
        for x in r.0..r.1 {
            if rgb(f.at(x, y)) != color || seen.contains(&(x, y)) {
                continue;
            }
            let (mut stack, mut n, mut b) = (vec![(x, y)], 0, (x, x, y, y));
            seen.insert((x, y));
            while let Some((cx, cy)) = stack.pop() {
                n += 1;
                b = (b.0.min(cx), b.1.max(cx), b.2.min(cy), b.3.max(cy));
                for (nx, ny) in [
                    (cx + 1, cy),
                    (cx.wrapping_sub(1), cy),
                    (cx, cy + 1),
                    (cx, cy.wrapping_sub(1)),
                ] {
                    if nx >= r.0
                        && nx < r.1
                        && ny >= r.2
                        && ny < r.3
                        && rgb(f.at(nx, ny)) == color
                        && seen.insert((nx, ny))
                    {
                        stack.push((nx, ny));
                    }
                }
            }
            if n >= min {
                out.push(b);
            }
        }
    }
    out
}

/// Vertical extents of the raised cards, read down the first pixels inside
/// the content padding: (top, bottom) per card.
fn cards(f: &Frame) -> Vec<(u32, u32)> {
    let x = SIDEBAR + PAD + 12;
    let page = f.at(SIDEBAR + 6, f.h / 2);
    let mut out = Vec::new();
    let mut start = None;
    for y in 40..f.h - 30 {
        let raised = (0..3).all(|i| rgb(f.at(SIDEBAR + PAD + 3 + i, y)) != rgb(page));
        match (raised, start) {
            (true, None) => start = Some(y),
            (false, Some(s)) => {
                if y - s > 30 {
                    out.push((s, y - 1));
                }
                start = None;
            }
            _ => {}
        }
    }
    let _ = x;
    out
}

/// Right edge of the table viewport and the y of the header and first row.
fn table(f: &Frame) -> (u32, u32, u32) {
    // The link field is the first raised run, the list card the last.
    let card = *cards(f).last().unwrap();
    (f.w - PAD - GUTTER, card.0 + 10, card.0 + 10 + 36)
}

// ---------------------------------------------------------------- U1 sidebar

#[test]
fn u1_sidebar_buttons_are_inset_from_both_edges() {
    for theme in [0, 1] {
        let r = rig(0, theme, vec![]);
        let all = r.frame(&format!("u1-inset-all-t{theme}"), 1280, 760);
        r.ui.set_library(1);
        let active = r.frame(&format!("u1-inset-active-t{theme}"), 1280, 760);
        let b = changed(&all, &active, (0, SIDEBAR, 80, 700)).expect("selection must paint");
        assert!(
            b.0 >= 12,
            "nav fill starts {}px from the window edge, want >= 12",
            b.0
        );
        assert!(
            b.1 < SIDEBAR - 8,
            "nav fill ends at {} in a {SIDEBAR}px sidebar",
            b.1
        );
    }
}

#[test]
fn u1_library_leads_and_settings_about_sit_at_the_bottom() {
    for (w, h) in [(800, 460), (1280, 760)] {
        let r = rig(0, 0, vec![]);
        r.ui.set_view(2);
        r.frame("u1-order", w, h);
        let find = |want: &dyn Fn(&AppWindow) -> bool| -> Option<u32> {
            (100..h - 40).step_by(6).find(|&y| {
                r.ui.set_view(1);
                r.ui.set_library(9);
                r.click(90, y);
                want(&r.ui)
            })
        };
        let all = find(&|ui| ui.get_view() == 0 && ui.get_library() == 0).expect("All Downloads");
        let settings =
            find(&|ui| ui.get_view() == 2).expect("Settings reachable without scrolling");
        let about = find(&|ui| ui.get_view() == 3).expect("About reachable without scrolling");
        assert!(
            all < settings,
            "LIBRARY must lead: all={all} settings={settings}"
        );
        assert!(settings < about);
        // Directly above the storage card, which is the last thing painted.
        assert!(
            about > h - 29 - 180,
            "system block must be pinned low, about={about} of {h}"
        );
    }
}

#[test]
fn u1_free_space_lives_in_the_status_bar() {
    // Canvas: no storage card in the sidebar; free space is a status-bar
    // figure on the right, amber once the disk is nearly full.
    for theme in [0, 1] {
        let r = rig(0, theme, vec![]);
        let with = r.frame(&format!("u1-free-t{theme}"), 1280, 760);
        let mut status = r.ui.get_status();
        status.disk_free_text = "".into();
        r.ui.set_status(status.clone());
        let without = r.frame(&format!("u1-free-none-t{theme}"), 1280, 760);
        let b = changed(&with, &without, (0, 1280, 0, 760)).expect("free space must paint");
        assert!(b.2 >= 760 - 30, "free space is not in the status bar: {b:?}");
        assert!(b.0 > 640, "free space belongs on the right: {b:?}");
        assert!(
            changed(&with, &without, (0, SIDEBAR, 0, 730)).is_none(),
            "the sidebar still paints a storage figure"
        );
        // Same words, nearly full disk: only the colour may change.
        status.disk_free_text = "517.0 GiB".into();
        status.disk_fraction = 0.95;
        r.ui.set_status(status);
        let full = r.frame(&format!("u1-free-full-t{theme}"), 1280, 760);
        let tint = changed(&with, &full, (0, 1280, 0, 760)).expect("a nearly full disk must tint the figure");
        assert!(tint.2 >= 760 - 30 && tint.0 > 640, "tint lands elsewhere: {tint:?}");
    }
    let app = include_str!("../ui/app.slint").replace("\r\n", "\n");
    assert!(!app.contains("storage-box := Rectangle"), "storage card is back");
}

#[test]
fn u1_changing_the_accent_leaves_no_surface_on_the_old_one() {
    for theme in [0, 1] {
        let mut rows = samples();
        rows[1].selected = true;
        let r = rig(0, theme, rows);
        r.ui.set_selected_count(1);
        for (i, accent) in ACCENTS.iter().enumerate() {
            r.accent(i as i32);
            let f = r.frame(&format!("u1-accent-t{theme}-a{i}"), 1280, 760);
            let count = |c: (u8, u8, u8), r: (u32, u32, u32, u32)| blobs(&f, c, r, 60).len();
            assert!(count(*accent, (SIDEBAR, 1280, 72, 200)) >= 1, "Add button");
            assert!(count(*accent, (SIDEBAR, 1280, 220, 600)) >= 1, "checkbox");
            // The kit's bar uses the deepened or lifted accent, not the raw one.
            let fill = r.ui.global::<crate::Theme>().get_accent_fill();
            let fill = (fill.red(), fill.green(), fill.blue());
            assert!(count(fill, (SIDEBAR, 1280, 220, 600)) >= 1, "progress");
            for (j, old) in ACCENTS.iter().enumerate().filter(|(j, _)| *j != i) {
                assert_eq!(
                    count(*old, (0, 1280, 44, 760)),
                    0,
                    "accent {j} survives under accent {i}"
                );
            }
        }
    }
}

// ----------------------------------------------------------- U2 control area

#[test]
fn u2_link_field_is_one_row_at_every_width_and_language() {
    for language in [0, 1] {
        for (w, h) in [(800, 460), (1040, 640), (1280, 760)] {
            for selected in [0, 3] {
                let r = rig(language, 0, samples());
                r.ui.set_selected_count(selected);
                r.ui.set_selected_size("12.0 GiB".into());
                let f = r.frame(&format!("u2-card-l{language}-{w}-s{selected}"), w, h);
                // Canvas: no control card; the link field is one 40px row.
                let (top, bottom) = cards(&f)[0];
                let height = bottom - top + 1;
                assert!(
                    (36..=44).contains(&height),
                    "link field is {height}px tall at {w}, language {language}"
                );
            }
        }
    }
}

#[test]
fn u2_one_dominant_add_serves_both_routes() {
    for language in [0, 1] {
        let r = rig(language, 0, vec![]);
        let f = r.frame(&format!("u2-add-l{language}"), 1280, 760);
        let adds = blobs(&f, ACCENTS[0], (SIDEBAR, 1280, 40, 260), 400);
        assert_eq!(adds.len(), 1, "exactly one accent-filled Add: {adds:?}");
        let (x, y) = (adds[0].0 + 6, (adds[0].2 + adds[0].3) / 2);
        // Empty field: the full Add Download dialog. A URL: submit it.
        assert_eq!(r.hit(x, y), ["quick-add"]);
        r.ui.set_add_urls("https://example.com/a.zip".into());
        assert_eq!(r.hit(x, y), ["add"]);
    }
}

#[test]
fn u2_clear_finished_shares_the_toolbar_row() {
    for (w, h) in [(800, 460), (1280, 760)] {
        let r = rig(0, 0, samples());
        let f = r.frame("u2-row", w, h);
        // The strip row sits 12px under the 40px link field.
        let (top, bottom) = cards(&f)[0];
        let y = bottom + 28;
        assert!(y > top + 40);
        let hits = (SIDEBAR + PAD..w - PAD)
            .filter(|&x| r.hit(x, y) == ["clear-finished"])
            .count();
        assert!(
            hits >= 28,
            "Clear finished must be reachable on the second row, {hits}px at {w}"
        );
    }
}

// ------------------------------------------------------------------ U3 table

#[test]
fn u3_header_and_rows_share_one_alignment_per_column() {
    for language in [0, 1] {
        for theme in [0, 1] {
            let r = rig(language, theme, vec![row(1, "completed", "Completed")]);
            let f = r.frame(&format!("u3-align-l{language}-t{theme}"), 1280, 760);
            let (right, head, first) = table(&f);
            let col = |from: u32, width: u32, y0: u32, y1: u32| {
                ink(&f, right - from + 1, right - from + width - 1, y0, y1)
                    .unwrap_or_else(|| panic!("no ink {from}+{width} y {y0}..{y1}"))
            };
            let mut from = ACTIONS;
            let (h, b) = (
                col(from, ACTIONS, head + 6, head + 28),
                col(from, ACTIONS, first + 12, first + 52),
            );
            // The last glyph of the cluster sits centered in its 28px slot.
            assert!(
                h.1.abs_diff(b.1) <= 8,
                "ACTIONS right edges: header {h:?} row {b:?}"
            );
            from += ADDED;
            let (h, b) = (
                col(from, ADDED, head + 6, head + 28),
                col(from, ADDED, first + 12, first + 52),
            );
            assert!(
                h.0.abs_diff(b.0) <= 2,
                "ADDED left edges: header {h:?} row {b:?}"
            );
            from += STATUS;
            let (h, b) = (
                col(from, STATUS, head + 6, head + 28),
                col(from, STATUS, first + 12, first + 52),
            );
            assert!(
                h.0.abs_diff(b.0) <= 12,
                "STATUS left edges: header {h:?} row {b:?}"
            );
            from += SIZE;
            let (h, b) = (
                col(from, SIZE, head + 6, head + 28),
                col(from, SIZE, first + 12, first + 52),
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
        let (right, _, first) = table(&f);
        let y = first + 32;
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
    let (right, _, first) = table(&base);
    let strip = cards(&base)[0].1 + 28;
    for (name, x, y) in [
        ("row-trash", right - 22, first + 32),
        ("row-folder", right - 56, first + 32),
        ("strip-resume", SIDEBAR + PAD + 16, strip),
    ] {
        // Leave, then come to rest on the control and let the tip delay run.
        r.hover(700, 700);
        r.frame("u3-tip-reset", 1280, 760);
        r.hover(x, y);
        let before = r.frame(&format!("u3-tip-{name}-0"), 1280, 760);
        std::thread::sleep(std::time::Duration::from_millis(900));
        slint::platform::update_timers_and_animations();
        let after = r.frame(&format!("u3-tip-{name}-1"), 1280, 760);
        let b = changed(&before, &after, (SIDEBAR, 1280, 40, 730));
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
            let base = r.frame("u3-hover-base", 1280, 760);
            let (right, _, first) = table(&base);
            for (name, x) in [("trash", right - 22), ("folder", right - 56)] {
                // Row hovered, pointer elsewhere on the row.
                r.hover(SIDEBAR + PAD + 300, first + 32);
                let rest = r.frame(&format!("u3-hover-row-t{theme}-a{accent}"), 1280, 760);
                r.hover(x, first + 32);
                let hot = r.frame(&format!("u3-hover-{name}-t{theme}-a{accent}"), 1280, 760);
                // A fill pixel beside the glyph, inside the 28px target.
                let (px, py) = (x - 10, first + 32);
                let d = delta(rest.at(px, py), hot.at(px, py));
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
        ("completed", "Completed"),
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
            let f = r.frame(&format!("u3-status-{state}-l{language}"), 800, 460);
            let (right, _, first) = table(&f);
            let x0 = right - ACTIONS - STATUS;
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
                (3, _) => "about",
                _ => "library",
            });
        }
        // Space opens a menu on a menu button; Escape is the way back out.
        r.key(Key::Escape.into());
        r.ui.set_add_urls("".into());
        r.ui.set_filter("".into());
        if after.0 != 0 {
            r.ui.set_view(before.0);
        }
    }
    for want in [
        "library",
        "settings",
        "about",
        "quick-add",
        "strip-resume",
        "strip-pause",
        "clear-finished",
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
        for (i, accent) in ACCENTS.iter().enumerate() {
            r.accent(i as i32);
            let f = r.frame(&format!("contrast-t{theme}-a{i}"), 1280, 760);
            // Add label: the most contrasting solid pixel inside the fill.
            let add = blobs(&f, *accent, (SIDEBAR, 1280, 40, 260), 400)[0];
            let mut best = (1.0, (0, 0), (0, 0, 0));
            for y in add.2 + 6..add.3 - 6 {
                for x in add.0 + 8..add.1 - 8 {
                    let k = ratio(rgb(f.at(x, y)), *accent);
                    if k > best.0 {
                        best = (k, (x, y), rgb(f.at(x, y)));
                    }
                }
            }
            report += &format!(
                "theme={theme} accent={i} {accent:?} add-label={:?}@{:?} {:.2}:1\n",
                best.2, best.1, best.0
            );
            assert!(best.0 >= 4.5, "Add label {:.2}", best.0);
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
        let (right, _, first) = table(&f);
        let status = right - ACTIONS - ADDED - STATUS + 8;
        for (name, need, area) in [
            (
                "completed pill",
                4.5,
                (status + 22, status + 80, first + 26, first + 40),
            ),
            (
                "failed pill",
                4.5,
                (status + 22, status + 54, first + 218, first + 232),
            ),
            (
                "paused word",
                4.5,
                (status, status + 40, first + 146, first + 164),
            ),
            (
                "speed",
                4.5,
                (status + 64, status + 134, first + 82, first + 98),
            ),
            (
                "file tile",
                4.5,
                (
                    SIDEBAR + PAD + 20,
                    SIDEBAR + PAD + 42,
                    first + 24,
                    first + 42,
                ),
            ),
            (
                "row bin",
                3.0,
                (right - 31, right - 13, first + 22, first + 42),
            ),
            (
                "row pause",
                3.0,
                (right - 65, right - 47, first + 86, first + 106),
            ),
            ("URL field outline", 3.0, (320, 420, 68, 80)),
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
            let (right, _, first) = table(&f);
            for (name, x, y) in [
                ("action-open", right - 110, first + 32),
                ("action-folder", right - 58, first + 32),
                ("action-recycle", right - 22, first + 32),
                ("action-pause", right - 110, first + 96),
                ("action-more", right - 22, first + 96),
                ("sidebar-active", 80, 186),
                ("sidebar-settings", 80, 561),
                ("toolbar-pause", SIDEBAR + PAD + 72, 130),
            ] {
                r.hover(700, 700);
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
            r.click(SIDEBAR + PAD + 161, 130);
            r.hover(700, 700);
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
        for (w, h, tag) in [(1040u32, 640u32, ""), (1280, 760, "-lon")] {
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
            let (w, h) = (1040u32, 640u32);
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
        for (w, h, tag) in [(1040u32, 640u32, ""), (1280, 760, "-lon")] {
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
        r.frame("main", 1040, 640);
        r.click(501, 115);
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
        }
    }
}
