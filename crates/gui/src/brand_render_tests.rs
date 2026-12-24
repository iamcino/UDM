//! UDM's logo in the sidebar brand row: the rabbit made of the material of
//! the theme, with no tile, standing on the window itself. PNG evidence
//! lands under UDM_BRAND_RENDER_DIR when that env var is set.
use crate::AppWindow;
use slint::ComponentHandle;

const W: u32 = 900;
const H: u32 = 700;
// The 28px mark opens the 44px caption row, 12px from the left.
const MARK: (u32, u32) = (12, 8);

fn render_frame(
    window: &slint::platform::software_renderer::MinimalSoftwareWindow,
) -> Vec<slint::Rgb8Pixel> {
    window.set_size(slint::PhysicalSize::new(W, H));
    let mut pixels = vec![slint::Rgb8Pixel::default(); (W * H) as usize];
    for pass in 0..4 {
        window.request_redraw();
        assert!(window.draw_if_needed(|renderer| {
            renderer.render(&mut pixels, W as usize);
        }));
        if pass == 1 {
            crate::state::test_platform::settle_animations();
        }
    }
    pixels
}

fn render(dark: bool, family: i32) -> Vec<slint::Rgb8Pixel> {
    crate::state::test_platform::install();
    crate::state::test_platform::set_event_loop_proxy(true);
    let ui = AppWindow::new().unwrap();
    ui.global::<crate::I18n>()
        .on_translate(|key, _language| key);
    ui.set_language_index(0);
    if !dark {
        ui.set_theme_pref(1);
        ui.set_theme_index(1);
    }
    ui.set_theme_family(family);
    ui.invoke_apply_native_theme();
    crate::glyphs::dress(&ui.global(), &ui.global(), &ui.global(), &ui.global());
    ui.show().unwrap();
    let window = crate::state::test_platform::latest_window();
    ui.window()
        .set_size(slint::LogicalSize::new(W as f32, H as f32));
    slint::platform::update_timers_and_animations();
    render_frame(&window)
}

fn save(name: &str, pixels: &[slint::Rgb8Pixel]) {
    let Some(dir) = std::env::var_os("UDM_BRAND_RENDER_DIR").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    // The brand row, cropped and blown up 4x so the 28px mark is readable.
    let (cw, ch, k) = (140u32, 44u32, 4u32);
    let mut bytes = Vec::with_capacity((cw * ch * k * k * 3) as usize);
    for y in 0..ch * k {
        for x in 0..cw * k {
            let p = pixels[((y / k) * W + x / k) as usize];
            bytes.extend([p.r, p.g, p.b]);
        }
    }
    image::save_buffer(
        dir.join(name),
        &bytes,
        cw * k,
        ch * k,
        image::ColorType::Rgb8,
    )
    .unwrap();
}

/// The colour at a place in the logo, on its canvas of 28.
fn at(pixels: &[slint::Rgb8Pixel], dx: u32, dy: u32) -> [i32; 3] {
    let p = pixels[((MARK.1 + dy) * W + MARK.0 + dx) as usize];
    [i32::from(p.r), i32::from(p.g), i32::from(p.b)]
}

#[test]
fn the_brand_row_shows_the_rabbit_of_the_theme() {
    let mut seen = Vec::new();
    for (family, name) in usagi::config::THEME_NAMES.iter().enumerate().take(6) {
        for dark in [false, true] {
            let picture = render(dark, family as i32);
            let side = if dark { "dark" } else { "light" };
            save(&format!("brand-{name}-{side}.png"), &picture);
            // No tile: the corner is the window. The body and its tail, down
            // the middle, are not.
            let corner = at(&picture, 0, 0);
            let apart = (12..24)
                .map(|y| {
                    let p = at(&picture, 14, y);
                    (0..3).map(|c| (p[c] - corner[c]).abs()).sum::<i32>()
                })
                .max();
            assert!(apart > Some(100), "{name} {side}: no rabbit ({apart:?})");
            let logo: Vec<_> = (0..28 * 28).map(|k| at(&picture, k % 28, k / 28)).collect();
            assert!(!seen.contains(&logo), "{name} {side} looks like another");
            seen.push(logo);
        }
    }
}
