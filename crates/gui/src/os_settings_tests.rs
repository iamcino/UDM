//! Windows contrast theme and text size (cino-ui `OsSettings`): UDM puts them
//! on the main window's `Theme` and `sync_kit_theme` carries them to the
//! secondary windows.
use crate::kit_frame::{apply_os_settings, sync_kit_theme};
use crate::{AppWindow, PopupWindow};
use cino_ui::accessibility::{ContrastPalette, OsSettings};
use slint::ComponentHandle;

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
