//! DLG1 section 2 dialog tests: integration footer/header, title-bar
//! icons, Detail fitted labels and spread footer. Pixel legs use the
//! headless software renderer; source legs pin the no-clip mechanism.
use crate::{DetailWindow, IntegrationWindow, QuickAddWindow};
use slint::platform::software_renderer::MinimalSoftwareWindow;
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, ModelRc, Rgb8Pixel, SharedString, VecModel};
use std::cell::RefCell;
use std::rc::Rc;

fn install() {
    crate::state::test_platform::install();
    crate::state::test_platform::set_event_loop_proxy(true);
}

fn render_frame(
    window: &Rc<MinimalSoftwareWindow>,
    width: u32,
    height: u32,
) -> Vec<Rgb8Pixel> {
    window.set_size(slint::PhysicalSize::new(width, height));
    let mut pixels = vec![Rgb8Pixel::default(); (width * height) as usize];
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
    pixels: &[Rgb8Pixel],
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


fn key(window: &slint::Window, text: SharedString) {
    window.dispatch_event(WindowEvent::KeyPressed {
        text: text.clone(),
    });
    window.dispatch_event(WindowEvent::KeyReleased { text });
    slint::platform::update_timers_and_animations();
}

fn click(window: &slint::Window, pos: slint::LogicalPosition) {
    window.dispatch_event(WindowEvent::PointerMoved { position: pos });
    window.dispatch_event(WindowEvent::PointerPressed {
        position: pos,
        button: PointerEventButton::Left,
    });
    window.dispatch_event(WindowEvent::PointerReleased {
        position: pos,
        button: PointerEventButton::Left,
    });
    slint::platform::update_timers_and_animations();
}

fn channel_delta(a: Rgb8Pixel, b: Rgb8Pixel) -> u8 {
    (a.r as i16 - b.r as i16)
        .abs()
        .max((a.g as i16 - b.g as i16).abs())
        .max((a.b as i16 - b.b as i16).abs()) as u8
}

fn pixel(pixels: &[Rgb8Pixel], width: u32, x: u32, y: u32) -> Rgb8Pixel {
    pixels[(y * width + x) as usize]
}

fn build_integration(language: i32, theme: i32, expired: bool, countdown_low: bool) -> IntegrationWindow {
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
    ui.set_countdown_low(countdown_low);
    ui.set_size_text("24.6 MB".into());
    ui.set_size_state(2);
    ui.set_category_labels(labels(&["Documents", "Programs", "Videos"]));
    ui.set_category_index(0);
    ui.set_dir_text("C:\\Users\\Cino\\Downloads".into());
    ui.set_recent_labels(labels(&["C:\\Users\\Cino\\Downloads", "D:\\Phim"]));
    ui.set_recent_names(labels(&["Downloads", "Phim"]));
    ui.set_filename_text("udm-manual.pdf".into());
    ui.set_preview_text("C:\\Users\\Cino\\Downloads\\udm-manual.pdf".into());
    ui.set_expired(expired);
    ui.show().unwrap();
    ui
}

fn build_quickadd(language: i32, theme: i32) -> QuickAddWindow {
    let ui = QuickAddWindow::new().unwrap();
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
    ui.set_filename_text("udm-manual.pdf".into());
    ui.set_dir_text("C:\\Users\\Cino\\Downloads".into());
    ui.set_category_labels(labels(&["Documents", "Programs", "Videos"]));
    ui.set_category_index(0);
    ui.show().unwrap();
    ui
}

/// Every window but the main one, in every theme at 200%, not a check: env
/// UDM_THEME_RENDER_DIR.
#[test]
fn window_themes_render_dump() {
    let Some(dir) = std::env::var_os("UDM_THEME_RENDER_DIR").map(std::path::PathBuf::from) else {
        return;
    };
    install();
    let only = std::env::var("UDM_THEME_RENDER_ONLY").ok();
    for family in 0..usagi::config::THEME_NAMES.len() as i32 {
        if only.as_ref().is_some_and(|n| *n != family.to_string()) {
            continue;
        }
        for theme in [0, 1] {
            let mode = if theme == 1 { "sang" } else { "toi" };
            // Classic as it starts: aqua.
            let accent = if family == 7 { 5 } else { 0 };
            macro_rules! shoot {
                ($ui:ident, $name:literal, $wear:ident, $width:expr, $height:expr) => {{
                    $ui.set_theme_family(family);
                    $ui.$wear();
                    if family == 0 {
                        burn(&$ui.global());
                    }
                    crate::glyphs::dress(&$ui.global(), &$ui.global(), &$ui.global(), &$ui.global());
                    let window = crate::state::test_platform::latest_window();
                    window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: 2.0 });
                    let (width, height) = (2 * $width as u32, 2 * $height as u32);
                    let pixels = render_frame(&window, width, height);
                    save(&dir, &format!("{family}-{mode}-{}.png", $name), &pixels, width, height);
                    window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: 1.0 });
                    $ui.hide().unwrap();
                }};
            }
            let iso = "ubuntu-26.04-desktop-amd64.iso";
            let url = "https://releases.ubuntu.com/26.04/ubuntu-26.04-desktop-amd64.iso";

            let ui = build_detail(1, theme);
            crate::land::wire_pictures(&ui.global());
            ui.set_status_text("Đang tải".into());
            let parts = [(250, 250), (250, 210), (250, 120), (250, 180), (250, 20), (250, 90), (250, 0), (250, 140)];
            ui.set_parts(crate::land::parts_text(&parts).as_str().into());
            ui.set_accent_index(accent);
            shoot!(ui, "chi-tiet", invoke_apply_appearance, 560, ui.get_fit_height().round());

            let ui = build_detail(1, theme);
            crate::land::wire_pictures(&ui.global());
            ui.set_status_text("Đã xong".into());
            ui.set_tone(2);
            ui.set_downloaded_text("24,6 MiB".into());
            ui.set_size_text("24,6 MiB".into());
            ui.set_average_text("6,75 MiB/s".into());
            ui.set_took_text("0:04".into());
            ui.set_eta_text("".into());
            ui.set_percent_text("100%".into());
            ui.set_percent_value(1.0);
            ui.set_can_pause(false);
            ui.set_can_resume(false);
            ui.set_can_cancel(false);
            ui.set_can_open_file(true);
            ui.set_done(true);
            ui.set_accent_index(accent);
            shoot!(ui, "chi-tiet-xong", invoke_apply_appearance, 560, ui.get_fit_height().round());

            let ui = build_quickadd(1, theme);
            ui.set_url_text(url.into());
            ui.set_filename_text(iso.into());
            ui.set_category_labels(labels(&["Tự động (theo loại)", "Đĩa ảnh"]));
            ui.set_category_ids(labels(&["", "disk-images"]));
            ui.set_category_index(1);
            ui.set_host_text("releases.ubuntu.com".into());
            ui.set_file_kind("disk-images".into());
            ui.set_preview_resolved(true);
            ui.set_preview_size_text("6,20 GiB".into());
            ui.set_preview_resumable(true);
            ui.set_accent_index(accent);
            shoot!(ui, "them", invoke_apply_appearance, 560, 584);

            let ui = build_integration(1, theme, false, false);
            ui.set_url_text(url.into());
            ui.set_filename_text(iso.into());
            ui.set_countdown_text("Còn 0:47".into());
            ui.set_size_text("6,20 GiB".into());
            ui.set_category_labels(labels(&["Đĩa ảnh"]));
            ui.set_accent_index(accent);
            shoot!(ui, "trinh-duyet", invoke_apply_appearance, 560, 504);

            let ui = crate::DropTargetWindow::new().unwrap();
            vietnamese(&ui.global());
            ui.set_language_index(1);
            ui.set_theme_index(theme);
            ui.show().unwrap();
            ui.set_accent_index(accent);
            shoot!(ui, "tha", invoke_apply_appearance, 560, 400);

            let ui = crate::BatchWindow::new().unwrap();
            vietnamese(&ui.global());
            ui.set_language_index(1);
            ui.set_theme_index(theme);
            ui.set_pattern_text("https://example.com/anh-*.jpg".into());
            ui.set_from_text("1".into());
            ui.set_to_text("50".into());
            ui.set_total(50);
            ui.set_can_submit(true);
            ui.show().unwrap();
            ui.set_accent_index(accent);
            shoot!(ui, "hang-loat", invoke_apply_appearance, 680, 660);

            let ui = crate::PopupWindow::new().unwrap();
            vietnamese(&ui.global());
            ui.global::<crate::I18n>().set_language(1);
            crate::land::wire_pictures(&ui.global());
            ui.set_theme_dark(theme == 0);
            let row = |id: f32, name: &str, glyph: &str, percent: f32| crate::TaskRow {
                id,
                name: name.into(),
                state: "downloading".into(),
                state_label: "Đang tải".into(),
                percent,
                speed_text: "6,2 MiB/s".into(),
                eta_text: "còn 2:11".into(),
                glyph: glyph.into(),
                can_pause: true,
                ..Default::default()
            };
            ui.set_rows(slint::ModelRc::new(slint::VecModel::from(vec![
                row(1.0, iso, "ISO", 0.62),
                row(2.0, "field-recording.flac", "AUD", 0.31),
                row(3.0, "handbook-2027.pdf", "PDF", 0.8),
            ])));
            ui.set_total_text("3 đang tải · 18,6 MiB/s".into());
            ui.set_can_pause_all(true);
            ui.set_available_width(460.0);
            ui.set_available_height(800.0);
            ui.show().unwrap();
            // The tray window takes the accent of the main one.
            if family == 7 {
                let aqua = slint::Color::from_rgb_u8(0x85, 0xce, 0xd1);
                ui.global::<crate::Theme>().set_accent(aqua);
            }
            shoot!(ui, "khay", invoke_apply_theme, 460, 320);
        }
    }
}

