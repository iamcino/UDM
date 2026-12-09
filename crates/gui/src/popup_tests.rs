//! Popup rendering fixtures: real component, shared vector icons, both locales,
//! and a constrained work area. Opt-in PNGs make visual review reproducible.
use crate::{PopupWindow, TaskRow};
use slint::{ComponentHandle, ModelRc, VecModel};

#[test]
fn popup_renders_live_rows_and_constrained_viewport() {
    crate::state::test_platform::install();
    let pop = PopupWindow::new().unwrap();
    let window = crate::state::test_platform::latest_window();
    pop.show().unwrap();
    for vi in [false, true] {
        pop.set_open_label(if vi { "Mở UDM" } else { "Open UDM" }.into());
        pop.set_quit_label(if vi { "Thoát" } else { "Quit" }.into());
        pop.set_update_label(if vi { "Cập nhật" } else { "Update" }.into());
        pop.set_update_enabled(true);
        pop.set_total_text("3 active · 12.8 MB/s".into());
        let rows: Vec<_> = (0..5)
            .map(|i| TaskRow {
                id: i as f32,
                name: [
                    "Ubuntu 27.04 desktop.iso",
                    "Design resources.zip",
                    "Product walkthrough.mp4",
                    "Archive.tar.zst",
                    "Documentation.pdf",
                ][i]
                    .into(),
                percent: 0.18 + i as f32 * 0.16,
                speed_text: if i == 1 { "0 B/s" } else { "4.27 MB/s" }.into(),
                eta_text: if vi { "còn 02:34" } else { "02:34 left" }.into(),
                can_pause: i != 1,
                can_resume: i == 1,
                can_open_folder: true,
                ..TaskRow::default()
            })
            .collect();
        pop.set_rows(ModelRc::new(VecModel::from(rows)));
        for (width, height) in [(392u32, 598u32), (392, 360)] {
            pop.set_available_height(height as f32);
            window.set_size(slint::PhysicalSize::new(width, height));
            slint::platform::update_timers_and_animations();
            window.request_redraw();
            let mut pixels = vec![slint::Rgb8Pixel::default(); (width * height) as usize];
            assert!(window.draw_if_needed(|r| {
                r.render(&mut pixels, width as usize);
            }));
            // Smoke-check the actual component render. Footer reachability and
            // scroll clipping are reviewed visually in the exported PNGs.
            assert!(pixels.iter().filter(|p| p.b > 60).count() > 1000);
            if let Some(dir) = std::env::var_os("UDM_TRAY_RENDER_DIR") {
                let dir = std::path::PathBuf::from(dir);
                std::fs::create_dir_all(&dir).unwrap();
                let bytes: Vec<_> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
                image::save_buffer(
                    dir.join(format!(
                        "popup-{}-{height}.png",
                        if vi { "vi" } else { "en" }
                    )),
                    &bytes,
                    width,
                    height,
                    image::ColorType::Rgb8,
                )
                .unwrap();
            }
        }
    }
}

#[test]
fn update_button_state_and_label_pins() {
    use crate::state::{popup_update_label, popup_update_state, PopupUpdate};

    // Derivation precedence: busy beats a held offer, the offer beats a
    // stale failure, and nothing pending is idle.
    assert_eq!(
        popup_update_state(true, false, Some("0.6.0".into()), true),
        PopupUpdate::Checking
    );
    assert_eq!(
        popup_update_state(false, true, None, false),
        PopupUpdate::Checking
    );
    assert_eq!(
        popup_update_state(false, false, Some("0.6.0".into()), true),
        PopupUpdate::Available("0.6.0".into())
    );
    assert_eq!(
        popup_update_state(false, false, None, true),
        PopupUpdate::Failed
    );
    assert_eq!(
        popup_update_state(false, false, None, false),
        PopupUpdate::Idle
    );

    for vi in [false, true] {
        assert_eq!(
            popup_update_label(vi, &PopupUpdate::Idle),
            (if vi { "Cập nhật" } else { "Update" }.to_string(), true)
        );
        assert_eq!(
            popup_update_label(vi, &PopupUpdate::Checking),
            (
                if vi { "Đang kiểm tra..." } else { "Checking..." }.to_string(),
                false
            )
        );
        assert_eq!(
            popup_update_label(vi, &PopupUpdate::Available("0.6.0".into())),
            (
                if vi { "Cập nhật" } else { "Update" }.to_string(),
                true
            )
        );
        assert_eq!(
            crate::state::popup_update_version(&PopupUpdate::Available("0.6.0".into())),
            "0.6.0"
        );
        assert_eq!(
            popup_update_label(vi, &PopupUpdate::Failed),
            (
                if vi { "Kiểm tra lỗi" } else { "Check failed" }.to_string(),
                true
            )
        );
    }
}

