//! UDM 0.7.0 capture rules (Yumi package, Cino split 2026-12-12 21:31).
//! U4: the extension sends facts, UDM decides. Every decision lives in
//! the core matcher here; the GUI only applies the verdict.

use usagi::capture::{
    browser_of_caller, decide, default_decision, validate_capture_rules, CaptureAction,
    CaptureFacts, CaptureRule,
};
use usagi::config::Settings;
use usagi::integration::IntegrationIntent;

fn rule(id: &str, action: CaptureAction) -> CaptureRule {
    CaptureRule {
        id: id.to_string(),
        action,
        ..Default::default()
    }
}

fn facts<'a>(
    url: &'a str,
    filename: Option<&'a str>,
    browser: Option<&'a str>,
) -> CaptureFacts<'a> {
    CaptureFacts {
        url,
        filename,
        browser,
    }
}

fn settings_with(rules: &[CaptureRule]) -> Settings {
    let mut s = Settings::default();
    s.capture_rules = Some(rules.to_vec());
    s.sanitize();
    s
}

#[test]
fn defaults_keep_the_pre_070_behaviour_of_asking_every_time() {
    let s = Settings::default();
    assert!(s.capture_enabled);
    assert!(s.ask_before_capture);
    assert_eq!(s.capture_rules, None);
    let v = decide(
        &s,
        &facts("https://example.com/a.zip", Some("a.zip"), Some("chrome")),
    );
    assert_eq!(v.action, CaptureAction::Ask);
    assert_eq!(v.rule_id, None);
}

#[test]
fn capture_disabled_ignores_even_a_capture_rule() {
    let mut s = settings_with(&[{
        let mut r = rule("take", CaptureAction::Capture);
        r.url_contains = Some("example".into());
        r
    }]);
    s.capture_enabled = false;
    let v = decide(&s, &facts("https://example.com/a.zip", Some("a.zip"), None));
    assert_eq!(v.action, CaptureAction::Ignore);
    assert_eq!(v.rule_id, None, "the global switch outranks every rule");
}

#[test]
fn no_rule_matches_and_the_ask_toggle_decides_the_fallback() {
    let s_on = Settings::default();
    let mut s_off = Settings::default();
    s_off.ask_before_capture = false;
    let f = facts("https://example.com/a.zip", Some("a.zip"), Some("firefox"));
    assert_eq!(decide(&s_on, &f).action, CaptureAction::Ask);
    assert_eq!(decide(&s_off, &f).action, CaptureAction::Capture);
}

#[test]
fn rules_are_evaluated_in_order_and_the_first_match_wins() {
    let mut ask = rule("ask-first", CaptureAction::Ask);
    ask.url_contains = Some("example".into());
    let mut ignore = rule("ignore-second", CaptureAction::Ignore);
    ignore.url_contains = Some("example".into());
    let s = settings_with(&[ask.clone(), ignore.clone()]);
    let v = decide(&s, &facts("https://example.com/a.zip", Some("a.zip"), None));
    assert_eq!(v.action, CaptureAction::Ask);
    assert_eq!(v.rule_id.as_deref(), Some("ask-first"));
    // Reordering flips the verdict: order, not action strength, resolves ties.
    let s = settings_with(&[ignore, ask]);
    let v = decide(&s, &facts("https://example.com/a.zip", Some("a.zip"), None));
    assert_eq!(v.action, CaptureAction::Ignore);
    assert_eq!(v.rule_id.as_deref(), Some("ignore-second"));
}

