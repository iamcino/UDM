//! B11.3 keyboard behavior tests for the zoned integration dialog:
//! D3 (Return = Download when the event reaches the root focus scope
//! unconsumed) and the tab order (design section 4: tab follows the
//! zones; in the action bar it follows the landed visual order
//! Cancel -> Add -> Download). Every stop in the walk is proven by
//! the observable effect of activating it, per rule R1 - a control
//! that renders but does nothing is a defect.
//!
//! The enumerated list in design section 4 predates the zoned
//! rebuild: it names the filename field second and the action bar
//! as Download -> Add -> Cancel. The B11.2 zoned layout (landed)
//! places the filename field at the end of Zone B and the action
//! bar in Windows commit order, and section 4's governing rule is
//! "tab order follows the zones and, in the action bar, the visual
//! order" - so the walk below pins the zoned order. The delta is
//! named in the B11.3 delivery checkpoint for the gate to confirm.
use crate::IntegrationWindow;
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::cell::Cell;
use std::rc::Rc;

fn labels(items: &[&str]) -> ModelRc<SharedString> {
    ModelRc::new(Rc::new(VecModel::from(
        items.iter().map(|s| SharedString::from(*s)).collect::<Vec<_>>(),
    )))
}

struct Fixture {
    ui: IntegrationWindow,
    copy: Rc<Cell<u32>>,
    download: Rc<Cell<u32>>,
    dismiss: Rc<Cell<u32>>,
    add_paused: Rc<Cell<u32>>,
    browse: Rc<Cell<u32>>,
    quick_toggle: Rc<Cell<u32>>,
    quick_save: Rc<Cell<u32>>,
    quick_cancel: Rc<Cell<u32>>,
}

fn build(use_category: bool) -> Fixture {
    crate::state::test_platform::install();
    crate::state::test_platform::set_event_loop_proxy(true);
    let ui = IntegrationWindow::new().unwrap();
    ui.global::<crate::I18n>().on_translate(|key, _language| key);
    ui.set_language_index(0);
    ui.invoke_apply_appearance();
    ui.set_url_text("https://example.com/files/udm-manual.pdf".into());
    ui.set_countdown_text("Time left 0:47".into());
    ui.set_size_text("24.6 MB".into());
    ui.set_size_state(2);
    ui.set_use_category(use_category);
    ui.set_category_labels(labels(&["Documents", "Programs", "Videos"]));
    ui.set_category_index(0);
    ui.set_dir_text("C:\\Users\\Cino\\Downloads".into());
    ui.set_recent_labels(labels(&["C:\\Users\\Cino\\Downloads"]));
    ui.set_filename_text("udm-manual.pdf".into());
    let f = Fixture {
        copy: Rc::new(Cell::new(0)),
        download: Rc::new(Cell::new(0)),
        dismiss: Rc::new(Cell::new(0)),
        add_paused: Rc::new(Cell::new(0)),
        browse: Rc::new(Cell::new(0)),
        quick_toggle: Rc::new(Cell::new(0)),
        quick_save: Rc::new(Cell::new(0)),
        quick_cancel: Rc::new(Cell::new(0)),
        ui,
    };
    let c = f.copy.clone();
    f.ui.on_copy_url(move || c.set(c.get() + 1));
    let c = f.download.clone();
    f.ui.on_download(move || c.set(c.get() + 1));
    let c = f.dismiss.clone();
    f.ui.on_dismiss(move || c.set(c.get() + 1));
    let c = f.add_paused.clone();
    f.ui.on_add_paused(move || c.set(c.get() + 1));
    let c = f.browse.clone();
    f.ui.on_browse(move || c.set(c.get() + 1));
    let c = f.quick_toggle.clone();
    f.ui.on_quick_toggle(move || c.set(c.get() + 1));
    let c = f.quick_save.clone();
    f.ui.on_quick_save(move || c.set(c.get() + 1));
    let c = f.quick_cancel.clone();
    f.ui.on_quick_cancel(move || c.set(c.get() + 1));
    f.ui.show().unwrap();
    // The test platform starts the window at 0x0; without a real size
    // there is no layout, so pointer hits land nowhere and no element
    // can take focus. Pin the dialog's preferred size (560x460).
    f.ui
        .window()
        .set_size(slint::LogicalSize::new(560.0, 460.0));
    slint::platform::update_timers_and_animations();
    f
}

fn key(ui: &IntegrationWindow, text: SharedString) {
    ui.window().dispatch_event(WindowEvent::KeyPressed {
        text: text.clone(),
    });
    ui.window().dispatch_event(WindowEvent::KeyReleased { text });
    slint::platform::update_timers_and_animations();
}

fn tab(ui: &IntegrationWindow) {
    key(ui, Key::Tab.into());
}

fn enter(ui: &IntegrationWindow) {
    key(ui, Key::Return.into());
}

fn space(ui: &IntegrationWindow) {
    key(ui, " ".into());
}

fn type_text(ui: &IntegrationWindow, text: &str) {
    for ch in text.chars() {
        let s = ch.to_string();
        key(ui, s.into());
    }
}

