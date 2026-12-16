//! W4 frame rigs (successor to the Unit 1 rigs).
//!
//! - Frame-spec rig (mechanism): the main window caption geometry
//!   handed to the kit `bind_frame` must match the painted strip
//!   (26px full-width, minimize+maximize+resizable, no menu exclusion:
//!   the menu sits below the strip), and the dialog spec must match
//!   the 32px ChromeOverlay strip. The HT hit-test itself is kit code,
//!   verified on the real desktop.
//! - Popup opacity rig (pixel assertion): the popup body region must be
//!   the opaque kit `Theme.window-bg`, in dark AND in light.
use crate::{AppWindow, PopupWindow, TaskRow};
use slint::{ComponentHandle, ModelRc, VecModel};

#[test]
fn kit_frame_specs_match_the_painted_strips() {
    let main = crate::kit_frame::FrameSpec::main_window();
    assert_eq!(main.caption_height, cino_ui::layout::CAPTION_STRIP_HEIGHT);
    assert!(main.minimize && main.maximize && main.resizable);
    assert_eq!(
        main.exclusions,
        vec![[12, 4, 132, 40]],
        "only the brand row (logo + UDM) is clickable inside the strip"
    );
    let dialog = crate::kit_frame::FrameSpec::dialog();
    assert_eq!(dialog.caption_height, 32);
    assert!(dialog.minimize && dialog.maximize && dialog.resizable);
    assert!(dialog.exclusions.is_empty());
}

#[test]
fn chrome_slint_half_exists_and_starts_inactive() {
    crate::state::test_platform::install();
    let ui = AppWindow::new().unwrap();
    // The painted strip starts inactive in render tests; the kit
    // frame state starts non-native until bind_frame installs.
    assert!(!ui.get_chrome_active());
    assert!(!ui.get_window_maximized());
    assert!(!ui.get_frame().native);
}

/// Render the popup body and return the frame. `dark` drives the kit
/// `Theme` through the popup's own appearance entry point (the same
/// path production `refresh_popup` uses).
fn render_popup_frame(dark: bool) -> (Vec<slint::Rgb8Pixel>, u32, u32) {
    crate::state::test_platform::install();
    let pop = PopupWindow::new().unwrap();
    let window = crate::state::test_platform::latest_window();
    pop.set_theme_dark(dark);
    pop.invoke_apply_theme();
    pop.set_total_text("1 downloading".into());
    pop.set_rows(ModelRc::new(VecModel::from(vec![TaskRow {
        id: 1.0,
        name: "Field proof.bin".into(),
        percent: 0.5,
        speed_text: "4.27 MB/s".into(),
        eta_text: "02:34 left".into(),
        can_pause: true,
        can_open_folder: true,
        ..TaskRow::default()
    }])));
    pop.set_open_label("Open UDM".into());
    pop.set_quit_label("Quit".into());
    pop.set_update_label("Update".into());
    pop.set_update_enabled(true);
    pop.show().unwrap();
    let (width, height) = (620u32, 520u32);
    window.set_size(slint::PhysicalSize::new(width, height));
    slint::platform::update_timers_and_animations();
    window.request_redraw();
    let mut pixels = vec![slint::Rgb8Pixel::default(); (width * height) as usize];
    assert!(window.draw_if_needed(|r| {
        r.render(&mut pixels, width as usize);
    }));
    (pixels, width, height)
}

/// Opaque kit surface, both themes: a padding pixel (inside the clipped
/// content layer, over the FramelessSurface shell) must equal the kit
/// `Theme.window-bg` - dark `#202020`, light `#f3f3f3` (the Windows 11
/// surfaces of cino-ui 0.6.0). The UDM 0.6.0 hard-coded `#0B0E14`
/// surface fails both arms.
#[test]
fn popup_body_is_opaque_kit_surface_dark_and_light() {
    for dark in [true, false] {
        let (pixels, width, height) = render_popup_frame(dark);
        // Top-edge padding: inside the rounded rect, outside every card.
        let x = 310usize;
        let y = 8usize;
        assert!(x < width as usize && y < height as usize);
        let p = pixels[y * width as usize + x];
        let expected = if dark {
            (0x20, 0x20, 0x20)
        } else {
            (0xf3, 0xf3, 0xf3)
        };
        assert_eq!(
            (p.r, p.g, p.b),
            expected,
            "popup body must be the opaque kit Theme.window-bg (dark={dark})"
        );
        if let Some(dir) = std::env::var_os("UDM_UNIT1_RENDER_DIR") {
            let dir = std::path::PathBuf::from(dir);
            std::fs::create_dir_all(&dir).unwrap();
            let bytes: Vec<_> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
            image::save_buffer(
                dir.join(format!("popup-unit1-{}.png", if dark { "dark" } else { "light" })),
                &bytes,
                width,
                height,
                image::ColorType::Rgb8,
            )
            .unwrap();
        }
    }
}