#[test]
fn predicates_within_one_rule_are_anded() {
    let mut r = rule("narrow", CaptureAction::Ignore);
    r.host = Some("example.com".into());
    r.filename_suffix = Some(".zip".into());
    let s = settings_with(&[r]);
    let both = decide(&s, &facts("https://example.com/a.zip", Some("a.zip"), None));
    assert_eq!(both.action, CaptureAction::Ignore);
    let wrong_name = decide(&s, &facts("https://example.com/a.7z", Some("a.7z"), None));
    assert_eq!(
        wrong_name.action,
        CaptureAction::Ask,
        "suffix fails, rule misses"
    );
    let wrong_host = decide(&s, &facts("https://other.com/a.zip", Some("a.zip"), None));
    assert_eq!(
        wrong_host.action,
        CaptureAction::Ask,
        "host fails, rule misses"
    );
}

#[test]
fn host_wildcard_covers_the_apex_and_real_subdomains_only() {
    let mut r = rule("wild", CaptureAction::Ignore);
    r.host = Some("*.example.com".into());
    let s = settings_with(&[r]);
    for hit in [
        "https://example.com/a",
        "https://dl.example.com/a",
        "https://a.b.example.com/a",
    ] {
        assert_eq!(
            decide(&s, &facts(hit, None, None)).action,
            CaptureAction::Ignore,
            "{hit} should match the wildcard"
        );
    }
    for miss in [
        "https://notexample.com/a",
        "https://example.com.evil.test/a",
        "https://other.org/a",
    ] {
        assert_eq!(
            decide(&s, &facts(miss, None, None)).action,
            CaptureAction::Ask,
            "{miss} must not match the wildcard"
        );
    }
}

#[test]
fn matching_is_case_insensitive_across_url_host_suffix_and_hint() {
    let mut r = rule("mixed", CaptureAction::Ignore);
    r.url_contains = Some("MEDIA/File".into());
    r.filename_suffix = Some(".ZIP".into());
    let s = settings_with(&[r]);
    let v = decide(
        &s,
        &facts(
            "https://EXample.com/media/file/archive.zip",
            Some("Archive.ZIP"),
            None,
        ),
    );
    assert_eq!(v.action, CaptureAction::Ignore);
}

#[test]
fn a_suffix_rule_needs_a_filename_to_hit() {
    let mut r = rule("sfx", CaptureAction::Ignore);
    r.filename_suffix = Some(".exe".into());
    let s = settings_with(&[r]);
    assert_eq!(
        decide(&s, &facts("https://example.com/setup.exe", None, None)).action,
        CaptureAction::Ask,
        "no filename fact, the suffix predicate cannot fire"
    );
    assert_eq!(
        decide(
            &s,
            &facts("https://example.com/setup.exe", Some("setup.exe"), None)
        )
        .action,
        CaptureAction::Ignore
    );
}

#[test]
fn browser_predicate_reads_the_paired_caller_family() {
    assert_eq!(browser_of_caller("chrome:abc123ext"), Some("chrome"));
    assert_eq!(browser_of_caller("firefox:ext-id"), Some("firefox"));
    assert_eq!(browser_of_caller("chrome:"), Some("chrome"));
    assert_eq!(browser_of_caller("chrome"), None);
    assert_eq!(browser_of_caller("safari:x"), None);
    assert_eq!(browser_of_caller(""), None);

    let mut r = rule("ff-only", CaptureAction::Ignore);
    r.browser = Some("Firefox".into());
    let s = settings_with(&[r]);
    assert_eq!(
        decide(
            &s,
            &facts("https://example.com/a", Some("a"), Some("firefox"))
        )
        .action,
        CaptureAction::Ignore
    );
    assert_eq!(
        decide(
            &s,
            &facts("https://example.com/a", Some("a"), Some("chrome"))
        )
        .action,
        CaptureAction::Ask
    );
    assert_eq!(
        decide(&s, &facts("https://example.com/a", Some("a"), None)).action,
        CaptureAction::Ask
    );
}

