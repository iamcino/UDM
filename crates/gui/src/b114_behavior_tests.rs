//! B11.4 per-control behavior tests for the DLG1 integration dialog:
//! every visible control, activated by real input (tab walk + Space
//! or typing) against recording handlers, must fire its callback -
//! a control that renders but does nothing is a defect (rule R1).
//! The fixture mirrors b113's: the production handlers are replaced
//! by counters/recorders so the test proves the .slint wiring and
//! the control's own activation path, nothing downstream.
use crate::IntegrationWindow;
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::cell::{Cell, RefCell};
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
    dir_edited: Rc<Cell<u32>>,
    filename_edited: Rc<Cell<u32>>,
    remember: Rc<RefCell<Vec<bool>>>,
    category_picked: Rc<RefCell<Vec<i32>>>,
    recent_picked: Rc<RefCell<Vec<String>>>,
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
    ui.set_recent_labels(labels(&["C:\\Users\\Cino\\Downloads", "D:\\Archive"]));
    ui.set_filename_text("udm-manual.pdf".into());
    let f = Fixture {
        copy: Rc::new(Cell::new(0)),
        download: Rc::new(Cell::new(0)),
        dismiss: Rc::new(Cell::new(0)),
        browser_return: Rc::new(Cell::new(0)),
        browse: Rc::new(Cell::new(0)),
        new_category: Rc::new(Cell::new(0)),
        dir_edited: Rc::new(Cell::new(0)),
        filename_edited: Rc::new(Cell::new(0)),
        remember: Rc::new(RefCell::new(Vec::new())),
        category_picked: Rc::new(RefCell::new(Vec::new())),
        recent_picked: Rc::new(RefCell::new(Vec::new())),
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
    let c = f.dir_edited.clone();
    f.ui.on_dir_edited(move || c.set(c.get() + 1));
    let c = f.filename_edited.clone();
    f.ui.on_filename_edited(move || c.set(c.get() + 1));
    let v = f.remember.clone();
    f.ui.on_remember_dir_toggled(move |checked| v.borrow_mut().push(checked));
    let v = f.category_picked.clone();
    f.ui.on_category_picked(move |index| v.borrow_mut().push(index));
    let v = f.recent_picked.clone();
    f.ui.on_recent_picked(move |value| v.borrow_mut().push(value.to_string()));
    f.ui.show().unwrap();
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
/// scope so the scope itself holds focus (the b113 focus_body) - the
/// tab walk starts from the body.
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

/// Tab from the body to the stop numbered `n` (b113's redesigned walk,
/// with this fixture's 2 recent folders and 3 categories):
/// 1 file name, 2 Copy URL, 3 path field, 4 Browse, 5-6 recent-folder
/// chips, 7-9 category chips, 10 "+", 11 remember switch, 12 Via
/// browser (browser-return), 13 Cancel, 14 Download.
fn tab_to(ui: &IntegrationWindow, n: usize) {
    for _ in 0..n {
        tab(ui);
    }
}

#[test]
fn copy_button_activation_fires_copy_url() {
    let f = build();
    focus_body(&f.ui);
    tab_to(&f.ui, 2);
    space(&f.ui);
    assert_eq!(f.copy.get(), 1, "Copy URL button must fire copy-url");
}

#[test]
fn filename_field_typing_fires_filename_edited() {
    let f = build();
    focus_body(&f.ui);
    tab_to(&f.ui, 1);
    type_text(&f.ui, "x");
    assert!(
        f.filename_edited.get() >= 1,
        "typing in the file name field must fire filename-edited"
    );
    assert!(f.ui.get_filename_text().ends_with('x'));
}

#[test]
fn folder_field_typing_fires_dir_edited() {
    let f = build();
    focus_body(&f.ui);
    tab_to(&f.ui, 3);
    type_text(&f.ui, "x");
    assert!(
        f.dir_edited.get() >= 1,
        "typing in the folder field must fire dir-edited"
    );
    assert!(
        f.ui.get_dir_text().ends_with('x'),
        "the typed character must land in the folder field, got {:?}",
        f.ui.get_dir_text()
    );
}

#[test]
fn browse_button_activation_fires_browse() {
    let f = build();
    focus_body(&f.ui);
    tab_to(&f.ui, 4);
    space(&f.ui);
    assert_eq!(f.browse.get(), 1, "Browse button must fire browse");
}

/// A category chip, activated by Space, selects its category.
#[test]
fn category_chip_activation_picks_the_category() {
    let f = build();
    f.category_picked.borrow_mut().clear();
    focus_body(&f.ui);
    tab_to(&f.ui, 9);
    space(&f.ui);
    assert_eq!(
        f.ui.get_category_index(),
        2,
        "the third chip selects category 2"
    );
    assert_eq!(*f.category_picked.borrow(), vec![2]);
}

/// A recent-folder chip, activated by Space, fills Save to.
#[test]
fn recent_chip_activation_fills_save_to() {
    let f = build();
    focus_body(&f.ui);
    tab_to(&f.ui, 6);
    space(&f.ui);
    assert_eq!(f.ui.get_dir_text().as_str(), "D:\\Archive");
    assert_eq!(*f.recent_picked.borrow(), vec!["D:\\Archive".to_string()]);
}

#[test]
fn category_index_change_fires_category_picked() {
    let f = build();
    f.category_picked.borrow_mut().clear();
    f.ui.set_category_index(2);
    slint::platform::update_timers_and_animations();
    assert_eq!(
        *f.category_picked.borrow(),
        vec![2],
        "picking a category must report its index"
    );
}

#[test]
fn plus_button_activation_fires_new_category() {
    let f = build();
    focus_body(&f.ui);
    tab_to(&f.ui, 10);
    space(&f.ui);
    assert_eq!(
        f.new_category.get(),
        1,
        "the + button must fire new-category"
    );
}

/// AC-DLG-REMEMBER (control leg): the checkbox opens unchecked,
/// reports its new value, and a category switch does not clear it.
/// Persistence legs (checked writes, unchecked writes nothing) are
/// the U4 rigs in integration_dialog.rs.
#[test]
fn remember_opens_unchecked_and_survives_category_switch() {
    let f = build();
    assert!(!f.ui.get_remember_dir(), "switch opens unchecked");
    focus_body(&f.ui);
    tab_to(&f.ui, 11);
    space(&f.ui);
    assert_eq!(
        *f.remember.borrow(),
        vec![true],
        "turning the remember switch on must report true"
    );
    f.ui.set_category_index(1);
    slint::platform::update_timers_and_animations();
    assert!(
        f.ui.get_remember_dir(),
        "switching category must not clear the switch"
    );
}

#[test]
fn browser_return_activation_is_distinct_from_dismiss_and_download() {
    let f = build();
    focus_body(&f.ui);
    // Footer order: Via browser (12) - Cancel (13) - Download (14).
    tab_to(&f.ui, 12);
    space(&f.ui);
    assert_eq!(
        f.browser_return.get(),
        1,
        "the browser-return button must fire browser-return"
    );
    assert_eq!(f.dismiss.get(), 0, "browser-return is not Discard");
    assert_eq!(
        f.download.get(),
        0,
        "browser-return is not the primary download action"
    );
}

#[test]
fn cancel_button_activation_dismisses() {
    let f = build();
    focus_body(&f.ui);
    tab_to(&f.ui, 13);
    space(&f.ui);
    assert_eq!(f.dismiss.get(), 1, "the Cancel button must fire dismiss");
    assert_eq!(f.download.get(), 0);
}

/// AC-DLG-EMPTY-CAT (control leg): with the empty-folder hint on,
/// Download stays enabled and fires.
#[test]
fn empty_category_folder_keeps_download_enabled() {
    let f = build();
    f.ui.set_empty_category_folder(true);
    slint::platform::update_timers_and_animations();
    focus_body(&f.ui);
    tab_to(&f.ui, 14);
    space(&f.ui);
    assert_eq!(f.download.get(), 1, "Download must stay enabled");
}

/// AC-DLG-LAYOUT (source leg): no segmented control or inline
/// quick-open remains in the dialog source.
#[test]
fn dlg1_source_has_no_segmented_or_quick_open() {
    let source = include_str!("../ui/integration.slint");
    for gone in ["use-category", "quick-open", "add-paused", "seg-fs"] {
        assert!(!source.contains(gone), "DLG1 removes {gone}");
    }
    let quick = include_str!("../ui/quickadd.slint");
    for gone in ["callback later", "Adds paused", "Start Download"] {
        assert!(!quick.contains(gone), "DLG1 removes {gone} from quick-add");
    }
}
