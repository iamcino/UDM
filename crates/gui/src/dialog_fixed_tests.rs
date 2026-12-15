//! Browser download dialog fixed-size contract (owner report
//! 2026-12-15): the IntegrationWindow (and its QuickAdd sibling, same
//! form-dialog class) must not stretch or maximize, the category
//! control must not run the full row, and the File name / Save to
//! labels must stay readable (UX-CONTRAST-01, UX-TEXT-01).
//!
//! Expected values derive from the named layout blocks in the .slint
//! sources and the pinned kit theme tokens, never from constants
//! copied out of the code under test.

fn px(source: &str, key: &str) -> f64 {
    let marker = format!("{key}: ");
    let start = source
        .find(&marker)
        .unwrap_or_else(|| panic!("missing {key}"))
        + marker.len();
    let rest = &source[start..];
    let end = rest.find("px;").expect("px value");
    rest[..end].trim().parse().expect("numeric px")
}

fn assert_fixed_geometry(name: &str, source: &str) {
    // Geometry keys also appear in composed rows above the window
    // component; only the window block carries the size contract.
    let start = source.find("inherits Window {").expect("window component");
    let source = &source[start..];
    let (pw, ph) = (
        px(source, "preferred-width"),
        px(source, "preferred-height"),
    );
    assert_eq!(
        px(source, "min-width"),
        pw,
        "{name}: min-width must equal preferred-width"
    );
    assert_eq!(
        px(source, "max-width"),
        pw,
        "{name}: max-width must equal preferred-width"
    );
    assert_eq!(
        px(source, "min-height"),
        ph,
        "{name}: min-height must equal preferred-height"
    );
    assert_eq!(
        px(source, "max-height"),
        ph,
        "{name}: max-height must equal preferred-height"
    );
    assert!(
        !source.contains("100000px"),
        "{name}: the resizable 100000px cap must be gone (min < max is the winit resizable flag)"
    );
}

#[test]
fn browser_download_dialog_is_fixed_size_no_maximize() {
    assert_fixed_geometry("integration", include_str!("../ui/integration.slint"));
}

#[test]
fn quickadd_sibling_dialog_is_fixed_size_no_maximize() {
    assert_fixed_geometry("quickadd", include_str!("../ui/quickadd.slint"));
}

#[test]
fn fixed_dialogs_bind_the_fixed_frame_spec() {
    // Native layer: kit bind_frame ORs WS_OVERLAPPEDWINDOW (thick frame
    // + maximize box) into every caption window, so the fixed dialogs
    // must bind a spec with maximize/resizable off AND strip the style
    // bits after install. Slint min = max alone does not remove the
    // native affordance.
    let kit_frame = include_str!("kit_frame.rs");
    let fixed = kit_frame
        .find("pub fn fixed_dialog()")
        .expect("FrameSpec::fixed_dialog must exist");
    let block = &kit_frame[fixed..fixed + 400];
    assert!(
        block.contains("maximize: false"),
        "fixed_dialog must disable maximize"
    );
    assert!(
        block.contains("resizable: false"),
        "fixed_dialog must disable resize"
    );

    let win32 = include_str!("win32_theme.rs");
    assert!(
        win32.contains("WS_THICKFRAME") && win32.contains("WS_MAXIMIZEBOX"),
        "win32_theme must strip WS_THICKFRAME/WS_MAXIMIZEBOX for fixed dialogs"
    );
    assert!(
        win32.contains("SWP_FRAMECHANGED"),
        "style strip must be followed by SWP_FRAMECHANGED"
    );

    for (name, source) in [
        ("integration_dialog", include_str!("integration_dialog.rs")),
        ("quick_add", include_str!("quick_add.rs")),
    ] {
        assert!(
            source.contains("wire_fixed_dialog_chrome_ops!"),
            "{name} must wire the fixed-dialog chrome ops"
        );
    }
    // Resizable siblings keep the resizable spec.
    for (name, source) in [
        ("detail_window", include_str!("detail_window.rs")),
        ("batch", include_str!("batch.rs")),
    ] {
        assert!(
            source.contains("wire_frameless_chrome_ops!"),
            "{name} stays resizable"
        );
    }
}

fn category_combo_block(source: &str) -> &str {
    let start = source
        .find("model: root.category-labels;")
        .expect("category ComboBox");
    let block_start = source[..start].rfind("ComboBox {").expect("ComboBox open");
    &source[block_start..start]
}

