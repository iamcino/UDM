//! Windows contrast theme and text size (cino-ui `OsSettings`): UDM puts them
//! on the main window's `Theme` and `sync_kit_theme` carries them to the
//! secondary windows. Text scale must enlarge UDM control metrics; contrast
//! tokens must stay readable under Desert/Aquatic even when Theme.dark is on.
use crate::kit_frame::{apply_os_settings, sync_kit_theme};
use crate::{AppWindow, PopupWindow};
use cino_ui::accessibility::{text_scale_from_percent, ContrastPalette, OsSettings};
use slint::ComponentHandle;

#[test]
fn text_scale_factor_parsing_matches_windows_percent() {
    assert_eq!(text_scale_from_percent(None), 1.0);
    assert_eq!(text_scale_from_percent(Some(100)), 1.0);
    assert_eq!(text_scale_from_percent(Some(150)), 1.5);
    assert_eq!(text_scale_from_percent(Some(225)), 2.25);
    assert_eq!(text_scale_from_percent(Some(90)), 1.0);
    assert_eq!(text_scale_from_percent(Some(400)), 1.0);
}

#[test]
fn contrast_theme_and_text_size_reach_the_popup() {
    crate::state::test_platform::install();
    let ui = AppWindow::new().unwrap();
    let pop = PopupWindow::new().unwrap();
    let main = ui.global::<crate::Theme>();
    let desert = ContrastPalette::from_rgb(ContrastPalette::DESERT);

    apply_os_settings(
        &main,
        OsSettings {
            reduced_transparency: false,
            contrast: Some(desert),
            text_scale: 1.5,
            reduced_motion: false,
        },
    );
    assert!(main.get_high_contrast());
    assert_eq!(main.get_contrast_colors().window, desert.window);
    assert_eq!(main.get_contrast_colors().highlight, desert.highlight);
    assert_eq!(main.get_text_scale(), 1.5);

    let theme = pop.global::<crate::Theme>();
    sync_kit_theme(&main, &theme);
    assert!(theme.get_high_contrast());
    assert_eq!(theme.get_contrast_colors().window_text, desert.window_text);
    assert_eq!(theme.get_text_scale(), 1.5);

    apply_os_settings(&main, OsSettings::default());
    sync_kit_theme(&main, &theme);
    assert!(!main.get_high_contrast());
    assert!(!theme.get_high_contrast());
    assert_eq!(theme.get_text_scale(), 1.0);
}

#[test]
fn text_scale_grows_udm_control_height() {
    crate::state::test_platform::install();
    let ui = AppWindow::new().unwrap();
    let theme = ui.global::<crate::Theme>();
    let state = ui.global::<crate::UdmState>();

    apply_os_settings(&theme, OsSettings::default());
    let at_100 = state.get_control_height();
    assert!((at_100 - 32.0).abs() < 0.05, "100% control-height={at_100}");

    apply_os_settings(
        &theme,
        OsSettings {
            reduced_transparency: false,
            contrast: None,
            text_scale: 1.5,
            reduced_motion: false,
        },
    );
    let at_150 = state.get_control_height();
    // line-grow at 1.5 = (1.5 - 1.0) * 14 * 1.3 = 9.1 → control-height 41.1
    assert!(
        at_150 > at_100 + 8.0,
        "control-height must grow with TextScaleFactor 150% (100%={at_100} 150%={at_150})"
    );
    assert!(
        (at_150 - 41.1).abs() < 0.05,
        "expected 32 + line-grow(9.1)=41.1, got {at_150}"
    );
}