#[test]
fn speed_refresh_keeps_the_popup_model_and_updates_the_sample() {
    crate::state::test_platform::install();
    let pop = PopupWindow::new().unwrap();
    let row = TaskRow {
        id: 42.0,
        speed_text: "1 MB/s".into(),
        ..TaskRow::default()
    };
    crate::state::set_popup_rows(&pop, vec![row.clone()]);
    let before = pop.get_rows();
    let next = TaskRow {
        speed_text: "2 MB/s".into(),
        percent: 0.5,
        ..row
    };
    crate::state::set_popup_rows(&pop, vec![next]);
    assert_eq!(before, pop.get_rows());
    use slint::Model;
    assert_eq!(before.row_data(0).unwrap().speed_text, "2 MB/s");
    assert_eq!(before.row_data(0).unwrap().percent, 0.5);
}

#[test]
fn popup_has_no_in_body_close_control() {
    // P-AC1 (popup U1): Cino's rule - the popup body carries no
    // Close button; dismissal is Esc, the tray toggle, or an action.
    let src = include_str!("../ui/popup.slint");
    assert!(
        !src.contains("icon: \"close\""),
        "popup.slint must not contain a close control"
    );
}

#[test]
fn popup_escape_fires_close_popup() {
    // P-AC2 (popup U1): with the popup shown and focus grabbed, an
    // Escape key event fires the close-popup callback exactly once.
    use slint::platform::{Key, WindowEvent};
    use std::cell::Cell;
    use std::rc::Rc;
    crate::state::test_platform::install();
    let pop = PopupWindow::new().unwrap();
    let closes = Rc::new(Cell::new(0u32));
    let counter = closes.clone();
    pop.on_close_popup(move || counter.set(counter.get() + 1));
    pop.show().unwrap();
    // The test platform starts windows at 0x0; pin a real size so
    // layout and focus exist (same lesson as the B11.3 fixture).
    pop.window()
        .set_size(slint::LogicalSize::new(392.0, 360.0));
    slint::platform::update_timers_and_animations();
    pop.invoke_grab_focus();
    pop.window()
        .dispatch_event(WindowEvent::KeyPressed { text: Key::Escape.into() });
    slint::platform::update_timers_and_animations();
    assert_eq!(closes.get(), 1, "Escape must fire close-popup once");
}


// ---------------------------------------------------------------------------
// Unit 1: the compact Update control. The size assertion reads the real
// Slint layout (absolute Position + width), so it fails on the old
// full-width footer bar (~520px) and passes only when the control has the
// same compact weight as its siblings. The lit-state assertion counts the
// kit accent fill inside the rendered control rectangle.
// ---------------------------------------------------------------------------

fn unit1_fixture(available: bool, version: &str) -> PopupWindow {
    use crate::state::test_platform;
    test_platform::install();
    test_platform::set_event_loop_proxy(true);
    let pop = PopupWindow::new().unwrap();
    pop.set_open_label("Open UDM".into());
    pop.set_pause_label("Pause".into());
    pop.set_resume_label("Resume".into());
    pop.set_retry_label("Retry".into());
    pop.set_cancel_label("Cancel".into());
    pop.set_file_label("Open File".into());
    pop.set_folder_label("Open Folder".into());
    pop.set_update_label("Update".into());
    pop.set_update_version(version.into());
    pop.set_update_available(available);
    pop.set_update_checking(false);
    pop.set_update_enabled(true);
    pop.set_hide_label("Hide".into());
    pop.set_quit_label("Quit".into());
    pop.set_total_text("3 active - 12.8 MB/s".into());
    pop.set_empty_text("No active downloads".into());
    let rows = vec![TaskRow {
        id: 1.0,
        name: "Ubuntu 27.04 desktop.iso".into(),
        percent: 0.42,
        speed_text: "4.27 MB/s".into(),
        eta_text: "02:34 left".into(),
        can_pause: true,
        can_open_folder: true,
        ..TaskRow::default()
    }];
    pop.set_rows(ModelRc::new(VecModel::from(rows)));
    pop.set_available_width(620.0);
    pop.set_available_height(356.0);
    pop.show().unwrap();
    pop.window()
        .set_size(slint::LogicalSize::new(620.0, 356.0));
    slint::platform::update_timers_and_animations();
    crate::state::test_platform::settle_animations();
    pop
}

