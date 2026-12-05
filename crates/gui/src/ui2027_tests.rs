//! Windows software-render evidence for the approved shell. Fixture strings are
//! deliberately local; these tests do not start transfers or register browsers.
use crate::{AppWindow, CategoryNav, I18n, StatusInfo, TaskRow};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::{path::PathBuf, rc::Rc};

#[test]
fn shell_states_render_in_both_languages_themes_and_saved_accents() {
    crate::state::test_platform::install();
    let ui = AppWindow::new().unwrap();
    let window = crate::state::test_platform::latest_window();
    ui.global::<I18n>().on_translate(|key, language| {
        if language == 1 {
            crate::i18n::vi(key.as_str()).into()
        } else {
            key
        }
    });
    ui.set_category_nav(ModelRc::new(VecModel::from(
        [
            "All categories",
            "Documents",
            "Music",
            "Videos",
            "Images",
            "Archives",
            "Programs",
            "Disk images",
            "Other",
        ]
        .iter()
        .enumerate()
        .map(|(i, name)| CategoryNav {
            id: if i == 0 {
                "".into()
            } else {
                name.to_lowercase().replace(' ', "-").into()
            },
            label: (*name).into(),
            badge: "1".into(),
            kind: 0,
            ..Default::default()
        })
        .collect::<Vec<_>>(),
    )));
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
    ui.set_tasks(ModelRc::new(VecModel::from(
        [
            ("downloading", "Downloading", 0.35),
            ("completed", "Completed", 1.0),
            ("paused", "Paused", 0.42),
            ("failed", "Failed", 0.19),
            ("probing", "Contacting server", -1.0),
            ("verifying", "Verifying", 1.0),
            ("recovery-required", "Needs recovery", -1.0),
        ]
        .iter()
        .enumerate()
        .map(|(i, (state, label, fraction))| TaskRow {
            id: (i + 1) as f32,
            key: (i + 1).to_string().into(),
            name: if i == 0 {
                "ubuntu-24.04.3-desktop-amd64.iso".into()
            } else {
                format!("{}-sample.pdf", state).into()
            },
            state: (*state).into(),
            state_label: (*label).into(),
            percent: *fraction,
            selected: i == 0,
            total_text: "6.20 GiB".into(),
            received_text: "2.17 GiB".into(),
            speed_text: if i == 0 {
                "254.5 KiB/s".into()
            } else {
                "0 B/s".into()
            },
            eta_text: "04:36:44".into(),
            created_text: "2026-12-05 14:28".into(),
            glyph: if i == 0 { "ISO".into() } else { "PDF".into() },
            transport: "H3".into(),
            transport_label: "HTTP/3".into(),
            segments_text: "8 / 8".into(),
            can_pause: i == 0,
            can_open_file: i == 1,
            can_open_folder: i == 1,
            can_resume: i == 2,
            can_retry: i == 3,
            can_remove: i < 6,
            can_cancel: i == 0,
            can_dismiss: i == 6,
            ..Default::default()
        })
        .collect::<Vec<_>>(),
    )));
    ui.set_selected_count(1);
    ui.set_view(0);
    ui.show().unwrap();
    let full = std::env::var_os("UDM_UI2027_FULL_MATRIX").is_some();
    let scales: &[f32] = if full { &[1.0, 1.25, 1.5, 2.0] } else { &[1.0] };
    let sizes: &[(u32, u32)] = if full {
        &[(800, 460), (1040, 640), (1280, 800), (1600, 1000)]
    } else {
        &[(800, 460), (1040, 640), (1280, 800)]
    };
    for language in [0, 1] {
        ui.set_language_index(language);
        ui.set_category_nav(ModelRc::new(VecModel::from(
            ui.get_category_nav()
                .iter()
                .map(|mut row| {
                    row.label = ui.invoke_translate(row.label);
                    row
                })
                .collect::<Vec<_>>(),
        )));
        for theme in [0, 1] {
            ui.set_theme_pref(theme);
            ui.set_theme_index(theme);
            ui.invoke_apply_native_theme();
            for &scale in scales {
                window.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged {
                    scale_factor: scale,
                });
                for &(w, h) in sizes {
                    render(
                        &window,
                        &format!(
                            "shell-l{language}-t{theme}-{}x{h}-dpi{}",
                            w,
                            (scale * 100.0) as u32
                        ),
                        ((w as f32 * scale) as u32, (h as f32 * scale) as u32),
                    );
                }
            }
        }
    }
    window.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor: 1.0 });
    ui.set_language_index(1);
    for theme in [0, 1] {
        for accent in 0..5 {
            ui.set_theme_pref(theme);
            ui.set_accent_index(accent);
            ui.invoke_apply_native_theme();
            render(&window, &format!("accent-t{theme}-a{accent}"), (1040, 640));
        }
    }
    for fraction in [0.0, 0.9, 1.0] {
        let mut status = ui.get_status();
        status.disk_fraction = fraction;
        ui.set_status(status);
        render(
            &window,
            &format!("storage-{}", (fraction * 100.0) as u32),
            (800, 460),
        );
    }
    let mut status = ui.get_status();
    status.disk_text = "".into();
    status.disk_fraction = 0.0;
    ui.set_status(status);
    render(&window, "storage-measuring", (800, 460));
    ui.set_language_index(1);
    ui.set_theme_pref(0);
    ui.set_accent_index(0);
    ui.invoke_apply_native_theme();
    ui.set_detail(crate::TaskDetail {
        name: "ubuntu-24.04.3-desktop-amd64.iso".into(),
        state: "downloading".into(),
        state_label: "Downloading".into(),
        percent: 0.35,
        progress_text: "2.17 GiB / 6.20 GiB".into(),
        speed_text: "254.5 KiB/s".into(),
        eta_text: "04:36:44".into(),
        segments_text: "8 / 8".into(),
        transport_label: "HTTP/3 (QUIC)".into(),
        url: "https://example.invalid/ubuntu.iso".into(),
        final_path: "C:/downloads/ubuntu.iso".into(),
        dest_dir: "C:/downloads".into(),
        created_text: "2026-12-05 14:28".into(),
        started_text: "2026-12-05 14:28".into(),
        finished_text: "-".into(),
        attempts_text: "1".into(),
        checksum_status: "SHA-256 - Downloading".into(),
        ..Default::default()
    });
    ui.set_detail_visible(true);
    for size in [(800, 460), (1040, 640), (1280, 800)] {
        render(
            &window,
            &format!("embedded-open-{}x{}", size.0, size.1),
            size,
        );
    }
    ui.set_detail_visible(false);
    render(&window, "embedded-closed-1280x800", (1280, 800));
    ui.hide().unwrap();
}

