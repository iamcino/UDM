//! U3 action-bar behavior tests for the tray popup: every bar
//! control, activated by a real pointer click at its rendered
//! position against recording handlers, must fire its callback with
//! the SELECTED row's id. A disabled control must not fire.
use crate::{PopupWindow, TaskRow};
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

fn row(
    id: f32,
    name: &str,
    can_pause: bool,
    can_resume: bool,
    can_cancel: bool,
    can_open_file: bool,
) -> TaskRow {
    TaskRow {
        id,
        name: name.into(),
        percent: 0.42,
        speed_text: "4.27 MB/s".into(),
        eta_text: "02:34 left".into(),
        can_pause,
        can_resume,
        can_cancel,
        can_open_file,
        can_open_folder: true,
        ..TaskRow::default()
    }
}

fn failed_row(id: f32, name: &str) -> TaskRow {
    // Failed caps (caps_for_state): can-retry only.
    TaskRow {
        id,
        name: name.into(),
        percent: 0.42,
        speed_text: "4.27 MB/s".into(),
        eta_text: "02:34 left".into(),
        can_retry: true,
        ..TaskRow::default()
    }
}

struct Fixture {
    ui: PopupWindow,
    pause: Rc<RefCell<Vec<f32>>>,
    resume: Rc<RefCell<Vec<f32>>>,
    cancel: Rc<RefCell<Vec<f32>>>,
    open_row: Rc<RefCell<Vec<f32>>>,
    open_file: Rc<RefCell<Vec<f32>>>,
    open_main: Rc<Cell<u32>>,
    retry: Rc<RefCell<Vec<f32>>>,
}