/// The accent of a new installation.
fn burn(theme: &crate::Theme<'_>) {
    theme.set_accent(slint::Color::from_rgb_u8(0xae, 0x4c, 0));
}

fn vietnamese(i18n: &crate::I18n<'_>) {
    i18n.on_translate(|key, _| crate::i18n::vi(key.as_str()).into());
}

fn build_detail(language: i32, theme: i32) -> DetailWindow {
    let ui = DetailWindow::new().unwrap();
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
    ui.set_filename_text("udm-manual.pdf".into());
    ui.set_url_text("https://example.com/files/udm-manual.pdf".into());
    ui.set_status_text("Downloading".into());
    ui.set_size_text("24.6 MB".into());
    ui.set_downloaded_text("12.3 MB".into());
    ui.set_percent_text("50%".into());
    ui.set_percent_value(0.5);
    ui.set_speed_text("1.2 MB/s".into());
    ui.set_eta_text("0:10".into());
    ui.set_resume_text("Yes".into());
    ui.set_resume_help("Resume is supported by the server.".into());
    ui.set_destination_text("C:\\Users\\Cino\\Downloads".into());
    ui.set_category_text("Documents".into());
    ui.set_can_pause(true);
    ui.set_can_resume(true);
    ui.set_can_cancel(true);
    ui.set_can_open_folder(true);
    ui.set_can_open_udm(true);
    ui.set_kind_id("documents".into());
    ui.set_tone(1);
    ui.set_resumable(true);
    ui.set_connections_text("8".into());
    ui.set_transport_text("HTTP/3 (QUIC)".into());
    ui.set_started_text("2026-12-16 12:24".into());
    ui.set_average_text("1.0 MB/s".into());
    ui.show().unwrap();
    ui
}

