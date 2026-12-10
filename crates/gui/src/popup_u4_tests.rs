//! U4 behavior tests for the tray popup: Copy URL / Copy
//! Destination icon buttons on the selected row's card (with the
//! check-feedback state), Ctrl+C copying the selected row's URL,
//! Tab cycling the enabled controls with a visible focus
//! position, and Enter/Space activating the focused control or,
//! with no focus position, the contextual primary. Handlers are
//! recorders; activation is by real pointer clicks and real key
//! events at the rendered positions.
use crate::{PopupWindow, TaskRow};
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::cell::RefCell;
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

struct Fixture {
    ui: PopupWindow,
    pause: Rc<RefCell<Vec<f32>>>,
    resume: Rc<RefCell<Vec<f32>>>,
    copy_url: Rc<RefCell<Vec<f32>>>,
    copy_dest: Rc<RefCell<Vec<f32>>>,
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
    ui.set_file_label("Open File".into());
    ui.set_folder_label("Open Folder".into());
    ui.set_copy_url_label("Copy URL".into());
    ui.set_copy_dest_label("Copy Destination".into());
    ui.set_update_label("Update".into());
    ui.set_update_enabled(true);
    ui.set_quit_label("Quit".into());
    ui.set_total_text("3 active - 12.8 MB/s".into());
    ui.set_empty_text("No active downloads".into());
    let rows = vec![
        row(1.0, "Ubuntu 27.04 desktop.iso", true, false, true, false),
        row(2.0, "Design resources.zip", false, true, true, false),
        row(3.0, "Documentation.pdf", false, false, false, true),
    ];
    ui.set_rows(ModelRc::new(VecModel::from(rows)));
    let f = Fixture {
        pause: Rc::new(RefCell::new(Vec::new())),
        resume: Rc::new(RefCell::new(Vec::new())),
        copy_url: Rc::new(RefCell::new(Vec::new())),
        copy_dest: Rc::new(RefCell::new(Vec::new())),
        ui,
    };
    let v = f.pause.clone();
    f.ui.on_pause_row(move |id| v.borrow_mut().push(id));
    let v = f.resume.clone();
    f.ui.on_resume_row(move |id| v.borrow_mut().push(id));
    let v = f.copy_url.clone();
    f.ui.on_copy_url(move |id| v.borrow_mut().push(id));
    let v = f.copy_dest.clone();
    f.ui.on_copy_destination(move |id| v.borrow_mut().push(id));
    f.ui.set_available_width(620.0);
    f.ui.set_available_height(356.0);
    f.ui.show().unwrap();
    slint::platform::update_timers_and_animations();
    f
}

fn click(ui: &PopupWindow, x: f32, y: f32) {
    let pos = slint::LogicalPosition::new(x, y);
    ui.window()
        .dispatch_event(WindowEvent::PointerPressed {
            position: pos,
            button: PointerEventButton::Left,
        });
    ui.window()
        .dispatch_event(WindowEvent::PointerReleased {
            position: pos,
            button: PointerEventButton::Left,
        });
    slint::platform::update_timers_and_animations();
}

fn key(ui: &PopupWindow, text: slint::SharedString) {
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text });
    slint::platform::update_timers_and_animations();
}

// Copy buttons on the selected (first) row's card, top-right:
// card inner right edge at x=592; dest button center 579, URL
// button center 545; name-row center y=87.
const COPY_URL_POS: (f32, f32) = (385.0, 87.0);
const COPY_DEST_POS: (f32, f32) = (419.0, 87.0);

#[test]
fn copy_url_button_fires_for_the_selected_row_and_shows_check() {
    let f = build();
    click(&f.ui, COPY_URL_POS.0, COPY_URL_POS.1);
    assert_eq!(*f.copy_url.borrow(), vec![1.0]);
    assert_eq!(f.ui.get_copied_which(), "url");
    assert!(f.copy_dest.borrow().is_empty());
}

#[test]
fn copy_destination_button_fires_for_the_selected_row() {
    let f = build();
    click(&f.ui, COPY_DEST_POS.0, COPY_DEST_POS.1);
    assert_eq!(*f.copy_dest.borrow(), vec![1.0]);
    assert_eq!(f.ui.get_copied_which(), "dest");
    assert!(f.copy_url.borrow().is_empty());
}

#[test]
fn ctrl_c_copies_the_selected_rows_url() {
    let f = build();
    f.ui.invoke_grab_focus();
    let control: slint::SharedString = Key::Control.into();
    f.ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: control.clone() });
    f.ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: "c".into() });
    assert_eq!(*f.copy_url.borrow(), vec![1.0]);
    f.ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text: "c".into() });
    f.ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text: control });
    slint::platform::update_timers_and_animations();
}

#[test]
fn enter_without_focus_activates_the_contextual_primary() {
    // Row 1 is downloading: the contextual primary is Pause.
    let f = build();
    f.ui.invoke_grab_focus();
    key(&f.ui, Key::Return.into());
    assert_eq!(*f.pause.borrow(), vec![1.0]);
}

#[test]
fn tab_cycles_to_the_first_enabled_control_and_enter_activates_it() {
    // Row 1 (downloading): resume/retry disabled, so the first
    // enabled control in the cycle is Pause (index 1).
    let f = build();
    f.ui.invoke_grab_focus();
    key(&f.ui, Key::Tab.into());
    assert_eq!(f.ui.get_tab_index(), 1);
    key(&f.ui, Key::Return.into());
    assert_eq!(*f.pause.borrow(), vec![1.0]);
}

#[test]
fn tab_skips_disabled_controls() {
    // Select row 3 (completed): pause/resume/cancel disabled;
    // the cycle must land on Open File (index 3) first.
    let f = build();
    f.ui.set_selected_index(2);
    f.ui.invoke_grab_focus();
    key(&f.ui, Key::Tab.into());
    assert_eq!(f.ui.get_tab_index(), 3);
}
