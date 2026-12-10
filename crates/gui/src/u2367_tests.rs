use slint::platform::software_renderer::MinimalSoftwareWindow;
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, Rgb8Pixel};
use std::cell::Cell;
use std::rc::Rc;

fn render(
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

fn caption_pixels(pixels: &[Rgb8Pixel], width: u32) -> usize {
    let background = pixels[0];
    let left = width.saturating_sub(150);
    pixels
        .iter()
        .enumerate()
        .filter(|(index, pixel)| {
            let x = *index as u32 % width;
            let y = *index as u32 / width;
            y < 32 && x >= left && **pixel != background
        })
        .count()
}

macro_rules! caption_case {
    ($name:ident, $ty:ty, $width:expr, $height:expr) => {
        #[test]
        fn $name() {
            crate::state::test_platform::install();
            let ui = <$ty>::new().unwrap();
            let window = crate::state::test_platform::latest_window();
            ui.set_theme_index(0);
            ui.invoke_apply_appearance();
            ui.show().unwrap();
            let pixels = render(&window, $width, $height);
            assert!(
                caption_pixels(&pixels, $width) > 8,
                "caption glyphs must render inside the top 32px strip"
            );
            ui.hide().unwrap();
        }
    };
}

caption_case!(
    integration_caption_renders_in_top_strip,
    crate::IntegrationWindow,
    560,
    460
);
caption_case!(
    detail_caption_renders_in_top_strip,
    crate::DetailWindow,
    600,
    292
);
caption_case!(
    batch_caption_renders_in_top_strip,
    crate::BatchWindow,
    640,
    480
);
caption_case!(
    quickadd_caption_renders_in_top_strip,
    crate::QuickAddWindow,
    560,
    430
);

#[test]
fn detail_error_is_visible_at_the_default_size() {
    crate::state::test_platform::install();
    let ui = crate::DetailWindow::new().unwrap();
    let window = crate::state::test_platform::latest_window();
    ui.set_theme_index(0);
    ui.invoke_apply_appearance();
    ui.set_filename_text("failed-download.bin".into());
    ui.set_status_text("Failed".into());
    ui.set_failed(true);
    ui.set_size_text("12.5 GiB".into());
    ui.set_downloaded_text("0 B".into());
    ui.set_percent_text("0%".into());
    ui.set_error_text(
        format!(
            "destination already exists: C:/Users/Viktor/Downloads/{}/failed-download.bin.udm.part",
            "a-very-long-path-component/".repeat(4)
        )
        .into(),
    );
    ui.show().unwrap();
    let pixels = render(&window, 600, 292);
    let red_below_grid = pixels
        .iter()
        .enumerate()
        .filter(|(index, pixel)| {
            let y = *index as u32 / 600;
            y >= 135 && y < 235 && pixel.r > 170 && pixel.g < 130 && pixel.b < 130
        })
        .count();
    assert!(
        red_below_grid > 10,
        "the wrapped error text must be visible without scrolling"
    );
    ui.hide().unwrap();
}

#[test]
fn detail_error_source_precedes_url_and_the_panel_error_wraps() {
    let detail = include_str!("../ui/detail.slint");
    let error = detail.find("if root.error-text !=").unwrap();
    let url = detail.find("KeyValue { key: I18n.tr(\"URL\")").unwrap();
    assert!(error < url, "detail error must sit directly under the status grid");

    let app = include_str!("../ui/app.slint");
    let error = app.find("if root.detail.error-text != \"\": HorizontalLayout").unwrap();
    let wrap = app[error..error + 1400].find("wrap: word-wrap");
    assert!(wrap.is_some(), "bottom detail panel error must wrap instead of eliding");
}

#[test]
fn drop_target_body_pointer_down_requests_drag() {
    crate::state::test_platform::install();
    let ui = crate::DropTargetWindow::new().unwrap();
    ui.set_theme_index(0);
    ui.invoke_apply_appearance();
    let drags = Rc::new(Cell::new(0));
    let d = drags.clone();
    ui.on_drag(move || d.set(d.get() + 1));
    ui.show().unwrap();
    ui.window()
        .set_size(slint::LogicalSize::new(420.0, 300.0));
    slint::platform::update_timers_and_animations();
    let pos = slint::LogicalPosition::new(210.0, 62.0);
    ui.window().dispatch_event(WindowEvent::PointerPressed {
        position: pos,
        button: PointerEventButton::Left,
    });
    ui.window().dispatch_event(WindowEvent::PointerReleased {
        position: pos,
        button: PointerEventButton::Left,
    });
    slint::platform::update_timers_and_animations();
    assert_eq!(drags.get(), 1, "body mouse-down must reach the drag callback");
    ui.hide().unwrap();
}

#[test]
fn confirm_bar_hides_clear_finished_and_row_remove_is_icon_only() {
    let source = include_str!("../ui/views/downloads.slint");
    assert!(
        source.contains("if !root.armed: LabeledIconButton {"),
        "Clear finished must be absent while the remove confirmation is armed"
    );
    assert_eq!(
        source.matches("cancel-armed => { root.bulk-remove-armed = false; }").count(),
        2,
        "both normal and wrapped utility clusters must wire Cancel"
    );
    let remove = source.find("remove-b := ActionButton {").unwrap();
    let block = &source[remove..remove + 700];
    assert!(block.contains("icon: Icons.close;"), "row remove must use the kit close icon");
    assert!(block.contains("icon-only: true;"), "row remove must use the 28x28 icon-only layout");
    assert!(!block.contains("label: \"×\";"), "row remove must not paint a duplicate text glyph");
}

#[test]
fn dark_error_token_meets_text_contrast_on_group_and_confirm_bar() {
    fn luminance(rgb: (u8, u8, u8)) -> f64 {
        let channel = |v: u8| {
            let x = v as f64 / 255.0;
            if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * channel(rgb.0) + 0.7152 * channel(rgb.1) + 0.0722 * channel(rgb.2)
    }
    fn ratio(a: (u8, u8, u8), b: (u8, u8, u8)) -> f64 {
        let (hi, lo) = (luminance(a).max(luminance(b)), luminance(a).min(luminance(b)));
        (hi + 0.05) / (lo + 0.05)
    }
    let source = include_str!("../ui/state.slint");
    assert!(source.contains("err: Theme.dark ? #ffa096 : #ba2424;"));
    let err = (255, 160, 150);
    let group = (44, 44, 46);
    let confirm_bar = (
        (255.0 * 0.14 + 44.0 * 0.86) as u8,
        (160.0 * 0.14 + 44.0 * 0.86) as u8,
        (150.0 * 0.14 + 44.0 * 0.86) as u8,
    );
    let selected_row = (59, 74, 94);
    assert!(ratio(err, group) >= 4.5, "dark error/group ratio {}", ratio(err, group));
    assert!(ratio(err, confirm_bar) >= 4.5, "dark error/confirm-bar ratio {}", ratio(err, confirm_bar));
    assert!(ratio(err, selected_row) >= 4.5, "dark error/selected-row ratio {}", ratio(err, selected_row));
}

#[test]
fn drop_target_title_follows_the_selected_language() {
    crate::state::test_platform::install();
    let ui = crate::DropTargetWindow::new().unwrap();
    ui.global::<crate::I18n>().on_translate(|text, language| {
        if language == 1 {
            crate::i18n::vi(text.as_str()).into()
        } else {
            text
        }
    });
    ui.set_language_index(0);
    ui.set_theme_index(0);
    ui.invoke_apply_appearance();
    assert_eq!(ui.get_title_text(), "Drop Target");
    ui.set_language_index(1);
    ui.invoke_apply_appearance();
    assert_eq!(ui.get_title_text(), "Cửa sổ thả");
    let open = include_str!("drop_target.rs");
    assert!(
        open.contains("created.invoke_apply_appearance();"),
        "the production open path must apply language before the title is first shown"
    );
}