#[test]
fn integration_header_is_only_cancel_sentence() {
    install();
    let ui = IntegrationWindow::new().unwrap();
    let keys = Rc::new(RefCell::new(Vec::<String>::new()));
    let recorded = keys.clone();
    ui.global::<crate::I18n>().on_translate(move |key, _language| {
        recorded.borrow_mut().push(key.to_string());
        key
    });
    ui.set_language_index(1);
    ui.invoke_apply_appearance();
    ui.set_language_index(0);
    ui.invoke_apply_appearance();
    ui.show().unwrap();
    let window = crate::state::test_platform::latest_window();
    let _ = render_frame(&window, 560, 504);
    let keys = keys.borrow();
    // The cancel sentence now rides on the Cancel button (description and
    // tooltip) instead of a visible header line.
    let source = include_str!("../ui/integration.slint");
    let cancel_at = source.find("label: I18n.tr(\"Cancel\");").expect("Cancel button");
    assert!(
        source[cancel_at..cancel_at + 400].contains("I18n.tr(\"Cancel discards this file.\")"),
        "Cancel button must carry the cancel-only sentence"
    );
    assert!(
        keys.iter().any(|k| k == "Via browser"),
        "missing Via browser key: {keys:?}"
    );
    assert!(
        !keys.iter().any(|k| k.contains("handed to UDM")),
        "old handed-to-UDM header key still rendered: {keys:?}"
    );
    assert!(
        !keys.iter().any(|k| k == "Let the browser download it"),
        "removed body browser action key still rendered: {keys:?}"
    );
}

#[test]
fn integration_footer_via_browser_left_actions_right() {
    install();
    let _ui = build_integration(0, 1, false, false);
    let window = crate::state::test_platform::latest_window();
    let (width, height) = (560u32, 504u32);
    // Redesign: Via browser is a quiet text action on the left; Cancel
    // and the primary Download trail on the right. No button stretches.
    let pixels = render_frame(&window, width, height);
    // Zone C is 64px tall. The top hairline is not part of the centering
    // box; the scan itself excludes the outer 4px noise margin.
    let scan_top = height - 64 + 4;
    let scan_bottom = height - 4;
    let content_top = height - 64 + 1;
    let content_bottom = height;
    let bg = pixel(&pixels, width, 2, (scan_top + scan_bottom) / 2);
    let mut left = None;
    let mut right = None;
    let mut y_sum = 0u64;
    let mut y_count = 0u64;
    for x in 0..width {
        let mut occupied = false;
        for y in scan_top..scan_bottom {
            if channel_delta(pixel(&pixels, width, x, y), bg) > 24 {
                occupied = true;
                y_sum += y as u64;
                y_count += 1;
            }
        }
        if occupied {
            if left.is_none() {
                left = Some(x);
            }
            right = Some(x);
        }
    }
    let (left, right) = (left.expect("footer group renders"), right.expect("footer group renders"));
    let left_margin = left;
    let right_margin = width - 1 - right;
    let asymmetry = (left_margin as i32 - right_margin as i32).abs();
    let measured_center = y_sum as f32 / y_count.max(1) as f32;
    let band_center = (content_top + content_bottom - 1) as f32 / 2.0;
    let vertical_delta = (measured_center - band_center).abs();
    let _ = asymmetry;
    assert!(
        (14..=30).contains(&left_margin) && (18..=22).contains(&right_margin) && vertical_delta <= 3.0,
        "footer layout failed: left_margin={left_margin}, right_margin={right_margin}, measured_center={measured_center:.2}, band_center={band_center:.2}, vertical_delta={vertical_delta:.2}, y_count={y_count}"
    );
}