#[test]
fn category_control_is_proportionate_not_full_row() {
    // Longest built-in label: EN "Disk images" / VI "Chu\u{1b0}\u{1a1}ng tr\u{00ec}nh"
    // (12 chars). At the 13px dialog font that is ~90px of text; with
    // field padding and the chevron slot the control needs ~150px.
    // 200px covers custom names up to ~24 chars and stays well under
    // the 488px inner row (560 - 32 page padding - 24 card padding -
    // 8 spacing - 28 "+" button).
    for (name, source) in [
        ("integration", include_str!("../ui/integration.slint")),
        ("quickadd", include_str!("../ui/quickadd.slint")),
    ] {
        let block = category_combo_block(source);
        assert!(
            !block.contains("horizontal-stretch"),
            "{name}: category ComboBox must not stretch the full row"
        );
        let width = px(block, "width");
        assert!(
            (160.0..=240.0).contains(&width),
            "{name}: category width {width}px outside the proportionate 160..=240 bound"
        );
    }
}

#[test]
fn section_labels_are_readable_size_and_contrast() {
    let widgets = include_str!("../ui/widgets.slint");
    let start = widgets
        .find("component SectionTitle")
        .expect("SectionTitle component");
    let block = &widgets[start..start + 700];
    let size = px(block, "font-size");
    assert!(
        size >= 13.0,
        "SectionTitle font-size {size}px below the 13px dialog body size"
    );
    assert!(
        block.contains("color: Theme.label2;"),
        "SectionTitle must use Theme.label2, not the washed text-faint token"
    );

    // Contrast of Theme.label2 on the surfaces the labels sit on
    // (group card in the browser dialog, window-bg in quick-add),
    // computed from the pinned kit theme tokens.
    type Rgba = (u8, u8, u8, u8);
    fn first_colour(text: &str) -> Rgba {
        let start = text.find('#').unwrap();
        let end = text[start..]
            .find(|c: char| !(c.is_ascii_hexdigit() || c == '#'))
            .map(|n| start + n)
            .unwrap_or(text.len());
        let raw = &text[start + 1..end];
        let channel = |at: usize| u8::from_str_radix(&raw[at..at + 2], 16).unwrap();
        (
            channel(0),
            channel(2),
            channel(4),
            if raw.len() == 8 { channel(6) } else { 255 },
        )
    }
    fn theme_pair(source: &str, name: &str) -> (Rgba, Rgba) {
        let marker = format!("{name}: dark ? ");
        let start = source
            .find(&marker)
            .unwrap_or_else(|| panic!("missing Theme.{name}"))
            + marker.len();
        let (dark, light) = source[start..].split_once(':').unwrap();
        (first_colour(dark), first_colour(light))
    }
    fn over(fg: Rgba, bg: (u8, u8, u8)) -> (u8, u8, u8) {
        let a = fg.3 as f32 / 255.0;
        (
            (fg.0 as f32 * a + bg.0 as f32 * (1.0 - a)).round() as u8,
            (fg.1 as f32 * a + bg.1 as f32 * (1.0 - a)).round() as u8,
            (fg.2 as f32 * a + bg.2 as f32 * (1.0 - a)).round() as u8,
        )
    }
    fn luminance(rgb: (u8, u8, u8)) -> f64 {
        let channel = |v: u8| {
            let x = v as f64 / 255.0;
            if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(rgb.0) + 0.7152 * channel(rgb.1) + 0.0722 * channel(rgb.2)
    }
    fn ratio(a: (u8, u8, u8), b: (u8, u8, u8)) -> f64 {
        let (hi, lo) = (
            luminance(a).max(luminance(b)),
            luminance(a).min(luminance(b)),
        );
        (hi + 0.05) / (lo + 0.05)
    }

    let kit_theme = std::fs::read_to_string(cino_ui::ui_dir().join("theme.slint"))
        .expect("cino-ui theme.slint in the pinned package");
    let label2 = theme_pair(&kit_theme, "label2");
    for (surface, pair) in [
        ("group", theme_pair(&kit_theme, "group")),
        ("window-bg", theme_pair(&kit_theme, "window-bg")),
    ] {
        for (theme, fg, bg) in [("dark", label2.0, pair.0), ("light", label2.1, pair.1)] {
            let bg = (bg.0, bg.1, bg.2);
            let r = ratio(over(fg, bg), bg);
            assert!(
                r >= 4.5,
                "label2 on {surface} ({theme}) contrast {r:.2} below UX-CONTRAST-01 4.5"
            );
        }
    }
}
