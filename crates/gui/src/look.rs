//! Language and accent on "Auto": what Windows uses, now and when it changes.
//! Dark mode on Auto is older and lives in `state::resolve_auto_theme`.

use cino_ui::prefs::OsLook;
use slint::ComponentHandle as _;
use usagi::config::Settings;

use crate::{AppWindow, AppearanceEvents};

pub const AUTO: &str = "auto";

/// Whether text built in Rust is Vietnamese under these settings.
pub fn speaks_vietnamese(settings: &Settings) -> bool {
    match settings.language.as_str() {
        AUTO => cino_ui::prefs::os_look().english == Some(false),
        language => language == "vi",
    }
}

/// Hands the Windows values to the window. Follow with [`resolve`].
pub fn set_os_look(ui: &AppWindow, mut look: OsLook) {
    look.accent = look.accent.map(readable_accent);
    cino_ui::set_os_look!(ui.global::<AppearanceEvents>(), look);
}

/// Shows which choices are on Auto.
pub fn push_choices(ui: &AppWindow, settings: &Settings) {
    let events = ui.global::<AppearanceEvents>();
    events.set_auto_language(settings.language == AUTO);
    events.set_auto_accent(settings.accent == AUTO);
}

/// Puts the Windows language in place where Auto is on. The accent is read
/// by `apply-native-theme`, so call that afterwards. Where the system
/// language is not known, UDM speaks English.
pub fn resolve(ui: &AppWindow) {
    let events = ui.global::<AppearanceEvents>();
    if events.get_auto_language() {
        let vietnamese = events.get_has_os_language() && !events.get_os_english();
        ui.set_language_index(if vietnamese { 1 } else { 0 });
    }
    crate::num::set_vietnamese(ui.get_language_index() == 1);
}

/// Reads the Windows values and calls `changed` each time they move. Keep
/// the returned timer alive for the life of the event loop.
pub fn follow(ui: &AppWindow, changed: impl Fn(&AppWindow) + 'static) -> slint::Timer {
    let weak = ui.as_weak();
    cino_ui::prefs::watch_look(cino_ui::prefs::os_look(), move |look| {
        if let Some(ui) = weak.upgrade() {
            set_os_look(&ui, look);
            changed(&ui);
        }
    })
}

/// UDM writes white on the accent and uses it as ink on white, and its own
/// five colours are picked for that. A Windows accent can be any colour, so
/// it is darkened (or, near black, lightened) into the same range. The hue
/// stays.
fn readable_accent(rgb: [u8; 3]) -> [u8; 3] {
    let blend =
        |to: f32, part: f32| rgb.map(|c| (f32::from(c) + (to - f32::from(c)) * part).round() as u8);
    let steps = || (0..=50).map(|i| i as f32 / 50.0);
    if white_contrast(rgb) < 4.5 {
        steps()
            .map(|p| blend(0.0, p))
            .find(|c| white_contrast(*c) >= 4.5)
    } else {
        steps()
            .map(|p| blend(255.0, p))
            .find(|c| white_contrast(*c) <= 9.0)
    }
    .unwrap_or(rgb)
}

/// WCAG contrast of white on `rgb`.
fn white_contrast(rgb: [u8; 3]) -> f32 {
    let [r, g, b] = rgb.map(|c| {
        let c = f32::from(c) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    });
    1.05 / (0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_windows_accent_ends_up_readable() {
        for rgb in [
            [255, 185, 0],
            [255, 255, 255],
            [0, 0, 0],
            [0, 120, 212],
            [16, 137, 62],
            [232, 17, 35],
            [76, 74, 72],
        ] {
            let contrast = white_contrast(readable_accent(rgb));
            assert!((4.5..=9.0).contains(&contrast), "{rgb:?}: {contrast}");
        }
    }

    #[test]
    fn udm_own_accents_are_left_alone() {
        for rgb in [
            [0x1c, 0x48, 0xb8],
            [0x0d, 0x70, 0x48],
            [0xb8, 0x38, 0x0a],
            [0xa8, 0x14, 0x1a],
            [0x6a, 0x35, 0xa8],
        ] {
            assert_eq!(readable_accent(rgb), rgb);
        }
    }
}