fn render(
    window: &Rc<slint::platform::software_renderer::MinimalSoftwareWindow>,
    tag: &str,
    (w, h): (u32, u32),
) {
    window.set_size(slint::PhysicalSize::new(w, h));
    let mut pixels = vec![slint::Rgb8Pixel::default(); (w * h) as usize];
    for pass in 0..4 {
        window.request_redraw();
        assert!(window.draw_if_needed(|r| {
            r.render(&mut pixels, w as usize);
        }));
        if pass == 1 {
            crate::state::test_platform::settle_animations();
        }
    }
    assert!(
        pixels.iter().any(|p| p.r != p.b),
        "colored content must render"
    );
    if let Some(dir) = std::env::var_os("UDM_UI2027_RENDER_DIR") {
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let bytes: Vec<_> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
        image::save_buffer(
            dir.join(format!("{tag}.png")),
            &bytes,
            w,
            h,
            image::ColorType::Rgb8,
        )
        .unwrap();
    }
}

#[test]
fn numeric_ruler_uses_fixed_advances_in_the_actual_backend() {
    crate::state::test_platform::install();
    let ui = AppWindow::new().unwrap();
    ui.set_measure_font_size(12.0);
    ui.set_measure_numeric(true);
    let width = |s: &str| {
        ui.set_measure_text(s.into());
        ui.get_measured_text_width()
    };
    let advances: Vec<_> = (0..10).map(|n| width(&n.to_string())).collect();
    assert!(advances[0] > 5.0);
    for advance in advances {
        assert!((advance - width("0")).abs() < 0.05);
    }
    assert!(
        (width("iiii") - width("WWWW")).abs() < 0.05,
        "the selected numeric family must actually be fixed-width"
    );
}

