//! Downloads that were running when UDM last closed or lost its power.
//!
//! They come back paused. The main window asks once whether to go on with
//! them; with "Continue downloads when UDM opens" on they go on unasked.

use std::rc::Rc;

use slint::ComponentHandle;

use crate::state::Gui;
use crate::CarryOnPage;

pub(crate) fn wire(ui: &crate::AppWindow, g: &Rc<Gui>) {
    let page = ui.global::<CarryOnPage>();
    let gui = g.clone();
    page.on_go_on(move || {
        gui.engine.resume_interrupted();
        tick(&gui);
    });
    let gui = g.clone();
    page.on_leave(move || {
        gui.engine.leave_interrupted();
        tick(&gui);
    });
}

fn message(count: usize, vi: bool) -> String {
    match (vi, count) {
        (true, _) => format!("{count} lượt tải đang dở từ lần mở trước."),
        (false, 1) => "1 download was cut off when UDM last closed.".into(),
        (false, _) => format!("{count} downloads were cut off when UDM last closed."),
    }
}

/// Called on every refresh. Downloads are only cut off by a restart, so once
/// none is left there is nothing more to look at.
pub(crate) fn tick(g: &Rc<Gui>) {
    if g.carried_on.get() {
        return;
    }
    let Some(ui) = g.ui.upgrade() else { return };
    let mut count = g.engine.interrupted().len();
    if count > 0 && g.engine.settings().resume_on_start {
        tracing::info!(count, "continuing the downloads of the last session");
        g.engine.resume_interrupted();
        count = g.engine.interrupted().len();
    }
    // A resume reaches the engine a moment later; the next refresh sees it.
    let page = ui.global::<CarryOnPage>();
    if count > 0 {
        page.set_message(message(count, ui.get_language_index() == 1).into());
    }
    page.set_count(count as i32);
    g.carried_on.set(count == 0);
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use usagi::store::TaskState;
    use usagi::{Engine, EngineBuilder, Paths};

    use super::*;
    use crate::state::{gui_for_test_with_ui, refresh, test_platform};

    struct Rig {
        root: PathBuf,
        engine: Arc<Engine>,
        g: Rc<Gui>,
        ui: crate::AppWindow,
    }

    impl Drop for Rig {
        fn drop(&mut self) {
            let _ = self.ui.hide();
            self.engine.shutdown();
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn engine(root: &Path, idle: bool) -> Engine {
        std::fs::create_dir_all(root.join("downloads")).unwrap();
        EngineBuilder::new()
            .paths(Paths {
                root: root.into(),
                db_file: root.join("test.redb"),
                log_file: root.join("logs/test.log"),
                temp_dir: root.join("tmp"),
                default_download_dir: root.join("downloads"),
                portable: true,
                exe_dir: Some(root.into()),
            })
            .idle(idle)
            .worker_threads(2)
            .build()
            .unwrap()
    }

    /// A window over an engine whose last session closed with `count`
    /// downloads running, against a server that never answers.
    fn rig(tag: &str, count: u64, resume_on_start: bool) -> Rig {
        test_platform::install();
        let root = std::env::temp_dir().join(format!("udm-carry-on-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let silent = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = silent.local_addr().unwrap().port();
        let last = engine(&root, false);
        let mut settings = last.settings();
        settings.use_system_proxy = false;
        settings.resume_on_start = resume_on_start;
        last.save_settings(settings).unwrap();
        for n in 0..count {
            let url = format!("http://127.0.0.1:{port}/{n}.iso");
            last.add(usagi::AddRequest::new(url)).unwrap();
        }
        let started = Instant::now();
        while last.totals().active < count {
            assert!(started.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(5));
        }
        last.shutdown();
        drop(last);

        let ui = crate::AppWindow::new().unwrap();
        ui.global::<crate::I18n>()
            .on_translate(|key, language| match language {
                1 => crate::i18n::vi(key.as_str()).into(),
                _ => key,
            });
        ui.show().unwrap();
        let engine = Arc::new(engine(&root, true));
        let g = gui_for_test_with_ui(engine.clone(), None, ui.as_weak());
        wire(&ui, &g);
        refresh(&g);
        tick(&g);
        Rig {
            root,
            engine,
            g,
            ui,
        }
    }

    fn count(r: &Rig) -> i32 {
        r.ui.global::<CarryOnPage>().get_count()
    }

    fn states(r: &Rig) -> Vec<TaskState> {
        r.engine.snapshot().iter().map(|t| t.state).collect()
    }

    /// The engine takes a command a moment later.
    fn until(r: &Rig, what: &str, done: impl Fn(&Rig) -> bool) {
        let started = Instant::now();
        while !done(r) {
            assert!(started.elapsed() < Duration::from_secs(10), "{what}");
            std::thread::sleep(Duration::from_millis(5));
            tick(&r.g);
        }
    }

    #[test]
    fn the_window_asks_and_continue_puts_them_back() {
        let r = rig("ask", 2, false);
        assert_eq!(count(&r), 2);
        assert_eq!(
            states(&r),
            [TaskState::Paused; 2],
            "nothing goes on unasked"
        );
        for task in r.engine.snapshot() {
            assert_eq!(
                crate::state::error_text(&task, true),
                "",
                "the bar says why"
            );
        }
        r.ui.global::<CarryOnPage>().invoke_go_on();
        until(&r, "still asking", |r| count(r) == 0);
        assert!(!states(&r).contains(&TaskState::Paused), "{:?}", states(&r));
    }

    #[test]
    fn later_leaves_them_paused_and_stops_asking() {
        let r = rig("later", 1, false);
        assert_eq!(count(&r), 1);
        r.ui.global::<CarryOnPage>().invoke_leave();
        assert_eq!(count(&r), 0);
        assert_eq!(states(&r), [TaskState::Paused]);
    }

    #[test]
    fn the_setting_goes_on_without_asking() {
        let r = rig("always", 1, true);
        until(&r, "never went on", |r| states(r) != [TaskState::Paused]);
        until(&r, "asked", |r| count(r) == 0);
    }

    #[test]
    fn a_waiting_row_says_when_it_is_tried_again() {
        let r = rig("row", 1, false);
        let mut task = r.engine.snapshot().remove(0);
        task.state = TaskState::Failed;
        task.error = Some("no network".into());
        for (seconds, vi, says) in [
            (239, true, "Tự thử lại sau 4 phút"),
            (24, true, "Tự thử lại sau 25 giây"),
            (299, false, "Trying again in 5 min"),
            (59, false, "Trying again in 60 s"),
        ] {
            task.retry_in = Some(Duration::from_secs(seconds));
            let text = crate::state::error_text(&task, vi);
            assert!(
                text.starts_with(says) && text.contains(" \u{b7} "),
                "{text}"
            );
        }
        task.retry_in = None;
        assert_eq!(crate::state::error_text(&task, false), "no network");
    }

    /// Frames of the bar for the review, not a check: env UDM_CARRY_RENDER_DIR.
    #[test]
    fn carry_on_render_dump() {
        let Some(dir) = std::env::var_os("UDM_CARRY_RENDER_DIR").map(PathBuf::from) else {
            return;
        };
        std::fs::create_dir_all(&dir).unwrap();
        let r = rig("render", 3, false);
        let window = test_platform::latest_window();
        for (family, theme, vi) in
            (0..usagi::config::THEME_NAMES.len() as i32).flat_map(|f| [(f, 0, 1), (f, 1, 0)])
        {
            let ui = &r.ui;
            ui.set_language_index(vi);
            ui.set_theme_pref(theme);
            ui.set_theme_index(theme);
            ui.set_theme_family(family);
            ui.invoke_apply_native_theme();
            crate::glyphs::dress(&ui.global(), &ui.global(), &ui.global(), &ui.global());
            tick(&r.g);
            window.set_size(slint::PhysicalSize::new(1000, 620));
            let mut pixels = vec![slint::Rgb8Pixel::default(); 1000 * 620];
            for _ in 0..3 {
                window.request_redraw();
                window.draw_if_needed(|w| {
                    w.render(&mut pixels, 1000);
                });
                test_platform::settle_animations();
            }
            let bytes: Vec<_> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
            let name = dir.join(format!("{family}-{theme}.png"));
            image::save_buffer(name, &bytes, 1000, 620, image::ColorType::Rgb8).unwrap();
        }
    }
}