#[test]
fn titlebar_icon_drawn_integration_and_quickadd() {
    install();
    for theme in [1, 0] {
        for is_integration in [true, false] {
            let (width, height) = if is_integration { (560u32, 504u32) } else { (560u32, 584u32) };
            if is_integration {
                let ui = build_integration(0, theme, false, false);
                crate::glyphs::dress(&ui.global(), &ui.global(), &ui.global(), &ui.global());
                let window = crate::state::test_platform::latest_window();
                let pixels = render_frame(&window, width, height);
                assert_title_icon(&pixels, width, "Integration", theme);
                ui.hide().unwrap();
            } else {
                let ui = build_quickadd(0, theme);
                crate::glyphs::dress(&ui.global(), &ui.global(), &ui.global(), &ui.global());
                let window = crate::state::test_platform::latest_window();
                let pixels = render_frame(&window, width, height);
                assert_title_icon(&pixels, width, "QuickAdd", theme);
                ui.hide().unwrap();
            }
        }
    }
}

fn assert_title_icon(pixels: &[Rgb8Pixel], width: u32, name: &str, theme: i32) {
    let bg = pixel(pixels, width, 40, 4);
    let corroborating_bg = pixel(pixels, width, width - 160, 4);
    assert!(
        channel_delta(bg, corroborating_bg) <= 8,
        "title-strip background sample x=40,y=4 is not empty for {name} theme={theme}: {bg:?} vs {corroborating_bg:?}"
    );
    let count = (8u32..28)
        .flat_map(|x| (8u32..24).map(move |y| (x, y)))
        .filter(|(x, y)| channel_delta(pixel(pixels, width, *x, *y), bg) > 24)
        .count();
    assert!(
        count >= 20,
        "{name} theme={theme} title-bar icon drew only {count} contrasting pixels"
    );
}

#[test]
fn detail_height_fits_its_content_at_every_text_size() {
    install();
    let mut fits = Vec::new();
    for scale in [1.0, 1.25, 1.5, 2.0] {
        for error in ["", "destination already exists: C:/Downloads/file.bin.udm.part"] {
            let ui = build_detail(1, 1);
            ui.global::<crate::Theme>().set_text_scale(scale);
            ui.set_error_text(error.into());
            let window = crate::state::test_platform::latest_window();
            let height = ui.get_fit_height().round() as u32;
            let pixels = render_frame(&window, 560, height);
            // The hairline above the buttons, seen in the left margin. Below
            // it: 14px, a button and 18px, unless content pushed them down.
            let ground = pixel(&pixels, 560, 3, height - 14);
            let line = (0..height - 14)
                .rev()
                .find(|y| channel_delta(pixel(&pixels, 560, 3, *y), ground) > 4)
                .expect("hairline");
            let grow = ui.global::<crate::Theme>().get_line_grow();
            let footer = (height - 1 - line) as f32;
            fits.push((scale, error.is_empty(), footer - (14.0 + 32.0 + grow + 18.0)));
            if let Some(dir) = std::env::var_os("UDM_SECTION2_RENDER_DIR") {
                let name = format!("detail-text-{scale}-{}.png", !error.is_empty());
                save(std::path::Path::new(&dir), &name, &pixels, 560, height);
            }
            ui.hide().unwrap();
        }
    }
    assert!(
        fits.iter().all(|(_, _, off)| off.abs() < 1.5),
        "buttons pushed out of place (text size, no error, by px): {fits:?}"
    );
}

#[test]
fn detail_long_link_and_path_keep_the_footer_in_place() {
    // A signed Discord link wrapped to six lines and pushed the buttons out
    // of the fixed-height window (owner report 2026-12-22).
    install();
    let (width, height) = (560u32, 476u32);
    let footer = |long: bool, error: &str| {
        let ui = build_detail(0, 1);
        let window = crate::state::test_platform::latest_window();
        if long {
            ui.set_url_text(
                format!(
                    "https://cdn.example.com/attachments/1000000000000000001/1000000000000000002/report.pdf?ex=00000001&is=00000002&hm={}&",
                    "0123456789abcdef".repeat(4)
                )
                .into(),
            );
            ui.set_destination_text(
                format!("C:\\Users\\Cino\\Downloads\\{}report.pdf", "long-folder-name\\".repeat(8)).into(),
            );
        }
        ui.set_error_text(error.into());
        let pixels = render_frame(&window, width, height);
        if let Some(dir) = std::env::var_os("UDM_SECTION2_RENDER_DIR") {
            let name = format!("detail-link-{long}-error-{}.png", !error.is_empty());
            save(std::path::Path::new(&dir), &name, &pixels, width, height);
        }
        ui.hide().unwrap();
        // The hairline above the buttons and everything under it.
        pixels[(width * (height - 66)) as usize..].to_vec()
    };
    let expected = footer(false, "");
    assert!(footer(true, "") == expected, "a long link moved the footer");
    let error = "destination already exists: C:/Users/Cino/Downloads/a-very-long-path-component/failed-download.bin.udm.part";
    assert!(
        footer(true, error) == expected,
        "a long link under an error moved the footer"
    );
}

