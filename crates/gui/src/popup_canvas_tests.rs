//! Tray popup rebuilt to the canvas Tray board: header pause-all, one card
//! of flat rows (click opens the detail window, one inline control), and a
//! bottom bar of five shortcuts. Every control is driven by a real pointer
//! click at its rendered position against recording handlers.
use crate::{PopupWindow, TaskRow};
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::cell::RefCell;
use std::rc::Rc;

fn row(id: f32, state: &str, pause: bool, resume: bool, retry: bool, file: bool) -> TaskRow {
    TaskRow {
        id,
        name: format!("file-{id}.zip").into(),
        state: state.into(),
        state_label: state.into(),
        percent: 0.42,
        speed_text: "4.27 MB/s".into(),
        eta_text: "02:34 left".into(),
        glyph: "ZIP".into(),
        can_pause: pause,
        can_resume: resume,
        can_retry: retry,
        can_open_file: file,
        ..TaskRow::default()
    }
}

struct Fixture {
    ui: PopupWindow,
    log: Rc<RefCell<Vec<String>>>,
}

fn build(rows: Vec<TaskRow>) -> Fixture {
    crate::state::test_platform::install();
    crate::state::test_platform::set_event_loop_proxy(true);
    let ui = PopupWindow::new().unwrap();
    ui.set_total_text("2 downloading · 12.8 MB/s".into());
    ui.set_can_pause_all(rows.iter().any(|r| r.can_pause));
    ui.set_can_resume_all(rows.iter().any(|r| r.can_resume));
    ui.set_rows(ModelRc::new(VecModel::from(rows)));
    let log = Rc::new(RefCell::new(Vec::new()));
    macro_rules! rec {
        ($on:ident, $name:expr) => {{
            let l = log.clone();
            ui.$on(move || l.borrow_mut().push($name.to_string()));
        }};
    }
    macro_rules! rec_id {
        ($on:ident, $name:expr) => {{
            let l = log.clone();
            ui.$on(move |id| l.borrow_mut().push(format!("{}:{}", $name, id)));
        }};
    }
    rec!(on_pause_all, "pause-all");
    rec!(on_resume_all, "resume-all");
    rec!(on_add_download, "add");
    rec!(on_open_drop_target, "drop");
    rec!(on_open_main, "open-main");
    rec!(on_open_settings, "settings");
    rec!(on_quit, "quit");
    rec_id!(on_open_detail, "detail");
    rec_id!(on_pause_row, "pause");
    rec_id!(on_resume_row, "resume");
    rec_id!(on_retry_row, "retry");
    rec_id!(on_open_file_row, "file");
    ui.set_available_width(460.0);
    ui.set_available_height(800.0);
    ui.show().unwrap();
    slint::platform::update_timers_and_animations();
    Fixture { ui, log }
}

fn click(ui: &PopupWindow, x: f32, y: f32) {
    let pos = slint::LogicalPosition::new(x, y);
    ui.window()
        .dispatch_event(WindowEvent::PointerMoved { position: pos });
    ui.window().dispatch_event(WindowEvent::PointerPressed {
        position: pos,
        button: PointerEventButton::Left,
    });
    ui.window().dispatch_event(WindowEvent::PointerReleased {
        position: pos,
        button: PointerEventButton::Left,
    });
    slint::platform::update_timers_and_animations();
}

fn row_center_y(f: &Fixture, index: usize) -> f32 {
    f.ui.get_card_y() + f.ui.get_row_height() * (index as f32 + 0.5)
}

fn row_button_x(f: &Fixture) -> f32 {
    // Row padding-right 8px, 32px button.
    f.ui.get_card_x() + f.ui.get_card_width() - 8.0 - 16.0
}

fn bar_button_center(f: &Fixture, slot: usize) -> (f32, f32) {
    let pitch = (f.ui.get_card_width() + 20.0 - 16.0) / 5.0;
    (
        8.0 + pitch * (slot as f32 + 0.5),
        f.ui.get_bar_y() + 7.0 + 27.0,
    )
}

fn standard() -> Fixture {
    build(vec![
        row(1.0, "downloading", true, false, false, false),
        row(2.0, "paused", false, true, false, false),
        row(3.0, "failed", false, false, true, false),
        row(4.0, "completed", false, false, false, true),
    ])
}

#[test]
fn row_inline_control_fires_the_right_verb_per_state() {
    let f = standard();
    for i in 0..4 {
        click(&f.ui, row_button_x(&f), row_center_y(&f, i));
    }
    assert_eq!(
        *f.log.borrow(),
        vec!["pause:1", "resume:2", "retry:3", "file:4"]
    );
}

#[test]
fn row_body_click_opens_the_detail_window() {
    let f = standard();
    click(&f.ui, f.ui.get_card_x() + 120.0, row_center_y(&f, 1));
    assert_eq!(*f.log.borrow(), vec!["detail:2"]);
}

#[test]
fn header_control_pauses_all_while_anything_runs() {
    let f = standard();
    click(
        &f.ui,
        f.ui.get_pause_all_x() + 16.0,
        f.ui.get_pause_all_y() + 16.0,
    );
    assert_eq!(*f.log.borrow(), vec!["pause-all"]);
}

