//! # UDM: Universal Download Manager desktop app
//!
//! A native Rust/Slint front-end for the Usagi (`usagi`) download engine,
//! targeting Windows 11. The desktop app presents task/detail views,
//! category options, EN/VI strings, Dark/Light/Auto appearance, tray totals
//! and an active-downloads popup. The engine performs the transfers.
//!
//! Closing hides to the tray by default; minimize-to-tray, start-minimized
//! and start-with-Windows are separate opt-ins. Startup uses a disclosed
//! per-user HKCU Run entry. The optional browser-integration coordinator serves
//! registered local callers and exposes pending associations as read-only
//! Needs recovery rows, distinct from engine tasks. A prepared integration
//! opens its own confirmation window.
//!
//! No telemetry, administrator rights or services are required or
//! implemented. Startup removes the previous update's `.old` backups
//! before the engine and the window start. Update checks are on by
//! default and run at startup and every 6 hours while the app runs, as
//! well as from the manual Check for Updates button; a durable opt-out
//! turns them off. An explicit Apply downloads the new build, verifies
//! it, swaps it in and relaunches into it - apply is never automatic.
//! Application data
//! is per-user, or in `data/` beside the
//! executable in portable mode; downloads have their own destination.
//! Panic diagnostics stay in the local log. See `docs/PRIVACY.md` and
//! `docs/OPERATIONS.md` in the repository. `UDM-cli` is the standalone
//! headless front-end, not a remote controller for this process.

// Hide the console window on release builds for Windows.
#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]
// The slint 1.6 code generator still emits `core::usize::MAX`; silence that.
#![allow(deprecated)]

#[cfg(test)]
mod b112_render_tests;
#[cfg(test)]
mod b113_keyboard_tests;
#[cfg(test)]
mod b114_behavior_tests;
#[cfg(test)]
mod b114_render_tests;
mod after_done;
mod batch;
#[cfg(test)]
mod brand_render_tests;
mod browser;
mod caption;
mod carry_on;
mod detail_assoc;
mod detail_manual;
mod detail_window;
#[cfg(test)]
mod dialog_fixed_tests;
#[cfg(test)]
mod dlg1_unit5_u9_tests;
mod drop_target;
mod first_frame;
#[cfg(test)]
mod flicker_tests;
#[cfg(test)]
mod grow_render_tests;
mod cinder;
mod classic;
#[cfg(test)]
mod classic_tests;
mod glyphs;
mod i18n;
mod integration_boot;
mod integration_dialog;
mod kit_frame;
mod land;
mod land_paint;
mod lens;
#[cfg(test)]
mod list_state;
mod look;
mod life;
mod log_rotate;
mod logo;
#[cfg(test)]
mod mainwin_redesign_tests;
mod net_page;
mod noel;
mod props;
mod notify;
mod num;
mod os_drop;
#[cfg(test)]
mod os_settings_tests;
mod parity;
#[cfg(test)]
mod popup_canvas_tests;
#[cfg(test)]
mod popup_tests;
mod media_pick;
mod power;
mod queue_page;
mod quick_add;
#[cfg(all(test, windows))]
mod real_window_tests;
mod recycle;
#[cfg(test)]
mod section2_tests;
mod season;
mod setup;
mod selection;
mod speed_limit;
mod startup;
mod sound;
mod state;
mod task_actions;
mod taskbar;
mod tet;
mod toast;
mod tray;
#[cfg(test)]
mod u2367_tests;
#[cfg(test)]
mod u9_field_labels_tests;
#[cfg(all(test, windows))]
mod ui2027_tests;
#[cfg(test)]
mod unit1_rigs;
mod win32_theme;
mod unpack;
mod why;
mod window_ops;

use std::sync::Arc;

use usagi::engine::EngineBuilder;
use usagi::paths::Paths;
use usagi::updater::InstallLayout;

slint::include_modules!();

/// Render the startup-heal notice in the user's language. The
/// English text doubles as the i18n catalog key, like every other
/// string in the catalog; `{files}` is substituted after the
/// translation lookup so the lookup sees the bare template.
fn heal_notice_text(heal: &usagi::paths::HealNotice, vietnamese: bool) -> String {
    let (key, files) = match heal {
        usagi::paths::HealNotice::Restored => (
            "UDM restored your tasks and settings from before the update.",
            None,
        ),
        usagi::paths::HealNotice::SetAside { files } => (
            "UDM restored your tasks and settings from before the update. \
             Downloads created after the update were not merged; they are \
             preserved in {files} beside the portable database.",
            Some(files),
        ),
    };
    let text = if vietnamese {
        crate::i18n::vi(key)
    } else {
        key
    };
    match files {
        Some(files) => text.replace("{files}", &files.join(", ")),
        None => text.to_string(),
    }
}

