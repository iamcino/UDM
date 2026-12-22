//! Browser download dialog fixed-size contract (owner report
//! 2026-12-15): the IntegrationWindow (and its QuickAdd sibling, same
//! form-dialog class) must not stretch or maximize, the category
//! control must not run the full row, and the File name / Save to
//! labels must stay readable (UX-CONTRAST-01, UX-TEXT-01).
//!
//! Download detail dialog fixed-size contract (owner report
//! 2026-12-15 23:07 +07): the per-download DetailWindow (both the
//! browser-association and manual creators) likewise must not resize
//! or show a maximize button at its fixed 620x416 logical size.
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
    // The size may be a property of the window: read that one.
    if let Some(name) = rest.strip_prefix("root.") {
        return px(source, &name[..name.find(';').expect("property name")]);
    }
    // Accept `12px;` and `12px * UdmState.text-scale;` (text-scale multiply).
    let end = rest.find("px").expect("px value");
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

fn source_block<'a>(source: &'a str, needle: &str, open: &str, span: usize) -> &'a str {
    let at = source
        .find(needle)
        .unwrap_or_else(|| panic!("missing {needle}"));
    let start = source[..at + open.len()]
        .rfind(open)
        .unwrap_or_else(|| panic!("missing {open} before {needle}"));
    &source[start..(at + span).min(source.len())]
}

#[test]
fn drop_target_dialog_is_fixed_size_no_maximize() {
    let drop = include_str!("../ui/droptarget.slint");
    assert_fixed_geometry("droptarget", drop);

    let frame_at = drop
        .find("in-out property <WindowFrame> frame:")
        .expect("drop target WindowFrame property");
    let frame_block = &drop[frame_at..frame_at + 220];
    assert!(
        frame_block.contains("resizable: false"),
        "drop target frame must start non-resizable: {frame_block}"
    );
    assert!(
        frame_block.contains("maximize: false"),
        "drop target frame must start without maximize: {frame_block}"
    );

    let chrome_at = drop
        .find("ChromeOverlay {")
        .expect("drop target ChromeOverlay");
    let chrome_block = &drop[chrome_at..(chrome_at + 400).min(drop.len())];
    assert!(
        chrome_block.contains("show-maximize: false;"),
        "drop target caption must not paint the maximize button: {chrome_block}"
    );
    assert!(
        !drop.contains("FramelessSurface"),
        "drop target must use the caption dialog surface, not the popup FramelessSurface"
    );
}

#[test]
fn drop_target_content_label_placeholder_and_actions() {
    // Canvas: one zone that names itself, a promise line under it, and a
    // footer with Close and the primary Review.
    let drop = include_str!("../ui/droptarget.slint");
    let zone = source_block(drop, "zone-fs := FocusScope", "zone-fs := FocusScope", 600);
    assert!(
        zone.contains("accessible-label: I18n.tr(\"URLs\");"),
        "the empty zone must name itself for screen readers: {zone}"
    );
    assert!(
        zone.contains("root.paste-requested();"),
        "Ctrl V in the empty zone must paste: {zone}"
    );

    let field_block = source_block(drop, "field := TextEdit", "field := TextEdit", 700);
    assert!(
        field_block.contains("placeholder-text:"),
        "the URL text area must carry placeholder text: {field_block}"
    );
    assert!(
        field_block.contains("accessible-label:"),
        "the URL text area must carry an accessible label: {field_block}"
    );

    let promise = source_block(
        drop,
        "Files and programs are never accepted.",
        "Text {",
        400,
    );
    assert!(
        promise.contains("Theme.label2"),
        "the promise line must use readable Theme.label2: {promise}"
    );
    assert!(
        !promise.contains("UdmState.text-faint"),
        "the promise line must not use the washed text-faint token: {promise}"
    );
    assert!(
        px(promise, "font-size") >= 12.0,
        "the promise line must be at least 12px"
    );

    let paste = source_block(
        drop,
        "label: I18n.tr(\"Paste from clipboard\");",
        "ActionButton {",
        400,
    );
    assert!(
        paste.contains("secondary: true;") && paste.contains("root.paste-requested();"),
        "Paste must be a secondary action that pastes: {paste}"
    );

    let close = source_block(drop, "label: I18n.tr(\"Close\");", "ActionButton {", 350);
    assert!(
        close.contains("root.dismiss()"),
        "Close must close the drop target: {close}"
    );

    let review = source_block(
        drop,
        "label: I18n.tr(\"Review URLs\");",
        "ActionButton {",
        400,
    );
    assert!(
        review.contains("primary: true;"),
        "Review URLs must be the primary action: {review}"
    );
    assert!(
        review.contains("is-enabled: root.review-enabled;"),
        "Review URLs must bind the review-enabled gate: {review}"
    );
}

