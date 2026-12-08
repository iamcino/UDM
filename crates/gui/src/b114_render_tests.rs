//! B11.4 acceptance renders for the integration dialog: default 560px
//! and 460px GROW widths, dark and light themes, English and
//! Vietnamese, plus the expired state in Vietnamese (the state whose
//! banner string was re-keyed to the terminology standard in this
//! package). PNG evidence lands under UDM_B114_RENDER_DIR when set.
use crate::IntegrationWindow;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::rc::Rc;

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

fn labels(items: &[&str]) -> ModelRc<SharedString> {
    ModelRc::new(Rc::new(VecModel::from(
        items.iter().map(|s| SharedString::from(*s)).collect::<Vec<_>>(),
    )))
}

fn build_window(language: i32, theme: i32, expired: bool) -> IntegrationWindow {
    let ui = IntegrationWindow::new().unwrap();
    ui.global::<crate::I18n>().on_translate(|key, language| {
        if language == 1 {
            crate::i18n::vi(key.as_str()).into()
        } else {
            key
        }
    });
    ui.set_language_index(language);
    ui.set_theme_index(theme);
    ui.invoke_apply_appearance();
    ui.set_url_text("https://example.com/files/udm-manual.pdf".into());
    ui.set_countdown_text("Time left 0:47".into());
    ui.set_countdown_low(true);
    ui.set_size_text("24.6 MB".into());
    ui.set_size_state(2);
    ui.set_use_category(true);
    ui.set_category_labels(labels(&["Documents", "Programs", "Videos"]));
    ui.set_category_index(0);
    ui.set_category_inferred(true);
    ui.set_dir_text("C:\\Users\\Cino\\Downloads\\Documents".into());
    ui.set_recent_labels(labels(&["C:\\Users\\Cino\\Downloads"]));
    ui.set_filename_text("udm-manual.pdf".into());
    ui.set_preview_text("C:\\Users\\Cino\\Downloads\\Documents\\udm-manual.pdf".into());
    ui.set_expired(expired);
    ui.show().unwrap();
    ui
}

#[test]
#[ignore = "evidence generator: run explicitly with UDM_B114_RENDER_DIR set"]
fn b114_dialog_renders() {
    crate::state::test_platform::install();
    crate::state::test_platform::set_event_loop_proxy(true);
    let out = std::env::var_os("UDM_B114_RENDER_DIR").map(std::path::PathBuf::from);
    for language in [0i32, 1i32] {
        let lang = if language == 1 { "vi" } else { "en" };
        for theme in [0i32, 1i32] {
            let th = if theme == 0 { "dark" } else { "light" };
            let ui = build_window(language, theme, false);
            let window = crate::state::test_platform::latest_window();
            for (width, height) in [(560u32, 460u32), (460u32, 460u32)] {
                slint::platform::update_timers_and_animations();
                let pixels = render_frame(&window, width, height);
                assert!(
                    pixels.iter().filter(|p| p.b > 60).count() > 1000,
                    "dialog frame at {width}px ({lang}/{th}) looks blank"
                );
                if let Some(dir) = &out {
                    save(
                        dir,
                        &format!("b114-dialog-{lang}-{th}-{width}.png"),
                        &pixels,
                        width,
                        height,
                    );
                }
            }
            drop(ui);
        }
    }
    // Expired state, Vietnamese, both widths: the re-keyed banner
    // must render (and fit) in the language it was broken in.
    for theme in [0i32, 1i32] {
        let th = if theme == 0 { "dark" } else { "light" };
        let ui = build_window(1, theme, true);
        let window = crate::state::test_platform::latest_window();
        for (width, height) in [(560u32, 460u32), (460u32, 460u32)] {
            slint::platform::update_timers_and_animations();
            let pixels = render_frame(&window, width, height);
            assert!(
                pixels.iter().filter(|p| p.b > 60).count() > 1000,
                "expired frame at {width}px (vi/{th}) looks blank"
            );
            if let Some(dir) = &out {
                save(
                    dir,
                    &format!("b114-expired-vi-{th}-{width}.png"),
                    &pixels,
                    width,
                    height,
                );
            }
        }
        drop(ui);
    }
}