/// How long a start waits for the data folder. Longer than a closing UDM
/// needs to stop its downloads (`Engine::shutdown`: 6 s + 3 s).
const LOCK_WAIT: std::time::Duration = std::time::Duration::from_secs(12);

/// The theme that was picked in the setup window, as `--theme=paper`.
const THEME_ARG: &str = "--theme=";

/// The new build did not start and the files of this one are back.
const UNDONE_ARG: &str = "--update-undone";

/// Arguments for the start after an update. The person just pressed Update,
/// so the new build shows its window even when this one was started hidden.
fn relaunch_args(args: &[String]) -> Vec<&str> {
    args.iter()
        .skip(1)
        .map(String::as_str)
        .filter(|arg| {
            !startup::start_hidden_from_args([*arg])
                && !arg.starts_with(THEME_ARG)
                && *arg != UNDONE_ARG
        })
        .collect()
}

fn main() {
    // Debug-only evidence hook: force this thread to unaware DPI so a
    // PrintWindow rig at a scaled desktop still renders the popup at its
    // 1x logical geometry. Release builds never read this variable.
    #[cfg(all(windows, debug_assertions))]
    if std::env::var_os("UDM_POPUP_RIG_DPI100").is_some() {
        use windows_sys::Win32::UI::HiDpi::{
            SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_UNAWARE,
        };
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_UNAWARE);
        }
    }
    // The installer uses this program for its window. No data folder, no log: a
    // UDM that is running keeps both.
    #[cfg(windows)]
    if let Some(order) = setup::order(std::env::args().skip(1)) {
        std::process::exit(setup::run(order));
    }
    let paths = match Paths::discover() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("UDM: cannot work out where to store data: {e}");
            std::process::exit(1);
        }
    };
    if let Err(e) = paths.ensure_dirs() {
        eprintln!(
            "UDM: cannot create data directories at {}: {e}",
            paths.root.display()
        );
        std::process::exit(1);
    }
    life::init_logging(&paths.log_file);
    #[cfg(windows)]
    life::watch_for_crashes(&paths.log_file);

    // The GUI has no console (windows_subsystem = "windows"): without this
    // hook a panic would vanish without a trace. Now it lands in udm.log.
    std::panic::set_hook(Box::new(|info| {
        let bt = std::backtrace::Backtrace::force_capture();
        tracing::error!(panic = %info, backtrace = %bt, "PANIC");
    }));

    tracing::info!(
        data_dir = %paths.root.display(),
        portable = paths.portable,
        "udm starting"
    );

    // 0.5.0 caps branding: a bridge install (lowercase exe names from
    // the portable zip) renames itself to caps before anything records
    // exe paths. Non-fatal; a failed rename retries on the next start.
    #[cfg(windows)]
    let renamed_running_exe = paths
        .exe_dir
        .as_deref()
        .and_then(usagi::caps::ensure_caps_exe_names);

    // Updater startup: a previous apply left `.old` backups, and may
    // have left stale Firefox archives. Remove them on a background
    // thread (120 tries, 500 ms apart). The previous process may still
    // be exiting. A check stores nothing, and there is no swap journal.
    let update_layout = paths.exe_dir.clone().map(InstallLayout::new);
    // The Apply action sets this flag and quits the event loop; the new
    // exe starts below, after the engine released its databases, so the
    // new build can open them.
    let relaunch_after_apply = Arc::new(std::sync::atomic::AtomicBool::new(false));
    if let Some(layout) = &update_layout {
        usagi::updater::finish_previous_update(layout);
    }

    let args: Vec<String> = std::env::args().collect();
    let hidden = startup::start_hidden_from_args(args.iter().map(String::as_str));
    #[cfg(windows)]
    let data_folder = paths.root.display().to_string();
    #[cfg(windows)]
    tray::set_data_folder(&data_folder);

    let integration_paths = paths.clone();
    // The data folder can be locked for a moment: after an update the old
    // process is still closing when the new one starts. Keep trying, or UDM
    // would seem to have vanished.
    let deadline = std::time::Instant::now() + LOCK_WAIT;
    let built = loop {
        let built = EngineBuilder::new().paths(paths.clone()).build();
        if !matches!(built, Err(usagi::error::Error::DatabaseLocked(_))) {
            break built;
        }
        // UDM already runs, often hidden in the tray: a start from the
        // Start menu shows its window. A --minimized start stays quiet.
        #[cfg(windows)]
        if !hidden && tray::show_running_instance(&data_folder) {
            tracing::info!("UDM already runs; asked it to show its window");
            std::process::exit(0);
        }
        if std::time::Instant::now() >= deadline {
            break built;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    };
    let engine = match built {
        Ok(e) => Arc::new(e),
        Err(usagi::error::Error::DatabaseLocked(p)) => {
            tracing::error!(path = %p.display(), "another udm instance holds the database");
            eprintln!(
                "UDM is already running (the database at {} is locked).",
                p.display()
            );
            std::process::exit(2);
        }
        Err(e) => {
            tracing::error!(error = %e, "engine failed to start");
            eprintln!("UDM: {e}");
            std::process::exit(1);
        }
    };

    if let Some(theme) = args.iter().find_map(|arg| arg.strip_prefix(THEME_ARG)) {
        if usagi::config::THEME_NAMES.contains(&theme) {
            let mut settings = engine.settings();
            settings.theme_name = theme.to_string();
            if let Err(error) = engine.save_settings(settings) {
                tracing::warn!(%error, "cannot keep the theme picked in setup");
            }
        }
    }

    life::started(&paths.log_file);
    life::follow_level(&engine.settings().log_level);
    tracing::info!("engine ready");
    let integration = integration_boot::start(&integration_paths, engine.clone());

    // W4: kit corner preference from the first HWND frame.
    kit_frame::select_backend(engine.settings().draw_on_cpu);
    let ui = match AppWindow::new() {
        Ok(ui) => ui,
        Err(e) => {
            tracing::error!(error = %e, "cannot create the window");
            eprintln!("UDM: cannot create the window: {e}");
            life::stopped();
            std::process::exit(1);
        }
    };
    tracing::info!("window created");
    // The drop of liquid glass under a pressed key. Only the Glass theme on a
    // graphics card has it.
    let _drops = cino_ui::bind_drops!(ui, Drops);

    // Without a window manager (headless CI, Xvfb, bare X11) winit ignores the
    // preferred/min size declared in app.slint and falls back to a small
    // default that clips the downloads table. Ask for the designed size
    // explicitly there; real desktops (Windows, macOS, composited X11/Wayland)
    // honour the .slint declaration on their own.
    #[cfg(all(unix, not(target_os = "macos")))]
    ui.window().set_size(slint::LogicalSize::new(1280.0, 760.0));

    // The winit backend materialises the native window only once the event
    // loop runs, so a pre-run set_size can be dropped on the floor. Re-assert
    // the designed size once from inside the loop (headless X11 only).
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let ui_weak = ui.as_weak();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(400));
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = ui_weak.upgrade() {
                    ui.window().set_size(slint::LogicalSize::new(1280.0, 760.0));
                }
            });
        });
    }

    // G3: the Start-with-Windows entry appends --minimized when the
    // start_minimized setting is on; the app then starts hidden in the
    // tray (see state::setup). A normal launch shows the window as usual.
    let layout = update_layout.clone();
    let relaunch = relaunch_after_apply.clone();
    let eng = engine.clone();
    // 0.5.3 startup heal: if discover() healed a flipped install,
    // the first UI says so (state::setup raises it as a toast).
    let notice = usagi::paths::take_heal_notice()
        .map(|heal| heal_notice_text(&heal, look::speaks_vietnamese(&engine.settings())))
        .or_else(|| {
            let key = "The new version did not start, perhaps because of an antivirus. The one you had is back.";
            args.iter().any(|arg| arg == UNDONE_ARG).then(|| {
                if look::speaks_vietnamese(&engine.settings()) {
                    i18n::vi(key).to_owned()
                } else {
                    key.to_owned()
                }
            })
        });
    window_ops::fit_main_window(ui.window());
    let gui = state::setup(&ui, eng, integration, hidden, notice, layout, relaunch);
    // Windows contrast theme and text size, read now and followed while
    // UDM runs. The timer lives until the event loop ends.
    let _os_settings = kit_frame::follow_os_settings(&ui);
    // Language, accent and dark mode of Windows, for what is on Auto.
    let _os_look = look::follow(&ui, |ui| ui.invoke_os_look_changed());

    // The Run entry was just re-synced from current_exe(), which can
    // still report the pre-rename name. Repoint it at the caps path.
    #[cfg(windows)]
    if let Some(new_exe) = &renamed_running_exe {
        if startup::is_enabled() {
            startup::repoint_exe(&new_exe.with_file_name("udm.exe"), new_exe);
        }
    }

    tracing::info!("entering event loop");

    // 0.2.3 U1: the app must outlive its window. Both `ui.run()` and
    // `slint::run_event_loop()` quit when the last window hides: Slint
    // keeps a keepalive count of visible windows (plus its own visible
    // SystemTrayIcon components), and hiding the last one posts a quit.
    // UDM's tray comes from the tray_icon crate, which Slint cannot see,
    // so close-to-tray dropped the count to zero and killed the process
    // (and a --minimized start with it). The until-quit variant is the
    // daemon-style loop: it ends only via `life::quit` —
    // tray Exit, a real close with close-to-tray off, or the
    // update-apply restart paths. A hidden launch stays hidden: setup
    // has already applied the start-hidden state, so only a normal
    // launch is shown here.
    if !hidden {
        let _ = ui.show();
        // W4: the kit frame was bound in state::setup; its timer
        // installs the native frame once the HWND exists.
        state::ensure_main_chrome(&gui);
    }
    let result = slint::run_event_loop_until_quit();
    match &result {
        Ok(()) => life::loop_ended(),
        Err(e) => tracing::error!(error = %e, "the event loop failed"),
    }
    let _ = ui.hide();
    // From here a second start must wait for this process to end, not ask
    // it to show its window.
    gui.tray.borrow_mut().take();
    gui.unpacker.borrow_mut().close();
    // Graceful: stop the supervisor, flush redb, close QUIC connections.
    engine.shutdown();
    life::stopped();

    if let Err(e) = result {
        eprintln!("UDM: window error: {e}");
        std::process::exit(1);
    }

    // An explicit Apply succeeded, so start the new build now. The
    // swap target is the install base's UDM.exe. A failed spawn is logged;
    // the files are already swapped, so the next manual start runs the
    // new build.
    if relaunch_after_apply.load(std::sync::atomic::Ordering::SeqCst) {
        if let Some(layout) = &update_layout {
            let exe = layout.base().join(usagi::caps::GUI_EXE);
            match start_new_build(&exe, &relaunch_args(&args)) {
                Ok(()) => tracing::info!(path = %exe.display(), "relaunched the updated build"),
                Err(why) => {
                    tracing::error!(path = %exe.display(), %why, "the updated build does not start");
                    if usagi::updater::put_back(layout, &why) {
                        let mut args = relaunch_args(&args);
                        args.push(UNDONE_ARG);
                        let _ = std::process::Command::new(&exe).args(args).spawn();
                    }
                }
            }
        }
    }
}

