//! The window that installs, updates and removes UDM.
//!
//! `installer.nsi` does the work, always without a window of its own. It starts
//! UDM.exe with one of the switches below to ask the person and to show how it
//! goes; the window then runs the installer again, silently ([`program`]). An
//! update from inside UDM shows the same window ([`update`]) and never runs the
//! installer. What both of them show is painted by [`scene`] and moved by [`stage`].

mod scene;
mod shell;
mod stage;
pub mod update;

use std::path::PathBuf;

use slint::ComponentHandle as _;

use crate::{Lang, Material, SetupWindow, Theme, UdmState};

#[cfg(windows)]
mod program;
#[cfg(windows)]
pub use program::run;

/// What the installer asked for on the command line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Order {
    Install(Install),
    Remove(Remove),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Install {
    /// The installer to run.
    pub setup: PathBuf,
    /// An older or equal version is there and keeps its place.
    pub update: bool,
    /// For everyone on the PC, or only for this person.
    pub everyone: bool,
    /// Where UDM goes in either case.
    pub everyone_dir: PathBuf,
    pub own_dir: PathBuf,
    /// `/D=` was given, so both of the above are that folder.
    pub fixed_dir: bool,
    /// Starts by itself and closes at the end. For the test of the real setup.
    pub alone: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Remove {
    pub dir: PathBuf,
    pub everyone: bool,
    pub alone: bool,
}

/// The first word is `--setup` or `--setup-remove`; anything else is not for us.
pub fn order(args: impl IntoIterator<Item = String>) -> Option<Order> {
    let mut args = args.into_iter();
    let install = match args.next()?.as_str() {
        "--setup" => true,
        "--setup-remove" => false,
        _ => return None,
    };
    let first = PathBuf::from(args.next()?);
    let rest: Vec<String> = args.collect();
    let has = |name: &str| rest.iter().any(|arg| arg == name);
    let folder = |name: &str| {
        let at = rest.iter().position(|arg| arg == name)?;
        rest.get(at + 1).map(PathBuf::from)
    };
    let (everyone, alone) = (has("--everyone"), has("--alone"));
    Some(if install {
        Order::Install(Install {
            setup: first,
            update: has("--update"),
            everyone,
            everyone_dir: folder("--everyone-dir")?,
            own_dir: folder("--own-dir")?,
            fixed_dir: has("--fixed-dir"),
            alone,
        })
    } else {
        Order::Remove(Remove {
            dir: first,
            everyone,
            alone,
        })
    })
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
impl Install {
    fn dir(&self, everyone: bool) -> &PathBuf {
        if everyone {
            &self.everyone_dir
        } else {
            &self.own_dir
        }
    }

    /// The switches for the silent installer. NSIS wants `/D=` last and bare.
    fn switches(&self, everyone: bool) -> String {
        let scope = if everyone {
            "/PERMACHINE /ELEVATED"
        } else {
            "/PERUSER"
        };
        let mut line = format!("/S {scope} /NOLAUNCH");
        if self.fixed_dir {
            line += &format!(" /D={}", self.dir(everyone).display());
        }
        line
    }
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
impl Remove {
    /// NSIS wants `_?=` last and bare.
    fn switches(&self, data_too: bool) -> String {
        let data = if data_too { " /REMOVEDATA" } else { "" };
        format!("/S{data} _?={}", self.dir.display())
    }
}

/// The kit's number of a UDM theme; its Cinder is the last one.
fn kind_of(family: i32) -> i32 {
    if family == 0 {
        6
    } else {
        family - 1
    }
}

/// The UDM theme of a choice in the window, by its name in the settings.
fn theme_name(kind: i32) -> &'static str {
    let family = if kind == 6 { 0 } else { kind + 1 };
    let names = usagi::config::THEME_NAMES;
    names.get(family as usize).unwrap_or(&names[0])
}

/// The season to offer today, as the kit numbers it.
fn season_today() -> Option<i32> {
    let (year, month, day) = crate::season::today();
    cino_ui::season::on(year, month, day).map(|kind| kind as i32)
}

/// Theme and language of a new window, and its scene. The scene lives as long as
/// what this returns.
#[must_use]
fn dress(
    ui: &SetupWindow,
    family: i32,
    dark: bool,
    vietnamese: bool,
    offer_season: bool,
) -> stage::Stage {
    // The rabbit works a material here, and Classic has none: white and blue is
    // the nearest.
    let family = if family == crate::classic::FAMILY {
        1
    } else {
        family
    };
    cino_ui::bind_materials!(ui.global::<Material>());
    let material = ui.global::<Material>();
    let accent = ui.global::<Theme>().get_accent();
    ui.global::<UdmState>().invoke_wear(family, dark, accent);
    ui.global::<Lang>().set_english(!vietnamese);
    let season = season_today().filter(|_| offer_season);
    if let Some(kind) = season {
        // The season does the installing; what is picked after it is the theme.
        material.set_season(kind);
        material.set_kind(kind);
    }
    ui.set_season(season.is_some());
    ui.set_material(material.get_kind());
    stage::Stage::new(ui)
}

/// The size of the window in ui/setup.slint.
const SIZE: (f32, f32) = (scene::WIDTH, scene::HEIGHT);

/// The window carries its own buttons and says itself where it is dragged.
fn frame(ui: &SetupWindow) -> slint::Timer {
    crate::window_ops::centre_on_screen(ui.window(), SIZE);
    ui.on_drag_window({
        let ui = ui.as_weak();
        move || {
            if let Some(ui) = ui.upgrade() {
                cino_ui::window::drag(ui.window());
            }
        }
    });
    let spec = crate::kit_frame::FrameSpec {
        caption_height: 0,
        minimize: false,
        ..crate::kit_frame::FrameSpec::fixed_dialog()
    };
    crate::kit_frame::bind(ui, spec, |ui, frame| ui.set_frame(frame))
}

#[cfg(test)]
mod tests;
