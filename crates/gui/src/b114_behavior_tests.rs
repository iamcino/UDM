//! B11.4 per-control behavior tests for the integration dialog:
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
    dir_edited: Rc<Cell<u32>>,
    filename_edited: Rc<Cell<u32>>,
    use_category: Rc<RefCell<Vec<bool>>>,
    remember: Rc<RefCell<Vec<bool>>>,
    category_picked: Rc<RefCell<Vec<i32>>>,
    recent_picked: Rc<RefCell<Vec<String>>>,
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
    ui.set_recent_labels(labels(&[
        "C:\\Users\\Cino\\Downloads",
        "D:\\Archive",
    ]));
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
        dir_edited: Rc::new(Cell::new(0)),
        filename_edited: Rc::new(Cell::new(0)),
        use_category: Rc::new(RefCell::new(Vec::new())),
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
    let c = f.dir_edited.clone();
    f.ui.on_dir_edited(move || c.set(c.get() + 1));
    let c = f.filename_edited.clone();
    f.ui.on_filename_edited(move || c.set(c.get() + 1));
    let v = f.use_category.clone();
    f.ui
        .on_use_category_toggled(move |checked| v.borrow_mut().push(checked));
    let v = f.remember.clone();
    f.ui
        .on_remember_dir_toggled(move |checked| v.borrow_mut().push(checked));
    let v = f.category_picked.clone();
    f.ui
        .on_category_picked(move |index| v.borrow_mut().push(index));
    let v = f.recent_picked.clone();
    f.ui
        .on_recent_picked(move |value| v.borrow_mut().push(value.to_string()));
    f.ui.show().unwrap();
    f.ui.window()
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

/// Tab from the body to the stop numbered `n` (b113's walk, category
/// on): 1 Copy, 2 use-category, 3 category ComboBox, 4 quick-add +,
/// 5 folder field, 6 Browse, 7 recents ComboBox, 8 remember CheckBox,
/// 9 filename field, 10 Cancel, 11 Add paused, 12 Download.
fn tab_to(ui: &IntegrationWindow, n: usize) {
    for _ in 0..n {
        tab(ui);
    }
}

#[test]
fn copy_button_activation_fires_copy_url() {
    let f = build(true);
    focus_body(&f.ui);
    tab_to(&f.ui, 1);
    space(&f.ui);
    assert_eq!(f.copy.get(), 1, "Copy button must fire copy-url");
}

#[test]
fn use_category_toggle_fires_with_the_new_value() {
    // The destination control is a two-segment switch (Folder |
    // Category) behind one FocusScope: arrows, Space and Return each
    // toggle it. The fixture's own set_use_category(true) already
    // recorded one callback, so clear the recorder first; then one
    // Space at the stop must report exactly the flipped value.
    let f = build(true);
    focus_body(&f.ui);
    f.use_category.borrow_mut().clear();
    tab_to(&f.ui, 2);
    space(&f.ui);
    assert_eq!(
        *f.use_category.borrow(),
        vec![false],
        "toggling the destination segment to Folder must report false"
    );
}

#[test]
fn browse_button_activation_fires_browse() {
    let f = build(true);
    focus_body(&f.ui);
    tab_to(&f.ui, 6);
    space(&f.ui);
    assert_eq!(f.browse.get(), 1, "Browse button must fire browse");
}

#[test]
fn folder_field_typing_fires_dir_edited() {
    let f = build(true);
    focus_body(&f.ui);
    tab_to(&f.ui, 5);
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
fn remember_checkbox_toggle_fires_with_the_new_value() {
    let f = build(true);
    focus_body(&f.ui);
    tab_to(&f.ui, 7);
    space(&f.ui);
    assert_eq!(
        *f.remember.borrow(),
        vec![true],
        "ticking the remember checkbox must report true"
    );
}

#[test]
fn cancel_button_activation_dismisses() {
    let f = build(true);
    focus_body(&f.ui);
    tab_to(&f.ui, 9);
    space(&f.ui);
    assert_eq!(f.dismiss.get(), 1, "the Cancel button must fire dismiss");
    assert_eq!(f.download.get(), 0);
}

#[test]
fn quick_add_toggle_fires_and_panel_controls_answer() {
    let f = build(true);
    focus_body(&f.ui);
    tab_to(&f.ui, 4);
    space(&f.ui);
    assert_eq!(f.quick_toggle.get(), 1, "the + button must fire quick-toggle");
    // The production toggle handler opens the panel (quick-open) and
    // moves focus into it; mirror that state, then walk the panel:
    // its two fields take typed input and its Cancel button fires.
    f.ui.set_quick_open(true);
    f.ui.set_quick_folder("Games".into());
    // Panel tab stops follow the + stop: folder field, extensions
    // field, Cancel, Add category.
    tab_to(&f.ui, 3);
    space(&f.ui);
    assert_eq!(
        f.quick_cancel.get(),
        1,
        "the quick-add Cancel button must fire quick-cancel"
    );
}

#[test]
fn quick_add_save_button_fires() {
    let f = build(true);
    focus_body(&f.ui);
    f.ui.set_quick_open(true);
    f.ui.set_quick_folder("Games".into());
    // From the body with the panel open the walk is: Copy,
    // use-category, category ComboBox, +, quick folder, quick
    // extensions, quick Cancel, quick Add category.
    tab_to(&f.ui, 8);
    space(&f.ui);
    assert_eq!(
        f.quick_save.get(),
        1,
        "the quick-add Add category button must fire quick-save"
    );
}

#[test]
fn category_segment_mouse_click_toggles_on() {
    let f = build(false);
    f.use_category.borrow_mut().clear();
    for x in [150.0, 400.0] {
        let pos = slint::LogicalPosition::new(x, 220.0);
        f.ui.window().dispatch_event(WindowEvent::PointerMoved { position: pos });
        f.ui.window().dispatch_event(WindowEvent::PointerPressed {
            position: pos,
            button: PointerEventButton::Left,
        });
        f.ui.window().dispatch_event(WindowEvent::PointerReleased {
            position: pos,
            button: PointerEventButton::Left,
        });
        slint::platform::update_timers_and_animations();
    }
    assert!(f.ui.get_use_category(), "mouse click on Category must toggle the segment");
    assert_eq!(*f.use_category.borrow(), vec![true]);
}
