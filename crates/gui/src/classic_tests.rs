//! The Classic page as the person meets it: the real window, drawn and used.
//! UDM_CLASSIC_RENDER_DIR keeps the pictures (UDM_CLASSIC_SCALE=2 for large ones).
use crate::mainwin_redesign_tests::fill;
use crate::{AppWindow, CategoryNav, ClassicPage, TaskRow, Theme};
use slint::platform::software_renderer::MinimalSoftwareWindow;
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, ModelRc, Rgb8Pixel, SharedString, VecModel};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

const SIZE: (u32, u32) = (1120, 680);

struct Rig {
    ui: AppWindow,
    window: Rc<MinimalSoftwareWindow>,
    log: Rc<RefCell<Vec<String>>>,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = self.ui.hide();
    }
}

fn files() -> Vec<TaskRow> {
    let file = |id: i32, name: &str, host: &str, state: &str, percent, total: &str, time: &str| {
        let label = match state {
            "downloading" => "Downloading",
            "paused" => "Paused",
            "failed" => "Failed",
            _ => "Completed",
        };
        TaskRow {
            id: id as f32,
            key: SharedString::from(id.to_string()),
            name: name.into(),
            host: host.into(),
            state: state.into(),
            state_label: label.into(),
            percent,
            total_text: total.into(),
            received_text: "3,84 GB".into(),
            time_text: time.into(),
            glyph: crate::state::glyph_for(name).into(),
            transport: "H2".into(),
            transport_label: "HTTP/2".into(),
            speed_text: if state == "downloading" {
                "18,4 MB/s"
            } else {
                ""
            }
            .into(),
            error_text: if state == "failed" {
                "Mất kết nối"
            } else {
                ""
            }
            .into(),
            selected: id == 1,
            can_pause: state == "downloading",
            can_resume: state == "paused",
            can_retry: state == "failed",
            can_open_file: state == "completed",
            can_open_folder: true,
            can_remove: true,
            ..Default::default()
        }
    };
    vec![
        file(
            1,
            "ubuntu-26.04-desktop-amd64.iso",
            "releases.ubuntu.com",
            "downloading",
            0.62,
            "6,20 GB",
            "2:08",
        ),
        file(
            2,
            "Phim gia đình Tết.mp4",
            "drive.example.com",
            "downloading",
            0.22,
            "4,26 GB",
            "7:48",
        ),
        file(
            3,
            "VSCodeUserSetup-x64.exe",
            "code.visualstudio.com",
            "downloading",
            0.31,
            "910 MB",
            "3:16",
        ),
        file(
            4,
            "Bài giảng tuần 12.pdf",
            "lop.example.edu",
            "paused",
            0.48,
            "86 MB",
            "",
        ),
        file(
            5,
            "Bản thu buổi hòa nhạc.flac",
            "example.com",
            "failed",
            0.08,
            "348 MB",
            "",
        ),
        file(
            6,
            "Ảnh Đà Lạt.zip",
            "drive.example.com",
            "completed",
            1.0,
            "940 MB",
            "09:12",
        ),
        file(
            7,
            "Hợp đồng thuê nhà.docx",
            "mail.example.com",
            "completed",
            1.0,
            "2,4 MB",
            "08:47",
        ),
        file(
            8,
            "Áp phích hội xuân.jpg",
            "drive.example.com",
            "completed",
            1.0,
            "18 MB",
            "08:31",
        ),
        file(
            9,
            "Danh sách khách.xlsx",
            "mail.example.com",
            "completed",
            1.0,
            "0,6 MB",
            "28/12",
        ),
    ]
}

