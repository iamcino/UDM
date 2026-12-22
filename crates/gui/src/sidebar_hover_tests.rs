//! Sidebar row state coverage (UDM logo hover field report, 2026-12-15):
//! the brand/logo row at the top of the sidebar is a nav entry like every
//! other sidebar row, so it must share the SidebarSectionToggle
//! state mechanism - hover wash, pressed wash, keyboard focus ring,
//! Space/Return activation and an accessible name (UX-STATE-01,
//! UX-FOCUS-01, UX-TARGET-01). The source-binding tests pin the shared
//! mechanism on both UDM row components; the behavior test drives the
//! real AppWindow: hovering the brand row must repaint its wash, pressing
//! must repaint again, and clicking across the row (logo, gap, label)
//! must still go home (view 0, library 0) exactly as before.
use crate::AppWindow;
use slint::platform::{PointerEventButton, WindowEvent};
use slint::ComponentHandle;

fn component_slice<'a>(app: &'a str, start_marker: &str, end_marker: &str) -> &'a str {
    let start = app
        .find(start_marker)
        .unwrap_or_else(|| panic!("app.slint missing {start_marker}"));
    let end = app[start..]
        .find(end_marker)
        .unwrap_or_else(|| panic!("app.slint missing {end_marker} after {start_marker}"));
    &app[start..start + end]
}

#[test]
fn brand_row_uses_shared_nav_row_states() {
    let app = include_str!("../ui/app.slint");
    let brand = component_slice(
        app,
        "component SidebarBrandRow",
        "component SidebarSectionToggle",
    );
    assert!(
        brand.contains("touch.has-hover"),
        "brand row hover must bind the wash to touch.has-hover (UX-STATE-01): {brand}"
    );
    assert!(
        brand.contains("touch.pressed"),
        "brand row pressed state must bind to touch.pressed (UX-STATE-01)"
    );
    assert!(
        brand.contains("key-pressed"),
        "brand row must be keyboard-operable (UX-FOCUS-01)"
    );
    assert!(
        brand.contains("has-focus"),
        "brand row must show a keyboard focus ring (UX-FOCUS-01)"
    );
    assert!(
        brand.contains("UdmState.accent-ring"),
        "brand row focus ring must follow the app accent (UX-COLOR-01)"
    );
    assert!(
        brand.contains("accessible-role: button"),
        "brand row must expose button role (UX-FOCUS-01)"
    );
    assert!(
        brand.contains("accessible-label"),
        "brand row must expose an accessible name (UX-FOCUS-01)"
    );
    // The sidebar instance keeps the exact home behavior.
    let instance_at = app
        .find("SidebarBrandRow {")
        .expect("sidebar must instantiate SidebarBrandRow");
    // The instance now sits near the end of the file (in the caption
    // strip, after AppLayout), so clamp the window to the file.
    let mut end = (instance_at + 400).min(app.len());
    while !app.is_char_boundary(end) {
        end -= 1;
    }
    let instance = &app[instance_at..end];
    assert!(
        instance.contains("root.view = 0") && instance.contains("root.library = 0"),
        "brand row click must still go home (view 0, library 0): {instance}"
    );
}

#[test]
fn nav_rows_are_the_kit_sidebar_item() {
    // Hover, pressed, focus ring and activation belong to the kit's row now;
    // UDM only has to use it everywhere, with no copy of its own.
    let app = include_str!("../ui/app.slint");
    let settings = include_str!("../ui/views/settings.slint");
    assert!(!app.contains("component NavItem") && !settings.contains("NavItem"));
    assert_eq!(
        app.matches("SidebarItem {").count(),
        10,
        "library, category, settings-page and pinned rows share one component"
    );
}

/// A click focuses the row it lands on. The "All Downloads" row of the
/// settings rail goes away with that click, so the shell must get the focus
/// back or no shortcut works until the next click.
#[test]
fn leaving_settings_by_click_keeps_keyboard_shortcuts() {
    let app = include_str!("../ui/app.slint");
    let rail = component_slice(app, "if root.view == 2: VerticalLayout", "SettingsPages.names");
    assert!(rail.contains("clicked => { shell-scope.focus(); root.view = 0;"));
}

#[test]
fn section_toggle_has_pressed_and_accent_focus_ring() {
    let app = include_str!("../ui/app.slint");
    let toggle = component_slice(
        app,
        "component SidebarSectionToggle",
        "export component AppWindow",
    );
    assert!(
        toggle.contains("touch.has-hover"),
        "section toggle hover binding regressed"
    );
    assert!(
        toggle.contains("touch.pressed"),
        "section toggle must bind a pressed state (UX-STATE-01)"
    );
    assert!(
        toggle.contains("UdmState.accent-ring"),
        "section toggle focus ring must follow the app accent (UX-FOCUS-01)"
    );
}

