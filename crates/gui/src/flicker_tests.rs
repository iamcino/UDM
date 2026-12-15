//! Pixel-identity regression tests for the restore-repaint pulse.
use crate::{AppWindow, BatchWindow, DetailWindow, QuickAddWindow, StatusInfo, TaskRow};
use slint::{ComponentHandle, ModelRc, VecModel};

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

fn assert_pixel_identical(
    rest: &[slint::Rgb8Pixel],
    pulse: &[slint::Rgb8Pixel],
    width: u32,
    context: &str,
) {
    assert_eq!(rest.len(), pulse.len(), "{context}: buffer lengths differ");
    let mut count = 0usize;
    let mut first = None;
    for (index, (a, b)) in rest.iter().zip(pulse.iter()).enumerate() {
        if a != b {
            count += 1;
            if first.is_none() {
                first = Some((index, *a, *b));
            }
        }
    }
    if let Some((index, a, b)) = first {
        let x = index as u32 % width;
        let y = index as u32 / width;
        panic!(
            "{context}: restore pulse changed {count} pixels; first at ({x},{y}): rest rgb({},{},{}) pulse rgb({},{},{})",
            a.r, a.g, a.b, b.r, b.g, b.b
        );
    }
}

fn install() {
    crate::state::test_platform::install();
}

fn populate_app(ui: &AppWindow) {
    ui.set_status(StatusInfo {
        active_count: 1,
        completed_count: 1,
        paused_count: 1,
        failed_count: 1,
        speed_text: "254.5 KiB/s".into(),
        disk_text: "128.4 GiB / 512 GiB".into(),
        disk_fraction: 0.25,
        ..Default::default()
    });
    ui.set_tasks(ModelRc::new(VecModel::from(vec![TaskRow {
        id: 1.0,
        key: "1".into(),
        name: "ubuntu-24.04.3-desktop-amd64.iso".into(),
        state: "downloading".into(),
        state_label: "Downloading".into(),
        percent: 0.35,
        selected: true,
        total_text: "6.20 GiB".into(),
        received_text: "2.17 GiB".into(),
        speed_text: "254.5 KiB/s".into(),
        eta_text: "04:36:44".into(),
        created_text: "2026-12-05 14:28".into(),
        glyph: "ISO".into(),
        transport: "H3".into(),
        transport_label: "HTTP/3".into(),
        segments_text: "8 / 8".into(),
        can_pause: true,
        can_remove: true,
        can_cancel: true,
        ..Default::default()
    }])));
    ui.set_selected_count(1);
    ui.set_view(0);
}

#[test]
fn restore_pulse_renders_identical_pixels_main() {
    install();
    let ui = AppWindow::new().unwrap();
    let window = crate::state::test_platform::latest_window();
    populate_app(&ui);
    ui.show().unwrap();
    for theme in [0, 1] {
        for accent in 0..5 {
            ui.set_theme_pref(theme);
            ui.set_theme_index(theme);
            ui.set_accent_index(accent);
            ui.invoke_apply_native_theme();
            ui.set_repaint_pulse(false);
            let rest = render_frame(&window, 1040, 640);
            ui.set_repaint_pulse(true);
            let pulse = render_frame(&window, 1040, 640);
            assert_pixel_identical(
                &rest,
                &pulse,
                1040,
                &format!("AppWindow theme {theme} accent {accent}"),
            );
        }
    }
}

#[test]
fn restore_pulse_renders_identical_pixels_detail() {
    install();
    let ui = DetailWindow::new().unwrap();
    let window = crate::state::test_platform::latest_window();
    ui.show().unwrap();
    for theme in [0, 1] {
        ui.set_theme_index(theme);
        ui.set_accent_index(0);
        ui.invoke_apply_appearance();
        ui.set_repaint_pulse(false);
        let rest = render_frame(&window, 620, 416);
        ui.set_repaint_pulse(true);
        let pulse = render_frame(&window, 620, 416);
        assert_pixel_identical(&rest, &pulse, 620, &format!("DetailWindow theme {theme} accent 0"));
    }
}

#[test]
fn restore_pulse_renders_identical_pixels_quickadd() {
    install();
    let ui = QuickAddWindow::new().unwrap();
    let window = crate::state::test_platform::latest_window();
    ui.show().unwrap();
    for theme in [0, 1] {
        ui.set_theme_index(theme);
        ui.set_accent_index(0);
        ui.invoke_apply_appearance();
        ui.set_repaint_pulse(false);
        let rest = render_frame(&window, 560, 584);
        ui.set_repaint_pulse(true);
        let pulse = render_frame(&window, 560, 584);
        assert_pixel_identical(&rest, &pulse, 560, &format!("QuickAddWindow theme {theme} accent 0"));
    }
}

#[test]
fn restore_pulse_renders_identical_pixels_batch() {
    install();
    let ui = BatchWindow::new().unwrap();
    let window = crate::state::test_platform::latest_window();
    ui.show().unwrap();
    for theme in [0, 1] {
        ui.set_theme_index(theme);
        ui.set_accent_index(0);
        ui.invoke_apply_appearance();
        ui.set_repaint_pulse(false);
        let rest = render_frame(&window, 680, 660);
        ui.set_repaint_pulse(true);
        let pulse = render_frame(&window, 680, 660);
        assert_pixel_identical(&rest, &pulse, 680, &format!("BatchWindow theme {theme} accent 0"));
    }
}

#[test]
fn pixel_identity_check_detects_real_change() {
    install();
    let ui = AppWindow::new().unwrap();
    let window = crate::state::test_platform::latest_window();
    populate_app(&ui);
    ui.show().unwrap();
    ui.set_repaint_pulse(false);
    ui.set_theme_pref(0);
    ui.set_theme_index(0);
    ui.set_accent_index(0);
    ui.invoke_apply_native_theme();
    let dark = render_frame(&window, 1040, 640);
    ui.set_theme_pref(1);
    ui.set_theme_index(1);
    ui.invoke_apply_native_theme();
    let light = render_frame(&window, 1040, 640);
    assert_ne!(
        dark, light,
        "theme 0 and theme 1 must render different pixels, proving the comparator is not vacuous"
    );
}