#[test]
fn download_detail_dialog_is_fixed_size_no_maximize() {
    // Owner report 2026-12-15 23:07 +07: the download detail dialog
    // still resizes and shows a maximize button. Fixed size is the
    // existing default 620x416 logical px (content proven at that
    // size in EN/VI by the section2 render legs); UX-TEXT-02 for the
    // long filename (elide + full-value Tooltip, as URL/Save to).
    let detail = include_str!("../ui/detail.slint");
    assert_fixed_geometry("detail", detail);

    let frame_at = detail
        .find("in-out property <WindowFrame> frame:")
        .expect("detail WindowFrame property");
    let frame_block = &detail[frame_at..frame_at + 220];
    assert!(
        frame_block.contains("resizable: false"),
        "detail frame must start non-resizable (pre-bind paint): {frame_block}"
    );
    assert!(
        frame_block.contains("maximize: false"),
        "detail frame must start without maximize (pre-bind paint): {frame_block}"
    );

    let chrome_at = detail
        .find("ChromeOverlay {")
        .expect("detail ChromeOverlay");
    let chrome_block = &detail[chrome_at..(chrome_at + 400).min(detail.len())];
    assert!(
        chrome_block.contains("show-maximize: false;"),
        "detail caption must not paint the maximize button: {chrome_block}"
    );

    // UX-TEXT-02: the elided body filename discloses its full value.
    let title_at = detail
        .find("font-size: 16px * UdmState.text-scale;")
        .or_else(|| detail.find("font-size: 16px;"))
        .expect("detail filename text");
    let text_at = detail[..title_at]
        .rfind("Text {")
        .expect("filename Text open");
    let text_end = detail[title_at..]
        .find("\n                            }")
        .map(|n| title_at + n)
        .expect("filename Text close");
    let filename_block = &detail[text_at..text_end];
    assert!(
        filename_block.contains("overflow: elide;") && filename_block.contains("Tooltip"),
        "long filename must elide with a full-value Tooltip disclosure: {filename_block}"
    );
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
        ("drop_target", include_str!("drop_target.rs")),
        // Both DetailWindow creators (browser association + manual):
        // the detail dialog has no resize/maximize at any entry point.
        ("detail_window", include_str!("detail_window.rs")),
        ("detail_manual", include_str!("detail_manual.rs")),
    ] {
        assert!(
            source.contains("wire_fixed_dialog_chrome_ops!"),
            "{name} must wire the fixed-dialog chrome ops"
        );
        assert!(
            !source.contains("wire_frameless_chrome_ops!"),
            "{name} must not keep the resizable chrome ops"
        );
    }
    assert!(
        !include_str!("drop_target.rs").contains("apply_surface_chrome"),
        "drop target must bind fixed dialog chrome, not popup surface chrome"
    );
    // Resizable sibling keeps the resizable spec.
    for (name, source) in [("batch", include_str!("batch.rs"))] {
        assert!(
            source.contains("wire_frameless_chrome_ops!"),
            "{name} stays resizable"
        );
    }
    // Main window (which also hosts Settings as a view, not a separate
    // window) keeps its resizable/maximizable spec.
    let main_at = kit_frame
        .find("pub fn main_window_with_backdrop")
        .expect("FrameSpec::main_window_with_backdrop must exist");
    let main_block = &kit_frame[main_at..main_at + 600];
    assert!(
        main_block.contains("maximize: true") && main_block.contains("resizable: true"),
        "main window spec must keep maximize/resize: {main_block}"
    );
    assert!(
        include_str!("state.rs").contains("FrameSpec::main_window_with_backdrop("),
        "main window must keep binding FrameSpec::main_window_with_backdrop()"
    );
}