fn pointer(ui: &AppWindow, kind: PointerKind, x: f32, y: f32) {
    let position = slint::LogicalPosition::new(x, y);
    match kind {
        PointerKind::Move => ui
            .window()
            .dispatch_event(WindowEvent::PointerMoved { position }),
        PointerKind::Press => ui.window().dispatch_event(WindowEvent::PointerPressed {
            position,
            button: PointerEventButton::Left,
        }),
        PointerKind::Release => ui.window().dispatch_event(WindowEvent::PointerReleased {
            position,
            button: PointerEventButton::Left,
        }),
    }
    slint::platform::update_timers_and_animations();
}

#[derive(Clone, Copy)]
enum PointerKind {
    Move,
    Press,
    Release,
}

fn click(ui: &AppWindow, x: f32, y: f32) {
    pointer(ui, PointerKind::Move, x, y);
    pointer(ui, PointerKind::Press, x, y);
    pointer(ui, PointerKind::Release, x, y);
}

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

fn build_app_window(
    dark: bool,
) -> (
    AppWindow,
    std::rc::Rc<slint::platform::software_renderer::MinimalSoftwareWindow>,
) {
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
    ui.invoke_apply_native_theme();
    ui.show().unwrap();
    let window = crate::state::test_platform::latest_window();
    ui.window().set_size(slint::LogicalSize::new(900.0, 700.0));
    slint::platform::update_timers_and_animations();
    (ui, window)
}

/// Locate the brand row empirically: starting from Settings (view 2), the
/// first sidebar point whose click lands home is on the brand row.
fn find_brand_point(ui: &AppWindow) -> (f32, f32) {
    for y in (8..=180).step_by(8) {
        for x in [24.0_f32, 60.0, 120.0, 190.0] {
            ui.set_view(2);
            click(ui, x, y as f32);
            if ui.get_view() == 0 {
                return (x, y as f32);
            }
        }
    }
    panic!("brand row click target not found in sidebar scan");
}

fn pixel_at(pixels: &[slint::Rgb8Pixel], width: u32, x: u32, y: u32) -> (u8, u8, u8) {
    let p = pixels[(y * width + x) as usize];
    (p.r, p.g, p.b)
}