/// The window in Classic, with a file chosen and an update that waits.
fn rig(language: i32, theme: i32) -> Rig {
    crate::state::test_platform::install();
    let ui = AppWindow::new().unwrap();
    let window = crate::state::test_platform::latest_window();
    let files = files();
    fill(&ui, language, theme, files.clone());
    ui.set_theme_family(crate::classic::FAMILY);
    ui.set_accent_index(5);
    ui.invoke_apply_native_theme();
    crate::glyphs::dress(&ui.global(), &ui.global(), &ui.global(), &ui.global());
    crate::land::wire_pictures(&ui.global());
    crate::classic::wire(&ui);
    ui.set_library(0);
    ui.set_selected_count(1);
    ui.set_can_strip_pause(true);
    ui.set_can_strip_remove(true);
    ui.set_update_available(true);
    ui.set_update_version("0.17.0".into());
    let nav = |id: &str, badge: &str| CategoryNav {
        id: id.into(),
        label: crate::state::category_item_label(id, language == 1).into(),
        badge: badge.into(),
        ..Default::default()
    };
    ui.set_category_nav(ModelRc::new(VecModel::from(vec![
        nav("", "9"),
        nav("documents", "3"),
        nav("music", "1"),
        nav("videos", "1"),
        nav("images", "1"),
        nav("archives", "1"),
        nav("programs", "1"),
        nav("disk-images", "1"),
        nav("other", ""),
    ])));
    {
        let page = ui.global::<ClassicPage>();
        page.set_total("9".into());
        page.set_unfinished("5".into());
        page.set_finished("4".into());
        page.set_summary("3 tệp đang tải, 28,7 MB/s".into());
        page.set_at_once("Tối đa 3 tệp cùng lúc".into());
        page.set_file(files[0].clone());
        page.set_live(true);
        let speeds = (0..40)
            .map(|i| 18.0 + 3.0 * (i as f32 * 0.5).sin() + (i as f32 * 1.7).sin())
            .collect();
        let line = crate::classic::line(&speeds);
        page.set_area(crate::classic::area(&line, 40).into());
        page.set_line(line.into());
        page.set_parts(ModelRc::new(VecModel::from(vec![
            0.9, 0.7, 0.62, 0.8, 0.4, 0.55, 0.35, 0.66,
        ])));
        page.set_requests(8);
        page.set_folder("D:\\Tải xuống".into());
        page.set_at("2026-12-29 09:12".into());
        page.set_shown(true);
    }
    let log: Rc<RefCell<Vec<String>>> = Rc::default();
    macro_rules! note {
        ($($hook:ident => $name:literal),* $(,)?) => {$({
            let l = log.clone();
            ui.$hook(move || l.borrow_mut().push($name.into()));
        })*};
    }
    note!(on_quick_add_requested => "add", on_strip_pause => "pause", on_strip_resume => "resume",
        on_strip_remove => "remove", on_bulk_remove => "bulk-remove", on_update_apply_clicked => "update");
    let l = log.clone();
    ui.on_sort_column(move |id| l.borrow_mut().push(format!("sort {id}")));
    let l = log.clone();
    ui.on_row_clicked(move |key, _, _| l.borrow_mut().push(format!("row {key}")));
    let l = log.clone();
    ui.on_list_key_action(move |action, _| l.borrow_mut().push(format!("key {action}")));
    let l = log.clone();
    ui.on_open_folder(move |id| l.borrow_mut().push(format!("folder {id}")));
    ui.set_view(0);
    ui.show().unwrap();
    Rig { ui, window, log }
}

impl Rig {
    fn draw_at(&self, scale: u32) -> (u32, u32, Vec<Rgb8Pixel>) {
        self.window.dispatch_event(WindowEvent::ScaleFactorChanged {
            scale_factor: scale as f32,
        });
        let (w, h) = (SIZE.0 * scale, SIZE.1 * scale);
        self.window.set_size(slint::PhysicalSize::new(w, h));
        let mut pixels = vec![Rgb8Pixel::default(); (w * h) as usize];
        for _ in 0..3 {
            self.window.request_redraw();
            self.window.draw_if_needed(|r| {
                r.render(&mut pixels, w as usize);
            });
            crate::state::test_platform::settle_animations();
        }
        (w, h, pixels)
    }

    fn draw(&self, name: &str) -> Vec<Rgb8Pixel> {
        let folder = std::env::var_os("UDM_CLASSIC_RENDER_DIR").map(PathBuf::from);
        let scale = folder
            .as_ref()
            .and_then(|_| std::env::var("UDM_CLASSIC_SCALE").ok()?.parse().ok())
            .unwrap_or(1);
        let (w, h, pixels) = self.draw_at(scale);
        if let Some(folder) = folder {
            std::fs::create_dir_all(&folder).unwrap();
            let bytes: Vec<u8> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
            let file = folder.join(format!("{name}.png"));
            image::save_buffer(file, &bytes, w, h, image::ColorType::Rgb8).unwrap();
        }
        pixels
    }

    /// What a click at this point reaches.
    fn click(&self, x: f32, y: f32) -> Vec<String> {
        self.log.borrow_mut().clear();
        let position = LogicalPosition::new(x, y);
        let button = PointerEventButton::Left;
        self.window
            .dispatch_event(WindowEvent::PointerMoved { position });
        self.window
            .dispatch_event(WindowEvent::PointerPressed { position, button });
        self.window
            .dispatch_event(WindowEvent::PointerReleased { position, button });
        std::mem::take(&mut *self.log.borrow_mut())
    }

    fn key(&self, text: SharedString) -> Vec<String> {
        self.log.borrow_mut().clear();
        self.window
            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        self.window
            .dispatch_event(WindowEvent::KeyReleased { text });
        std::mem::take(&mut *self.log.borrow_mut())
    }
}

