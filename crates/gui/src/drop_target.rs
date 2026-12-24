//! A4 floating drop target: a small always-on-top window opened only by the
//! explicit Settings button and closed by its own close/Escape. It accepts
//! URL text (paste, or text dropped onto the field) and routes it through
//! the same reviewed intake as the clipboard monitor: one URL opens the
//! quick-add draft, a list opens the batch preview. File or executable
//! content is classified and rejected - never run, never turned into a
//! task. Nothing here touches the network (GA4); no clipboard or field
//! content is ever logged.
//!
//! OS-level drag-drop reception onto this surface is the CS3/4 gap reported
//! not-verified at the headless seat; the shipped, tested path is text
//! intake + classification.

use std::rc::Rc;

use slint::{ComponentHandle, SharedString};

use crate::parity::clipboard::{self, DropContent};
use crate::state::{read_clipboard_text, Gui};

pub struct DropTargetSession {
    window: Option<Rc<crate::DropTargetWindow>>,
    open: bool,
    /// Work area captured at open time; placement stays inside it.
    area: Option<(i32, i32, i32, i32)>,
}

impl Default for DropTargetSession {
    fn default() -> Self {
        DropTargetSession {
            window: None,
            open: false,
            area: None,
        }
    }
}

fn tr(g: &Gui, key: &str) -> String {
    g.ui.upgrade()
        .map(|ui| ui.invoke_translate(key.into()).to_string())
        .unwrap_or_else(|| key.to_string())
}

/// Explicit open (or focus). Never called from intake itself - the window
/// is a user surface, not an automatic prompt.
pub fn open(g: &Rc<Gui>) {
    if g.drop_target.borrow().window.is_none() {
        let created = match crate::DropTargetWindow::new() {
            Ok(window) => window,
            Err(error) => {
                tracing::error!(%error, "drop target: cannot create the window");
                return;
            }
        };
        created
            .global::<crate::I18n>()
            .on_translate(|text, language| {
                if language == 1 {
                    crate::i18n::vi(text.as_str()).into()
                } else {
                    text
                }
            });
        wire(&created, g);
        created.invoke_apply_appearance();
        g.drop_target.borrow_mut().window = Some(Rc::new(created));
    }
    g.drop_target.borrow_mut().area = Some(crate::tray::cursor_work_area());
    g.drop_target.borrow_mut().open = true;
    paint(g);
    set_status(g, String::new(), false);
    text_edited(g);
    let window = g.drop_target.borrow().window.clone();
    if let Some(window) = window {
        // Show first: an unrealised window reports a zero size, which would
        // anchor it off-screen (the popup's lesson).
        let _ = window.show();
        if let Some(main) = g.ui.upgrade() {
            crate::kit_frame::backdrop_like_main(&main, window.window());
        }
        place(g);
        window.invoke_grab_focus();
    }
    tracing::info!("drop target opened");
}

/// Explicit close. Hides the window and drops the ephemeral field text so
/// nothing typed or pasted here outlives the session.
pub fn close(g: &Rc<Gui>) {
    let window = g.drop_target.borrow().window.clone();
    if let Some(window) = window {
        window.set_drop_text(SharedString::new());
        window.set_status_text(SharedString::new());
        window.set_status_error(false);
        window.set_review_enabled(false);
        let _ = window.hide();
    }
    let mut session = g.drop_target.borrow_mut();
    session.open = false;
    session.area = None;
}

fn dismiss(g: &Rc<Gui>) {
    close(g);
    if let Some(ui) = g.ui.upgrade() {
        if ui.window().is_visible() {
            crate::state::focus_native_window(ui.window());
        }
    }
}

/// Poll path: keep the appearance in step with the main window while open.
/// Closed means no work, like the popup.
pub fn refresh(g: &Rc<Gui>) {
    if !g.drop_target.borrow().open {
        return;
    }
    paint(g);
}