#[test]
fn detail_footer_spreads_full_content_width() {
    install();
    let ui = build_detail(0, 1);
    let window = crate::state::test_platform::latest_window();
    let (width, height) = (560u32, 476u32);
    // Pause is the fifth Detail tab stop: two card-row copy buttons,
    // then Cancel download, Open Folder and the Pause/Resume toggle.
    let _initial_layout = render_frame(&window, width, height);
    click(ui.window(), slint::LogicalPosition::new(6.0, 200.0));
    for _ in 0..5 {
        key(ui.window(), Key::Tab.into());
    }
    let pixels = render_frame(&window, width, height);
    // Footer: 20px side padding, 18px bottom padding, 32px buttons.
    let (content_left, content_right) = (20u32, 20u32);
    let band_top = height - 18 - 32;
    let band_bottom = height - 18;
    let bg = pixel(&pixels, width, 6, height - 6);
    let mut left = None;
    let mut right = None;
    for x in 0..width {
        let occupied = (band_top..band_bottom)
            .any(|y| channel_delta(pixel(&pixels, width, x, y), bg) > 24);
        if occupied {
            if left.is_none() {
                left = Some(x);
            }
            right = Some(x);
        }
    }
    let (left, right) = (left.expect("detail footer renders"), right.expect("detail footer renders"));
    // Cancel download is a text button: its first ink is the glyph after
    // the button's own 11px inset.
    assert!(
        left <= content_left + 12,
        "spread footer must reach content left: left={left}, content_left={content_left}"
    );
    assert!(
        right >= width - content_right - 6,
        "spread footer must reach content right: right={right}, limit={}",
        width - content_right - 6
    );
}

#[test]
fn finished_detail_opens_the_folder_and_the_file() {
    install();
    let ui = build_detail(1, 0);
    ui.set_can_pause(false);
    ui.set_can_resume(false);
    ui.set_can_cancel(false);
    ui.set_can_open_file(true);
    ui.set_done(true);
    let window = crate::state::test_platform::latest_window();
    let opened = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let log = opened.clone();
    ui.on_open_folder(move || log.borrow_mut().push("folder"));
    let log = opened.clone();
    ui.on_open_file(move || log.borrow_mut().push("file"));
    let _initial_layout = render_frame(&window, 560, 476);
    click(ui.window(), slint::LogicalPosition::new(6.0, 200.0));
    // After the two copy buttons: there is no Cancel download to stop at.
    for _ in 0..3 {
        key(ui.window(), Key::Tab.into());
    }
    key(ui.window(), " ".into());
    key(ui.window(), Key::Tab.into());
    key(ui.window(), " ".into());
    assert_eq!(*opened.borrow(), ["folder", "file"]);
}

#[test]
fn detail_labels_fitted_and_never_clip() {
    // Canvas card rows: one fixed 110px label column shared by every row,
    // so values line up; the value elides and keeps a full-text Tooltip.
    let detail = include_str!("../ui/detail.slint");
    let start = detail.find("component CardRow").expect("CardRow");
    let end = detail[start..].find("export component DetailWindow").map(|n| start + n).expect("CardRow end");
    let row = &detail[start..end];
    assert!(row.contains("width: 110px;"), "CardRow label column must be 110px");
    assert!(row.contains("overflow: elide;"), "CardRow value must elide");
    assert!(
        row.contains("Tooltip { text: @markdown(\"\\{root.value}\"); }"),
        "CardRow value must disclose the full text"
    );
    assert_eq!(detail.matches("CardRow {").count(), 4, "four info rows");
}

#[test]
fn compact_enlarged_copy_icons() {
    let integration = include_str!("../ui/integration.slint");
    for icon in ["icon: Glyphs.link;"] {
        let icon_at = integration.find(icon).unwrap_or_else(|| panic!("{icon} missing"));
        let button_at = integration[..icon_at]
            .rfind("ActionButton {")
            .unwrap_or_else(|| panic!("ActionButton before {icon} missing"));
        let chunk = &integration[button_at..icon_at + icon.len()];
        assert!(chunk.contains("compact: true;"), "{icon} button is not compact");
        assert!(chunk.contains("icon-size: 18px;"), "{icon} button is not enlarged");
    }
    let detail = include_str!("../ui/detail.slint");
    // Canvas card rows: compact copy button with a 16px glyph.
    let copy_icon = detail.find("icon: Glyphs.copy;").expect("CardRow copy icon");
    let button_at = detail[..copy_icon].rfind("ActionButton {").expect("CardRow copy button");
    let chunk = &detail[button_at..copy_icon];
    assert!(chunk.contains("compact: true;"), "CardRow copy button is not compact");
    assert!(chunk.contains("icon-size: 16px;"), "CardRow copy button glyph is not 16px");
    let widgets = include_str!("../ui/widgets.slint");
    assert!(
        widgets.contains("width: root.icon-size; height: root.icon-size;"),
        "ActionButton Icon must consume root.icon-size"
    );
}