fn contrast_ratio(a: (u8, u8, u8), b: (u8, u8, u8)) -> f64 {
    fn luminance((r, g, b): (u8, u8, u8)) -> f64 {
        let channel = |c: u8| {
            let c = c as f64 / 255.0;
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
    }
    let (l1, l2) = (luminance(a), luminance(b));
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

/// Pixel in the label box closest to the expected solid label color
/// (a glyph interior, not an antialiased edge).
fn label_pixel(
    pixels: &[slint::Rgb8Pixel],
    width: u32,
    y0: u32,
    y1: u32,
    expected: (i32, i32, i32),
) -> (u8, u8, u8) {
    let mut best: Option<(i32, (u8, u8, u8))> = None;
    for y in y0..y1 {
        for x in 46..120u32 {
            let p = pixel_at(pixels, width, x, y);
            let d = (p.0 as i32 - expected.0).pow(2)
                + (p.1 as i32 - expected.1).pow(2)
                + (p.2 as i32 - expected.2).pow(2);
            if best.map_or(true, |(bd, _)| d < bd) {
                best = Some((d, p));
            }
        }
    }
    best.expect("label box has pixels").1
}

fn save_png(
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

fn differing_in_box(
    a: &[slint::Rgb8Pixel],
    b: &[slint::Rgb8Pixel],
    width: u32,
    x0: u32,
    x1: u32,
    y0: u32,
    y1: u32,
) -> usize {
    let mut count = 0;
    for y in y0..y1.min(width) {
        for x in x0..x1.min(width) {
            let i = (y * width + x) as usize;
            if a[i] != b[i] {
                count += 1;
            }
        }
    }
    count
}

/// UX-STATE-01 on the real surface: hover and press repaint the brand
/// row, and the whole row (logo through label) stays one click target.
#[test]
fn brand_row_hover_and_press_repaint_and_click_stays_home() {
    let (ui, window) = build_app_window(true);
    let (bx, by) = find_brand_point(&ui);

    // Baseline with the pointer parked away from the sidebar, then hover.
    ui.set_view(2);
    pointer(&ui, PointerKind::Move, 850.0, 650.0);
    crate::state::test_platform::settle_animations();
    let away = render_frame(&window, 900, 700);
    pointer(&ui, PointerKind::Move, bx, by);
    crate::state::test_platform::settle_animations();
    let hover = render_frame(&window, 900, 700);
    let y0 = (by as u32).saturating_sub(20);
    let hover_diff = differing_in_box(&away, &hover, 900, 0, 220, y0, y0 + 40);
    assert!(
        hover_diff > 100,
        "hovering the brand row must repaint its hover wash ({hover_diff} px changed)"
    );

    // Pressed repaints again (stronger wash), then release.
    pointer(&ui, PointerKind::Press, bx, by);
    slint::platform::update_timers_and_animations();
    let pressed = render_frame(&window, 900, 700);
    let press_diff = differing_in_box(&hover, &pressed, 900, 0, 220, y0, y0 + 40);
    assert!(
        press_diff > 20,
        "pressing the brand row must repaint its pressed wash ({press_diff} px changed)"
    );
    pointer(&ui, PointerKind::Release, bx, by);

    // One target across the row: logo, gap and wordmark all go home.
    for dx in [0.0_f32, 40.0, 80.0] {
        let x = bx + dx;
        if x > 128.0 {
            break;
        }
        ui.set_view(2);
        click(&ui, x, by);
        assert_eq!(
            ui.get_view(),
            0,
            "brand row click at x={x} must go home (no dead zone)"
        );
        assert_eq!(ui.get_library(), 0, "brand row click must reset library");
    }
}

/// Evidence generator (UX-CONTRAST-01): renders the brand row in normal,
/// hover and pressed states in both themes, saves PNGs under
/// UDM_SIDEBAR_EVIDENCE_DIR when set, and prints sampled background and
/// label RGB pairs with WCAG ratios. Run explicitly:
/// `cargo test -p udm-gui sidebar_brand_states_render_evidence -- --ignored --nocapture`
#[test]
#[ignore = "evidence generator: run explicitly with UDM_SIDEBAR_EVIDENCE_DIR set"]
fn sidebar_brand_states_render_evidence() {
    let out = std::env::var_os("UDM_SIDEBAR_EVIDENCE_DIR").map(std::path::PathBuf::from);
    // Ring samples: UdmState.accent-ring on the default blue accent.
    for (theme, dark, label_rgb, ring_rgb) in [
        ("dark", true, (245, 245, 247), (144, 187, 238)),
        ("light", false, (29, 29, 31), (9, 105, 218)),
    ] {
        let (ui, window) = build_app_window(dark);
        let (bx, by) = find_brand_point(&ui);
        let by_u = by as u32;
        let sample = |pixels: &[slint::Rgb8Pixel],
                      state: &str,
                      dir: &Option<std::path::PathBuf>| {
            // Background-only point at the row's empty right end; the scan
            // hit is at the row's top edge, its center is ~20px below.
            let bg = pixel_at(pixels, 900, 200, by_u + 20);
            let fg = label_pixel(pixels, 900, by_u + 4, by_u + 36, label_rgb);
            let text_ratio = contrast_ratio(fg, bg);
            let ring_ratio = contrast_ratio(ring_rgb, bg);
            println!(
                "SIDEBAR_EVIDENCE theme={theme} state={state} bg={bg:?} label={fg:?} \
                 text_ratio={text_ratio:.2} ring_ratio={ring_ratio:.2}"
            );
            assert!(
                text_ratio >= 4.5,
                "{theme}/{state} brand label contrast {text_ratio:.2} < 4.5 (bg={bg:?} label={fg:?})"
            );
            assert!(
                ring_ratio >= 3.0,
                "{theme}/{state} focus-ring contrast {ring_ratio:.2} < 3.0 (bg={bg:?})"
            );
            if let Some(dir) = dir {
                save_png(
                    dir,
                    &format!("sidebar-brand-{theme}-{state}.png"),
                    pixels,
                    900,
                    700,
                );
            }
        };
        ui.set_view(2);
        pointer(&ui, PointerKind::Move, 850.0, 650.0);
        crate::state::test_platform::settle_animations();
        let normal = render_frame(&window, 900, 700);
        sample(&normal, "normal", &out);

        pointer(&ui, PointerKind::Move, bx, by);
        crate::state::test_platform::settle_animations();
        let hover = render_frame(&window, 900, 700);
        sample(&hover, "hover", &out);

        pointer(&ui, PointerKind::Press, bx, by);
        slint::platform::update_timers_and_animations();
        let pressed = render_frame(&window, 900, 700);
        sample(&pressed, "pressed", &out);
        pointer(&ui, PointerKind::Release, bx, by);
        drop(ui);
    }
}