/// Starts the new build and stays until it has had a moment to run. An
/// antivirus can hold the new file for a while, or take it away.
fn start_new_build(exe: &std::path::Path, args: &[&str]) -> Result<(), String> {
    let pause = || std::thread::sleep(std::time::Duration::from_millis(300));
    let mut command = std::process::Command::new(exe);
    command.args(args);
    let mut tries = 0;
    let mut child = loop {
        match command.spawn() {
            Ok(child) => break child,
            Err(err) if tries == 10 || !exe.exists() => return Err(err.to_string()),
            Err(_) => tries += 1,
        }
        pause();
    };
    for _ in 0..8 {
        pause();
        if !exe.exists() {
            return Err("the file is gone".into());
        }
        if let Ok(Some(status)) = child.try_wait() {
            // Windows ended it: an exception, or a missing part.
            if status.code().is_some_and(|code| code as u32 >= 0xC000_0000) {
                return Err(status.to_string());
            }
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod heal_notice_tests {
    use super::heal_notice_text;
    use usagi::paths::HealNotice;

    #[test]
    fn restored_notice_renders_in_both_languages() {
        let en = heal_notice_text(&HealNotice::Restored, false);
        assert_eq!(
            en,
            "UDM restored your tasks and settings from before the update."
        );
        let vi = heal_notice_text(&HealNotice::Restored, true);
        assert!(vi.contains("khôi phục"), "vi: {vi}");
        assert!(!vi.contains("{files}"));
    }

    #[test]
    fn set_aside_notice_names_the_backup_files() {
        let heal = HealNotice::SetAside {
            files: vec!["udm.redb.set-aside-1764000000".to_string()],
        };
        let en = heal_notice_text(&heal, false);
        assert!(en.contains("udm.redb.set-aside-1764000000"), "en: {en}");
        assert!(en.contains("not merged"), "en: {en}");
        assert!(!en.contains("{files}"));
        let vi = heal_notice_text(&heal, true);
        assert!(vi.contains("udm.redb.set-aside-1764000000"), "vi: {vi}");
        assert!(!vi.contains("{files}"));
    }
}

#[cfg(test)]
mod relaunch_tests {
    #[test]
    fn the_start_after_an_update_is_never_hidden() {
        let args = ["UDM.exe", "--minimized", "--theme=ink", "--update-undone", "--other"].map(String::from);
        assert_eq!(super::relaunch_args(&args), ["--other"]);
    }
}