#[test]
fn desert_contrast_tokens_keep_filter_and_cancel_readable() {
    crate::state::test_platform::install();
    let ui = AppWindow::new().unwrap();
    let theme = ui.global::<crate::Theme>();
    let state = ui.global::<crate::UdmState>();
    let desert = ContrastPalette::from_rgb(ContrastPalette::DESERT);

    // Appearance may still be dark while Windows Desert HC is on (Shen r4).
    theme.set_dark(true);
    apply_os_settings(
        &theme,
        OsSettings {
            reduced_transparency: false,
            contrast: Some(desert),
            text_scale: 1.0,
            reduced_motion: false,
        },
    );

    let input_bg = state.get_input_bg();
    let err = state.get_err();
    let window = theme.get_contrast_colors().window;
    let window_text = theme.get_contrast_colors().window_text;

    // Filter field must not keep the dark-mode fill under Desert.
    assert_ne!(
        input_bg,
        slint::Color::from_rgb_u8(0x0d, 0x12, 0x1b),
        "Filter input-bg stayed dark under Desert HC"
    );
    assert_eq!(
        input_bg, window,
        "Filter input-bg should follow contrast window under HC"
    );

    // Cancel tint must follow contrast window-text, not the dark-mode pale pink.
    assert_ne!(
        err,
        slint::Color::from_rgb_u8(0xff, 0xbc, 0xb4),
        "Cancel err tint stayed dark-mode pale pink under Desert HC"
    );
    assert_eq!(
        err, window_text,
        "Cancel err tint should follow contrast window-text under HC"
    );
}

#[test]
fn aquatic_contrast_tokens_keep_filter_readable() {
    crate::state::test_platform::install();
    let ui = AppWindow::new().unwrap();
    let theme = ui.global::<crate::Theme>();
    let state = ui.global::<crate::UdmState>();
    let aquatic = ContrastPalette::from_rgb(ContrastPalette::AQUATIC);

    theme.set_dark(false);
    apply_os_settings(
        &theme,
        OsSettings {
            reduced_transparency: false,
            contrast: Some(aquatic),
            text_scale: 1.0,
            reduced_motion: false,
        },
    );

    assert_eq!(state.get_input_bg(), theme.get_contrast_colors().window);
    assert_eq!(state.get_err(), theme.get_contrast_colors().window_text);
}

#[test]
fn udm_font_sizes_multiply_by_text_scale() {
    // Seam: hardcoded px fonts ignore Theme.text-scale unless multiplied.
    let sources = [
        include_str!("../ui/app.slint"),
        include_str!("../ui/detail.slint"),
        include_str!("../ui/views/downloads.slint"),
        include_str!("../ui/widgets.slint"),
        include_str!("../ui/state.slint"),
    ];
    let joined = sources.join("\n");
    assert!(
        joined.contains("UdmState.text-scale") || joined.contains("Theme.text-scale"),
        "UDM UI must reference text-scale so Windows Text size enlarges labels"
    );
    // A representative hardcoded size must be scaled (ActionButton body).
    assert!(
        joined.contains("12px * UdmState.text-scale")
            || joined.contains("12.5px * UdmState.text-scale")
            || joined.contains("font-size: Theme.fs-"),
        "representative body font-size must multiply by text-scale or use Theme.fs-*"
    );
}

/// The standard of the kit: no text under 12px, nothing heavier than 600, and
/// every animation takes its time from `Motion`, which Windows can turn off.
#[test]
fn slint_sources_keep_to_the_type_and_motion_standard() {
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "slint") {
                out.push(path);
            }
        }
    }
    let number = |text: &str, key: &str| -> Option<f32> {
        let rest = text.split(key).nth(1)?.trim_start();
        let end = rest.find(|c: char| !c.is_ascii_digit() && c != '.')?;
        rest[..end].parse().ok()
    };
    let mut files = Vec::new();
    walk(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui"),
        &mut files,
    );
    assert!(files.len() > 10);
    for path in files {
        for (i, line) in std::fs::read_to_string(&path).unwrap().lines().enumerate() {
            let at = format!("{}:{}: {line}", path.display(), i + 1);
            assert!(number(line, "font-size:").is_none_or(|n| n >= 12.0), "{at}");
            assert!(
                number(line, "font-weight:").is_none_or(|n| n <= 600.0),
                "{at}"
            );
            assert!(number(line, "duration:").is_none(), "{at}");
        }
    }
}