fn wire(created: &crate::DropTargetWindow, g: &Rc<Gui>) {
    crate::wire_fixed_dialog_chrome_ops!(*created, g);
    let weak = Rc::downgrade(g);
    created.on_dismiss(move || {
        if let Some(g) = weak.upgrade() {
            dismiss(&g);
        }
    });
    let weak = Rc::downgrade(g);
    created.on_paste_requested(move || {
        if let Some(g) = weak.upgrade() {
            paste(&g);
        }
    });
    let weak = Rc::downgrade(g);
    created.on_review_requested(move || {
        if let Some(g) = weak.upgrade() {
            review(&g);
        }
    });
    let weak = Rc::downgrade(g);
    created.on_text_edited(move || {
        if let Some(g) = weak.upgrade() {
            text_edited(&g);
        }
    });
    let weak = Rc::downgrade(g);
    created.window().on_close_requested(move || {
        if let Some(g) = weak.upgrade() {
            dismiss(&g);
        }
        slint::CloseRequestResponse::HideWindow
    });
}

fn paste(g: &Rc<Gui>) {
    paste_text(g, read_clipboard_text());
}

fn paste_text(g: &Rc<Gui>, text: Option<String>) {
    let Some(text) = text.filter(|text| !text.trim().is_empty()) else {
        set_status(
            g,
            tr(
                g,
                "The clipboard has no text. Copy a URL, then press Paste.",
            ),
            true,
        );
        return;
    };
    let window = g.drop_target.borrow().window.clone();
    if let Some(window) = window {
        let existing = window.get_drop_text().to_string();
        let merged = if existing.trim().is_empty() {
            text
        } else {
            format!("{}\n{}", existing.trim_end_matches(['\r', '\n']), text)
        };
        window.set_drop_text(SharedString::from(merged));
    }
    text_edited(g);
}

fn text_edited(g: &Rc<Gui>) {
    let window = g.drop_target.borrow().window.clone();
    let Some(window) = window else { return };
    let text = window.get_drop_text().to_string();
    match clipboard::classify_drop(&text) {
        DropContent::Ignored => {
            window.set_review_enabled(false);
            set_status(
                g,
                tr(g, "Review URLs needs at least one HTTP(S) URL."),
                false,
            );
        }
        DropContent::File => {
            window.set_review_enabled(false);
            set_status(
                g,
                tr(
                    g,
                    "No HTTP(S) URL found. Files and programs are not accepted - paste text with http:// or https:// links.",
                ),
                true,
            );
        }
        DropContent::Urls(urls) => {
            window.set_review_enabled(true);
            let status = if urls.len() == 1 {
                tr(g, "1 URL ready to review.")
            } else {
                tr(g, "{n} URLs ready to review.").replace("{n}", &urls.len().to_string())
            };
            set_status(g, status, false);
        }
    }
}

/// Classify the field text and route it. URL lists go to the reviewed
/// draft/batch intake; file-like content is rejected with a plain message
/// and nothing else happens (GA4: no execution, no task, no request).
fn review(g: &Rc<Gui>) {
    let text = {
        let session = g.drop_target.borrow();
        let Some(window) = session.window.as_ref() else {
            return;
        };
        window.get_drop_text().to_string()
    };
    match clipboard::classify_drop(&text) {
        DropContent::Ignored => {
            set_status(g, tr(g, "Nothing to review. Paste URL text first."), true);
        }
        DropContent::File => {
            set_status(
                g,
                tr(
                    g,
                    "Files and programs are not accepted. Only HTTP(S) URL text.",
                ),
                true,
            );
        }
        DropContent::Urls(urls) => match clipboard::route(urls) {
            Some(clipboard::Route::Draft(url)) => {
                close(g);
                crate::quick_add::open_with_url(g, &url);
            }
            Some(clipboard::Route::Batch(list)) => {
                close(g);
                crate::quick_add::open_batch(g, &list);
            }
            None => {
                set_status(g, tr(g, "Nothing to review. Paste URL text first."), true);
            }
        },
    }
}

fn set_status(g: &Rc<Gui>, text: String, error: bool) {
    let window = g.drop_target.borrow().window.clone();
    if let Some(window) = window {
        window.set_status_text(SharedString::from(text));
        window.set_status_error(error);
    }
}