#[test]
fn open_udm_button_shows_text() {
    let lf = include_str!("../ui/detail.slint").replace("\r\n", "\n");
    assert_open_udm_button_text(&lf);
    // Exercise Windows line endings even when .gitattributes forces LF.
    assert_open_udm_button_text(&lf.replace("\n", "\r\n"));
}

fn assert_open_udm_button_text(detail: &str) {
    let detail = detail.replace("\r\n", "\n");
    let start = detail.find("component OpenUdmButton").expect("OpenUdmButton");
    let end = detail[start..].find("\n}\n\n// Canvas card row").map(|n| start + n).expect("OpenUdmButton end");
    let component = &detail[start..end];
    assert!(
        component.contains("Text {") && component.contains("text: root.description;"),
        "OpenUdmButton must visibly render its description text"
    );
}

/// The straight upright edges in a region: columns where most pixels differ
/// from the ones two to the left. Text is too broken up to pass as one.
fn upright_edges(pixels: &[Rgb8Pixel], width: u32, x: (u32, u32), y: (u32, u32)) -> Vec<u32> {
    (x.0..x.1)
        .filter(|&x| {
            let differ = (y.0..y.1).filter(|&y| {
                channel_delta(pixel(pixels, width, x, y), pixel(pixels, width, x - 2, y)) >= 4
            });
            differ.count() * 4 >= (y.1 - y.0) as usize * 3
        })
        .collect()
}

#[test]
fn browse_is_a_visible_button() {
    install();
    let ui = build_integration(0, 1, false, false);
    let window = crate::state::test_platform::latest_window();
    let (width, height) = (560u32, 504u32);
    let pixels = render_frame(&window, width, height);
    let edges = upright_edges(&pixels, width, (width - 100, width - 8), (178, 200));
    let wide = edges.last().zip(edges.first()).map_or(0, |(b, a)| b - a);
    assert!(wide >= 40, "Integration Browse has no sides of its own: {edges:?}");
    ui.hide().unwrap();

    let ui = build_quickadd(0, 1);
    let window = crate::state::test_platform::latest_window();
    let (width, height) = (560u32, 584u32);
    let pixels = render_frame(&window, width, height);
    let edges = upright_edges(&pixels, width, (width - 100, width - 8), (200, 222));
    let wide = edges.last().zip(edges.first()).map_or(0, |(b, a)| b - a);
    assert!(wide >= 40, "QuickAdd Browse has no sides of its own: {edges:?}");
    ui.hide().unwrap();
}

#[test]
fn section2_render_dump() {
    let Some(dir) = std::env::var_os("UDM_SECTION2_RENDER_DIR").map(std::path::PathBuf::from) else {
        return;
    };
    install();
    for language in [0, 1] {
        let lang = if language == 1 { "vi" } else { "en" };
        for theme in [1, 0] {
            let th = if theme == 1 { "light" } else { "dark" };
            let ui = build_integration(language, theme, false, true);
            let window = crate::state::test_platform::latest_window();
            let pixels = render_frame(&window, 560, 504);
            save(&dir, &format!("integration-{lang}-{th}.png"), &pixels, 560, 504);
            ui.hide().unwrap();

            let ui = build_detail(language, theme);
            let window = crate::state::test_platform::latest_window();
            let pixels = render_frame(&window, 560, 476);
            save(&dir, &format!("detail-{lang}-{th}.png"), &pixels, 560, 476);
            ui.hide().unwrap();
        }
    }
    for theme in [1, 0] {
        let th = if theme == 1 { "light" } else { "dark" };
        let ui = build_quickadd(0, theme);
        let window = crate::state::test_platform::latest_window();
        let pixels = render_frame(&window, 560, 584);
        save(&dir, &format!("quickadd-en-{th}.png"), &pixels, 560, 584);
        ui.hide().unwrap();
    }
}

// Probe the live TouchArea through its callback. The icon pixels alone
// cannot distinguish a compact button from a stretched transparent one.
#[test]
fn handoff_geometry_copy() {
    install();
    let ui = build_integration(0, 1, false, false);
    ui.set_url_text("https://example.com/file.zip".into());
    let window = crate::state::test_platform::latest_window();
    render_frame(&window, 560, 504);
    let copied = Rc::new(std::cell::Cell::new(false));
    let flag = copied.clone();
    ui.on_copy_url(move || flag.set(true));
    let hits = |x: u32, y: u32| {
        click(
            ui.window(),
            slint::LogicalPosition::new(x as f32 + 0.5, y as f32 + 0.5),
        );
        copied.replace(false)
    };
    // Search the file card below the header, then sweep through the hit.
    let (x, y) = (66..160)
        .step_by(8)
        .find_map(|y| {
            (340..550)
                .rev()
                .step_by(8)
                .find(|&x| hits(x, y))
                .map(|x| (x, y))
        })
        .expect("Copy URL must be reachable");
    let xs: Vec<_> = (0..560).filter(|&i| hits(i, y)).collect();
    let height = (50..180).filter(|&i| hits(x, i)).count();
    ui.hide().unwrap();
    eprintln!(
        "Add Download copy x={:?}..={:?}, {}x{height}",
        xs.first(),
        xs.last(),
        xs.len()
    );
    assert_eq!(xs.last().unwrap() - xs[0] + 1, xs.len() as u32);
    assert!((28..=31).contains(&xs.len()) && height >= 28);
}

