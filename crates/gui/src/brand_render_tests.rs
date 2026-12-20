//! UDM logo on Cino-UI's theme-aware tile (cino-ui 0.11): the sidebar brand
//! row renders `UdmMark` in Cinder dark, Cinder light and Liquid Glass. The
//! tile follows the theme (graphite, light, glass); the rabbit keeps its
//! colours in all three. PNG evidence lands under UDM_BRAND_RENDER_DIR when
//! that env var is set.
use crate::AppWindow;
use slint::ComponentHandle;

const W: u32 = 900;
const H: u32 = 700;
// SidebarBrandRow sits at (12, 4), 36px tall; the 28px mark is padded 8px
// from its left and centred, so it spans x 20..48, y 8..36.
const MARK: (u32, u32) = (20, 8);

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
    ui.show().unwrap();
    let window = crate::state::test_platform::latest_window();
    ui.window()
        .set_size(slint::LogicalSize::new(W as f32, H as f32));
    slint::platform::update_timers_and_animations();
    render_frame(&window)
}

fn at(pixels: &[slint::Rgb8Pixel], dx: u32, dy: u32) -> (i32, i32, i32) {
    let p = pixels[((MARK.1 + dy) * W + MARK.0 + dx) as usize];
    (p.r as i32, p.g as i32, p.b as i32)
}

fn luma((r, g, b): (i32, i32, i32)) -> f32 {
    0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32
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

#[test]
fn brand_row_tile_follows_theme_and_rabbit_keeps_its_colours() {
    let dark = render(true, 0);
    let light = render(false, 0);
    let glass = render(true, 1);
    save("brand-cinder-dark.png", &dark);
    save("brand-cinder-light.png", &light);
    save("brand-liquid-glass-dark.png", &glass);

    // Tile: the left edge, half-way down, clear of the 1px border and of
    // the rabbit's arm (which starts about 5px in).
    let tile = |p: &[slint::Rgb8Pixel]| at(p, 3, 14);
    assert!(
        luma(tile(&dark)) < 50.0,
        "Cinder dark tile is graphite: {:?}",
        tile(&dark)
    );
    assert!(
        luma(tile(&light)) > 200.0,
        "Cinder light tile is light: {:?}",
        tile(&light)
    );
    assert_ne!(tile(&glass), tile(&dark), "Liquid Glass draws its own tile");
    // Rabbit: the cream body above the tail, the same warm colour on every
    // tile. The art is drawn at 86% and centred, so (16, 12) in the art
    // lands at about (16, 13) on the 28px mark.
    for (name, p) in [("dark", &dark), ("light", &light), ("glass", &glass)] {
        let (r, g, b) = at(p, 16, 13);
        assert!(
            r > 200 && r - b > 60,
            "rabbit body on {name} keeps its cream: {:?}",
            (r, g, b)
        );
    }
}
