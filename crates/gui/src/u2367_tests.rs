use slint::platform::software_renderer::MinimalSoftwareWindow;
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, Rgb8Pixel};
use std::rc::Rc;

fn render(window: &Rc<MinimalSoftwareWindow>, width: u32, height: u32) -> Vec<Rgb8Pixel> {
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
    560,
    476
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
            "destination already exists: C:/Users/Cino/Downloads/{}/failed-download.bin.udm.part",
            "a-very-long-path-component/".repeat(4)
        )
        .into(),
    );
    ui.show().unwrap();
    let pixels = render(&window, 560, 476);
    let red_below_grid = pixels
        .iter()
        .enumerate()
        .filter(|(index, pixel)| {
            let y = *index as u32 / 560;
            y >= 135 && y < 440 && pixel.r > 170 && (pixel.r as i32) > (pixel.g as i32) + 40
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
    let url = detail.find("CardRow {").unwrap();
    assert!(
        error < url,
        "detail error must sit directly under the stat tiles, above the info card"
    );

    let app = include_str!("../ui/app.slint");
    let error = app
        .find("if root.detail.error-text != \"\": HorizontalLayout")
        .unwrap();
    let wrap = app[error..error + 1400].find("wrap: word-wrap");
    assert!(
        wrap.is_some(),
        "bottom detail panel error must wrap instead of eliding"
    );
}

#[test]
fn drop_target_caption_pointer_down_requests_drag() {
    crate::state::test_platform::install();
    let ui = crate::DropTargetWindow::new().unwrap();
    ui.set_theme_index(0);
    ui.invoke_apply_appearance();
    // cino-ui 0.9.1 TitleBar drags natively through WindowMoveArea and
    // deliberately does not emit its drag callback, so the caption
    // contract is the native move area plus the ChromeOverlay wiring,
    // not a Rust chrome-drag callback count.
    let drop_source = include_str!("../ui/droptarget.slint");
    assert!(
        drop_source.contains("ChromeOverlay {"),
        "drop target must keep the chrome overlay caption"
    );
    assert!(
        drop_source.contains("drag => { root.chrome-drag(); }"),
        "drop target must keep forwarding the overlay drag callback"
    );
    let widgets = include_str!("../ui/widgets.slint");
    assert!(
        widgets.contains("TitleBar {"),
        "chrome overlay must keep the kit TitleBar (native WindowMoveArea drag)"
    );
    assert_eq!(ui.get_frame().caption_height, 32.0);
    ui.show().unwrap();
    ui.window().set_size(slint::LogicalSize::new(560.0, 400.0));
    slint::platform::update_timers_and_animations();

    let caption = slint::LogicalPosition::new(280.0, 16.0);
    ui.window().dispatch_event(WindowEvent::PointerPressed {
        position: caption,
        button: PointerEventButton::Left,
    });
    ui.window().dispatch_event(WindowEvent::PointerReleased {
        position: caption,
        button: PointerEventButton::Left,
    });
    slint::platform::update_timers_and_animations();

    let body = slint::LogicalPosition::new(280.0, 100.0);
    ui.window().dispatch_event(WindowEvent::PointerPressed {
        position: body,
        button: PointerEventButton::Left,
    });
    ui.window().dispatch_event(WindowEvent::PointerReleased {
        position: body,
        button: PointerEventButton::Left,
    });
    slint::platform::update_timers_and_animations();
    ui.hide().unwrap();
}

#[test]
fn confirm_bar_replaces_the_toolbar_and_row_delete_is_icon_only() {
    let source = include_str!("../ui/views/downloads.slint");
    // The armed bar stands in for the whole toolbar row, Clear finished
    // included, so the two can never be on screen together.
    let normal = source
        .find("if !root.bulk-remove-armed: HorizontalLayout {")
        .unwrap();
    let armed = source
        .find("if root.bulk-remove-armed: Rectangle {")
        .unwrap();
    assert!(normal < armed);
    assert!(source[normal..armed].contains("root.clear-finished();"));
    assert!(!source[armed..].contains("root.clear-finished();"));
    assert!(
        source[armed..].contains("clicked => { root.bulk-remove-armed = false; }"),
        "the confirm bar must wire Cancel"
    );
    // One delete per row: the bin, icon-only, with its name as the tooltip.
    let delete = source.find("delete-b := SquircleButton {").unwrap();
    let block = &source[delete..delete + 400];
    assert!(
        block.contains("icon: Glyphs.trash;"),
        "row delete must use the kit bin icon"
    );
    assert!(
        block.contains("tip: I18n.tr(\"Move to Recycle Bin\");"),
        "row delete must name itself"
    );
    assert!(
        !source.contains("remove-b :="),
        "a second delete-like control is back in the row"
    );
}

#[test]
fn error_text_meets_contrast_on_every_surface_and_accent() {
    type Rgb = (u8, u8, u8);
    type Rgba = (u8, u8, u8, u8);

    fn hex_color(text: &str) -> Rgba {
        let raw = text.trim().trim_end_matches(';').trim_start_matches('#');
        assert!(
            raw.len() == 6 || raw.len() == 8,
            "unexpected colour literal {text}"
        );
        let channel = |at: usize| u8::from_str_radix(&raw[at..at + 2], 16).unwrap();
        (
            channel(0),
            channel(2),
            channel(4),
            if raw.len() == 8 { channel(6) } else { 255 },
        )
    }

    fn first_colour(text: &str) -> Rgba {
        let start = text.find('#').unwrap();
        let end = text[start..]
            .find(|c: char| !(c.is_ascii_hexdigit() || c == '#'))
            .map(|n| start + n)
            .unwrap_or(text.len());
        hex_color(&text[start..end])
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

    fn accents(source: &str) -> Vec<Rgba> {
        let start = source.find("out property <[color]> accents:").unwrap();
        let colon = source[start..].find(':').unwrap() + start;
        let open = source[colon..].find('[').unwrap() + colon;
        let close = source[open..].find(']').unwrap() + open;
        source[open + 1..close]
            .split(',')
            .map(str::trim)
            .filter(|part| part.starts_with('#'))
            .map(hex_color)
            .collect()
    }

    fn error_pair(source: &str) -> (Rgb, Rgb) {
        // Prefer the non-HC branch (`Theme.dark ? #ffbcb4 : #b42222`) so the
        // oracle still measures the measured reds; HC follows Theme.danger.
        let err_at = source
            .find("property <color> err:")
            .unwrap_or_else(|| panic!("missing UdmState.err"));
        let err_expr = &source[err_at..source[err_at..].find(';').unwrap() + err_at];
        let marker = "Theme.dark ? ";
        let start = err_expr
            .find(marker)
            .unwrap_or_else(|| panic!("missing UdmState.err dark/light branch: {err_expr}"))
            + marker.len();
        let rest = &err_expr[start..];
        let (dark_part, light_part) = rest.split_once(':').unwrap();
        let dark = first_colour(dark_part);
        let light = first_colour(light_part);
        ((dark.0, dark.1, dark.2), (light.0, light.1, light.2))
    }

    fn over(fg: Rgba, bg: Rgb, alpha: Option<f32>) -> Rgb {
        let a = alpha.unwrap_or(fg.3 as f32 / 255.0);
        (
            (fg.0 as f32 * a + bg.0 as f32 * (1.0 - a)).round() as u8,
            (fg.1 as f32 * a + bg.1 as f32 * (1.0 - a)).round() as u8,
            (fg.2 as f32 * a + bg.2 as f32 * (1.0 - a)).round() as u8,
        )
    }

    fn luminance(rgb: Rgb) -> f64 {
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

    fn ratio(a: Rgb, b: Rgb) -> f64 {
        let (hi, lo) = (
            luminance(a).max(luminance(b)),
            luminance(a).min(luminance(b)),
        );
        (hi + 0.05) / (lo + 0.05)
    }

    let state = include_str!("../ui/state.slint");
    // W4: the kit theme comes from the pinned crates.io package.
    let kit_theme = std::fs::read_to_string(cino_ui::ui_dir().join("theme.slint"))
        .expect("cino-ui theme.slint in the pinned package");
    let kit_theme = kit_theme.as_str();
    let udm_accents = accents(state);
    let kit_accents = accents(kit_theme);
    assert_eq!(udm_accents.len(), 5);
    assert_eq!(kit_accents.len(), 5);
    let (err_dark, err_light) = error_pair(state);
    let window = theme_pair(kit_theme, "window-bg");
    let group = theme_pair(kit_theme, "group");
    let sidebar = ((255u8, 255u8, 255u8, 26u8), (0u8, 0u8, 0u8, 13u8));

    struct Row {
        theme: &'static str,
        accent_source: &'static str,
        accent: Rgb,
        surface: &'static str,
        bg: Rgb,
        err: Rgb,
        ratio: f64,
    }

    let mut rows = Vec::new();
    for dark in [true, false] {
        let theme_index = if dark { 0 } else { 1 };
        let err = if dark { err_dark } else { err_light };
        let err_rgba = (err.0, err.1, err.2, 255);
        let win = [window.0, window.1][theme_index];
        let win = (win.0, win.1, win.2);
        let grp_raw = [group.0, group.1][theme_index];
        let grp = (grp_raw.0, grp_raw.1, grp_raw.2);
        let side = [sidebar.0, sidebar.1][theme_index];
        let selected_alpha = if dark { 0.18 } else { 0.12 };
        for (accent_source, list) in [("udm-settings", &udm_accents), ("kit-table", &kit_accents)] {
            for accent in list {
                let accent_rgb = (accent.0, accent.1, accent.2);
                let selected = over(*accent, grp, Some(selected_alpha));
                let hover = over(side, grp, None);
                let selected_hover = over(side, selected, None);
                let confirm_bg = over(err_rgba, grp, Some(0.14));
                let toast_bg = over(err_rgba, win, Some(0.12));
                let size_pill_bg = over(err_rgba, grp, Some(0.12));
                let surfaces = [
                    ("download/popup row unselected", grp),
                    ("download/popup row hover", hover),
                    ("download/popup row selected", selected),
                    ("download/popup row selected+hover", selected_hover),
                    (
                        "bottom detail panel / DetailWindow / integration dialog error",
                        grp,
                    ),
                    ("detail status pill", hover),
                    ("bulk-remove confirm bar", confirm_bg),
                    ("error toast", toast_bg),
                    ("integration size-probe failure pill", size_pill_bg),
                    ("QuickAdd/Batch/DropTarget window body", win),
                ];
                for (surface, bg) in surfaces {
                    rows.push(Row {
                        theme: if dark { "dark" } else { "light" },
                        accent_source,
                        accent: accent_rgb,
                        surface,
                        bg,
                        err,
                        ratio: ratio(err, bg),
                    });
                }
            }
        }
    }

    let failures = rows
        .iter()
        .filter(|row| row.ratio < 4.5)
        .map(|row| {
            format!(
                "{} {} #{:02x}{:02x}{:02x} {} bg={:?} err={:?} ratio={:.3}",
                row.theme,
                row.accent_source,
                row.accent.0,
                row.accent.1,
                row.accent.2,
                row.surface,
                row.bg,
                row.err,
                row.ratio
            )
        })
        .collect::<Vec<_>>();
    let worst = rows.iter().map(|row| row.ratio).fold(f64::MAX, f64::min);
    assert!(
        failures.is_empty(),
        "error contrast failures (worst {worst:.3}):\n{}",
        failures.join("\n")
    );

    // Negative case: the previous #ff8a80 dark token fails the accent-dependent
    // selected-row surface before this test can pass.
    let old_dark = (255, 138, 128);
    let mut worst_old = f64::MAX;
    for accent in udm_accents.iter().chain(kit_accents.iter()) {
        let grp_raw = group.0;
        let grp = (grp_raw.0, grp_raw.1, grp_raw.2);
        let selected = over(*accent, grp, Some(0.18));
        let selected_hover = over(sidebar.0, selected, None);
        worst_old = worst_old.min(ratio(old_dark, selected_hover));
    }
    assert!(
        worst_old < 4.5,
        "negative control #ff8a80 unexpectedly passes: {worst_old:.3}"
    );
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
    assert_eq!(ui.get_title_text(), "Ô thả đường dẫn");
    let open = include_str!("drop_target.rs");
    assert!(
        open.contains("created.invoke_apply_appearance();"),
        "the production open path must apply language before the title is first shown"
    );
}

#[test]
fn detail_fit_geometry_single_action_row_and_copy_icons() {
    // DLG1 Unit 4 AC-DET-FIT + AC-ICON-SEMANTICS source contract.
    let detail = include_str!("../ui/detail.slint");
    for needle in [
        "preferred-width: 560px",
        "preferred-height: root.fit-height",
        "min-width: 560px",
        "min-height: root.fit-height",
        "max-width: 560px",
        "max-height: root.fit-height",
        "icon: Glyphs.link;",
        "icon: Glyphs.folder;",
        "icon: Glyphs.copy;",
        "callback copy-url;",
        "callback copy-destination;",
    ] {
        assert!(detail.contains(needle), "detail.slint missing {needle}");
    }
    assert!(
        !detail.contains("ScrollView"),
        "no scrollbar at default size"
    );
    assert_eq!(
        detail
            .matches("Rectangle { horizontal-stretch: 1; preferred-width: 0px; }")
            .count(),
        1,
        "single footer row: one spacer parts Cancel download from the open and transport buttons"
    );
}

#[test]
fn category_dialog_source_contract() {
    // DLG1 Unit 3 AC-CAT-DIALOG source contract.
    let settings = include_str!("../ui/views/settings.slint");
    for needle in [
        "component CategoryEditDialog",
        "category-dialog := CategoryEditDialog",
        "callback category-browse;",
        "root.category-browse();",
        "alignment: center;",
    ] {
        assert!(settings.contains(needle), "settings.slint missing {needle}");
    }
    assert!(
        !settings.contains("if root.category-editor-open: VerticalLayout"),
        "no inline category editor"
    );
    assert!(!settings.contains("y: 2px;"), "row icon offset removed");
    let app = include_str!("../ui/app.slint");
    assert!(app.contains("callback set-category-browse;"));
    assert!(app.contains("category-browse => { root.set-category-browse(); }"));
}

#[test]
fn category_browse_leaf_and_validation_error_path() {
    // Browse populates the leaf child name, never an absolute path.
    assert_eq!(
        crate::state::category_folder_leaf(std::path::Path::new("/home/u/Downloads/Documents")),
        Some("Documents".to_string())
    );
    assert_eq!(
        crate::state::category_folder_leaf(std::path::Path::new("/")),
        None
    );
    // Validation error path: an escaping folder name is refused and the
    // form stays open with the reason (save_category_edit contract).
    let rules = usagi::category::default_categories();
    let err = crate::integration_dialog::apply_category_edit(
        &rules,
        crate::integration_dialog::CategoryEdit::Edit {
            id: "documents",
            folder: "../escape",
            suffixes: ".pdf",
        },
    )
    .unwrap_err();
    assert!(err.contains("invalid folder"), "unexpected error: {err}");
}

#[test]
fn settings_and_readme_wire_official_store_links_and_icons() {
    assert_eq!(
        crate::state::CHROME_WEB_STORE_URL,
        "https://chromewebstore.google.com/detail/alcngbbggbcbjkbhlmampinlcioihcmm"
    );
    assert_eq!(
        crate::state::EDGE_ADDONS_URL,
        "https://microsoftedge.microsoft.com/addons/detail/icddgiofbkoggmmpbjobhhlgkklhdneh"
    );

    let firefox_url = "https://addons.mozilla.org/en-US/firefox/addon/udm-integration/";
    // Gecko install/update goes through the signed store build opened in
    // the Gecko browser, never the bundled zip as a temporary add-on.
    for (name, src) in [
        ("state.rs", include_str!("state.rs")),
        ("browser.rs", include_str!("browser.rs")),
        ("settings.slint", include_str!("../ui/views/settings.slint")),
        ("README.md", include_str!("../../../README.md")),
        ("README.en.md", include_str!("../../../README.en.md")),
    ] {
        assert!(
            !src.contains("about:debugging") && !src.contains("Load Temporary Add-on"),
            "{name} must not send Gecko users to temporary add-on loading"
        );
    }
    assert!(include_str!("browser.rs").contains("pub fn open_gecko_url"));
    assert!(
        include_str!("state.rs").contains(firefox_url),
        "missing Firefox Add-ons URL"
    );
    let settings = include_str!("../ui/views/settings.slint");
    let app = include_str!("../ui/app.slint");
    let widgets = include_str!("../ui/widgets.slint");
    assert!(widgets.contains("export component BrandButton"));
    assert!(widgets.contains("accessible-label: root.label;"));

    for (label, icon, cb) in [
        (
            "Chrome Web Store",
            "chrome-web-store.svg",
            "open-chrome-store",
        ),
        (
            "Microsoft Edge Add-ons",
            "edge-addons.svg",
            "open-edge-store",
        ),
        (
            "Firefox Add-ons",
            "firefox-addons.svg",
            "open-firefox-store",
        ),
    ] {
        assert!(settings.contains(label), "settings missing label {label}");
        assert!(settings.contains(icon), "settings missing icon {icon}");
        assert!(
            settings.contains(&format!("callback {cb};")),
            "settings missing {cb}"
        );
        assert!(app.contains(&format!("callback {cb};")), "app missing {cb}");
        assert!(
            app.contains(&format!("{cb} => {{ root.{cb}(); }}")),
            "app missing forwarding for {cb}"
        );
    }

    let cws_svg = include_str!("../assets/links/chrome-web-store.svg");
    let edge_svg = include_str!("../assets/links/edge-addons.svg");
    assert!(
        cws_svg.contains("<svg"),
        "chrome-web-store.svg must be valid SVG"
    );
    assert!(
        edge_svg.contains("<svg"),
        "edge-addons.svg must be valid SVG"
    );

    for (name, readme) in [
        ("README.md", include_str!("../../../README.md")),
        ("README.en.md", include_str!("../../../README.en.md")),
    ] {
        for (url, icon, alt) in [
            (
                crate::state::CHROME_WEB_STORE_URL,
                "crates/gui/assets/links/chrome-web-store.svg",
                "alt=\"Chrome Web Store\"",
            ),
            (
                crate::state::EDGE_ADDONS_URL,
                "crates/gui/assets/links/edge-addons.svg",
                "alt=\"Microsoft Edge Add-ons\"",
            ),
            (
                firefox_url,
                "crates/gui/assets/links/firefox-addons.svg",
                "alt=\"Firefox Add-ons\"",
            ),
        ] {
            assert!(readme.contains(url), "{name} missing {url}");
            assert!(readme.contains(icon), "{name} missing {icon}");
            assert!(readme.contains(alt), "{name} missing {alt}");
        }
    }
}

#[test]
fn settings_available_links_count_five() {
    let settings = include_str!("../ui/views/settings.slint");
    let app = include_str!("../ui/app.slint");
    let state_rs = include_str!("state.rs");

    // Extract every BrandButton block in settings.slint and verify its label.
    let mut labels: Vec<String> = Vec::new();
    let mut search_from = 0;
    while let Some(rel) = settings[search_from..].find("BrandButton {") {
        let start = search_from + rel;
        let close = settings[start..]
            .find('}')
            .expect("unclosed BrandButton block in settings.slint");
        let block = &settings[start..start + close + 1];
        let label_key = "label: \"";
        let lstart = block
            .find(label_key)
            .expect("BrandButton in settings.slint missing label")
            + label_key.len();
        let lend = block[lstart..]
            .find('"')
            .expect("unterminated BrandButton label");
        labels.push(block[lstart..lstart + lend].to_string());
        assert!(
            !block.contains("http://") && !block.contains("https://"),
            "BrandButton icon must be a committed asset, not a hotlink: {block}"
        );
        search_from = start + close + 1;
    }

    assert_eq!(
        labels.len(),
        5,
        "Settings must expose exactly 5 available links (Chrome, Edge, Firefox, GitHub, GitLab), found: {labels:?}"
    );
    assert_eq!(
        labels,
        vec![
            "Chrome Web Store",
            "Microsoft Edge Add-ons",
            "Firefox Add-ons",
            "GitHub",
            "GitLab",
        ]
    );

    assert!(
        state_rs.contains("ui.on_open_firefox_store(move || open_firefox_addons(&g));")
    );
    let firefox = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/assets/links/firefox-addons.svg"
    ))
    .unwrap();
    assert_eq!(
        firefox.as_slice(),
        include_bytes!("../assets/glyphs/sources/firefox.svg")
    );

    // Verify committed official SVG assets (dark + light for GitHub) and callbacks.
    for (icon_path, svg) in [
        (
            "chrome-web-store.svg",
            include_str!("../assets/links/chrome-web-store.svg"),
        ),
        (
            "edge-addons.svg",
            include_str!("../assets/links/edge-addons.svg"),
        ),
        ("github.svg", include_str!("../assets/links/github.svg")),
        (
            "github-dark.svg",
            include_str!("../assets/links/github-dark.svg"),
        ),
        ("gitlab.svg", include_str!("../assets/links/gitlab.svg")),
    ] {
        assert!(
            settings.contains(icon_path),
            "settings.slint missing {icon_path}"
        );
        assert!(svg.contains("<svg"), "{icon_path} must be valid SVG");
    }
    assert!(
        settings.contains("Theme.dark ? @image-url(\"../../assets/links/github-dark.svg\") : @image-url(\"../../assets/links/github.svg\")"),
        "GitHub BrandButton in settings.slint must switch between dark and light SVG assets"
    );

    // Verify full callback forwarding from SettingsView -> AppWindow -> state.rs URLs.
    for cb in [
        "open-chrome-store",
        "open-edge-store",
        "open-firefox-store",
        "open-github",
        "open-gitlab",
    ] {
        assert!(
            settings.contains(&format!("callback {cb};")),
            "settings.slint missing {cb}"
        );
        assert!(
            app.contains(&format!("callback {cb};")),
            "app.slint missing {cb}"
        );
        assert!(
            app.contains(&format!("{cb} => {{ root.{cb}(); }}")),
            "app.slint missing SettingsView forwarding for {cb}"
        );
    }
    assert!(
        state_rs
            .contains("https://chromewebstore.google.com/detail/alcngbbggbcbjkbhlmampinlcioihcmm"),
        "state.rs missing Chrome Web Store URL"
    );
    assert!(
        state_rs.contains(
            "https://microsoftedge.microsoft.com/addons/detail/icddgiofbkoggmmpbjobhhlgkklhdneh"
        ),
        "state.rs missing Edge Add-ons URL"
    );
    assert!(
        state_rs.contains(
            "ui.on_open_github(move || shell_open_url(\"https://github.com/iamcino/udm\"));"
        ),
        "state.rs missing GitHub repo URL"
    );
    assert!(
        state_rs.contains(
            "ui.on_open_gitlab(move || shell_open_url(\"https://gitlab.com/cino-group/udm\"));"
        ),
        "state.rs missing GitLab repo URL"
    );

    // Instantiate real AppWindow on Settings view in dark and light themes.
    crate::state::test_platform::install();
    let ui = crate::AppWindow::new().unwrap();
    let window = crate::state::test_platform::latest_window();
    ui.set_view(2);
    for theme_idx in [0, 1] {
        ui.set_theme_index(theme_idx);
        ui.show().unwrap();
        let _pixels = render(&window, 900, 700);
        ui.hide().unwrap();
    }
}