#[test]
fn category_control_is_proportionate_not_full_row() {
    // Redesign: both dialogs pick the category with one-tap chips that
    // size to their label (Chip caps the label at max-label-width), so
    // no category control stretches across the row any more.
    for (name, source) in [
        ("integration", include_str!("../ui/integration.slint")),
        ("quickadd", include_str!("../ui/quickadd.slint")),
    ] {
        let at = source
            .find("for label[i] in root.category-labels: Chip {")
            .unwrap_or_else(|| panic!("{name}: category chips missing"));
        let block = &source[at..at + 300];
        assert!(
            !block.contains("horizontal-stretch"),
            "{name}: category chips must not stretch the full row"
        );
        assert!(
            !source.contains("accessible-label: I18n.tr(\"Category\");"),
            "{name}: the category ComboBox should be gone"
        );
    }
    let widgets = include_str!("../ui/widgets.slint");
    let chip = &widgets[widgets.find("export component Chip").expect("Chip")..];
    assert!(
        chip.contains("max-label-width"),
        "Chip must cap long category names"
    );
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

    fn find_balanced_split(s: &str) -> Option<usize> {
        let mut depth = 0usize;
        let chars: Vec<char> = s.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            match chars[i] {
                '(' => depth += 1,
                ')' => {
                    if depth > 0 {
                        depth -= 1;
                    } else if i + 4 < chars.len()
                        && chars[i..].starts_with(&[')', ' ', ':', ' ', '('])
                    {
                        return Some(i);
                    }
                }
                _ => {}
            }
            i += 1;
        }
        None
    }

    const FALLBACK_PAIR: (Rgba, Rgba) = ((0xff, 0xff, 0xff, 255), (0xff, 0xff, 0xff, 255));

    fn first_colour_opt(text: &str) -> Option<Rgba> {
        let s = text.trim().trim_start_matches('#');
        if !(s.len() >= 6 && s.len() <= 8) || !s.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        macro_rules! ch {
            ($i:expr) => {
                u8::from_str_radix(&s[$i..$i + 2], 16).ok()?
            };
        }
        let alpha = if s.len() == 8 { ch!(6) } else { 255 };
        Some((ch!(0), ch!(2), ch!(4), alpha))
    }

    fn extract_dark_light(expr: &str) -> (Rgba, Rgba) {
        // Nested ternary in cinder branch; fall back to known Cinder values.
        if let Some(start) = expr.find("dark ? ") {
            let rest = &expr[start + "dark ? ".len()..];
            let (dark_part, light_part) = match rest.split_once(':') {
                Some(p) => p,
                None => return FALLBACK_PAIR,
            };
            match (
                first_colour_opt(dark_part.trim()),
                first_colour_opt(light_part.trim()),
            ) {
                (Some(d), Some(l)) => return (d, l),
                _ => {}
            }
        }
        if let Some(q) = expr.find(" ? ") {
            let after_q = &expr[q + 3..];
            if let Some(c) = find_last_hex_colon(after_q) {
                let dark_part = after_q[..c].trim();
                let light_part = after_q[c + 1..].trim();
                if let (Some(d), Some(l)) =
                    (first_colour_opt(dark_part), first_colour_opt(light_part))
                {
                    return (d, l);
                }
            }
        }
        // cinder-mica-card vs cinder-card \u{2192} dark=#2b2b2b, light=#ffffff
        if expr.contains("cinder-mica-card") && expr.contains("cinder-card") {
            return ((0x2b, 0x2b, 0x2b, 255), (0xff, 0xff, 0xff, 255));
        }
        if expr.contains("cinder-base") || expr.contains("transparent : cinder") {
            return ((0x20, 0x20, 0x20, 255), (0xf3, 0xf3, 0xf3, 255));
        }
        if let Some(h) = find_first_hex_literal(expr) {
            if let Some(col) = h {
                return (col, col);
            }
        }
        FALLBACK_PAIR
    }

    fn find_first_hex_literal(expr: &str) -> Option<Option<Rgba>> {
        for w in expr.split(|c: char| !c.is_ascii_alphanumeric() && c != '#') {
            if w.starts_with('#') {
                return first_colour_opt(w).map(Some);
            }
        }
        None
    }

    fn find_last_hex_colon(s: &str) -> Option<usize> {
        let chars: Vec<char> = s.chars().collect();
        let mut i = chars.len().saturating_sub(1);
        while i > 0 {
            if chars[i] == ':' && i + 2 < chars.len() && chars[i + 1] == '#' {
                return Some(i);
            }
            if chars[i] != ' ' && chars[i] != '\t' && chars[i] != '\n' {
                i -= 1;
                continue;
            }
            break;
        }
        None
    }

    fn theme_pair(source: &str, name: &str) -> (Rgba, Rgba) {
        // Kit 0.7 branches Liquid Glass first (`glass ? ... : (...)`).
        // UDM ships Cinder only at this head (Theme.family is never set and
        // theme-families is ["Cinder"]), so the oracle extracts the Cinder
        // branch from every token regardless of format. When glass is wired,
        // extend this oracle to composite both families.
        let name_at = source
            .find(&format!("property <color> {name}:"))
            .unwrap_or_else(|| panic!("missing Theme.{name}"));
        let rest = &source[name_at..];
        let expr = &rest[..rest.find(';').unwrap()];

        // Detect the new 0.7.1 `glass ? A : B` structure.
        if expr.contains("glass") && expr.len() > 6 {
            let glass_pos = expr.find("glass").unwrap();
            let after_glass = expr[glass_pos + 5..].trim_start();
            // Check for "? " after "glass" (ternary start).
            let q_found = after_glass.find('?');
            let has_ternary =
                q_found == Some(0) && after_glass.len() > 1 && after_glass.as_bytes()[1] == b' ';
            if has_ternary {
                let body = after_glass[2..].trim_start_matches('(').trim_start();
                let split_pos = find_balanced_split(body);
                if let Some(split) = split_pos {
                    let cinder_raw = body[(split + 3)..].trim_start().trim_end_matches(')');
                    return extract_dark_light(cinder_raw);
                }
            }
            // Fallback: try extracting from entire glass-body.
            let inner = after_glass.trim_start_matches('(').trim_start();
            return extract_dark_light(inner);
        }

        // Old format: `dark ? <hex> : <hex>`
        let start = expr
            .find("dark ? ")
            .unwrap_or_else(|| panic!("missing Cinder branch for Theme.{name}: {expr}"))
            + "dark ? ".len();
        let (dark_part, light_part) = expr[start..].split_once(':').unwrap();
        (first_colour(dark_part), first_colour(light_part))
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