fn paint(g: &Rc<Gui>) {
    let Some(ui) = g.ui.upgrade() else { return };
    let window = g.drop_target.borrow().window.clone();
    let Some(window) = window else { return };
     let lang = ui.get_language_index();
     let theme = ui.get_theme_index();
     let accent = ui.get_accent_index();
     let family = ui.get_theme_family();
     let frosted = ui.get_theme_frosted();
     if window.get_language_index() != lang
         || window.get_theme_index() != theme
         || window.get_accent_index() != accent
         || window.get_theme_family() != family
         || window.get_theme_frosted() != frosted
     {
         window.set_language_index(lang);
         window.set_theme_index(theme);
         window.set_accent_index(accent);
         window.set_theme_family(family);
         window.set_theme_frosted(frosted);
         window.invoke_apply_appearance();
     }
     crate::kit_frame::follow_main_theme(&ui, &window.global::<crate::Theme>());
     crate::glyphs::dress(&window.global(), &window.global(), &window.global(), &window.global());
}

/// Top-right of the captured work area, clamped inside it. The tray popup
/// owns the bottom-right corner, so the two never stack on the same spot.
fn place(g: &Rc<Gui>) {
    let session = g.drop_target.borrow();
    let Some(window) = session.window.as_ref() else {
        return;
    };
    let Some((left, top, right, bottom)) = session.area else {
        return;
    };
    let size = window.window().size();
    let (w, h) = (size.width as i32, size.height as i32);
    if w <= 0 || h <= 0 {
        return;
    }
    let x = (right - w - 12).clamp(left, (right - w).max(left));
    let y = (top + 12).clamp(top, (bottom - h).max(top));
    let pos = slint::PhysicalPosition::new(x, y);
    if window.window().position() != pos {
        window.window().set_position(pos);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{gui_for_test_with_ui, refresh_ui, test_platform};
    use slint::platform::{Key, PointerEventButton, WindowEvent};
    use std::sync::Arc;

    struct Dir {
        root: std::path::PathBuf,
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn fresh_dir() -> Dir {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "udm-a4-drop-{}-{}-{}",
            std::process::id(),
            n,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|e| e.as_nanos())
                .unwrap_or(0)
        ));
        Dir { root }
    }

    fn idle_engine(root: &std::path::Path) -> usagi::Engine {
        std::fs::create_dir_all(root.join("downloads")).unwrap();
        usagi::EngineBuilder::new()
            .paths(usagi::Paths {
                root: root.to_path_buf(),
                db_file: root.join("test.redb"),
                log_file: root.join("logs").join("test.log"),
                temp_dir: root.join("tmp"),
                default_download_dir: root.join("downloads"),
                portable: true,
                exe_dir: Some(root.to_path_buf()),
            })
            .idle(true)
            .worker_threads(2)
            .build()
            .expect("idle engine")
    }

    struct Fixture {
        _dir: Dir,
        engine: Arc<usagi::Engine>,
        g: Rc<Gui>,
        ui: crate::AppWindow,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            close(&self.g);
            crate::quick_add::close(&self.g, true);
            let _ = self.ui.hide();
            self.engine.shutdown();
        }
    }

    fn fixture() -> Fixture {
        test_platform::install();
        let ui = crate::AppWindow::new().unwrap();
        ui.global::<crate::I18n>().on_translate(|key, language| {
            if language == 1 {
                crate::i18n::vi(key.as_str()).into()
            } else {
                key
            }
        });
        ui.show().unwrap();
        ui.set_language_index(0);
        ui.set_theme_pref(1);
        ui.set_theme_index(1);
        ui.invoke_apply_native_theme();
        let dir = fresh_dir();
        let engine = Arc::new(idle_engine(&dir.root));
        let g = gui_for_test_with_ui(engine.clone(), None, ui.as_weak());
        refresh_ui(&g);
        Fixture {
            _dir: dir,
            engine,
            g,
            ui,
        }
    }

    fn drop_window(g: &Rc<Gui>) -> Rc<crate::DropTargetWindow> {
        g.drop_target.borrow().window.clone().expect("drop window")
    }

    #[test]
    fn open_close_drops_ephemeral_text() {
        let f = fixture();
        open(&f.g);
        assert!(f.g.drop_target.borrow().open);
        drop_window(&f.g).set_drop_text(SharedString::from("https://a.test/x.bin"));
        close(&f.g);
        assert!(!f.g.drop_target.borrow().open);
        // Reopening must not resurrect the previous session's text.
        open(&f.g);
        assert!(drop_window(&f.g).get_drop_text().is_empty());
        assert_eq!(
            drop_window(&f.g).get_status_text().as_str(),
            "Review URLs needs at least one HTTP(S) URL."
        );
    }

    #[test]
    fn dismiss_closes_the_session() {
        let f = fixture();
        open(&f.g);
        drop_window(&f.g).invoke_dismiss();
        assert!(!f.g.drop_target.borrow().open);
    }

    #[test]
    fn frame_is_fixed_and_maximize_is_inert() {
        let f = fixture();
        open(&f.g);
        let w = drop_window(&f.g);
        let frame = w.get_frame();
        assert!(!frame.maximize, "drop target frame must not maximize");
        assert!(!frame.resizable, "drop target frame must not resize");
        w.invoke_chrome_toggle_maximize();
        slint::platform::update_timers_and_animations();
        assert!(
            !w.window().is_maximized(),
            "the fixed-dialog maximize callback must be inert"
        );
    }

    #[test]
    fn cancel_closes_without_routing() {
        let f = fixture();
        open(&f.g);
        let w = drop_window(&f.g);
        w.set_drop_text(SharedString::from("https://a.test/x.bin"));
        slint::platform::update_timers_and_animations();
        w.invoke_dismiss();
        assert!(!f.g.drop_target.borrow().open, "Cancel must close");
        assert!(
            !f.g.quick_add.borrow().is_open(),
            "Cancel must not route a draft"
        );
        assert_eq!(f.ui.get_view(), 0, "Cancel must not open batch preview");
        assert_eq!(
            f.engine.snapshot().len(),
            0,
            "Cancel must not create a task"
        );
        open(&f.g);
        assert!(drop_window(&f.g).get_drop_text().is_empty());
    }

    #[test]
    fn review_is_gated_until_a_valid_url() {
        let f = fixture();
        open(&f.g);
        let w = drop_window(&f.g);
        assert!(!w.get_review_enabled());
        assert!(!w.get_status_error());
        assert_eq!(
            w.get_status_text().as_str(),
            "Review URLs needs at least one HTTP(S) URL."
        );

        w.set_drop_text(SharedString::from("C:\\Users\\me\\setup.exe"));
        slint::platform::update_timers_and_animations();
        assert!(!w.get_review_enabled());
        assert!(w.get_status_error());
        assert_eq!(
            w.get_status_text().as_str(),
            "No HTTP(S) URL found. Files and programs are not accepted - paste text with http:// or https:// links."
        );
        assert_eq!(w.get_drop_text().as_str(), "C:\\Users\\me\\setup.exe");

        w.invoke_review_requested();
        slint::platform::update_timers_and_animations();
        assert!(
            f.g.drop_target.borrow().open,
            "disabled review must not close"
        );
        assert!(
            !f.g.quick_add.borrow().is_open(),
            "disabled review must not draft"
        );
        assert_eq!(f.ui.get_view(), 0, "disabled review must not batch");
        assert_eq!(f.engine.snapshot().len(), 0);

        w.set_drop_text(SharedString::from("https://a.test/x.bin"));
        slint::platform::update_timers_and_animations();
        assert!(w.get_review_enabled());
        assert!(!w.get_status_error());
        assert_eq!(w.get_status_text().as_str(), "1 URL ready to review.");

        w.set_drop_text(SharedString::from(
            "https://a.test/x.bin\nhttps://a.test/y.bin",
        ));
        slint::platform::update_timers_and_animations();
        assert!(w.get_review_enabled());
        assert_eq!(w.get_status_text().as_str(), "2 URLs ready to review.");
    }

    #[test]
    fn paste_inserts_and_reports_empty_clipboard() {
        let f = fixture();
        open(&f.g);
        let w = drop_window(&f.g);
        w.set_drop_text(SharedString::from("keep"));
        paste_text(&f.g, None);
        assert_eq!(w.get_drop_text().as_str(), "keep");
        assert!(w.get_status_error());
        assert_eq!(
            w.get_status_text().as_str(),
            "The clipboard has no text. Copy a URL, then press Paste."
        );
        paste_text(&f.g, Some("   ".to_string()));
        assert_eq!(w.get_drop_text().as_str(), "keep");
        assert_eq!(
            w.get_status_text().as_str(),
            "The clipboard has no text. Copy a URL, then press Paste."
        );

        w.set_drop_text(SharedString::new());
        paste_text(&f.g, Some("https://a.test/1.bin".to_string()));
        assert_eq!(w.get_drop_text().as_str(), "https://a.test/1.bin");
        assert!(w.get_review_enabled());
        assert_eq!(w.get_status_text().as_str(), "1 URL ready to review.");

        paste_text(&f.g, Some("https://a.test/2.bin".to_string()));
        assert_eq!(
            w.get_drop_text().as_str(),
            "https://a.test/1.bin\nhttps://a.test/2.bin"
        );
        assert_eq!(w.get_status_text().as_str(), "2 URLs ready to review.");
    }

    fn key(w: &crate::DropTargetWindow, text: SharedString) {
        w.window()
            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        w.window().dispatch_event(WindowEvent::KeyReleased { text });
        slint::platform::update_timers_and_animations();
    }

    fn click_body(w: &crate::DropTargetWindow) {
        let pos = slint::LogicalPosition::new(4.0, 40.0);
        w.window()
            .dispatch_event(WindowEvent::PointerMoved { position: pos });
        w.window().dispatch_event(WindowEvent::PointerPressed {
            position: pos,
            button: PointerEventButton::Left,
        });
        w.window().dispatch_event(WindowEvent::PointerReleased {
            position: pos,
            button: PointerEventButton::Left,
        });
        slint::platform::update_timers_and_animations();
    }

    #[test]
    fn keyboard_tab_order_follows_visual_order() {
        let f = fixture();
        open(&f.g);
        let w = drop_window(&f.g);
        w.window().set_size(slint::LogicalSize::new(560.0, 400.0));
        slint::platform::update_timers_and_animations();
        w.invoke_grab_focus();
        slint::platform::update_timers_and_animations();
        key(&w, "x".into());
        assert!(
            w.get_drop_text().contains('x'),
            "grab-focus must land in the URL text area: {:?}",
            w.get_drop_text()
        );
        w.set_drop_text(SharedString::from("https://a.test/x.bin"));
        slint::platform::update_timers_and_animations();

        // Canvas order once text is in: the list, then Close, then Review.
        // (Paste lives in the empty zone, where Ctrl V does the same.)
        let len = w.get_drop_text().len();
        w.invoke_grab_focus();
        key(&w, " ".into());
        assert_eq!(
            w.get_drop_text().len(),
            len + 1,
            "grab-focus with text must land in the URL text area"
        );

        key(&w, Key::Tab.into());
        key(&w, " ".into());
        assert!(
            !f.g.drop_target.borrow().open,
            "the next stop after the text area must be Close"
        );

        open(&f.g);
        let w = drop_window(&f.g);
        w.window().set_size(slint::LogicalSize::new(560.0, 400.0));
        w.set_drop_text(SharedString::from(
            "https://a.test/y.bin\nhttps://a.test/z.bin",
        ));
        slint::platform::update_timers_and_animations();
        click_body(&w);
        for _ in 0..3 {
            key(&w, Key::Tab.into());
        }
        key(&w, " ".into());
        slint::platform::update_timers_and_animations();
        assert!(
            !f.g.drop_target.borrow().open,
            "Review URLs must activate from the final stop"
        );
        assert_eq!(
            f.ui.get_view(),
            1,
            "Review URLs must route the batch preview"
        );

        open(&f.g);
        let w = drop_window(&f.g);
        key(&w, Key::Escape.into());
        assert!(
            !f.g.drop_target.borrow().open,
            "Escape anywhere in the dialog must close it"
        );
    }

    #[test]
    fn review_rejects_empty_and_file_content_without_tasks() {
        let f = fixture();
        open(&f.g);
        let w = drop_window(&f.g);
        w.invoke_review_requested();
        assert!(w.get_status_error());
        assert_eq!(
            w.get_status_text().as_str(),
            "Nothing to review. Paste URL text first."
        );
        w.set_drop_text(SharedString::from("C:\\Users\\me\\setup.exe"));
        w.invoke_review_requested();
        assert!(w.get_status_error());
        assert_eq!(
            w.get_status_text().as_str(),
            "Files and programs are not accepted. Only HTTP(S) URL text."
        );
        w.set_drop_text(SharedString::from("file:///C:/secret.txt"));
        w.invoke_review_requested();
        assert!(w.get_status_error());
        // Rejection never routes: no draft, no batch, no task, window stays.
        assert!(f.g.drop_target.borrow().open);
        assert!(!f.g.quick_add.borrow().is_open());
        assert_eq!(f.ui.get_view(), 0);
        assert_eq!(f.engine.snapshot().len(), 0);
    }

    #[test]
    fn review_single_url_opens_the_draft() {
        let f = fixture();
        open(&f.g);
        let w = drop_window(&f.g);
        w.set_drop_text(SharedString::from("https://a.test/x.bin"));
        w.invoke_review_requested();
        assert!(!f.g.drop_target.borrow().open);
        assert!(f.g.quick_add.borrow().is_open());
        let quick = crate::quick_add::window(&f.g).expect("draft window");
        assert_eq!(quick.get_url_text().as_str(), "https://a.test/x.bin");
        assert_eq!(f.engine.snapshot().len(), 0);
    }

    #[test]
    fn review_url_list_opens_the_batch_preview() {
        let f = fixture();
        open(&f.g);
        let w = drop_window(&f.g);
        w.set_drop_text(SharedString::from(
            "https://a.test/y.bin\nhttps://a.test/z.bin",
        ));
        w.invoke_review_requested();
        assert!(!f.g.drop_target.borrow().open);
        assert!(!f.g.quick_add.borrow().is_open());
        assert_eq!(f.ui.get_view(), 1);
        let add = f.ui.get_add_urls().to_string();
        assert!(add.contains("https://a.test/y.bin"));
        assert!(add.contains("https://a.test/z.bin"));
        assert_eq!(f.engine.snapshot().len(), 0);
    }
}

