//! U2 ask-before-capture: applying a capture verdict against the live
//! coordinator. The dialog mode of the boot (`require_decision: true`)
//! is the production posture: an auto-capture needs the prepare-time
//! browser-cancelled attestation the cancel-first extension carries,
//! and anything the core cannot decide stays on the dialog path.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use usagi::capture::{apply_verdicts, CaptureAction, CaptureRule};
use usagi::config::Settings;
use usagi::error::Result;
use usagi::integration::{
    Coordinator, CoordinatorConfig, DiscoveryEntry, EnginePort, IntegrationClock,
    IntegrationIntent, IntegrationStatus, MemoryStore, UserDecision,
};

const ALICE: &str = "chrome:alice-ext";
const BOB: &str = "firefox:bob-ext";
const T0: i64 = 1_700_000_000_000;

#[derive(Default)]
struct FakeEngine {
    added: Mutex<Vec<(String, Option<UserDecision>, u64)>>,
    next_id: Mutex<u64>,
}

impl EnginePort for FakeEngine {
    fn add_integration_task(
        &self,
        _intent: &IntegrationIntent,
        tx: &str,
        decision: Option<&UserDecision>,
    ) -> Result<u64> {
        let mut next = self.next_id.lock().unwrap();
        *next += 1;
        let id = 1000 + *next;
        self.added
            .lock()
            .unwrap()
            .push((tx.to_string(), decision.cloned(), id));
        Ok(id)
    }

    fn find_integration_task(&self, tx: &str) -> Result<Option<u64>> {
        Ok(self
            .added
            .lock()
            .unwrap()
            .iter()
            .find(|(t, _, _)| t == tx)
            .map(|(_, _, id)| *id))
    }
}

struct FixedClock;

impl IntegrationClock for FixedClock {
    fn now_ms(&self) -> i64 {
        T0
    }
}

fn coordinator(engine: Arc<FakeEngine>) -> Coordinator {
    Coordinator::open(
        Box::new(MemoryStore::new()),
        engine,
        Arc::new(FixedClock),
        CoordinatorConfig {
            lease: Duration::from_millis(60_000),
            allowed_callers: vec![ALICE.to_string(), BOB.to_string()],
            require_decision: true,
        },
    )
    .unwrap()
}

fn intent(url: &str, hint: Option<&str>) -> IntegrationIntent {
    IntegrationIntent {
        url: url.to_string(),
        method: "GET".to_string(),
        filename_hint: hint.map(str::to_string),
        size_hint: Some(65_536),
        browser_download_id: "browser-dl-1".to_string(),
        dest_dir: None,
    }
}

fn rule(id: &str, action: CaptureAction, f: impl FnOnce(&mut CaptureRule)) -> CaptureRule {
    let mut r = CaptureRule {
        id: id.to_string(),
        action,
        ..Default::default()
    };
    f(&mut r);
    r
}

fn settings_with(mut tweak: impl FnMut(&mut Settings)) -> Settings {
    let mut s = Settings::default();
    s.default_download_dir = "C:\\Downloads".to_string();
    tweak(&mut s);
    s.sanitize();
    s
}

fn discovery_of(c: &Coordinator, caller: &str) -> Vec<DiscoveryEntry> {
    c.discovery(caller).unwrap()
}

#[test]
fn ask_fallback_leaves_the_prepared_row_for_the_dialog() {
    let engine = Arc::new(FakeEngine::default());
    let c = coordinator(engine.clone());
    c.prepare(
        ALICE,
        "tx-ask",
        intent("https://example.com/a.zip", Some("a.zip")),
        true,
    )
    .unwrap();
    let kept = apply_verdicts(&c, &Settings::default(), &discovery_of(&c, ALICE));
    assert_eq!(
        kept.len(),
        1,
        "ask_before_capture on: the dialog still owns it"
    );
    assert_eq!(engine.added.lock().unwrap().len(), 0);
    assert_eq!(
        c.query(ALICE, "tx-ask").unwrap().status,
        IntegrationStatus::Prepared
    );
}

#[test]
fn an_ignore_rule_discards_the_row() {
    let engine = Arc::new(FakeEngine::default());
    let c = coordinator(engine.clone());
    let settings = settings_with(|s| {
        s.capture_rules = Some(vec![rule("no-exes", CaptureAction::Ignore, |r| {
            r.filename_suffix = Some(".exe".into())
        })])
    });
    c.prepare(
        ALICE,
        "tx-exe",
        intent("https://example.com/setup.exe", Some("setup.exe")),
        true,
    )
    .unwrap();
    let kept = apply_verdicts(&c, &settings, &discovery_of(&c, ALICE));
    assert!(kept.is_empty(), "discarded rows leave the queue");
    assert_eq!(engine.added.lock().unwrap().len(), 0);
    assert_eq!(
        c.query(ALICE, "tx-exe").unwrap().status,
        IntegrationStatus::Discarded
    );
    assert!(discovery_of(&c, ALICE).is_empty());
}

