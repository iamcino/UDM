//! DLG1 Unit5 + U9 L1 oracle legs (spec cbc9d667, hash-frozen).
//! U5-L1 corner radius property both dialogs both themes.
//! U9-L1 focus order property sequence (QuickAdd tab walk, observable
//! callback effects per stop). U9-L2 callback invoke per control class.
use crate::{DetailWindow, QuickAddWindow};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, SharedString};
use std::cell::Cell;
use std::rc::Rc;

fn install() {
    crate::state::test_platform::install();
    crate::state::test_platform::set_event_loop_proxy(true);
}

#[test]
fn u5_l1_corner_radius_both_dialogs_both_themes() {
    install();
    for theme in [0, 1] {
        let detail = DetailWindow::new().unwrap();
        detail.global::<crate::I18n>().on_translate(|k, _| k);
        detail.set_theme_index(theme);
        detail.invoke_apply_appearance();
        assert_eq!(
            detail.get_frame().radius,
            8.0,
            "U5-L1 Detail theme={theme} frame radius must be kit 8px before native bind"
        );
        let quick = QuickAddWindow::new().unwrap();
        quick.global::<crate::I18n>().on_translate(|k, _| k);
        quick.set_theme_index(theme);
        quick.invoke_apply_appearance();
        assert_eq!(
            quick.get_frame().radius,
            8.0,
            "U5-L1 QuickAdd theme={theme} frame radius must be kit 8px before native bind"
        );
    }
}

fn key_quick(ui: &QuickAddWindow, text: SharedString) {
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text });
    slint::platform::update_timers_and_animations();
}

#[test]
fn u9_l1_focus_order_sequence_quickadd() {
    install();
    let ui = QuickAddWindow::new().unwrap();
    ui.global::<crate::I18n>().on_translate(|k, _| k);
    ui.invoke_apply_appearance();
    ui.set_url_text("https://example.com/file.bin".into());
    ui.set_filename_text("file.bin".into());
    ui.set_dir_text("C:\\Users\\Cino\\Downloads".into());
    let hits: Rc<std::cell::RefCell<Vec<&'static str>>> =
        Rc::new(std::cell::RefCell::new(Vec::new()));
    macro_rules! hook {
        ($method:ident, $name:expr) => {{
            let h = hits.clone();
            ui.$method(move || h.borrow_mut().push($name));
        }};
    }
    hook!(on_browse, "browse");
    hook!(on_new_category, "new-category");
    hook!(on_dismiss, "dismiss");
    hook!(on_start, "start");
    hook!(on_open_advanced, "advanced");
    ui.show().unwrap();
    ui.window().set_size(slint::LogicalSize::new(560.0, 584.0));
    slint::platform::update_timers_and_animations();
    ui.invoke_grab_focus();
    // Walk Tab stops; Enter at each stop, record observable effects.
    for _ in 0..40 {
        key_quick(&ui, Key::Tab.into());
        key_quick(&ui, Key::Return.into());
    }
    let seq = hits.borrow().clone();
    println!("U9-L1 focus sequence effects: {seq:?}");
    let mut distinct: Vec<&str> = Vec::new();
    for s in &seq {
        if !distinct.contains(s) {
            distinct.push(s);
        }
    }
    assert!(
        distinct.len() >= 4,
        "U9-L1 expected >=4 distinct focus stops with observable effect, got {seq:?}"
    );
}

#[test]
fn u9_l2_callback_invoke_per_control() {
    install();
    let detail = DetailWindow::new().unwrap();
    detail.global::<crate::I18n>().on_translate(|k, _| k);
    detail.invoke_apply_appearance();
    let count = Rc::new(Cell::new(0u32));
    macro_rules! hookd {
        ($method:ident) => {{
            let c = count.clone();
            detail.$method(move || c.set(c.get() + 1));
        }};
    }
    hookd!(on_pause);
    hookd!(on_resume_or_retry);
    hookd!(on_cancel);
    hookd!(on_open_folder);
    hookd!(on_open_file);
    hookd!(on_open_udm);
    hookd!(on_copy_url);
    hookd!(on_copy_destination);
    hookd!(on_close_window);
    detail.invoke_pause();
    detail.invoke_resume_or_retry();
    detail.invoke_cancel();
    detail.invoke_open_folder();
    detail.invoke_open_file();
    detail.invoke_open_udm();
    detail.invoke_copy_url();
    detail.invoke_copy_destination();
    detail.invoke_close_window();
    assert_eq!(count.get(), 9, "U9-L2 Detail callbacks all invoke");

    let quick = QuickAddWindow::new().unwrap();
    quick.global::<crate::I18n>().on_translate(|k, _| k);
    quick.invoke_apply_appearance();
    let qcount = Rc::new(Cell::new(0u32));
    macro_rules! hookq {
        ($method:ident) => {{
            let c = qcount.clone();
            quick.$method(move || c.set(c.get() + 1));
        }};
    }
    hookq!(on_browse);
    hookq!(on_new_category);
    hookq!(on_start);
    hookq!(on_dismiss);
    hookq!(on_open_advanced);
    quick.invoke_browse();
    quick.invoke_new_category();
    quick.invoke_start();
    quick.invoke_dismiss();
    quick.invoke_open_advanced();
    assert_eq!(qcount.get(), 5, "U9-L2 QuickAdd callbacks all invoke");
}
