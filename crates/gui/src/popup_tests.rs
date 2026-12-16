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
        pop.set_add_label(if vi { "Thêm" } else { "Add" }.into());
        pop.set_settings_label(if vi { "Cài đặt" } else { "Settings" }.into());
        pop.set_drop_label(
            if vi {
                "Ô thả đường dẫn"
            } else {
                "Drop Target"
            }
            .into(),
        );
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
                state: if i == 1 { "paused" } else { "downloading" }.into(),
                state_label: if vi { "Tạm dừng" } else { "Paused" }.into(),
                glyph: ["ISO", "ZIP", "VID", "ZIP", "PDF"][i].into(),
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
                if vi {
                    "Đang kiểm tra..."
                } else {
                    "Checking..."
                }
                .to_string(),
                false
            )
        );
        assert_eq!(
            popup_update_label(vi, &PopupUpdate::Available("0.6.0".into())),
            (if vi { "Cập nhật" } else { "Update" }.to_string(), true)
        );
        assert_eq!(
            crate::state::popup_update_version(&PopupUpdate::Available("0.6.0".into())),
            "0.6.0"
        );
        assert_eq!(
            popup_update_label(vi, &PopupUpdate::Failed),
            (
                if vi {
                    "Kiểm tra lỗi"
                } else {
                    "Check failed"
                }
                .to_string(),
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
fn vietnamese_overflow_label_gets_full_width_and_wraps() {
    crate::state::test_platform::install();
    let pop = PopupWindow::new().unwrap();
    pop.set_more_text("và 3 nữa".into());
    assert_eq!(pop.get_more_text(), "và 3 nữa");
    let src = include_str!("../ui/popup.slint");
    let start = src
        .find("if root.more-text != \"\": HorizontalLayout {")
        .unwrap();
    let block = &src[start..start + 640];
    assert!(
        block.contains("width: 100%;"),
        "overflow label must use the popup content width"
    );
    assert!(
        block.contains("wrap: word-wrap;"),
        "overflow label must wrap instead of clipping"
    );
    assert!(
        !block.contains("overflow: elide"),
        "overflow label must not elide the translation"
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
    pop.window().set_size(slint::LogicalSize::new(392.0, 360.0));
    slint::platform::update_timers_and_animations();
    pop.invoke_grab_focus();
    pop.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Escape.into(),
    });
    slint::platform::update_timers_and_animations();
    assert_eq!(closes.get(), 1, "Escape must fire close-popup once");
}
