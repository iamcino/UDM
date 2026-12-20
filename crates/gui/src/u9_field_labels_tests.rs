//! U9 field-label source-leg tests: every text input in QuickAdd,
//! Integration (Add Download) and the Add view exposes a UIA name equal
//! to its visible label. include_str! pins the .slint sources.

fn input_blocks(src: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut offset = 0usize;
    for line in src.split_inclusive('\n') {
        let trimmed = line.trim_start().trim_end_matches(['\r', '\n']);
        let opens = (trimmed.ends_with("TextField {") || trimmed.contains(":= TextField {")
            || trimmed.ends_with("TextEdit {") || trimmed.contains(":= TextEdit {"))
            && !trimmed.starts_with("import");
        if opens {
            let start = src[offset..].find('{').map(|i| offset + i).unwrap();
            let mut depth = 0usize;
            let mut end = start;
            for (i, c) in src[start..].char_indices() {
                match c {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            end = start + i + 1;
                            break;
                        }
                    }
                    _ => {}
                }
            }
            blocks.push(src[start..end].to_string());
        }
        offset += line.len();
    }
    blocks
}

/// The name a text input gives screen readers: `accessible-label` on an
/// app element, or `label` on cino-ui's TextField, which puts it (and the
/// text-input role) on its inner TextInput. Setting the role on the
/// TextField as well makes Slint warn that the text is exposed twice.
fn label_of(block: &str) -> Option<String> {
    block.lines().find_map(|l| {
        let t = l.trim();
        t.strip_prefix("accessible-label:")
            .or_else(|| t.strip_prefix("label:"))
            .map(|v| v.trim().trim_end_matches(';').to_string())
    })
}

fn names_via_kit_label(block: &str) -> bool {
    block.lines().any(|l| l.trim().starts_with("label:"))
}

fn visible_key(src: &str, key: &str) -> bool {
    let needle = format!("I18n.tr(\"{key}\")");
    src.lines().any(|l| {
        let t = l.trim();
        if t.starts_with("accessible-") || t.starts_with("field-label:") {
            return false;
        }
        t.starts_with(&format!("label: {needle}"))
            || t.starts_with(&format!("text: {needle}"))
            || t.starts_with(&format!("placeholder: {needle}"))
            || l.contains(&format!("{{ label: {needle}"))
            || l.contains(&format!("{{ text: {needle}"))
    })
}

fn assert_blocks(
    file: &str,
    blocks: &[String],
    expected: &[&str],
) {
    assert_eq!(
        blocks.len(),
        expected.len(),
        "{file}: expected {} text input blocks, found {}",
        expected.len(),
        blocks.len()
    );
    for (i, (block, want)) in blocks.iter().zip(expected.iter()).enumerate() {
        let got = label_of(block).unwrap_or_else(|| {
            panic!("{file}: text input #{} has no accessible-label", i + 1)
        });
        assert_eq!(
            &got, want,
            "{file}: text input #{} accessible-label mismatch",
            i + 1
        );
        if names_via_kit_label(block) {
            assert!(
                !block.contains("accessible-role: text-input"),
                "{file}: text input #{} sets accessible-role on a kit TextField; its inner TextInput already has it",
                i + 1
            );
        } else {
            assert!(
                block.contains("accessible-role: text-input"),
                "{file}: text input #{} missing accessible-role: text-input",
                i + 1
            );
        }
    }
}

const QUICKADD: &str = include_str!("../ui/quickadd.slint");
const INTEGRATION: &str = include_str!("../ui/integration.slint");
const ADDVIEW: &str = include_str!("../ui/views/add.slint");
const DETAIL: &str = include_str!("../ui/detail.slint");

#[test]
fn u9_quickadd_text_inputs_named_by_visible_label() {
    assert_blocks(
        "quickadd.slint",
        &input_blocks(QUICKADD),
        &[
            "I18n.tr(\"URL\")",
            "I18n.tr(\"File name\")",
            "I18n.tr(\"Save to\")",
            "I18n.tr(\"Description (optional)\")",
            "I18n.tr(\"Segments\")",
            "I18n.tr(\"Checksum (sha256:..., optional)\")",
        ],
    );
}

#[test]
fn u9_integration_text_inputs_named_by_visible_label() {
    assert_blocks(
        "integration.slint",
        &input_blocks(INTEGRATION),
        &["root.field-label", "I18n.tr(\"File name\")"],
    );
    assert!(
        INTEGRATION.contains("field-label: I18n.tr(\"Save to\");"),
        "integration.slint: DialogPathPicker call site missing field-label: I18n.tr(\"Save to\");"
    );
    assert!(
        INTEGRATION.contains("SectionTitle { label: I18n.tr(\"Save to\"); }"),
        "integration.slint: missing SectionTitle {{ label: I18n.tr(\"Save to\"); }}"
    );
}

#[test]
fn u9_addview_text_inputs_named_by_visible_label() {
    assert_blocks(
        "views/add.slint",
        &input_blocks(ADDVIEW),
        &[
            "I18n.tr(\"URLs, one per line\")",
            "I18n.tr(\"Save to\")",
            "I18n.tr(\"Expected checksum (optional)\")",
        ],
    );
}

#[test]
fn u9_input_blocks_crlf_stable() {
    let crlf = QUICKADD.replace('\n', "\r\n");
    let lf_labels: Vec<_> = input_blocks(QUICKADD).iter().map(|b| label_of(b)).collect();
    let crlf_labels: Vec<_> = input_blocks(&crlf).iter().map(|b| label_of(b)).collect();
    assert_eq!(lf_labels, crlf_labels, "input_blocks drift on CRLF source");
}

#[test]
fn u9_no_generic_text_field_label() {
    for (file, src) in [
        ("quickadd.slint", QUICKADD),
        ("integration.slint", INTEGRATION),
        ("views/add.slint", ADDVIEW),
        ("detail.slint", DETAIL),
    ] {
        assert!(
            !src.contains("accessible-label: \"Text field\""),
            "{file}: still uses generic accessible-label \"Text field\""
        );
    }
    for (file, src, keys) in [
        (
            "quickadd.slint",
            QUICKADD,
            vec![
                "File name",
                "Save to",
                "Description (optional)",
                "Segments",
                "Checksum (sha256:..., optional)",
            ],
        ),
        ("integration.slint", INTEGRATION, vec!["File name", "Save to"]),
        (
            "views/add.slint",
            ADDVIEW,
            vec!["URLs, one per line", "Save to", "Expected checksum (optional)"],
        ),
    ] {
        for key in keys {
            assert!(
                visible_key(src, key),
                "{file}: key \"{key}\" not visible as label/text/placeholder"
            );
        }
    }
}