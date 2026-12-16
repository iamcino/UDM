//! B11.3 keyboard behavior tests for the DLG1 integration dialog:
//! AC-DLG-KEYS (grab-focus lands in the file name field, Enter in a
//! single-line field or on the body fires Download when not expired,
//! Esc dismisses) and the tab order, which follows the zones and, in
//! the action bar, the visual order Cancel -> Download. Every stop in
//! the walk is proven by the observable effect of activating it, per
//! rule R1 - a control that renders but does nothing is a defect.
use crate::IntegrationWindow;
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::cell::Cell;
use std::rc::Rc;

fn labels(items: &[&str]) -> ModelRc<SharedString> {
    ModelRc::new(Rc::new(VecModel::from(
        items
            .iter()
            .map(|s| SharedString::from(*s))
            .collect::<Vec<_>>(),
    )))
}

struct Fixture {
    ui: IntegrationWindow,
    copy: Rc<Cell<u32>>,
    download: Rc<Cell<u32>>,
    dismiss: Rc<Cell<u32>>,
    browser_return: Rc<Cell<u32>>,
    browse: Rc<Cell<u32>>,
    new_category: Rc<Cell<u32>>,
}

fn build() -> Fixture {
    crate::state::test_platform::install();
    crate::state::test_platform::set_event_loop_proxy(true);
    let ui = IntegrationWindow::new().unwrap();
    ui.global::<crate::I18n>()
        .on_translate(|key, _language| key);
    ui.set_language_index(0);
    ui.invoke_apply_appearance();
    ui.set_url_text("https://example.com/files/udm-manual.pdf".into());
    ui.set_countdown_text("Time left 0:47".into());
    ui.set_size_text("24.6 MB".into());
    ui.set_size_state(2);
    ui.set_category_labels(labels(&["Documents", "Programs", "Videos"]));
    ui.set_category_index(0);
    ui.set_dir_text("C:\\Users\\Cino\\Downloads".into());
    ui.set_recent_labels(labels(&["C:\\Users\\Cino\\Downloads"]));
    ui.set_filename_text("udm-manual.pdf".into());
    let f = Fixture {
        copy: Rc::new(Cell::new(0)),
        download: Rc::new(Cell::new(0)),
        dismiss: Rc::new(Cell::new(0)),
        browser_return: Rc::new(Cell::new(0)),
        browse: Rc::new(Cell::new(0)),
        new_category: Rc::new(Cell::new(0)),
        ui,
    };
    let c = f.copy.clone();
    f.ui.on_copy_url(move || c.set(c.get() + 1));
    let c = f.download.clone();
    f.ui.on_download(move || c.set(c.get() + 1));
    let c = f.dismiss.clone();
    f.ui.on_dismiss(move || c.set(c.get() + 1));
    let c = f.browser_return.clone();
    f.ui.on_browser_return(move || c.set(c.get() + 1));
    let c = f.browse.clone();
    f.ui.on_browse(move || c.set(c.get() + 1));
    let c = f.new_category.clone();
    f.ui.on_new_category(move || c.set(c.get() + 1));
    f.ui.show().unwrap();
    // The test platform starts the window at 0x0; without a real size
    // there is no layout, so pointer hits land nowhere and no element
    // can take focus. Pin the dialog's preferred size (560x504).
    f.ui.window()
        .set_size(slint::LogicalSize::new(560.0, 504.0));
    slint::platform::update_timers_and_animations();
    f
}

fn key(ui: &IntegrationWindow, text: SharedString) {
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text });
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
/// itself holds focus - the "focus is on the body" state.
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
fn enter_on_body_fires_download() {
    let f = build();
    focus_body(&f.ui);
    enter(&f.ui);
    assert_eq!(
        f.download.get(),
        1,
        "Return on the body is the default action"
    );
    assert_eq!(f.dismiss.get(), 0);
}

#[test]
fn enter_when_expired_does_not_fire_download() {
    let f = build();
    f.ui.set_expired(true);
    focus_body(&f.ui);
    enter(&f.ui);
    assert_eq!(f.download.get(), 0, "expired locks the default action");
    // Escape (Cancel) stays live when expired.
    key(&f.ui, Key::Escape.into());
    assert_eq!(f.dismiss.get(), 1);
}

