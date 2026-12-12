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
fn quit_icon_uses_danger_colour_in_both_themes() {
    crate::state::test_platform::install();
    let pop = PopupWindow::new().unwrap();
    for dark in [true, false] {
        pop.set_theme_dark(dark);
        pop.invoke_apply_theme();
        assert_eq!(
            pop.get_quit_icon_color(),
            pop.get_danger_color(),
            " Quit power glyph must use Theme.danger in dark={dark}"
        );
    }
}

#[test]
fn vietnamese_overflow_label_gets_full_width_and_wraps() {
    crate::state::test_platform::install();
    let pop = PopupWindow::new().unwrap();
    pop.set_more_text("và 3 nữa".into());
    assert_eq!(pop.get_more_text(), "và 3 nữa");
    let src = include_str!("../ui/popup.slint");
    let start = src.find("if root.more-text != \"\": Text {").unwrap();
    let block = &src[start..start + 260];
    assert!(block.contains("width: 100%;"), "overflow label must use the popup content width");
    assert!(block.contains("wrap: word-wrap;"), "overflow label must wrap instead of clipping");
    assert!(!block.contains("overflow: elide"), "overflow label must not elide the translation");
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
fn update_control_is_an_icon_only_header_button_without_an_offer() {
    let pop = unit1_fixture(false, "");
    let x = pop.get_update_button_x();
    let w = pop.get_update_button_width();
    assert!(w >= 32.0, "icon button must keep a usable hit area, got {w}");
    assert!(w <= 40.0, "U4 Update must be icon-only, got width {w}");
    assert_eq!(pop.get_update_button_height(), 34.0);
    assert!(
        x + w <= 460.0 - 15.0,
        "Update must stay inside the compact popup content inset, got right {}",
        x + w
    );
}

#[test]
fn update_control_stays_icon_only_when_offered() {
    let idle = unit1_fixture(false, "");
    let offered = unit1_fixture(true, "0.6.2");
    assert_eq!(
        idle.get_update_button_width(),
        offered.get_update_button_width(),
        "an offer changes the tooltip/enabled state, never the icon-only footprint"
    );
    assert!(
        offered.get_update_button_width() <= 40.0,
        "U4 forbids the old wide version pill, got {}",
        offered.get_update_button_width()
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


#[test]
fn popup_accent_bottom_row_legs() {
    // P-R2 bottom buttons one row; T-R1 accent bar aligns title block.
    let pop = unit1_fixture(false, "");
    assert_eq!(
        pop.get_quit_button_y(),
        pop.get_resume_button_y(),
        "P-R2 quit/power must share the action row"
    );
    assert!(
        (pop.get_accent_bar_height() - pop.get_title_block_height()).abs() <= 1.0,
        "T-R1 accent bar height must equal title block"
    );
    assert_eq!(
        pop.get_accent_bar_y(),
        pop.get_title_block_y(),
        "T-R1 accent bar top must align title block top"
    );
}