#[test]
fn validate_rejects_malformed_rule_sets() {
    // Empty id.
    assert!(validate_capture_rules(&[rule("", CaptureAction::Ignore)]).is_err());
    // Duplicate ids.
    assert!(validate_capture_rules(&[
        rule("dup", CaptureAction::Ignore),
        rule("dup", CaptureAction::Capture),
    ])
    .is_err());
    // A rule with no predicate at all would swallow every download.
    assert!(validate_capture_rules(&[rule("catchall", CaptureAction::Ignore)]).is_err());
    // Unknown browser family.
    let mut bad_browser = rule("b", CaptureAction::Ignore);
    bad_browser.browser = Some("safari".into());
    assert!(validate_capture_rules(&[bad_browser]).is_err());
    // A blank predicate value is not a predicate.
    let mut blank = rule("blank", CaptureAction::Ignore);
    blank.host = Some("   ".into());
    assert!(validate_capture_rules(&[blank]).is_err());
    // A wildcard that is only a wildcard dot.
    let mut bare_wild = rule("bare", CaptureAction::Ignore);
    bare_wild.host = Some("*.".into());
    assert!(validate_capture_rules(&[bare_wild]).is_err());
    // A suffix that carries a path separator.
    let mut sepsfx = rule("sepsfx", CaptureAction::Ignore);
    sepsfx.filename_suffix = Some(".a/b".into());
    assert!(validate_capture_rules(&[sepsfx]).is_err());
}

#[test]
fn validate_normalizes_host_suffix_and_browser_shapes() {
    let mut r = rule("norm", CaptureAction::Ignore);
    r.host = Some("*.Example.COM".into());
    r.filename_suffix = Some("ZIP".into());
    r.browser = Some("Chrome".into());
    let out = validate_capture_rules(&[r.clone()]).unwrap();
    assert_eq!(out[0].host.as_deref(), Some("*.example.com"));
    assert_eq!(out[0].filename_suffix.as_deref(), Some(".zip"));
    assert_eq!(out[0].browser.as_deref(), Some("chrome"));
    // The normalized rule still matches the raw-shaped facts.
    let s = settings_with(&out);
    assert_eq!(
        decide(
            &s,
            &facts(
                "https://EXAMPLE.com/x/file.zip",
                Some("file.zip"),
                Some("chrome")
            )
        )
        .action,
        CaptureAction::Ignore
    );
}

#[test]
fn sanitize_drops_a_stale_invalid_rule_set_instead_of_failing_the_load() {
    // Same posture as `categories`: a hand-edited db that no longer
    // validates falls back to "no rules", it never breaks settings load.
    let mut s = Settings::default();
    let mut broken = rule("ok-id", CaptureAction::Ignore);
    broken.browser = Some("ie".into());
    s.capture_rules = Some(vec![broken]);
    s.sanitize();
    assert_eq!(s.capture_rules, None);

    let mut good = rule("ok-id", CaptureAction::Ignore);
    good.filename_suffix = Some(".exe".into());
    s.capture_rules = Some(vec![good.clone()]);
    s.sanitize();
    assert_eq!(s.capture_rules, Some(vec![good]));
}

#[test]
fn apply_pair_writes_the_toggles_and_the_rule_set_strictly() {
    let mut s = Settings::default();
    s.apply_pair("capture_enabled", "false").unwrap();
    assert!(!s.capture_enabled);
    s.apply_pair("ask_before_capture", "false").unwrap();
    assert!(!s.ask_before_capture);
    assert!(s.apply_pair("capture_enabled", "banana").is_err());

    let json = r#"[{"id":"no-exes","action":"ignore","filename_suffix":".exe"}]"#;
    s.apply_pair("capture_rules", json).unwrap();
    let stored = s.capture_rules.clone().unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].id, "no-exes");
    assert_eq!(stored[0].action, CaptureAction::Ignore);

    assert!(s.apply_pair("capture_rules", "not json").is_err());
    let dup = r#"[{"id":"a","action":"ignore","host":"x.com"},{"id":"a","action":"capture","host":"y.com"}]"#;
    assert!(s.apply_pair("capture_rules", dup).is_err());
    let unknown_key = r#"[{"id":"a","action":"ignore","host":"x.com","pattern":"*"}]"#;
    assert!(
        s.apply_pair("capture_rules", unknown_key).is_err(),
        "an unknown rule field is rejected, never silently dropped"
    );
    assert_eq!(s.capture_rules.as_deref(), Some(&stored[..]));
}