#[test]
fn the_classic_page_draws() {
    for (theme, name) in [(1, "light"), (0, "dark")] {
        let r = rig(1, theme);
        let pixels = r.draw(name);
        let first = pixels[0];
        assert!(pixels.iter().any(|p| *p != first), "{name}: empty");
        // Words in a colour that can be read, not the bright fill of a mark.
        let state = r.ui.global::<crate::UdmState>();
        let theme = r.ui.global::<Theme>();
        let ground = theme.get_window_bg();
        let light = |c: slint::Color| {
            let part = |v: u8| (f32::from(v) / 255.0).powf(2.2);
            0.2126 * part(c.red()) + 0.7152 * part(c.green()) + 0.0722 * part(c.blue()) + 0.05
        };
        let apart = |a, b| {
            let (a, b) = (light(a), light(b));
            a.max(b) / a.min(b)
        };
        for ink in [
            state.get_ok(),
            state.get_warn(),
            state.get_err(),
            state.get_accent_hi(),
        ] {
            assert!(apart(ink, ground) > 4.5, "{name}: {ink:?}");
        }
        // Each accent: words on its fill and in it, and its mark on the sheet.
        for index in 0..6 {
            r.ui.set_accent_index(index);
            r.ui.invoke_apply_native_theme();
            let fill = theme.get_accent_fill();
            assert!(apart(fill, theme.get_on_accent()) > 4.5, "{name} {index}");
            assert!(apart(state.get_accent_hi(), ground) > 4.5, "{name} {index}");
            assert!(
                apart(theme.get_accent_mark(), ground) > 3.0,
                "{name} {index}"
            );
            if index == 5 {
                assert_eq!((fill.red(), fill.green(), fill.blue()), (0x85, 0xce, 0xd1));
            }
        }
        r.ui.set_view(2);
        r.draw(&format!("{name}-settings"));
        r.ui.set_view(4);
        r.draw(&format!("{name}-queues"));
    }
}

