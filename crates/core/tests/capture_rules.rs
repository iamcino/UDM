//! UDM 0.7.0 capture I2: the decision engine (`capture_rules`, D5).
//! A15 (shared vectors, Rust half; the JS half is
//! `extension/tests/capture-rules.test.js`), A16 (named verdicts through
//! the wire), A17 (legacy exclusion migration is merged once).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use usagi::capture_rules::{
    capture_action, decide, merge_legacy_exclusions, CaptureAction, CaptureRules, OfferView,
};
use usagi::config::Settings;
use usagi::error::Result;
use usagi::integration::{
    Coordinator, CoordinatorConfig, EnginePort, IntegrationClock, IntegrationIntent, MemoryStore,
    UserDecision,
};
use usagi::integration_wire::dispatch;

const ALICE: &str = "chrome:alice-ext";

fn vectors() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/capture_rules_vectors.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn merged(base: &Value, overrides: &Value) -> CaptureRules {
    let mut rules = base.clone();
    for (k, v) in overrides.as_object().unwrap() {
        rules[k] = v.clone();
    }
    serde_json::from_value(rules).unwrap()
}

/// A15 (Rust half): every shared vector decides as recorded.
#[test]
fn a15_shared_vectors_rust() {
    let doc = vectors();
    let vectors = doc["vectors"].as_array().unwrap();
    assert!(vectors.len() >= 20);
    for vector in vectors {
        let rules = merged(&doc["base_rules"], &vector["rules"]);
        let offer: OfferView = serde_json::from_value(vector["offer"].clone()).unwrap();
        let verdict = decide(&offer, &rules);
        let got = format!(
            "{}:{}",
            if verdict.take { "take" } else { "leave" },
            verdict.reason
        );
        assert_eq!(
            got,
            vector["expect"].as_str().unwrap(),
            "vector {}",
            vector["name"]
        );
    }
}

/// A15 guard: the vector file's base rules are exactly the shipped
/// defaults, so the JS half tests against what UDM actually sends.
#[test]
fn a15_vector_base_is_the_default_rule_set() {
    let doc = vectors();
    let base: CaptureRules = serde_json::from_value(doc["base_rules"].clone()).unwrap();
    assert_eq!(base, CaptureRules::default());
    assert_eq!(
        serde_json::to_value(CaptureRules::default()).unwrap(),
        doc["base_rules"]
    );
}

/// Owner decisions Q1 (context on) and Q4 (browser may start UDM) are the
/// defaults; 0.6.x reach is kept by "capture every browser download".
#[test]
fn defaults_follow_owner_decisions() {
    let rules = CaptureRules::default();
    assert!(rules.enabled);
    assert!(rules.send_context);
    assert!(rules.browser_may_start_udm);
    assert!(rules.ws_enabled);
    assert!(rules.all_browser_downloads);
    assert!(!rules.user_edited);
    // Ask-before-capture keeps the dialog for every take (0.6.x behavior).
    assert!(rules.ask);
}