#[test]
fn capture_fields_round_trip_and_legacy_json_loads_with_asking_defaults() {
    let mut s = Settings::default();
    s.capture_enabled = false;
    s.ask_before_capture = false;
    let mut r = rule("keep", CaptureAction::Capture);
    r.url_contains = Some("trusted".into());
    s.capture_rules = Some(vec![r.clone()]);
    let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    assert!(!back.capture_enabled);
    assert!(!back.ask_before_capture);
    assert_eq!(back.capture_rules, Some(vec![r]));

    // A pre-0.7.0 row carries none of the new keys.
    let legacy: Settings =
        serde_json::from_str(r#"{"theme":"light","close_to_tray":false,"segments_per_task":12}"#)
            .unwrap();
    assert!(legacy.capture_enabled);
    assert!(legacy.ask_before_capture);
    assert_eq!(legacy.capture_rules, None);
    assert_eq!(legacy.theme, "light");
    assert!(!legacy.close_to_tray);
    assert_eq!(legacy.segments_per_task, 12);
}

#[test]
fn to_pairs_lists_the_capture_keys() {
    let s = Settings::default();
    let pairs = s.to_pairs();
    for key in ["capture_enabled", "ask_before_capture", "capture_rules"] {
        assert!(
            pairs.iter().any(|(k, _)| k == key),
            "settings listing must expose {key}"
        );
    }
}

fn intent(url: &str, hint: Option<&str>) -> IntegrationIntent {
    IntegrationIntent {
        url: url.to_string(),
        method: "GET".to_string(),
        filename_hint: hint.map(str::to_string),
        size_hint: None,
        browser_download_id: "tx-capture-1".to_string(),
        dest_dir: None,
    }
}

#[test]
fn default_decision_falls_back_to_the_dialog_filename_order() {
    let mut s = Settings::default();
    s.default_download_dir = String::new();

    let d = default_decision(
        &s,
        &intent("https://example.com/path/report.pdf", Some("Notes.txt")),
    )
    .expect("a hint name is enough");
    assert_eq!(d.filename, "Notes.txt");

    // No usable hint: the URL path segment names the file, same as the dialog.
    let d = default_decision(
        &s,
        &intent("https://example.com/path/report.pdf", Some("   ")),
    )
    .expect("the url segment names the file");
    assert_eq!(d.filename, "report.pdf");

    // Neither hint nor URL gives a name: no decision, the caller keeps the ask.
    assert!(default_decision(&s, &intent("https://example.com/", None)).is_none());
}

#[test]
fn default_decision_mirrors_the_category_preview_when_auto_categorize_is_on() {
    let mut s = Settings::default();
    s.default_download_dir = "C:\\Downloads".to_string();
    s.auto_categorize = true;
    let d = default_decision(&s, &intent("https://example.com/x", Some("film.mkv")))
        .expect("mkv is nameable");
    assert_eq!(d.filename, "film.mkv");
    assert!(
        d.dest_dir
            .replace('/', "\\")
            .ends_with(r#"Downloads\Videos"#),
        "got {}",
        d.dest_dir
    );
    assert!(!d.start_paused);
}

#[test]
fn default_decision_without_auto_categorize_uses_the_download_root() {
    let mut s = Settings::default();
    s.default_download_dir = "C:\\Downloads".to_string();
    s.auto_categorize = false;
    let d = default_decision(&s, &intent("https://example.com/x", Some("film.mkv"))).unwrap();
    assert_eq!(d.dest_dir.replace('/', "\\"), "C:\\Downloads");
}
