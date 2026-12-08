//! Terminology v3 GROW renders: the U1 header surfaces at 460px width in
//! English and Vietnamese, via the software-renderer test platform. The
//! Settings content pane is 460px wide (664px AppWindow, including sidebar).
//! PNG evidence lands under UDM_GROW_RENDER_DIR when that env var is set.
//! Surfaces: main (GENERAL sidebar caption), Add (CONNECTIONS), Settings
//! (CATEGORIES + the settings section titles), About (WHERE YOUR DATA
//! LIVES, PROJECT), Batch window (URL PATTERN). "APPEARANCE & LANGUAGE"
//! has an i18n entry but no live UI surface in this tree - recorded as a
//! finding for the U6 reconciliation, not rendered.
use crate::{AppWindow, BatchWindow};
use slint::ComponentHandle;

fn render_frame(
    window: &slint::platform::software_renderer::MinimalSoftwareWindow,
    width: u32,
    height: u32,
) -> Vec<slint::Rgb8Pixel> {
    window.set_size(slint::PhysicalSize::new(width, height));
    let mut pixels = vec![slint::Rgb8Pixel::default(); (width * height) as usize];
    for pass in 0..4 {
        window.request_redraw();
        assert!(window.draw_if_needed(|renderer| {
            renderer.render(&mut pixels, width as usize);
        }));
        if pass == 1 {
            crate::state::test_platform::settle_animations();
        }
    }
    pixels
}

fn save(
    dir: &std::path::Path,
    name: &str,
    pixels: &[slint::Rgb8Pixel],
    width: u32,
    height: u32,
) {
    std::fs::create_dir_all(dir).unwrap();
    let bytes: Vec<_> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
    image::save_buffer(
        dir.join(name),
        &bytes,
        width,
        height,
        image::ColorType::Rgb8,
    )
    .unwrap();
}

#[test]
#[ignore = "evidence generator: run explicitly with UDM_GROW_RENDER_DIR set"]
fn grow_renders_460px() {
    crate::state::test_platform::install();
    let out = std::env::var_os("UDM_GROW_RENDER_DIR").map(std::path::PathBuf::from);
    // (view index, surface name, AppWindow width, frame height)
    // Settings uses a 460px content pane beside the ~204px sidebar.
    let surfaces: [(i32, &str, u32, u32); 4] = [
        (0, "main", 460, 1200),
        (1, "add", 460, 1000),
        (2, "settings", 664, 2400),
        (3, "about", 460, 1200),
    ];
    let mut en_settings: Vec<slint::Rgb8Pixel> = Vec::new();
    let mut vi_settings: Vec<slint::Rgb8Pixel> = Vec::new();
    // Fresh AppWindow per language: sub-view bindings evaluate I18n.tr at
    // creation, so the language is set before any view is first shown.
    for language in [0i32, 1i32] {
        let ui = AppWindow::new().unwrap();
        ui.global::<crate::I18n>().on_translate(|key, language| {
            if language == 1 {
                crate::i18n::vi(key.as_str()).into()
            } else {
                key
            }
        });
        ui.set_language_index(language);
        // Lang.english (the vendor kit switch I18n.tr reads) is only set
        // inside apply-appearance; without this call both frames render
        // Vietnamese (the kit default).
        ui.invoke_apply_native_theme();
        ui.show().unwrap();
        let window = crate::state::test_platform::latest_window();
        for (view, name, width, height) in surfaces {
            ui.set_view(view);
            slint::platform::update_timers_and_animations();
            let pixels = render_frame(&window, width, height);
            assert!(
                pixels.iter().filter(|p| p.b > 60).count() > 1000,
                "{name} frame looks blank"
            );
            if let Some(dir) = &out {
                let surface_name = if name == "settings" {
                    "settings-pane460"
                } else {
                    name
                };
                save(
                    dir,
                    &format!(
                        "grow-{surface_name}-{}-460.png",
                        if language == 1 { "vi" } else { "en" }
                    ),
                    &pixels,
                    width,
                    height,
                );
            }
            if name == "settings" {
                if language == 1 {
                    vi_settings = pixels;
                } else {
                    en_settings = pixels;
                }
            }
        }
        drop(ui);
    }
    let differing = en_settings
        .iter()
        .zip(vi_settings.iter())
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        differing > 1000,
        "settings frame must differ between English and Vietnamese ({differing} px)"
    );

    // Batch window carries the URL PATTERN header.
    let batch = BatchWindow::new().unwrap();
    batch.global::<crate::I18n>().on_translate(|key, language| {
        if language == 1 {
            crate::i18n::vi(key.as_str()).into()
        } else {
            key
        }
    });
    batch.show().unwrap();
    let bwindow = crate::state::test_platform::latest_window();
    for language in [0i32, 1i32] {
        batch.set_language_index(language);
        batch.invoke_apply_appearance();
        slint::platform::update_timers_and_animations();
        let pixels = render_frame(&bwindow, 460, 640);
        assert!(
            pixels.iter().filter(|p| p.b > 60).count() > 1000,
            "batch frame looks blank"
        );
        if let Some(dir) = &out {
            save(
                dir,
                &format!(
                    "grow-batch-{}-460.png",
                    if language == 1 { "vi" } else { "en" }
                ),
                &pixels,
                460,
                640,
            );
        }
    }
}