/// The pictures of the README, with the names the others have.
#[test]
fn landing_classic_pictures() {
    let Some(dir) = std::env::var_os("UDM_LANDING_RENDER_DIR").map(PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    for (language, l) in [(0, "en"), (1, "vi")] {
        let vi = language == 1;
        let num = |s: &str| if vi { s.replace('.', ",") } else { s.into() };
        for (theme, t) in [(0, "dark"), (1, "light")] {
            let r = rig(language, theme);
            r.ui.set_update_available(false);
            let sizes = [
                "6.2 GiB", "4.3 GiB", "910 MiB", "86 MiB", "348 MiB", "940 MiB", "2.4 MiB",
                "18 MiB", "0.6 MiB",
            ];
            let names = [
                "ubuntu-26.04-desktop-amd64.iso",
                "New Year at home.mp4",
                "VSCodeUserSetup-x64.exe",
                "Lecture 12.pdf",
                "Concert recording.flac",
                "Mountain trip.zip",
                "Rental agreement.docx",
                "Spring poster.jpg",
                "Guest list.xlsx",
            ];
            let mut rows = files();
            for (row, (size, name)) in rows.iter_mut().zip(sizes.iter().zip(names)) {
                row.total_text = num(size).into();
                row.received_text = num("3.8 GiB").into();
                if row.state == "downloading" {
                    row.speed_text = num("18.4 MiB/s").into();
                }
                if !vi {
                    row.name = name.into();
                    row.host = row.host.replace("lop.", "school.").into();
                    row.time_text = row.time_text.replace("28/12", "Dec 28").into();
                    if row.state == "failed" {
                        row.error_text = "Connection lost".into();
                    }
                }
            }
            let mut status = r.ui.get_status();
            status.disk_free_text = num("517.0 GiB").into();
            r.ui.set_status(status);
            let page = r.ui.global::<ClassicPage>();
            page.set_file(rows[0].clone());
            page.set_summary(crate::classic::summary(3, 28.7 * 1_048_576.0, vi).into());
            if !vi {
                page.set_at_once("Up to 3 files at a time".into());
                page.set_folder("D:\\Downloads".into());
            }
            r.ui.set_tasks(ModelRc::new(VecModel::from(rows)));
            let (w, h, pixels) = r.draw_at(2);
            let bytes: Vec<u8> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
            let file = dir.join(format!("theme-classic-{t}-{l}.png"));
            image::save_buffer(file, &bytes, w, h, image::ColorType::Rgb8).unwrap();
        }
    }
}

#[test]
fn classic_holds_large_text_and_a_contrast_theme() {
    let r = rig(1, 1);
    r.ui.global::<Theme>().set_text_scale(1.5);
    r.draw("large-text");
    r.ui.global::<Theme>().set_text_scale(1.0);
    r.ui.global::<Theme>().set_high_contrast(true);
    r.draw("contrast");
    assert!(!r.ui.global::<Theme>().get_crafted());
}

/// To a material and back without a new window: the same pixels again.
#[test]
fn classic_comes_back_as_it_was() {
    let r = rig(1, 1);
    let before = r.draw("before");
    r.ui.set_theme_family(1);
    r.ui.invoke_apply_native_theme();
    crate::glyphs::dress(
        &r.ui.global(),
        &r.ui.global(),
        &r.ui.global(),
        &r.ui.global(),
    );
    assert!(!r.ui.global::<Theme>().get_classic());
    assert!(r.draw("porcelain-between") != before);
    r.ui.set_theme_family(crate::classic::FAMILY);
    r.ui.invoke_apply_native_theme();
    crate::glyphs::dress(
        &r.ui.global(),
        &r.ui.global(),
        &r.ui.global(),
        &r.ui.global(),
    );
    assert!(r.draw("after") == before);
}

#[test]
fn the_side_list_the_keys_and_the_table_answer() {
    let r = rig(1, 1);
    r.draw("used-first");
    // The caption strip takes clicks only where the keys are.
    let parts = r.ui.get_caption_parts();
    assert_eq!((parts.left, parts.left_end), (0.0, 0.0));
    assert!(parts.right_end > 138.0 && parts.right < 700.0, "{parts:?}");
    let across = |y: f32, want: &str| {
        let left = SIZE.0 as f32 - parts.right;
        let right = SIZE.0 as f32 - parts.right_end;
        let mut x = left + 2.0;
        while x < right {
            if r.click(x, y) == [want] {
                return;
            }
            x += 6.0;
        }
        panic!("no {want} in the strip");
    };
    across(22.0, "add");
    across(22.0, "pause");
    across(22.0, "remove");
    // Side list, top to bottom.
    let mut seen = Vec::new();
    let mut kinds = Vec::new();
    r.ui.set_update_available(false);
    r.draw("used");
    for y in (46..676).step_by(6) {
        r.click(80.0, y as f32);
        let kind = r.ui.get_category().to_string();
        let now = (r.ui.get_view(), r.ui.get_library());
        if kind.is_empty() && seen.last() != Some(&now) {
            seen.push(now);
        } else if !kind.is_empty() && kinds.last() != Some(&kind) {
            kinds.push(kind);
        }
        if now.0 == 2 {
            break;
        }
    }
    assert!(
        seen.starts_with(&[(0, 0), (0, 4), (0, 2), (4, 2)]),
        "{seen:?}"
    );
    assert!(kinds.contains(&"documents".into()) && kinds.contains(&"other".into()));
    r.ui.set_view(0);
    r.ui.set_library(0);
    r.ui.set_category("".into());
    r.draw("used-again");
    // Rows, then the arrows and Delete.
    assert_eq!(r.click(400.0, 44.0 + 30.0 + 44.0 + 20.0), ["row 2"]);
    assert_eq!(r.key(Key::DownArrow.into()), ["key down"]);
    assert_eq!(r.key(Key::Delete.into()), ["key delete"]);
    assert_eq!(r.click(240.0, 58.0), ["sort name"]);
}

#[test]
fn the_theme_has_a_picture_to_choose_it_by() {
    for dark in [false, true] {
        let picture = crate::classic::sample(292, 116, 2.0, dark, [0x1a, 0x66, 0xe0]);
        let pixels = picture.to_rgba8_premultiplied().expect("a drawing");
        let colours: std::collections::HashSet<_> =
            pixels.as_slice().iter().map(|p| (p.r, p.g, p.b)).collect();
        assert!(colours.len() > 12, "{}", colours.len());
    }
}

/// Several files are only taken off the list after a yes.
#[test]
fn removing_several_asks_in_the_foot() {
    let r = rig(1, 1);
    r.ui.set_selected_count(3);
    r.draw("three");
    r.ui.set_bulk_remove_armed(true);
    r.draw("asks");
    let foot = SIZE.1 as f32 - 20.0;
    let mut reached = Vec::new();
    let mut x = 846.0;
    while x > 600.0 && reached.is_empty() {
        reached = r.click(x, foot);
        x -= 6.0;
    }
    assert_eq!(reached, ["bulk-remove"]);
    assert!(!r.ui.get_bulk_remove_armed());
}

#[test]
fn every_kind_of_file_has_a_picture() {
    for code in [
        "PDF", "DOC", "XLS", "PPT", "ZIP", "AUD", "ISO", "EXE", "VID", "IMG", "FILE",
    ] {
        let picture = crate::classic::picture(code, 28);
        assert_eq!(
            (picture.size().width, picture.size().height),
            (28, 30),
            "{code}"
        );
        let pixels = picture.to_rgba8_premultiplied().unwrap();
        let full = pixels.as_slice().iter().filter(|p| p.a > 200).count();
        assert!(full > 250, "{code}: {full} full pixels");
    }
}