#[test]
fn handoff_geometry_labels() {
    install();
    for language in [0, 1] {
        for theme in [0, 1] {
            let (width, height) = (560u32, 476u32);
            let ui = build_detail(language, theme);
            let window = crate::state::test_platform::latest_window();
            // Subtract otherwise identical frames to locate the first ink
            // of each card-row value independently of its font and color.
            let values = |s: &str| {
                ui.set_category_text(s.into());
                ui.set_url_text(s.into());
                ui.set_destination_text(s.into());
                ui.set_started_text(s.into());
                render_frame(&window, width, height)
            };
            let blank = values("");
            let marked = values("MMM");
            ui.hide().unwrap();
            let (left, right) = (20u32, width - 20);
            let mut rows = Vec::new();
            for y in 60..height - 64 {
                if let Some(x) = (left..right).find(|&x| {
                    channel_delta(pixel(&blank, width, x, y), pixel(&marked, width, x, y)) > 24
                }) {
                    rows.push((x, y));
                }
            }
            let mut spans = Vec::new();
            let mut starts = Vec::new();
            for band in rows.chunk_by(|a, b| b.1 <= a.1 + 2) {
                let start = band.iter().map(|p| p.0).min().unwrap();
                let ink: Vec<_> = (left..start)
                    .filter(|&x| {
                        band.iter().any(|&(_, y)| {
                            channel_delta(pixel(&blank, width, x, y), pixel(&blank, width, start, y))
                                > 24
                        })
                    })
                    .collect();
                assert!(!ink.is_empty(), "missing label before {start} at {band:?}");
                assert!(start - ink.last().unwrap() >= 6, "label crowds value at {start}");
                spans.push(start - ink[0]);
                starts.push(start);
            }
            eprintln!("Detail language={language} theme={theme} spans={spans:?} starts={starts:?}");
            assert_eq!(spans.len(), 4, "four card rows");
            assert!(
                starts.windows(2).all(|w| w[0].abs_diff(w[1]) <= 1),
                "card-row values share one column: {starts:?}"
            );
            assert!(spans.iter().all(|&span| span <= 160));
        }
    }
}

/// Canvas check render of the quick-add dialog in Vietnamese, with a
/// resolved metadata read (UDM_QUICKADD_RENDER_DIR, dark and light, and
/// a second pair with Advanced open).
#[test]
fn quickadd_canvas_render_dump() {
    let Some(dir) = std::env::var_os("UDM_QUICKADD_RENDER_DIR").map(std::path::PathBuf::from) else {
        return;
    };
    install();
    for open in [false, true] {
        for theme in [0, 1] {
            let th = if theme == 1 { "sang" } else { "toi" };
            let ui = build_quickadd(1, theme);
            ui.set_url_text("https://releases.ubuntu.com/26.04/ubuntu-26.04-desktop-amd64.iso".into());
            ui.set_filename_text("ubuntu-26.04-desktop-amd64.iso".into());
            ui.set_dir_text("C:\\Users\\Cino\\Downloads\\Đĩa ảnh".into());
            ui.set_category_labels(labels(&["Tự động (theo loại)", "Đĩa ảnh", "Tệp nén", "Chương trình"]));
            ui.set_category_ids(labels(&["", "disk-images", "archives", "programs"]));
            ui.set_category_index(1);
            ui.set_host_text("releases.ubuntu.com".into());
            ui.set_file_kind("disk-images".into());
            ui.set_preview_resolved(true);
            ui.set_preview_size_text("5,80 GiB".into());
            ui.set_preview_resumable(true);
            ui.set_remember_dir(true);
            ui.set_segments_text("8".into());
            ui.set_transport_labels(labels(&["Tự động - HTTP/3 khi có", "Ưu tiên HTTP/3"]));
            ui.set_transport_index(0);
            ui.set_advanced_open(open);
            let window = crate::state::test_platform::latest_window();
            let pixels = render_frame(&window, 560, 584);
            let suffix = if open { "-nang-cao" } else { "" };
            save(&dir, &format!("them-luot-tai{suffix}-{th}.png"), &pixels, 560, 584);
            ui.hide().unwrap();
        }
    }
}