#[test]
fn capture_off_ignores_everything_even_an_empty_rule_set() {
    let engine = Arc::new(FakeEngine::default());
    let c = coordinator(engine.clone());
    let settings = settings_with(|s| s.capture_enabled = false);
    c.prepare(
        ALICE,
        "tx-off",
        intent("https://example.com/a.zip", Some("a.zip")),
        true,
    )
    .unwrap();
    let kept = apply_verdicts(&c, &settings, &discovery_of(&c, ALICE));
    assert!(kept.is_empty());
    assert_eq!(
        c.query(ALICE, "tx-off").unwrap().status,
        IntegrationStatus::Discarded
    );
}

#[test]
fn a_capture_rule_commits_with_the_default_decision() {
    let engine = Arc::new(FakeEngine::default());
    let c = coordinator(engine.clone());
    let settings = settings_with(|s| {
        s.auto_categorize = true;
        s.capture_rules = Some(vec![rule("take-videos", CaptureAction::Capture, |r| {
            r.filename_suffix = Some(".mkv".into())
        })])
    });
    c.prepare(
        ALICE,
        "tx-mkv",
        intent("https://example.com/x/film.mkv", Some("film.mkv")),
        true,
    )
    .unwrap();
    let kept = apply_verdicts(&c, &settings, &discovery_of(&c, ALICE));
    assert!(kept.is_empty(), "auto-captured rows never reach the dialog");
    let added = engine.added.lock().unwrap();
    let (tx, decision, _) = &added[0];
    assert_eq!(tx, "tx-mkv");
    let decision = decision
        .as_ref()
        .expect("auto-capture carries the default decision");
    assert_eq!(decision.filename, "film.mkv");
    assert!(decision
        .dest_dir
        .replace('/', "\\")
        .ends_with(r#"Downloads\Videos"#));
    assert!(!decision.start_paused);
    assert_eq!(
        c.query(ALICE, "tx-mkv").unwrap().status,
        IntegrationStatus::Committed
    );
}

#[test]
fn ask_off_falls_back_to_capture_for_unnamed_rows() {
    let engine = Arc::new(FakeEngine::default());
    let c = coordinator(engine.clone());
    let settings = settings_with(|s| s.ask_before_capture = false);
    c.prepare(
        ALICE,
        "tx-auto",
        intent("https://example.com/file.bin", Some("file.bin")),
        true,
    )
    .unwrap();
    let kept = apply_verdicts(&c, &settings, &discovery_of(&c, ALICE));
    assert!(kept.is_empty());
    assert_eq!(engine.added.lock().unwrap().len(), 1);
}

#[test]
fn a_capture_verdict_without_a_nameable_default_stays_on_the_dialog() {
    let engine = Arc::new(FakeEngine::default());
    let c = coordinator(engine.clone());
    let settings = settings_with(|s| s.ask_before_capture = false);
    // No hint, and the URL path cannot name a file: the core refuses to
    // guess a destination, so the row keeps its dialog.
    c.prepare(
        ALICE,
        "tx-unnamed",
        intent("https://example.com/", None),
        true,
    )
    .unwrap();
    let kept = apply_verdicts(&c, &settings, &discovery_of(&c, ALICE));
    assert_eq!(kept.len(), 1);
    assert_eq!(engine.added.lock().unwrap().len(), 0);
    assert_eq!(
        c.query(ALICE, "tx-unnamed").unwrap().status,
        IntegrationStatus::Prepared
    );
}

#[test]
fn an_unattested_row_under_dialog_mode_stays_for_the_user() {
    let engine = Arc::new(FakeEngine::default());
    let c = coordinator(engine.clone());
    let settings = settings_with(|s| s.ask_before_capture = false);
    // prepare without the browser-cancelled attestation: commit refuses
    // (freeze §3 dialog mode), and the verdict falls back to the dialog.
    c.prepare(
        ALICE,
        "tx-noattest",
        intent("https://example.com/file.bin", Some("file.bin")),
        false,
    )
    .unwrap();
    let kept = apply_verdicts(&c, &settings, &discovery_of(&c, ALICE));
    assert_eq!(kept.len(), 1);
    assert_eq!(engine.added.lock().unwrap().len(), 0);
    assert_eq!(
        c.query(ALICE, "tx-noattest").unwrap().status,
        IntegrationStatus::Prepared
    );
}

#[test]
fn terminal_rows_are_not_retouched() {
    let engine = Arc::new(FakeEngine::default());
    let c = coordinator(engine.clone());
    let settings = settings_with(|s| {
        s.capture_rules = Some(vec![rule("no-exes", CaptureAction::Ignore, |r| {
            r.filename_suffix = Some(".exe".into())
        })])
    });
    c.prepare(
        ALICE,
        "tx-twice",
        intent("https://example.com/a.exe", Some("a.exe")),
        true,
    )
    .unwrap();
    let first = apply_verdicts(&c, &settings, &discovery_of(&c, ALICE));
    assert!(first.is_empty());
    // A stale copy of the row (the same tx, still labelled prepared)
    // passes through without resurrecting or erroring.
    let stale = DiscoveryEntry {
        caller: ALICE.to_string(),
        tx: "tx-twice".to_string(),
        intent: Some(intent("https://example.com/a.exe", Some("a.exe"))),
        created_at_ms: T0,
        expires_at_ms: Some(T0 + 60_000),
        expired: false,
    };
    let second = apply_verdicts(&c, &settings, &[stale]);
    assert!(
        second.is_empty(),
        "discard on a discarded row answers Discarded"
    );
    assert_eq!(
        c.query(ALICE, "tx-twice").unwrap().status,
        IntegrationStatus::Discarded
    );
}

#[test]
fn caller_family_drives_browser_rules() {
    let engine = Arc::new(FakeEngine::default());
    let c = coordinator(engine.clone());
    let settings = settings_with(|s| {
        s.capture_rules = Some(vec![rule("ff-blocks", CaptureAction::Ignore, |r| {
            r.browser = Some("firefox".into())
        })])
    });
    c.prepare(
        ALICE,
        "tx-chrome",
        intent("https://example.com/a.zip", Some("a.zip")),
        true,
    )
    .unwrap();
    c.prepare(
        BOB,
        "tx-ff",
        intent("https://example.com/b.zip", Some("b.zip")),
        true,
    )
    .unwrap();
    let kept_chrome = apply_verdicts(&c, &settings, &discovery_of(&c, ALICE));
    assert_eq!(kept_chrome.len(), 1, "the family predicate misses chrome");
    let kept_ff = apply_verdicts(&c, &settings, &discovery_of(&c, BOB));
    assert!(kept_ff.is_empty());
    assert_eq!(
        c.query(BOB, "tx-ff").unwrap().status,
        IntegrationStatus::Discarded
    );
}

#[test]
fn expired_notice_rows_pass_through_untouched() {
    let engine = Arc::new(FakeEngine::default());
    let c = coordinator(engine.clone());
    // No way to force an expired row through the coordinator without a
    // movable clock, so feed a hand-built one: apply must not touch it.
    let expired = DiscoveryEntry {
        caller: ALICE.to_string(),
        tx: "tx-expired".to_string(),
        intent: Some(intent("https://example.com/a.exe", Some("a.exe"))),
        created_at_ms: T0,
        expires_at_ms: Some(T0 - 1),
        expired: true,
    };
    let settings = settings_with(|s| s.capture_enabled = false);
    let kept = apply_verdicts(&c, &settings, &[expired]);
    assert_eq!(kept.len(), 1, "expiry notices stay in the notice lane");
    assert_eq!(engine.added.lock().unwrap().len(), 0);
}

#[test]
fn rule_order_and_ask_actions_coexist_in_one_pass() {
    let engine = Arc::new(FakeEngine::default());
    let c = coordinator(engine.clone());
    let settings = settings_with(|s| {
        s.capture_rules = Some(vec![
            rule("ask-archives", CaptureAction::Ask, |r| {
                r.filename_suffix = Some(".zip".into())
            }),
            rule("take-videos", CaptureAction::Capture, |r| {
                r.filename_suffix = Some(".mkv".into())
            }),
            rule("ignore-exes", CaptureAction::Ignore, |r| {
                r.filename_suffix = Some(".exe".into())
            }),
        ])
    });
    c.prepare(
        ALICE,
        "tx-zip",
        intent("https://example.com/a.zip", Some("a.zip")),
        true,
    )
    .unwrap();
    c.prepare(
        ALICE,
        "tx-mkv",
        intent("https://example.com/film.mkv", Some("film.mkv")),
        true,
    )
    .unwrap();
    c.prepare(
        ALICE,
        "tx-exe",
        intent("https://example.com/setup.exe", Some("setup.exe")),
        true,
    )
    .unwrap();
    let kept = apply_verdicts(&c, &settings, &discovery_of(&c, ALICE));
    let kept_tx: Vec<&str> = kept.iter().map(|e| e.tx.as_str()).collect();
    assert_eq!(kept_tx, ["tx-zip"], "only the ask-rule row stays queued");
    let statuses: Vec<IntegrationStatus> = ["tx-mkv", "tx-exe"]
        .iter()
        .map(|tx| c.query(ALICE, tx).unwrap().status)
        .collect();
    assert_eq!(
        statuses,
        vec![IntegrationStatus::Committed, IntegrationStatus::Discarded]
    );
    assert_eq!(engine.added.lock().unwrap().len(), 1);
}
