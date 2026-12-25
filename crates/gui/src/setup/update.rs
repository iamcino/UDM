//! The setup window as UDM shows it while it updates itself.

use std::rc::Rc;
use std::time::Duration;

use slint::ComponentHandle as _;
use usagi::updater::{Failure, InstallLayout};

use super::shell;
use crate::{AppWindow, SetupState, SetupWindow, Theme};

/// The scene is seen at rest before it starts to move.
const FIRST_LOOK: Duration = Duration::from_millis(700);
/// The scene plays its end before UDM opens again.
const LAST_LOOK: Duration = Duration::from_millis(3200);

pub struct UpdateWindow {
    ui: SetupWindow,
    _stage: cino_ui::scene::stage::Stage,
    _frame: slint::Timer,
}

impl UpdateWindow {
    /// `start` does the update. `finish` opens the new UDM, in the theme that was
    /// picked here if there was one.
    pub fn open(
        main: &AppWindow,
        version: &str,
        start: impl Fn() + 'static,
        finish: impl Fn(Option<&'static str>) + 'static,
    ) -> Result<Self, slint::PlatformError> {
        let ui = SetupWindow::new()?;
        ui.global::<crate::UdmState>()
            .invoke_calm(crate::kit_frame::less_motion());
        crate::kit_frame::sync_kit_theme(&main.global::<Theme>(), &ui.global::<Theme>());
        let stage = super::dress(
            &ui,
            main.get_theme_family(),
            main.get_theme_index() == 0,
            main.get_language_index() == 1,
            true,
        );
        ui.set_version(version.into());
        ui.set_state(SetupState::Upgrade);
        ui.on_install({
            let ui = ui.as_weak();
            move || {
                if let Some(ui) = ui.upgrade() {
                    ui.set_progress(-1.0);
                    ui.set_state(SetupState::Working);
                }
                start();
            }
        });
        let finish = Rc::new({
            let ui = ui.as_weak();
            move || {
                let theme = ui.upgrade().and_then(|ui| {
                    ui.get_material_touched()
                        .then(|| super::theme_name(ui.get_material()))
                });
                finish(theme);
            }
        });
        ui.on_open_app({
            let finish = finish.clone();
            move || finish()
        });
        ui.on_close_window({
            let ui = ui.as_weak();
            move || {
                let Some(ui) = ui.upgrade() else { return };
                // The new files are in place, so this UDM has to go.
                if ui.get_state() == SetupState::Done {
                    finish();
                }
                let _ = ui.hide();
            }
        });
        ui.window().on_close_requested({
            let ui = ui.as_weak();
            move || {
                let Some(ui) = ui.upgrade() else {
                    return slint::CloseRequestResponse::HideWindow;
                };
                if ui.get_state() != SetupState::Working {
                    ui.invoke_close_window();
                }
                slint::CloseRequestResponse::KeepWindowShown
            }
        });
        let frame = super::frame(&ui);
        ui.show()?;
        slint::Timer::single_shot(FIRST_LOOK, {
            let ui = ui.as_weak();
            move || {
                if let Some(ui) = ui.upgrade() {
                    ui.invoke_install();
                }
            }
        });
        Ok(Self {
            ui,
            _stage: stage,
            _frame: frame,
        })
    }

    pub fn bring_to_front(&self) {
        cino_ui::window::bring_to_front(self.ui.window());
    }

    pub fn is_open(&self) -> bool {
        self.ui.window().is_visible()
    }

    /// For the thread that does the work.
    pub fn progress(&self) -> Progress {
        Progress(self.ui.as_weak())
    }
}

#[derive(Clone)]
pub struct Progress(slint::Weak<SetupWindow>);

impl Progress {
    /// How much has arrived, from 0 to 1. The last tenth is checking and copying.
    pub fn arrived(&self, part: f32) {
        let _ = self
            .0
            .upgrade_in_event_loop(move |ui| ui.set_progress(part * 0.9));
    }

    /// Call it on the thread of the window.
    pub fn end(&self, result: &Result<(), Trouble>) {
        let Some(ui) = self.0.upgrade() else { return };
        match result {
            Ok(()) => {
                ui.set_progress(1.0);
                ui.set_state(SetupState::Done);
                // In a season the person picks a theme first.
                if !ui.get_season() {
                    let ui = ui.as_weak();
                    slint::Timer::single_shot(LAST_LOOK, move || {
                        if let Some(ui) = ui.upgrade() {
                            ui.invoke_open_app();
                        }
                    });
                }
            }
            Err(trouble) => {
                let english = ui.global::<crate::Lang>().get_english();
                ui.set_failure(trouble.in_short(english).into());
                ui.set_state(SetupState::Failed);
            }
        }
    }
}

/// Why an update did not happen.
#[derive(Debug)]
pub enum Trouble {
    Failed(Failure),
    /// The person said No where Windows asked for an administrator.
    Refused,
    /// The administrator's part ended without saying why.
    AsAdmin,
}

impl Trouble {
    /// One full sentence, for Settings. It is also the key of the translation.
    pub fn message(&self) -> String {
        match self {
            Self::Failed(failure) => failure.message(),
            Self::Refused => "Nothing was updated: Windows was not allowed to.".into(),
            Self::AsAdmin => "The update could not be installed. Try again.".into(),
        }
    }

    /// For the window, where there is room for one short line.
    fn in_short(&self, english: bool) -> &'static str {
        let (vi, en) = match self {
            Self::Refused => (
                "Bạn chưa cho phép nên chưa cập nhật gì.",
                "Nothing was updated: Windows was not allowed to.",
            ),
            Self::Failed(Failure::Download(_)) => (
                "Chưa tải được bản mới. Hãy xem lại mạng rồi thử lại.",
                "The new version did not download. Check your connection.",
            ),
            Self::Failed(Failure::Mismatch | Failure::Signature) => (
                "Bản vừa tải không đúng bản gốc nên đã bị bỏ.",
                "The download was not genuine, so it was thrown away.",
            ),
            Self::Failed(Failure::Install {
                restored: false, ..
            }) => (
                "Chưa cập nhật xong. Hãy cài lại UDM từ trang tải.",
                "The update is not complete. Install UDM again.",
            ),
            Self::Failed(Failure::Install { .. }) | Self::AsAdmin => (
                "Chưa ghi được bản mới. Bản đang dùng vẫn còn nguyên.",
                "The new version could not be written. Yours is untouched.",
            ),
        };
        if english {
            en
        } else {
            vi
        }
    }
}

/// Puts `version` in place. A UDM that was installed for everyone lies where only
/// an administrator may write, so there the installed `UDM-cli` does it with those
/// rights. Blocking.
pub fn perform(
    layout: &InstallLayout,
    version: &str,
    progress: &(dyn Fn(f32) + Sync),
) -> Result<(), Trouble> {
    if usagi::updater::may_write(layout) {
        return usagi::updater::download_and_install(layout, version, progress)
            .map_err(Trouble::Failed);
    }
    let cli = layout.base().join(usagi::caps::CLI_EXE);
    match shell::run(&cli, "update apply", true) {
        Ok(0) => Ok(()),
        Err(shell::REFUSED) => Err(Trouble::Refused),
        Ok(code) | Err(code) => {
            tracing::warn!(code, "the update with an administrator's rights failed");
            Err(Trouble::AsAdmin)
        }
    }
}