#[test]
fn detail_footer_and_escape_survive_small_windows_and_long_metadata() {
    use crate::DetailWindow;
    use std::cell::Cell;
    crate::state::test_platform::install();
    let ui = DetailWindow::new().unwrap();
    let window = crate::state::test_platform::latest_window();
    ui.global::<I18n>().on_translate(|key, language| {
        if language == 1 {
            crate::i18n::vi(key.as_str()).into()
        } else {
            key
        }
    });
    ui.set_filename_text("ubuntu-24.04.3-desktop-amd64.iso".into());
    ui.set_url_text(
        format!(
            "https://example.invalid/{}/ubuntu.iso",
            "very-long-source-directory/".repeat(8)
        )
        .into(),
    );
    ui.set_destination_text(
        format!("C:/downloads/{}/ubuntu.iso", "long-directory/".repeat(8)).into(),
    );
    ui.set_size_text("6.20 GiB".into());
    ui.set_downloaded_text("2.17 GiB".into());
    ui.set_percent_text("35%".into());
    ui.set_percent_value(0.35);
    ui.set_speed_text("254.5 KiB/s".into());
    ui.set_eta_text("04:36:44".into());
    ui.set_resume_text("Supported".into());
    ui.set_category_text("Disk images".into());
    ui.set_resume_help("The server supports byte ranges. A long explanatory message must scroll while every footer control remains reachable.".into());
    let closes = Rc::new(Cell::new(0));
    let cancels = Rc::new(Cell::new(0));
    let c = closes.clone();
    ui.on_close_window(move || c.set(c.get() + 1));
    let c = cancels.clone();
    ui.on_cancel(move || c.set(c.get() + 1));
    ui.show().unwrap();
    for language in [0, 1] {
        ui.set_language_index(language);
        for theme in [0, 1] {
            ui.set_theme_index(theme);
            ui.invoke_apply_appearance();
            for state in ["waiting", "active", "retry", "done", "failed"] {
                ui.set_waiting(state == "waiting");
                ui.set_failed(state == "failed");
                ui.set_done(state == "done");
                ui.set_can_resume(false);
                ui.set_can_retry(state == "retry");
                ui.set_can_pause(state == "active");
                ui.set_can_cancel(state == "active");
                ui.set_can_open_folder(state == "done");
                let key = match state {
                    "waiting" => "Waiting for recovery",
                    "active" => "Downloading",
                    "retry" => "Retry",
                    "done" => "Completed",
                    _ => "Failed",
                };
                ui.set_status_text(if language == 1 {
                    crate::i18n::vi(key).into()
                } else {
                    key.into()
                });
                ui.set_error_text(if state == "failed" { "A long failure message with recovery instructions must remain scrollable and must never cover the fixed footer.".into() } else { "".into() });
                ui.set_notice_text(if state == "waiting" {
                    "Waiting for a verified task association.".into()
                } else {
                    "".into()
                });
                for size in [(480, 280), (600, 292), (720, 480)] {
                    render(
                        &window,
                        &format!("detail-{state}-l{language}-t{theme}-{}x{}", size.0, size.1),
                        size,
                    );
                }
            }
        }
    }
    ui.invoke_grab_focus();
    window.dispatch_event(slint::platform::WindowEvent::KeyPressed {
        text: slint::platform::Key::Escape.into(),
    });
    assert_eq!(closes.get(), 1, "Escape must close the window");
    assert_eq!(cancels.get(), 0, "Escape must never cancel the task");
    ui.hide().unwrap();
}
