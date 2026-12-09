//! Unit 1 rigs (field UI defects, Cino order 2026-12-09 16:58).
//!
//! - Drag rig (mechanism): the retained-style `WindowChrome` hit-test must
//!   answer HTCAPTION over the title strip (the OS then moves the window
//!   for a press-drag there), the menu rect must stay client, and the
//!   caption buttons must sit in the close/maximize/min order. On the
//!   0.6.0 tree this rig FAILS: `window_chrome` was never installed or
//!   wired (zero references from `main.rs`/`state.rs`), and the
//!   `chrome-active` Slint half did not exist, so this module does not
//!   compile there.
//! - Popup opacity rig (pixel assertion): the popup body region must be
//!   the opaque kit `Theme.window-bg`, in dark AND in light. On 0.6.0 the
//!   surface was the hard-coded `#0B0E14`, so the same assertion FAILS
//!   there and PASSES here.
use crate::{AppWindow, PopupWindow, TaskRow};
use slint::{ComponentHandle, ModelRc, VecModel};

/// Logical caption geometry adopted by `state::ensure_main_chrome`
/// (app.slint strip-height 26px, button-width 46px, menu entry cluster
/// 236..540px; client width 900 in this fixture).
fn adopted_chrome() -> crate::window_chrome::ChromeConfig {
    crate::window_chrome::ChromeConfig {
        strip_height: 26,
        button_width: 46,
        has_maximize: true,
        resizable: true,
        menu_rects: vec![crate::window_chrome::ChromeRect::new(236, 0, 540, 26)],
    }
}

#[test]
fn drag_zone_is_caption_over_the_title_strip() {
    use crate::window_chrome::{hit_test_with_height, HitZone};
    let c = adopted_chrome();
    // A press in the empty title strip (right of the menu cluster,
    // left of the caption buttons) starts an OS move (HTCAPTION).
    assert_eq!(
        hit_test_with_height(&c, 900, 600, 700, 13, false, true),
        HitZone::Caption
    );
    // The menu bar rect painted over the strip keeps its input (client).
    assert_eq!(
        hit_test_with_height(&c, 900, 600, 300, 13, false, true),
        HitZone::Client
    );
    // Caption buttons hug the right edge: close, maximize, minimize.
    assert_eq!(
        hit_test_with_height(&c, 900, 600, 880, 13, false, true),
        HitZone::CloseButton
    );
    assert_eq!(
        hit_test_with_height(&c, 900, 600, 830, 13, false, true),
        HitZone::MaxButton
    );
    assert_eq!(
        hit_test_with_height(&c, 900, 600, 780, 13, false, true),
        HitZone::MinButton
    );
    // Below the strip is client: no accidental drags from the content.
    assert_eq!(
        hit_test_with_height(&c, 900, 600, 450, 40, false, true),
        HitZone::Client
    );
}

#[test]
fn chrome_slint_half_exists_and_starts_inactive() {
    crate::state::test_platform::install();
    let ui = AppWindow::new().unwrap();
    // The painted strip exists exactly when the native subclass backs
    // it; render tests and pre-adoption trees never set it.
    assert!(!ui.get_chrome_active());
    assert!(!ui.get_window_maximized());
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
/// `Theme.window-bg` - dark `#1c1c1e`, light `#ececf0`. The 0.6.0
/// hard-coded `#0B0E14` surface fails both arms.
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
            (0x1c, 0x1c, 0x1e)
        } else {
            (0xec, 0xec, 0xf0)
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