fn render_popup(_pop: &PopupWindow) -> Vec<slint::Rgb8Pixel> {
    let window = crate::state::test_platform::latest_window();
    let (width, height) = (620usize, 356usize);
    let mut pixels = vec![slint::Rgb8Pixel::default(); width * height];
    for pass in 0..3 {
        window.request_redraw();
        assert!(window.draw_if_needed(|r| {
            r.render(&mut pixels, width);
        }));
        if pass == 1 {
            crate::state::test_platform::settle_animations();
        }
    }
    pixels
}

fn count_accent(pixels: &[slint::Rgb8Pixel], rect: (f32, f32, f32, f32)) -> usize {
    let (x, y, w, h) = rect;
    let x0 = x.max(0.0) as usize;
    let y0 = y.max(0.0) as usize;
    let x1 = ((x + w) as usize).min(620);
    let y1 = ((y + h) as usize).min(356);
    let mut count = 0;
    for py in y0..y1 {
        for px in x0..x1 {
            let p = pixels[py * 620 + px];
            // cino-ui Theme.accent default #0a7aff.
            if p.r == 10 && p.g == 122 && p.b == 255 {
                count += 1;
            }
        }
    }
    count
}

#[test]
fn update_control_is_compact_and_quiet_without_an_offer() {
    let pop = unit1_fixture(false, "");
    let x = pop.get_update_button_x();
    let w = pop.get_update_button_width();
    let resume = pop.get_resume_button_width();
    assert!(w >= 40.0, "control must keep a usable hit area, got {w}");
    assert!(w <= 160.0, "compact Update must not be a footer bar, got {w}");
    assert!(
        w <= resume + 16.0,
        "Update {w} must stay within one control gap of the Resume sibling {resume}"
    );
    assert!(
        x + w <= 620.0 - 15.0,
        "Update must stay inside the 16px content inset, got right {}",
        x + w
    );
    let rect = (x, pop.get_update_button_y(), w, pop.get_update_button_height());
    let lit = count_accent(&render_popup(&pop), rect);
    assert_eq!(lit, 0, "idle Update must not paint the accent fill");
}

#[test]
fn update_control_lights_with_accent_and_version_badge() {
    let idle = unit1_fixture(false, "");
    let idle_rect = (
        idle.get_update_button_x(),
        idle.get_update_button_y(),
        idle.get_update_button_width(),
        idle.get_update_button_height(),
    );
    let idle_lit = count_accent(&render_popup(&idle), idle_rect);

    let lit = unit1_fixture(true, "0.6.0");
    let lit_rect = (
        lit.get_update_button_x(),
        lit.get_update_button_y(),
        lit.get_update_button_width(),
        lit.get_update_button_height(),
    );
    let lit_pixels = count_accent(&render_popup(&lit), lit_rect);
    assert!(
        lit_pixels > 200,
        "available Update must paint the accent pill, got {lit_pixels} accent px"
    );
    assert_eq!(
        idle_lit, 0,
        "the same rectangle must be accent-free before the offer"
    );
    assert!(
        lit.get_update_button_width() < 220.0,
        "the version badge must keep the control compact, got {}",
        lit.get_update_button_width()
    );
}

#[test]
fn update_and_hide_clicks_hit_their_handlers() {
    use slint::platform::{PointerEventButton, WindowEvent};
    let pop = unit1_fixture(true, "0.6.0");
    let fired = std::rc::Rc::new(std::cell::Cell::new(0u32));
    let c = fired.clone();
    pop.on_update_clicked(move || c.set(c.get() + 1));
    let hidden = std::rc::Rc::new(std::cell::Cell::new(0u32));
    let h = hidden.clone();
    pop.on_hide_clicked(move || h.set(h.get() + 1));

    let click = |x: f32, y: f32| {
        let pos = slint::LogicalPosition::new(x, y);
        pop.window().dispatch_event(WindowEvent::PointerPressed {
            position: pos,
            button: PointerEventButton::Left,
        });
        pop.window().dispatch_event(WindowEvent::PointerReleased {
            position: pos,
            button: PointerEventButton::Left,
        });
        slint::platform::update_timers_and_animations();
    };
    click(
        pop.get_update_button_x() + pop.get_update_button_width() / 2.0,
        pop.get_update_button_y() + pop.get_update_button_height() / 2.0,
    );
    assert_eq!(fired.get(), 1, "Update click must reach update-clicked");
    click(
        pop.get_hide_button_x() + pop.get_hide_button_width() / 2.0,
        pop.get_hide_button_y() + pop.get_hide_button_height() / 2.0,
    );
    assert_eq!(hidden.get(), 1, "Hide click must reach hide-clicked");
}