fn build() -> Fixture {
    crate::state::test_platform::install();
    crate::state::test_platform::set_event_loop_proxy(true);
    let ui = PopupWindow::new().unwrap();
    ui.set_open_label("Open UDM".into());
    ui.set_pause_label("Pause".into());
    ui.set_resume_label("Resume".into());
    ui.set_retry_label("Retry".into());
    ui.set_cancel_label("Cancel".into());
    ui.set_file_label("Open file".into());
    ui.set_folder_label("Open folder".into());
    ui.set_update_label("Update".into());
    ui.set_update_enabled(true);
    ui.set_quit_label("Quit".into());
    ui.set_total_text("3 active - 12.8 MB/s".into());
    ui.set_empty_text("No active downloads".into());
    let rows = vec![
        row(1.0, "Ubuntu 27.04 desktop.iso", true, false, true, false),
        row(2.0, "Design resources.zip", false, true, true, false),
        row(3.0, "Documentation.pdf", false, false, false, true),
        failed_row(4.0, "Manual.pdf"),
    ];
    ui.set_rows(ModelRc::new(VecModel::from(rows)));
    let f = Fixture {
        pause: Rc::new(RefCell::new(Vec::new())),
        resume: Rc::new(RefCell::new(Vec::new())),
        cancel: Rc::new(RefCell::new(Vec::new())),
        open_row: Rc::new(RefCell::new(Vec::new())),
        open_file: Rc::new(RefCell::new(Vec::new())),
        open_main: Rc::new(Cell::new(0)),
        retry: Rc::new(RefCell::new(Vec::new())),
        ui,
    };
    let v = f.pause.clone();
    f.ui.on_pause_row(move |id| v.borrow_mut().push(id));
    let v = f.resume.clone();
    f.ui.on_resume_row(move |id| v.borrow_mut().push(id));
    let v = f.retry.clone();
    f.ui.on_retry_row(move |id| v.borrow_mut().push(id));
    let v = f.cancel.clone();
    f.ui.on_cancel_row(move |id| v.borrow_mut().push(id));
    let v = f.open_row.clone();
    f.ui.on_open_row(move |id| v.borrow_mut().push(id));
    let v = f.open_file.clone();
    f.ui.on_open_file_row(move |id| v.borrow_mut().push(id));
    let c = f.open_main.clone();
    f.ui.on_open_main(move || c.set(c.get() + 1));
    f.ui.set_available_width(620.0);
    f.ui.set_available_height(356.0);
    f.ui.show().unwrap();
    slint::platform::update_timers_and_animations();
    f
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

// Bar geometry (logical): the action bar is the row above the
// footer; its vertical center sits at y=277. DLG1 Unit 2: exactly
// 4 row actions - Resume/Retry, Pause, Cancel, contextual Open
// (Open File when complete, Open Folder otherwise). Open UDM lives
// once in the header. Icon-only buttons are 36px wide on a 44px
// pitch from the 16px content padding.
const BAR_Y: f32 = 323.0;
const X_RESUME: f32 = 34.0;
const X_PAUSE: f32 = 78.0;
const X_CANCEL: f32 = 122.0;
const X_ROW_OPEN: f32 = 166.0;
// Old 5th/6th bar slots (Open Folder, Open UDM grid): must be inert.
const X_OLD_FOLDER_SLOT: f32 = 210.0;
const X_OLD_OPEN_UDM_SLOT: f32 = 254.0;
// Row cards: first card center y=118, second y=208 (82px card, 90px
// pitch, list starts under the 34px header + spacings).
const ROW1_Y: f32 = 126.0;
const ROW2_Y: f32 = 216.0;

#[test]
fn bar_pause_fires_for_the_selected_downloading_row() {
    let f = build();
    click(&f.ui, X_PAUSE, BAR_Y);
    assert_eq!(*f.pause.borrow(), vec![1.0]);
}

#[test]
fn bar_resume_is_disabled_for_a_downloading_row() {
    let f = build();
    click(&f.ui, X_RESUME, BAR_Y);
    assert!(
        f.resume.borrow().is_empty(),
        "Resume must not fire while the selected row is downloading"
    );
}

#[test]
fn row_click_selects_and_bar_resume_fires_for_the_paused_row() {
    let f = build();
    click(&f.ui, 120.0, ROW2_Y);
    assert_eq!(f.ui.get_selected_index(), 1, "row click must select row 2");
    click(&f.ui, X_RESUME, BAR_Y);
    assert_eq!(*f.resume.borrow(), vec![2.0]);
    assert!(f.pause.borrow().is_empty());
}

#[test]
fn bar_cancel_fires_for_the_selected_row() {
    let f = build();
    click(&f.ui, X_CANCEL, BAR_Y);
    assert_eq!(*f.cancel.borrow(), vec![1.0]);
}

#[test]
fn bar_open_folder_fires_for_the_selected_row() {
    // Row 2 is not complete, so the contextual Open slot is the
    // Open Folder action.
    let f = build();
    click(&f.ui, 120.0, ROW2_Y);
    click(&f.ui, X_ROW_OPEN, BAR_Y);
    assert_eq!(*f.open_row.borrow(), vec![2.0]);
    assert!(f.open_file.borrow().is_empty());
}

#[test]
fn bar_open_file_fires_for_the_completed_row() {
    let f = build();
    // Row 3 is below the fold at 356px height in the real popup; the
    // bar binds the selection model, so select it directly here -
    // the click path for selection is covered by the row-2 test.
    f.ui.set_selected_index(2);
    click(&f.ui, X_ROW_OPEN, BAR_Y);
    assert_eq!(*f.open_file.borrow(), vec![3.0]);
    assert!(f.open_row.borrow().is_empty());
}

#[test]
fn header_open_udm_fires() {
    // DLG1 Unit 2 (AC-POP-LAYOUT): Open UDM appears once, in the
    // header; click its rendered center via the rig geometry.
    let f = build();
    let x = f.ui.get_open_udm_button_x() + f.ui.get_open_udm_button_width() / 2.0;
    let y = f.ui.get_open_udm_button_y() + 17.0;
    assert!(y < 60.0, "Open UDM must sit in the header, got y={y}");
    click(&f.ui, x, y);
    assert_eq!(f.open_main.get(), 1);
}

#[test]
fn row_bar_has_exactly_four_actions() {
    // The old Open Folder and Open UDM bar slots are inert now.
    let f = build();
    click(&f.ui, X_OLD_FOLDER_SLOT, BAR_Y);
    click(&f.ui, X_OLD_OPEN_UDM_SLOT, BAR_Y);
    assert!(f.open_row.borrow().is_empty());
    assert!(f.open_file.borrow().is_empty());
    assert_eq!(f.open_main.get(), 0);
    // Contextual Open slot geometry matches the 4th pitch position.
    assert_eq!(f.ui.get_row_open_button_x(), 148.0);
}

#[test]
fn popup_width_floor_and_cap() {
    // AC-POP-LAYOUT: width caps at 460px, floors at 360px when the
    // available width allows, never exceeds available width.
    let f = build();
    // Headless platform does not drive window size from the width
    // binding; assert through rendered geometry instead: the
    // header cluster right edge sits inside the 460px cap inset.
    let right = f.ui.get_update_button_x() + f.ui.get_update_button_width();
    assert!(right <= 445.0, "header must fit the 460px cap, right={right}");
    assert!(f.ui.get_open_udm_button_x() > 200.0);
    f.ui.set_available_width(300.0);
    slint::platform::update_timers_and_animations();
    let right_narrow = f.ui.get_update_button_x() + f.ui.get_update_button_width();
    assert!(right_narrow <= 300.0, "never exceeds available width, right={right_narrow}");
}

#[test]
#[ignore = "evidence generator: run explicitly with UDM_POPUP_U3_RENDER_DIR set"]
fn popup_u3_render() {
    let f = build();
    // Drive the size through the window's own available-* contract
    // (the tray path): the height binding caps at available-height.
    f.ui.set_available_width(620.0);
    f.ui.set_available_height(356.0);
    let window = crate::state::test_platform::latest_window();
    let (width, height) = (620u32, 356u32);
    assert_eq!(window.size(), slint::PhysicalSize::new(width, height));
    slint::platform::update_timers_and_animations();
    let mut pixels = vec![slint::Rgb8Pixel::default(); (width * height) as usize];
    for pass in 0..4 {
        window.request_redraw();
        assert!(window.draw_if_needed(|r| {
            r.render(&mut pixels, width as usize);
        }));
        if pass == 1 {
            crate::state::test_platform::settle_animations();
        }
    }
    assert!(pixels.iter().filter(|p| p.b > 60).count() > 1000);
    if let Some(dir) = std::env::var_os("UDM_POPUP_U3_RENDER_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let bytes: Vec<_> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
        image::save_buffer(
            dir.join("popup-u3-620.png"),
            &bytes,
            width,
            height,
            image::ColorType::Rgb8,
        )
        .unwrap();
    }
}

#[test]
fn bar_retry_fires_for_the_failed_row() {
    let f = build();
    // The failed row is the 4th row; selecting it turns the shared
    // Resume/Retry slot into Retry (refresh glyph, retry-row verb).
    f.ui.set_selected_index(3);
    click(&f.ui, X_RESUME, BAR_Y);
    assert_eq!(*f.retry.borrow(), vec![4.0]);
    assert!(f.resume.borrow().is_empty());
}