#[test]
fn header_control_resumes_all_when_only_paused_work_is_left() {
    let f = build(vec![row(2.0, "paused", false, true, false, false)]);
    click(
        &f.ui,
        f.ui.get_pause_all_x() + 16.0,
        f.ui.get_pause_all_y() + 16.0,
    );
    assert_eq!(*f.log.borrow(), vec!["resume-all"]);
}

#[test]
fn bottom_bar_has_the_five_canvas_shortcuts_in_order() {
    let f = standard();
    for slot in 0..5 {
        let (x, y) = bar_button_center(&f, slot);
        click(&f.ui, x, y);
    }
    assert_eq!(
        *f.log.borrow(),
        vec!["add", "drop", "open-main", "settings", "quit"]
    );
}

#[test]
fn bar_sits_at_the_bottom_and_card_spans_the_rows() {
    let f = standard();
    let height = crate::tray::popup_height(4, false);
    assert_eq!(f.ui.get_bar_y() + f.ui.get_bar_height(), height);
    assert_eq!(f.ui.get_card_y(), 54.0);
    assert_eq!(f.ui.get_card_x(), 10.0);
    assert_eq!(f.ui.get_card_width(), 440.0);
}

#[test]
fn open_udm_uses_the_logo_not_a_home_glyph() {
    let src = include_str!("../ui/popup.slint");
    assert!(src.contains("BarButton { use-logo: true; label: root.open-label;"));
    assert!(src.contains("if root.use-logo: UdmMark { width: 20px; height: 20px; }"));
    assert!(!src.contains("Glyphs.home"));
}

#[test]
fn download_speed_uses_the_lime_speed_tint() {
    let src = include_str!("../ui/popup.slint");
    let at = src.find("text: row.speed-text;").unwrap();
    let block = &src[at..at + 420];
    assert!(block.contains("color: UdmState.speed;"));
    assert!(block.contains("font-weight: 700;"));
}

#[test]
fn header_total_speed_uses_the_lime_speed_tint() {
    let src = include_str!("../ui/popup.slint");
    let at = src.find("text: root.total-speed;").unwrap();
    let block = &src[at..at + 300];
    assert!(block.contains("color: UdmState.speed;"));
    assert!(block.contains("font-weight: 700;"));
}

#[test]
fn render_dump() {
    let Some(dir) = std::env::var_os("UDM_TRAY_CANVAS_DIR") else {
        return;
    };
    let mut a = row(1.0, "downloading", true, false, false, false);
    a.name = "Hoi-nghi-ATTT-2026-ghi-hinh.mp4".into();
    a.glyph = "VID".into();
    a.percent = 0.35;
    a.speed_text = "24,6 MiB/s".into();
    a.eta_text = "còn 4 phút".into();
    let mut b = row(2.0, "downloading", true, false, false, false);
    b.name = "ubuntu-26.04-desktop-amd64.iso".into();
    b.glyph = "ISO".into();
    b.percent = 0.18;
    b.speed_text = "6,8 MiB/s".into();
    b.eta_text = "còn 12 phút".into();
    let mut c = row(3.0, "paused", false, true, false, false);
    c.name = "ISO-27001-2022-Annex-A.pdf".into();
    c.glyph = "PDF".into();
    c.percent = 0.62;
    c.state_label = "Tạm dừng".into();
    let mut d = row(4.0, "failed", false, false, true, false);
    d.name = "bao-cao-quy-4.xlsx".into();
    d.glyph = "XLS".into();
    d.percent = 0.08;
    d.state_label = "Lỗi kết nối".into();
    let f = build(vec![a, b, c, d]);
    f.ui.set_total_text("2 đang tải · ".into());
    f.ui.set_total_speed("31,4 MiB/s".into());
    f.ui.set_add_label("Thêm".into());
    f.ui.set_drop_label("Ô thả đường dẫn".into());
    f.ui.set_open_label("Mở UDM".into());
    f.ui.set_settings_label("Cài đặt".into());
    f.ui.set_quit_label("Thoát".into());
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    for dark in [true, false] {
        f.ui.set_theme_dark(dark);
        f.ui.invoke_apply_theme();
        let window = crate::state::test_platform::latest_window();
        let (w, h) = (460u32, crate::tray::popup_height(4, false) as u32);
        window.set_size(slint::PhysicalSize::new(w, h));
        let mut pixels = vec![slint::Rgb8Pixel::default(); (w * h) as usize];
        for _ in 0..2 {
            slint::platform::update_timers_and_animations();
            crate::state::test_platform::settle_animations();
            window.request_redraw();
            window.draw_if_needed(|r| {
                r.render(&mut pixels, w as usize);
            });
        }
        let bytes: Vec<_> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
        image::save_buffer(
            dir.join(format!("tray-{}.png", if dark { "dark" } else { "light" })),
            &bytes,
            w,
            h,
            image::ColorType::Rgb8,
        )
        .unwrap();
    }
}