/// AC-DLG-KEYS: grab-focus focuses the file name field, and Enter
/// there fires Download.
#[test]
fn grab_focus_lands_in_filename_and_enter_downloads() {
    let f = build();
    f.ui.invoke_grab_focus();
    slint::platform::update_timers_and_animations();
    type_text(&f.ui, "x");
    assert!(
        f.ui.get_filename_text().contains('x'),
        "grab-focus must focus filename-field, got {:?}",
        f.ui.get_filename_text()
    );
    enter(&f.ui);
    assert_eq!(f.download.get(), 1, "Enter in the filename field downloads");
}

/// AC-DLG-KEYS: Enter in the Save-to path field fires Download.
#[test]
fn enter_inside_dir_field_downloads() {
    let f = build();
    focus_body(&f.ui);
    // Stops: file name, Copy URL, Save-to path field.
    for _ in 0..3 {
        tab(&f.ui);
    }
    type_text(&f.ui, "X");
    assert!(
        f.ui.get_dir_text().ends_with('X'),
        "typing reached the path field, got {:?}",
        f.ui.get_dir_text()
    );
    enter(&f.ui);
    assert_eq!(f.download.get(), 1, "Enter in the path field downloads");
}

#[test]
fn enter_inside_filename_when_expired_does_not_download() {
    let f = build();
    f.ui.set_expired(true);
    f.ui.invoke_grab_focus();
    slint::platform::update_timers_and_animations();
    enter(&f.ui);
    assert_eq!(f.download.get(), 0, "expired locks Enter in fields too");
}

/// Tab walk in reading order (redesign), with the fixture's 1 recent
/// folder and 3 categories: 1 file name, 2 Copy URL, 3 path field,
/// 4 Browse, 5 recent-folder chip, 6-8 category chips, 9 "+",
/// 10 remember switch, 11 Via browser (browser-return), 12 Cancel,
/// 13 Download.
#[test]
fn tab_walk_zone_order_to_cancel() {
    let f = build();
    focus_body(&f.ui);
    tab(&f.ui);
    type_text(&f.ui, "x");
    assert!(
        f.ui.get_filename_text().ends_with('x'),
        "first stop is the file name field, got {:?}",
        f.ui.get_filename_text()
    );

    tab(&f.ui);
    enter(&f.ui);
    assert_eq!(f.copy.get(), 1, "second tab stop is Copy URL");
    assert_eq!(f.download.get(), 0, "a focused button consumes Return");

    tab(&f.ui);
    type_text(&f.ui, "y");
    assert!(
        f.ui.get_dir_text().ends_with('y'),
        "third stop is the path field, got {:?}",
        f.ui.get_dir_text()
    );

    tab(&f.ui);
    enter(&f.ui);
    assert_eq!(f.browse.get(), 1, "Browse follows the path field");
    assert_eq!(f.download.get(), 0);

    // Stop 5: the recent-folder chip; 6-8: category chips. "+" landing
    // after them proves each chip holds one stop in the chain.
    for _ in 0..4 {
        tab(&f.ui);
    }
    tab(&f.ui);
    enter(&f.ui);
    assert_eq!(f.new_category.get(), 1, "the + chip fires new-category");
    assert_eq!(f.download.get(), 0);

    let before = f.ui.get_remember_dir();
    tab(&f.ui);
    space(&f.ui);
    assert_ne!(
        f.ui.get_remember_dir(),
        before,
        "Space toggles the remember switch"
    );

    tab(&f.ui);
    enter(&f.ui);
    assert_eq!(
        f.browser_return.get(),
        1,
        "Via browser is the first action-bar stop"
    );
    assert_eq!(f.dismiss.get(), 0, "Via browser is not Cancel");
    assert_eq!(f.download.get(), 0);

    tab(&f.ui);
    enter(&f.ui);
    assert_eq!(
        f.dismiss.get(),
        1,
        "Cancel follows Via browser in the footer"
    );
    assert_eq!(f.download.get(), 0);
}

#[test]
fn tab_walk_download_is_final_stop() {
    let f = build();
    focus_body(&f.ui);
    for _ in 0..13 {
        tab(&f.ui);
    }
    enter(&f.ui);
    assert_eq!(f.download.get(), 1, "Download is the final tab stop");
}

#[test]
fn escape_on_body_dismisses() {
    let f = build();
    focus_body(&f.ui);
    key(&f.ui, Key::Escape.into());
    assert_eq!(f.dismiss.get(), 1);
}
