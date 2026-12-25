//! UDM.exe as the window of the installer: see the module above.
//!
//! It must not touch the person's data: UDM may be running, and this copy lies in
//! the installer's own temporary folder.

use std::cell::Cell;
use std::path::Path;
use std::process::Command;
use std::rc::Rc;
use std::time::Duration;

use slint::ComponentHandle as _;

use super::shell::{is_admin, run as run_and_wait, REFUSED};
use super::{Install, Order, Remove};
use crate::{SetupState, SetupWindow, Theme, UdmState};

/// There was no window: the installer shows its own pages.
const NO_WINDOW: i32 = 99;
/// The installer is done, and had closed a UDM that was running.
const WAS_RUNNING: u32 = 10;

/// Shows the window until it closes. The result is the exit code.
pub fn run(order: Order) -> i32 {
    show(order).unwrap_or(NO_WINDOW)
}

/// The CPU draws this window, never the graphics card: where a driver leaves
/// windows empty, there would be no way to install.
fn select_backend() -> Result<(), slint::PlatformError> {
    use slint::winit_030::winit::platform::windows::{
        CornerPreference, WindowAttributesExtWindows,
    };
    slint::BackendSelector::new()
        .renderer_name("software".into())
        .with_winit_window_attributes_hook(|attrs| {
            crate::kit_frame::with_icons(attrs.with_corner_preference(CornerPreference::Round))
        })
        .select()
}

fn show(order: Order) -> Result<i32, slint::PlatformError> {
    select_backend()?;
    let ui = SetupWindow::new()?;
    let look = cino_ui::prefs::os_look();
    let os = cino_ui::accessibility::os_settings();
    ui.global::<UdmState>().invoke_calm(os.reduced_motion);
    crate::kit_frame::apply_os_settings(&ui.global::<Theme>(), os);
    let removes = matches!(order, Order::Remove(_));
    let _stage = super::dress(
        &ui,
        0,
        look.dark.unwrap_or(true),
        look.english == Some(false),
        // A season comes with an update; a first install opens in UDM's own theme.
        matches!(&order, Order::Install(install) if install.update),
    );
    let _frame = super::frame(&ui);
    ui.set_version(usagi::VERSION.into());
    let alone = match &order {
        Order::Install(install) => {
            ui.set_everyone(install.everyone);
            ui.set_asks_everyone(!install.update);
            ui.set_state(if install.update {
                SetupState::Upgrade
            } else {
                SetupState::Start
            });
            install.alone
        }
        Order::Remove(remove) => {
            ui.set_state(SetupState::Remove);
            remove.alone
        }
    };

    // Closing the window before anything happened counts as No.
    let result = Rc::new(Cell::new(REFUSED));
    let was_running = Rc::new(Cell::new(false));
    ui.on_finished({
        let (ui, result, was_running) = (ui.as_weak(), result.clone(), was_running.clone());
        move |code| {
            let Some(ui) = ui.upgrade() else { return };
            let code = code as u32;
            was_running.set(code == WAS_RUNNING);
            let done = code == 0 || code == WAS_RUNNING;
            result.set(if done { 0 } else { code });
            let vietnamese = !ui.global::<crate::Lang>().get_english();
            ui.set_failure(explain(code, vietnamese, removes).into());
            ui.set_state(match (done, removes) {
                (false, _) => SetupState::Failed,
                (true, false) => SetupState::Done,
                (true, true) => SetupState::Removed,
            });
            if alone {
                let ui = ui.as_weak();
                slint::Timer::single_shot(Duration::from_secs(4), move || {
                    if let Some(ui) = ui.upgrade() {
                        ui.invoke_close_window();
                    }
                });
            }
        }
    });

    let start: Rc<dyn Fn()> = Rc::new({
        let (ui, order) = (ui.as_weak(), order.clone());
        move || {
            let Some(window) = ui.upgrade() else { return };
            window.set_state(if removes {
                SetupState::Removing
            } else {
                SetupState::Working
            });
            let (everyone, data_too) = (window.get_everyone(), window.get_delete_data());
            let (ui, order) = (ui.clone(), order.clone());
            std::thread::spawn(move || {
                let code = match &order {
                    Order::Install(install) => perform_install(install, everyone),
                    Order::Remove(remove) => perform_remove(remove, data_too),
                };
                let _ = ui.upgrade_in_event_loop(move |ui| ui.invoke_finished(code as i32));
            });
        }
    });
    ui.on_install({
        let start = start.clone();
        move || start()
    });
    ui.on_remove({
        let start = start.clone();
        move || start()
    });

    // "Open UDM" shows it. Closing the window brings back only a UDM that ran
    // before, and leaves it in the tray.
    let open: Rc<dyn Fn(bool)> = Rc::new({
        let (ui, order) = (ui.as_weak(), order.clone());
        move |in_tray| {
            let (Some(ui), Order::Install(install)) = (ui.upgrade(), &order) else {
                return;
            };
            let theme = ui
                .get_material_touched()
                .then(|| super::theme_name(ui.get_material()));
            start_udm(install.dir(ui.get_everyone()), theme, in_tray);
        }
    });
    ui.on_open_app({
        let open = open.clone();
        move || {
            open(false);
            let _ = slint::quit_event_loop();
        }
    });
    ui.on_close_window({
        let ui = ui.as_weak();
        move || {
            let done = ui
                .upgrade()
                .is_some_and(|ui| ui.get_state() == SetupState::Done);
            if done && was_running.get() {
                open(true);
            }
            let _ = slint::quit_event_loop();
        }
    });
    // Alt+F4 and the taskbar close it like its own button does.
    ui.window().on_close_requested({
        let ui = ui.as_weak();
        move || {
            let Some(ui) = ui.upgrade() else {
                return slint::CloseRequestResponse::HideWindow;
            };
            if matches!(ui.get_state(), SetupState::Working | SetupState::Removing) {
                return slint::CloseRequestResponse::KeepWindowShown;
            }
            ui.invoke_close_window();
            slint::CloseRequestResponse::HideWindow
        }
    });
    ui.show()?;
    if alone {
        slint::Timer::single_shot(Duration::from_millis(1500), move || start());
    }
    slint::run_event_loop()?;
    Ok(result.get() as i32)
}