/// The Add download dialog and Download details at 200%, not a check (the
/// rest is `mainwin_redesign_tests::landing_pictures`).
#[test]
fn landing_dialog_pictures() {
    let Some(dir) = std::env::var_os("UDM_LANDING_RENDER_DIR").map(std::path::PathBuf::from) else {
        return;
    };
    install();
    for (language, l) in [(0, "en"), (1, "vi")] {
        let vi = language == 1;
        for (theme, t) in [(0, "dark"), (1, "light")] {
            let ui = build_quickadd(language, theme);
            ui.set_url_text("https://releases.ubuntu.com/26.04/ubuntu-26.04-desktop-amd64.iso".into());
            ui.set_filename_text("ubuntu-26.04-desktop-amd64.iso".into());
            ui.set_dir_text(if vi { "D:\\Tải xuống\\Đĩa ảnh" } else { "D:\\Downloads\\Disk images" }.into());
            ui.set_category_labels(labels(if vi {
                &["Tự động (theo loại)", "Đĩa ảnh", "Tệp nén", "Chương trình"]
            } else {
                &["Auto (by type)", "Disk images", "Archives", "Programs"]
            }));
            ui.set_category_ids(labels(&["", "disk-images", "archives", "programs"]));
            ui.set_category_index(1);
            ui.set_host_text("releases.ubuntu.com".into());
            ui.set_file_kind("disk-images".into());
            ui.set_preview_resolved(true);
            ui.set_preview_size_text(if vi { "6,20 GiB" } else { "6.20 GiB" }.into());
            ui.set_preview_resumable(true);
            ui.set_remember_dir(true);
            ui.set_segments_text("8".into());
            ui.set_transport_labels(labels(if vi {
                &["Tự động - HTTP/3 khi có", "Ưu tiên HTTP/3"]
            } else {
                &["Auto - HTTP/3 when offered", "Prefer HTTP/3"]
            }));
            ui.set_transport_index(0);
            let window = crate::state::test_platform::latest_window();
            let scale = |scale_factor| slint::platform::WindowEvent::ScaleFactorChanged { scale_factor };
            window.dispatch_event(scale(2.0));
            burn(&ui.global());
            crate::glyphs::dress(&ui.global(), &ui.global(), &ui.global(), &ui.global());
            let pixels = render_frame(&window, 1120, 1168);
            save(&dir, &format!("dialog-{t}-{l}.png"), &pixels, 1120, 1168);
            window.dispatch_event(scale(1.0));
            ui.hide().unwrap();

            let ui = build_detail(language, theme);
            let num = |text: &str| -> slint::SharedString {
                if vi { text.replace('.', ",").into() } else { text.into() }
            };
            ui.set_filename_text("ubuntu-26.04-desktop-amd64.iso".into());
            ui.set_url_text("https://releases.ubuntu.com/26.04/ubuntu-26.04-desktop-amd64.iso".into());
            ui.set_kind_id("disk-images".into());
            ui.set_status_text(if vi { "Đang tải" } else { "Downloading" }.into());
            ui.set_category_text(if vi { "Đĩa ảnh" } else { "Disk images" }.into());
            ui.set_destination_text(if vi { "D:\\Tải xuống\\Đĩa ảnh" } else { "D:\\Downloads\\Disk images" }.into());
            ui.set_size_text(num("6.20 GiB"));
            ui.set_downloaded_text(num("3.84 GiB"));
            ui.set_percent_text("62%".into());
            ui.set_percent_value(0.62);
            ui.set_speed_text(num("18.4 MiB/s"));
            ui.set_average_text(num("17.9 MiB/s"));
            ui.set_eta_text("2:11".into());
            ui.set_started_text("2026-12-23 09:12".into());
            crate::land::wire_pictures(&ui.global());
            let parts = [(100, 100), (100, 81), (100, 64), (100, 72), (100, 38), (100, 59), (100, 31), (100, 51)];
            ui.set_parts(crate::land::parts_text(&parts).as_str().into());
            let window = crate::state::test_platform::latest_window();
            window.dispatch_event(scale(2.0));
            let height = 2 * ui.get_fit_height().round() as u32;
            burn(&ui.global());
            crate::glyphs::dress(&ui.global(), &ui.global(), &ui.global(), &ui.global());
            let pixels = render_frame(&window, 1120, height);
            save(&dir, &format!("details-{t}-{l}.png"), &pixels, 1120, height);
            window.dispatch_event(scale(1.0));
            ui.hide().unwrap();
        }
    }
}

/// Canvas check render of the browser dialog in Vietnamese
/// (UDM_INTEGRATION_RENDER_DIR, dark and light).
#[test]
fn integration_canvas_render_dump() {
    let Some(dir) = std::env::var_os("UDM_INTEGRATION_RENDER_DIR").map(std::path::PathBuf::from) else {
        return;
    };
    install();
    for theme in [0, 1] {
        let th = if theme == 1 { "sang" } else { "toi" };
        let ui = build_integration(1, theme, false, false);
        ui.set_filename_text("rfc9110.txt".into());
        ui.set_url_text("https://www.ietf.org/rfc/rfc9110.txt".into());
        ui.set_host_text("ietf.org".into());
        ui.set_size_text("1,91 MiB".into());
        ui.set_size_state(2);
        ui.set_countdown_text("Đóng sau 9:59".into());
        ui.set_dir_text("C:\\Users\\Cino\\Downloads\\Tài liệu".into());
        ui.set_category_labels(labels(&["Tài liệu", "Hình ảnh", "Video", "Tệp nén"]));
        ui.set_category_ids(labels(&["documents", "images", "videos", "archives"]));
        ui.set_category_index(0);
        ui.set_remember_dir(true);
        let window = crate::state::test_platform::latest_window();
        let pixels = render_frame(&window, 560, 504);
        save(&dir, &format!("tai-tu-trinh-duyet-{th}.png"), &pixels, 560, 504);
        ui.hide().unwrap();
    }
}