/// Render evidence for the A4 surfaces: the drop-target window states and
/// the Settings clipboard section. PNGs land in UDM_A4_RENDER_DIR when set;
/// pixel-diff and content assertions stand in for eyes at this seat.
#[cfg(all(test, windows))]
mod a4_render_tests {
    use super::*;
    use crate::state::{gui_for_test_with_ui, refresh_ui, test_platform};
    use slint::platform::software_renderer::MinimalSoftwareWindow;
    use slint::platform::{Key, PointerEventButton, WindowEvent};
    use std::sync::Arc;

    const DROP: (u32, u32) = (560, 400);
    const SETTINGS: (u32, u32) = (1000, 2000);

    struct Dir {
        root: std::path::PathBuf,
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn fresh_dir() -> Dir {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "udm-a4-render-{}-{}-{}",
            std::process::id(),
            n,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|e| e.as_nanos())
                .unwrap_or(0)
        ));
        Dir { root }
    }

    fn idle_engine(root: &std::path::Path) -> usagi::Engine {
        std::fs::create_dir_all(root.join("downloads")).unwrap();
        usagi::EngineBuilder::new()
            .paths(usagi::Paths {
                root: root.to_path_buf(),
                db_file: root.join("test.redb"),
                log_file: root.join("logs").join("test.log"),
                temp_dir: root.join("tmp"),
                default_download_dir: root.join("downloads"),
                portable: true,
                exe_dir: Some(root.to_path_buf()),
            })
            .idle(true)
            .worker_threads(2)
            .build()
            .expect("idle engine")
    }

    struct Fixture {
        _dir: Dir,
        engine: Arc<usagi::Engine>,
        g: Rc<Gui>,
        ui: crate::AppWindow,
        drop: Rc<crate::DropTargetWindow>,
        drop_window: Rc<MinimalSoftwareWindow>,
        main_window: Rc<MinimalSoftwareWindow>,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            close(&self.g);
            crate::quick_add::close(&self.g, true);
            let _ = self.ui.hide();
            self.engine.shutdown();
        }
    }

    fn fixture() -> Fixture {
        test_platform::install();
        let ui = crate::AppWindow::new().unwrap();
        ui.global::<crate::I18n>().on_translate(|key, language| {
            if language == 1 {
                crate::i18n::vi(key.as_str()).into()
            } else {
                key
            }
        });
        ui.show().unwrap();
        ui.set_language_index(0);
        ui.set_theme_pref(1);
        ui.set_theme_index(1);
        ui.invoke_apply_native_theme();
        let dir = fresh_dir();
        let engine = Arc::new(idle_engine(&dir.root));
        let g = gui_for_test_with_ui(engine.clone(), None, ui.as_weak());
        refresh_ui(&g);
        // Capture the main window adapter BEFORE the drop target exists.
        let main_window = test_platform::latest_window();
        open(&g);
        let drop = g.drop_target.borrow().window.clone().expect("drop open");
        let drop_window = test_platform::latest_window();
        // Park the pointer on the outer padding so hover cannot vary frames.
        drop_window.dispatch_event(WindowEvent::PointerMoved {
            position: slint::LogicalPosition::new(5.0, 5.0),
        });
        Fixture {
            _dir: dir,
            engine,
            g,
            ui,
            drop,
            drop_window,
            main_window,
        }
    }

    fn render(
        window: &MinimalSoftwareWindow,
        tag: &str,
        size: (u32, u32),
    ) -> Vec<slint::Rgb8Pixel> {
        let (w, h) = size;
        window.set_size(slint::PhysicalSize::new(w, h));
        let mut pixels = vec![slint::Rgb8Pixel::default(); (w * h) as usize];
        // Two passes: the first settles layout after a resize, the second
        // is the frame under test (the A1/A5 pattern).
        for _ in 0..2 {
            window.request_redraw();
            assert!(window.draw_if_needed(|r| {
                r.render(&mut pixels, w as usize);
            }));
        }
        if let Some(root) = std::env::var_os("UDM_A4_RENDER_DIR") {
            let root = std::path::PathBuf::from(root);
            std::fs::create_dir_all(&root).unwrap();
            let bytes: Vec<_> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
            image::save_buffer(
                root.join(format!("{tag}.png")),
                &bytes,
                w,
                h,
                image::ColorType::Rgb8,
            )
            .unwrap();
        }
        pixels
    }

    fn diff(a: &[slint::Rgb8Pixel], b: &[slint::Rgb8Pixel]) -> usize {
        assert_eq!(a.len(), b.len());
        a.iter().zip(b).filter(|(x, y)| x != y).count()
    }

    fn content(frame: &[slint::Rgb8Pixel]) -> usize {
        let bg = frame[0];
        frame.iter().filter(|p| **p != bg).count()
    }

    fn reclassify_in_current_language(drop: &crate::DropTargetWindow) {
        let text = drop.get_drop_text();
        drop.set_drop_text(SharedString::new());
        slint::platform::update_timers_and_animations();
        drop.set_drop_text(text);
        slint::platform::update_timers_and_animations();
    }

    #[test]
    fn a4_drop_states_render_en_vi_light_dark() {
        let f = fixture();
        let empty = render(&f.drop_window, "a4-drop-empty-light-en", DROP);
        let repeat = render(&f.drop_window, "a4-drop-empty-repeat", DROP);
        assert_eq!(empty, repeat, "settled frame must be deterministic");
        assert!(content(&empty) > 500, "empty frame is blank");

        f.drop
            .set_drop_text(SharedString::from("https://a.test/file.bin"));
        slint::platform::update_timers_and_animations();
        assert!(f.drop.get_review_enabled(), "one valid URL enables Review");
        std::thread::sleep(std::time::Duration::from_millis(140));
        slint::platform::update_timers_and_animations();
        let ready = render(&f.drop_window, "a4-drop-url-ready", DROP);
        assert!(
            diff(&empty, &ready) > 100,
            "URL-ready state did not repaint"
        );

        f.drop.set_drop_text(SharedString::from(
            "https://a.test/file.bin\nhttps://a.test/other.bin",
        ));
        slint::platform::update_timers_and_animations();
        let urls = render(&f.drop_window, "a4-drop-urls", DROP);
        assert!(diff(&ready, &urls) > 50, "field text did not repaint");

        f.drop.invoke_grab_focus();
        let text: SharedString = Key::Backtab.into();
        f.drop_window
            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        f.drop_window
            .dispatch_event(WindowEvent::KeyReleased { text });
        slint::platform::update_timers_and_animations();
        let paste_focus = render(&f.drop_window, "a4-drop-focus-back", DROP);
        assert!(
            diff(&urls, &paste_focus) > 20,
            "Shift+Tab out of the field did not repaint"
        );
        let pos = slint::LogicalPosition::new(4.0, 40.0);
        f.drop_window
            .dispatch_event(WindowEvent::PointerMoved { position: pos });
        f.drop_window.dispatch_event(WindowEvent::PointerPressed {
            position: pos,
            button: PointerEventButton::Left,
        });
        f.drop_window.dispatch_event(WindowEvent::PointerReleased {
            position: pos,
            button: PointerEventButton::Left,
        });
        slint::platform::update_timers_and_animations();

        f.drop
            .set_drop_text(SharedString::from("C:\\Users\\me\\setup.exe"));
        f.drop.invoke_review_requested();
        assert!(f.drop.get_status_error());
        let rejected = render(&f.drop_window, "a4-drop-file-rejected", DROP);
        assert!(
            diff(&urls, &rejected) > 50,
            "rejection status did not repaint"
        );

        f.ui.set_language_index(1);
        f.ui.invoke_apply_native_theme();
        refresh(&f.g);
        reclassify_in_current_language(&f.drop);
        let vi_light = render(&f.drop_window, "a4-drop-vi-light", DROP);
        assert!(
            diff(&rejected, &vi_light) > 200,
            "VI labels did not repaint"
        );

        f.ui.set_language_index(0);
        f.ui.set_theme_pref(0);
        f.ui.set_theme_index(0);
        f.ui.invoke_apply_native_theme();
        refresh(&f.g);
        reclassify_in_current_language(&f.drop);
        let dark_en = render(&f.drop_window, "a4-drop-dark-en", DROP);
        assert!(
            diff(&rejected, &dark_en) > 3000,
            "dark theme did not repaint"
        );

        f.ui.set_language_index(1);
        f.ui.invoke_apply_native_theme();
        refresh(&f.g);
        reclassify_in_current_language(&f.drop);
        let dark_vi = render(&f.drop_window, "a4-drop-vi-dark", DROP);
        assert!(
            diff(&dark_en, &dark_vi) > 200,
            "dark VI labels did not repaint"
        );
    }

    #[test]
    fn a4_settings_clipboard_section_renders() {
        let f = fixture();
        f.ui.set_view(2);
        // Settings is split into pages; the clipboard switch is on page 5.
        f.ui.set_settings_page(5);
        refresh_ui(&f.g);
        let off = render(&f.main_window, "a4-settings-clipboard-off", SETTINGS);
        assert!(content(&off) > 1000, "settings frame is blank");

        f.ui.set_set_clipboard_monitor(true);
        // The switch animates its knob and fill; let the animation finish.
        let _ = render(&f.main_window, "a4-settings-clipboard-moving", SETTINGS);
        std::thread::sleep(std::time::Duration::from_millis(600));
        slint::platform::update_timers_and_animations();
        let on = render(&f.main_window, "a4-settings-clipboard-on", SETTINGS);
        assert!(diff(&off, &on) > 20, "checkbox state did not repaint");

        f.ui.set_language_index(1);
        f.ui.invoke_apply_native_theme();
        refresh_ui(&f.g);
        let vi = render(&f.main_window, "a4-settings-vi", SETTINGS);
        assert!(diff(&off, &vi) > 200, "VI settings did not repaint");
    }
}