fn perform_install(install: &Install, everyone: bool) -> u32 {
    let admin = everyone && !is_admin();
    run_and_wait(&install.setup, &install.switches(everyone), admin).unwrap_or_else(|error| error)
}

fn perform_remove(remove: &Remove, data_too: bool) -> u32 {
    let admin = remove.everyone && !is_admin();
    let uninstaller = remove.dir.join("uninstall.exe");
    let code =
        run_and_wait(&uninstaller, &remove.switches(data_too), admin).unwrap_or_else(|error| error);
    // An administrator who is somebody else removed their own data, not this
    // person's.
    if code == 0 && data_too {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let _ = std::fs::remove_dir_all(Path::new(&local).join("UDM"));
        }
        let _ = crate::startup::sync(false, false);
    }
    code
}

fn start_udm(dir: &Path, theme: Option<&str>, in_tray: bool) {
    let udm = dir.join(usagi::caps::GUI_EXE);
    let started = if is_admin() {
        // Through Explorer, so that UDM gets the person's own rights.
        Command::new("explorer.exe").arg(&udm).spawn()
    } else {
        let mut command = Command::new(&udm);
        if let Some(theme) = theme {
            command.arg(format!("{}{theme}", crate::THEME_ARG));
        }
        if in_tray {
            command.arg("--minimized");
        }
        command.spawn()
    };
    // The files are there; the person can open UDM from the Start menu.
    let _ = started;
}

fn explain(code: u32, vietnamese: bool, removal: bool) -> &'static str {
    let (vi, en) = match (code, removal) {
        (REFUSED, true) => (
            "Bạn chưa cho phép nên chưa gỡ gì.",
            "Nothing was removed: Windows was not allowed to.",
        ),
        (REFUSED, false) => (
            "Bạn chưa cho phép nên chưa cài gì.",
            "Nothing was installed: Windows was not allowed to.",
        ),
        // `close-running-udm.ps1` could not end UDM or free its files.
        (3 | 5, _) => (
            "UDM vẫn đang chạy. Hãy thoát UDM rồi thử lại.",
            "UDM is still running. Quit it and try again.",
        ),
        (_, true) => (
            "Chưa gỡ xong. Hãy khởi động lại máy rồi thử lại.",
            "It is not all removed. Restart the PC and try again.",
        ),
        (_, false) => (
            "Chưa ghi được tệp. Hãy xem ổ đĩa còn chỗ và phần mềm diệt virus có chặn không.",
            "Files could not be written. Check disk space and antivirus software.",
        ),
    };
    if vietnamese {
        vi
    } else {
        en
    }
}