/// Click a point on the window background inside the root focus
/// scope (left strip, clear of every card and control) so the scope
/// itself holds focus - the "focus is on the body" state of D3.
fn focus_body(ui: &IntegrationWindow) {
    let pos = slint::LogicalPosition::new(6.0, 200.0);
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

#[test]
fn d3_enter_on_body_fires_download() {
    let f = build(true);
    focus_body(&f.ui);
    enter(&f.ui);
    assert_eq!(f.download.get(), 1, "Return on the body is the default action");
    assert_eq!(f.dismiss.get(), 0);
}

#[test]
fn d3_enter_when_expired_does_not_fire_download() {
    let f = build(true);
    f.ui.set_expired(true);
    focus_body(&f.ui);
    enter(&f.ui);
    assert_eq!(f.download.get(), 0, "expired locks the default action");
    // Escape (Cancel) stays live when expired.
    key(&f.ui, Key::Escape.into());
    assert_eq!(f.dismiss.get(), 1);
}

#[test]
fn d3_enter_inside_filename_field_does_not_download() {
    let f = build(true);
    focus_body(&f.ui);
    // Stops: Copy, segmented, category ComboBox, "+", folder field,
    // Browse, recents ComboBox, remember CheckBox, filename field.
    for _ in 0..9 {
        tab(&f.ui);
    }
    type_text(&f.ui, "x");
    assert!(
        f.ui.get_filename_text().ends_with('x'),
        "typing reached the filename field, got {:?}",
        f.ui.get_filename_text()
    );
    enter(&f.ui);
    assert_eq!(
        f.download.get(),
        0,
        "Return inside a text field is consumed by the field"
    );
}

#[test]
fn tab_walk_zone_a_and_zone_b_first_half() {
    let f = build(false);
    focus_body(&f.ui);
    // Stop 1: Copy (Zone A).
    tab(&f.ui);
    enter(&f.ui);
    assert_eq!(f.copy.get(), 1, "first tab stop is the Copy button");
    assert_eq!(f.download.get(), 0, "a focused button consumes Return");
    // Stop 2: the segmented destination control (one stop).
    tab(&f.ui);
    assert!(!f.ui.get_use_category());
    enter(&f.ui);
    assert!(f.ui.get_use_category(), "Return toggles Folder -> Category");
    assert_eq!(f.download.get(), 0);
    // Stop 3: category ComboBox (appeared with use-category). Tab past
    // it; its presence in the chain is proven by the next stop landing.
    tab(&f.ui);
    // Stop 4: "+" quick-add toggle.
    tab(&f.ui);
    enter(&f.ui);
    assert_eq!(f.quick_toggle.get(), 1);
    assert_eq!(f.download.get(), 0);
    f.ui.set_quick_open(true);
    // Stop 5: quick-add folder field.
    tab(&f.ui);
    type_text(&f.ui, "Films");
    assert_eq!(f.ui.get_quick_folder(), "Films");
    enter(&f.ui);
    assert_eq!(f.quick_save.get(), 0, "Return in the field does not save");
    assert_eq!(f.download.get(), 0);
    // Stop 6: quick-add extensions field.
    tab(&f.ui);
    type_text(&f.ui, "mkv");
    assert_eq!(f.ui.get_quick_extensions(), "mkv");
    // Stop 7: quick-add Cancel.
    tab(&f.ui);
    enter(&f.ui);
    assert_eq!(f.quick_cancel.get(), 1, "quick Cancel is the seventh stop");
    assert_eq!(f.download.get(), 0);
}

#[test]
fn tab_walk_zone_b_second_half_and_action_bar() {
    let f = build(true);
    focus_body(&f.ui);
    // Stops 1-4: Copy, segmented, category ComboBox, "+".
    for _ in 0..4 {
        tab(&f.ui);
    }
    // Stop 5: folder field.
    tab(&f.ui);
    type_text(&f.ui, "X");
    assert!(
        f.ui.get_dir_text().ends_with('X'),
        "typing reached the folder field, got {:?}",
        f.ui.get_dir_text()
    );
    enter(&f.ui);
    assert_eq!(f.download.get(), 0);
    // Stop 6: Browse.
    tab(&f.ui);
    enter(&f.ui);
    assert_eq!(f.browse.get(), 1, "Browse is the sixth stop");
    assert_eq!(f.download.get(), 0);
    // Stop 7: recents ComboBox. Space must not reach the root scope;
    // Escape closes any popup it opened (and would dismiss via the
    // root scope only if no popup was open - either way the walk
    // continues; dismiss is asserted by its delta at the Cancel stop).
    tab(&f.ui);
    space(&f.ui);
    assert_eq!(f.download.get(), 0);
    key(&f.ui, Key::Escape.into());
    // Stop 8: remember CheckBox.
    let before = f.ui.get_remember_dir();
    tab(&f.ui);
    space(&f.ui);
    assert_ne!(
        f.ui.get_remember_dir(),
        before,
        "Space toggles the remember CheckBox"
    );
    assert_eq!(f.download.get(), 0);
    // Stop 9: filename field (consumption proven in the D3 test).
    tab(&f.ui);
    // Stop 10: Cancel (action bar, visual first).
    tab(&f.ui);
    let dismissed_before = f.dismiss.get();
    enter(&f.ui);
    assert_eq!(
        f.dismiss.get(),
        dismissed_before + 1,
        "Cancel is the first action-bar stop"
    );
    assert_eq!(f.download.get(), 0);
}

#[test]
fn tab_walk_action_bar_add_then_download() {
    // Add is the second action-bar stop (12th overall here).
    let f = build(true);
    focus_body(&f.ui);
    for _ in 0..11 {
        tab(&f.ui);
    }
    enter(&f.ui);
    assert_eq!(f.add_paused.get(), 1, "Add follows Cancel in the action bar");
    assert_eq!(f.download.get(), 0);
    // Download is the last stop.
    let f = build(true);
    focus_body(&f.ui);
    for _ in 0..12 {
        tab(&f.ui);
    }
    enter(&f.ui);
    assert_eq!(f.download.get(), 1, "Download is the final tab stop");
}

#[test]
fn escape_on_body_dismisses() {
    let f = build(true);
    focus_body(&f.ui);
    key(&f.ui, Key::Escape.into());
    assert_eq!(f.dismiss.get(), 1);
}