/// 0.6.x settings JSON (no `capture` key) loads with the default rules;
/// a stored rule set round-trips.
#[test]
fn settings_capture_field_is_backward_compatible() {
    let old: Settings = serde_json::from_str(r#"{"integration_lease_secs": 60}"#).unwrap();
    assert_eq!(old.capture, CaptureRules::default());
    let mut s = Settings::default();
    s.capture.exclude_hosts.push("*.example.com".into());
    s.capture.min_size = 4096;
    let text = serde_json::to_string(&s).unwrap();
    let back: Settings = serde_json::from_str(&text).unwrap();
    assert_eq!(back.capture, s.capture);
}

/// A17 (pure half): a merge is a set union; a second identical merge
/// changes nothing; a user-edited rule set is never merged into.
#[test]
fn a17_legacy_merge_is_once_and_respects_user_edits() {
    let mut rules = CaptureRules::default();
    let legacy = vec![
        "*.Example.com".to_string(),
        ".PDF".to_string(),
        "tracker".to_string(),
        "  ".to_string(),
    ];
    assert!(merge_legacy_exclusions(&mut rules, &legacy));
    assert_eq!(rules.rev, 2);
    assert_eq!(rules.exclude_hosts, vec!["*.example.com"]);
    assert_eq!(rules.exclude_types, vec!["pdf"]);
    assert_eq!(rules.exclude_urls, vec!["tracker"]);
    assert!(!merge_legacy_exclusions(&mut rules, &legacy));
    assert_eq!(rules.rev, 2);
    assert_eq!(rules.exclude_hosts.len(), 1);
    let mut edited = CaptureRules {
        user_edited: true,
        ..CaptureRules::default()
    };
    assert!(!merge_legacy_exclusions(&mut edited, &legacy));
    assert!(edited.exclude_hosts.is_empty());
}

struct NoEngine;
impl EnginePort for NoEngine {
    fn add_integration_task(
        &self,
        _: &IntegrationIntent,
        _: &str,
        _: Option<&UserDecision>,
    ) -> Result<u64> {
        Ok(1)
    }
    fn find_integration_task(&self, _: &str) -> Result<Option<u64>> {
        Ok(None)
    }
}

struct FixedClock;
impl IntegrationClock for FixedClock {
    fn now_ms(&self) -> i64 {
        1_700_000_000_000
    }
}

fn coordinator() -> Coordinator {
    Coordinator::open(
        Box::new(MemoryStore::new()),
        Arc::new(NoEngine),
        Arc::new(FixedClock),
        CoordinatorConfig {
            lease: Duration::from_secs(60),
            allowed_callers: vec![ALICE.to_string()],
            require_decision: false,
        },
    )
    .unwrap()
}

fn offer(tx: &str, request: Value, response: Value, trigger: &str) -> Value {
    json!({"v": 2, "op": "offer", "id": 1, "tx": tx,
           "source": {"engine": "chromium", "trigger": trigger},
           "request": request, "response": response})
}

/// A16: excluded host / below minimum size / MIME match / attachment give
/// `excluded-host` / `too-small` / `type` / `type` through the wire.
#[test]
fn a16_named_verdicts_through_the_wire() {
    let c = coordinator();
    c.set_capture_rules(CaptureRules {
        exclude_hosts: vec!["*.blocked.example".into()],
        min_size: 4096,
        ..CaptureRules::default()
    });
    let r = dispatch(
        &c,
        ALICE,
        &offer(
            "t1",
            json!({"url": "https://dl.blocked.example/a.zip", "method": "GET"}),
            json!({}),
            "download",
        ),
    );
    assert_eq!(
        (r["verdict"].as_str(), r["reason"].as_str()),
        (Some("leave"), Some("excluded-host"))
    );
    let r = dispatch(
        &c,
        ALICE,
        &offer(
            "t2",
            json!({"url": "https://ok.example/a.zip", "method": "GET"}),
            json!({"content_length": 100}),
            "download",
        ),
    );
    assert_eq!(
        (r["verdict"].as_str(), r["reason"].as_str()),
        (Some("leave"), Some("too-small"))
    );
    let r = dispatch(
        &c,
        ALICE,
        &offer(
            "t3",
            json!({"url": "https://ok.example/get?id=1", "method": "GET"}),
            json!({"content_type": "application/x-7z-compressed", "content_length": 99999}),
            "navigation",
        ),
    );
    assert_eq!(
        (r["verdict"].as_str(), r["reason"].as_str()),
        (Some("take"), Some("type"))
    );
    let r = dispatch(
        &c,
        ALICE,
        &offer(
            "t4",
            json!({"url": "https://ok.example/get.php", "method": "GET"}),
            json!({"disposition_filename": "notes.txt", "content_type": "text/plain"}),
            "navigation",
        ),
    );
    assert_eq!(
        (r["verdict"].as_str(), r["reason"].as_str()),
        (Some("take"), Some("type"))
    );
    // A leave holds nothing; a take holds an offer.
    assert!(c.live_offer(ALICE, "t1").is_none());
    assert!(c.live_offer(ALICE, "t4").is_some());
}

/// A17 (wire half): the first v2 `hello` with legacy exclusions merges
/// them and persists through the sink once; a second `hello` does not
/// duplicate or persist again. `hello` returns the D5.3 snapshot.
#[test]
fn a17_hello_migrates_legacy_exclusions_once() {
    let c = coordinator();
    let persisted: Arc<Mutex<Vec<CaptureRules>>> = Arc::default();
    let writes = Arc::new(AtomicUsize::new(0));
    {
        let persisted = persisted.clone();
        let writes = writes.clone();
        c.set_rules_sink(Box::new(move |rules| {
            writes.fetch_add(1, Ordering::SeqCst);
            persisted.lock().unwrap().push(rules.clone());
        }));
    }
    let hello = json!({"v": 2, "op": "hello", "id": 1, "ext_version": "0.7.0",
                       "legacy_exclusions": ["*.intranet.example", ".iso"]});
    let first = dispatch(&c, ALICE, &hello);
    assert_eq!(
        first["rules"]["exclude_hosts"],
        json!(["*.intranet.example"])
    );
    assert_eq!(first["rules"]["exclude_types"], json!(["iso"]));
    assert_eq!(first["rules"]["rev"], 2);
    let second = dispatch(&c, ALICE, &hello);
    assert_eq!(
        second["rules"]["exclude_hosts"],
        json!(["*.intranet.example"])
    );
    assert_eq!(second["rules"]["rev"], 2);
    assert_eq!(writes.load(Ordering::SeqCst), 1);
    assert_eq!(persisted.lock().unwrap()[0].exclude_types, vec!["iso"]);
    // The migrated rule applies to offers.
    let r = dispatch(
        &c,
        ALICE,
        &offer(
            "t-mig",
            json!({"url": "https://a.intranet.example/x.zip", "method": "GET"}),
            json!({}),
            "download",
        ),
    );
    assert_eq!(r["reason"], "excluded-host");
    // An unapproved caller cannot migrate anything.
    assert!(!c.merge_legacy_exclusions("chrome:stranger", &["evil".to_string()]));
}

/// Ask-before-capture (0.7.0 gap closure, RULING A): the flag rides the
/// rule set, defaults ON (0.6.x dialog behavior), and old configs load it
/// as on; a stored `false` round-trips.
#[test]
fn ask_defaults_on_and_survives_old_configs() {
    assert!(CaptureRules::default().ask);
    assert!(serde_json::from_str::<CaptureRules>("{}").unwrap().ask);
    assert!(!serde_json::from_str::<CaptureRules>(r#"{"ask":false}"#)
        .unwrap()
        .ask);
    let mut s = Settings::default();
    s.capture.ask = false;
    let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    assert!(!back.capture.ask);
}

/// The action seam the GUI consumes: a leave is always ignore; a take is
/// a dialog while ask is on, an auto-commit while it is off.
#[test]
fn capture_action_matrix() {
    let zip = OfferView {
        url: "https://files.example.com/pub/setup.exe".into(),
        method: "GET".into(),
        trigger: Some("download".into()),
        ..OfferView::default()
    };
    let on = CaptureRules::default();
    let off = CaptureRules {
        ask: false,
        ..CaptureRules::default()
    };
    assert_eq!(
        capture_action(&decide(&zip, &on), &on),
        CaptureAction::Ask
    );
    assert_eq!(
        capture_action(&decide(&zip, &off), &off),
        CaptureAction::AutoCommit
    );
    let disabled = CaptureRules {
        enabled: false,
        ..CaptureRules::default()
    };
    assert_eq!(
        capture_action(&decide(&zip, &disabled), &disabled),
        CaptureAction::Ignore
    );
    let excluded = CaptureRules {
        exclude_hosts: vec!["files.example.com".into()],
        ask: false,
        ..CaptureRules::default()
    };
    assert_eq!(
        capture_action(&decide(&zip, &excluded), &excluded),
        CaptureAction::Ignore
    );
}

/// A15 (ask half): shared vectors carry optional `action` expectations,
/// decided exactly as the JSON records; the action never contradicts the
/// recorded take/leave half.
#[test]
fn a15_action_vectors() {
    let doc = vectors();
    let mut with_action = 0;
    for vector in doc["vectors"].as_array().unwrap() {
        let Some(expected) = vector.get("action") else {
            continue;
        };
        with_action += 1;
        let rules = merged(&doc["base_rules"], &vector["rules"]);
        let offer: OfferView = serde_json::from_value(vector["offer"].clone()).unwrap();
        let verdict = decide(&offer, &rules);
        let action = capture_action(&verdict, &rules);
        let got = match action {
            CaptureAction::Ignore => "ignore",
            CaptureAction::Ask => "ask",
            CaptureAction::AutoCommit => "auto-commit",
        };
        assert_eq!(got, expected.as_str().unwrap(), "vector {}", vector["name"]);
        assert_eq!(
            vector["expect"].as_str().unwrap().starts_with("take:"),
            !matches!(action, CaptureAction::Ignore),
            "vector {} action contradicts verdict",
            vector["name"]
        );
    }
    assert!(with_action >= 5, "ask vectors must be present");
}

/// A16 (ask half): the wire contract is unchanged. The extension still
/// sees take/leave only; the ask bit never reaches it and never drops a
/// hold or an offer record.
#[test]
fn wire_shape_and_hold_ignore_the_ask_flag() {
    let c = coordinator();
    c.set_capture_rules(CaptureRules {
        ask: false,
        ..CaptureRules::default()
    });
    let r = dispatch(
        &c,
        ALICE,
        &offer(
            "t-ask",
            json!({"url": "https://ok.example/a.zip", "method": "GET"}),
            json!({}),
            "download",
        ),
    );
    assert_eq!(r["verdict"], "take");
    assert_eq!(r["reason"], "type");
    assert!(r.get("ask").is_none(), "the ask bit is UDM-internal: {r}");
    assert!(c.live_offer(ALICE, "t-ask").is_some());
}

/// The D5.3 `hello` snapshot carries the flag to clients, which ignore it.
#[test]
fn hello_snapshot_includes_ask() {
    let c = coordinator();
    let hello = json!({"v": 2, "op": "hello", "id": 1, "ext_version": "0.7.0"});
    let r = dispatch(&c, ALICE, &hello);
    assert_eq!(r["rules"]["ask"], json!(true));
}

/// The rule source, when set, is authoritative (the GUI passes Settings).
#[test]
fn rules_source_is_read_per_offer() {
    let c = coordinator();
    let off = Arc::new(Mutex::new(false));
    {
        let off = off.clone();
        c.set_rules_source(Box::new(move || CaptureRules {
            enabled: !*off.lock().unwrap(),
            ..CaptureRules::default()
        }));
    }
    let o = offer(
        "t-a",
        json!({"url": "https://x.example/a.zip", "method": "GET"}),
        json!({}),
        "download",
    );
    assert_eq!(dispatch(&c, ALICE, &o)["verdict"], "take");
    *off.lock().unwrap() = true;
    let o = offer(
        "t-b",
        json!({"url": "https://x.example/a.zip", "method": "GET"}),
        json!({}),
        "download",
    );
    assert_eq!(dispatch(&c, ALICE, &o)["reason"], "off");
}
