//! G5 slice 1 gates: the integration coordinator against the frozen
//! contract (`review-artifacts/zed-ipc-integration-freeze-2026-11-08.md`).
//! Every test names the freeze clause it locks. The engine is a fake
//! except in `engine_marker_round_trip`, which drives the real engine
//! hook, and `legacy_task_record_json_has_no_marker`, which locks the
//! schema-2 compatibility of the additive marker field.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use usagi::error::{Error, Result};
use usagi::integration::{
    BrowserDisposition, Coordinator, CoordinatorConfig, EngineAdapter, EnginePort, FileStore,
    IntegrationClock, IntegrationIntent, IntegrationRecord, IntegrationState, IntegrationStatus, MemoryStore,
    UserDecision,
};
use usagi::store::SCHEMA_VERSION;
use usagi::{EngineBuilder, Paths, Settings};

const ALICE: &str = "chrome:alice-ext";
const BOB: &str = "firefox:bob-ext";
const T0: i64 = 1_700_000_000_000;

fn intent() -> IntegrationIntent {
    IntegrationIntent {
        url: "https://example.com/file.bin".to_string(),
        method: "GET".to_string(),
        filename_hint: Some("file.bin".to_string()),
        size_hint: Some(65_536),
        browser_download_id: "browser-dl-1".to_string(),
        dest_dir: None,
        referrer: None,
        body_sha256: None,
        original_url: None,
        media: false,
    }
}

#[derive(Default)]
struct FakeEngine {
    tasks: Mutex<Vec<(String, u64)>>,
    next_id: Mutex<u64>,
    add_calls: Mutex<u32>,
    down: Mutex<bool>,
    fail_find: Mutex<bool>,
}

impl FakeEngine {
    fn with_task(tx: &str, id: u64) -> FakeEngine {
        let engine = FakeEngine::default();
        engine.tasks.lock().unwrap().push((tx.to_string(), id));
        engine
    }

    fn add_calls(&self) -> u32 {
        *self.add_calls.lock().unwrap()
    }

    fn task_count(&self) -> usize {
        self.tasks.lock().unwrap().len()
    }

    fn set_down(&self, down: bool) {
        *self.down.lock().unwrap() = down;
    }

    fn set_fail_find(&self, fail: bool) {
        *self.fail_find.lock().unwrap() = fail;
    }
}

impl EnginePort for FakeEngine {
    fn add_integration_task(
        &self,
        _intent: &IntegrationIntent,
        tx: &str,
        _decision: Option<&UserDecision>,
    ) -> Result<u64> {
        if *self.down.lock().unwrap() {
            return Err(Error::Other("fake engine down".into()));
        }
        *self.add_calls.lock().unwrap() += 1;
        let mut next = self.next_id.lock().unwrap();
        *next += 1;
        let id = 1000 + *next;
        self.tasks.lock().unwrap().push((tx.to_string(), id));
        Ok(id)
    }

    fn find_integration_task(&self, tx: &str) -> Result<Option<u64>> {
        if *self.down.lock().unwrap() || *self.fail_find.lock().unwrap() {
            return Err(Error::Other("fake engine lookup failed".into()));
        }
        Ok(self
            .tasks
            .lock()
            .unwrap()
            .iter()
            .find(|(t, _)| t == tx)
            .map(|(_, id)| *id))
    }
}

struct ManualClock {
    now: Mutex<i64>,
}

impl ManualClock {
    fn new() -> Self {
        ManualClock {
            now: Mutex::new(T0),
        }
    }

    fn advance(&self, ms: i64) {
        *self.now.lock().unwrap() += ms;
    }
}

impl IntegrationClock for ManualClock {
    fn now_ms(&self) -> i64 {
        *self.now.lock().unwrap()
    }
}

fn coordinator(engine: Arc<FakeEngine>, clock: Arc<ManualClock>, lease_ms: u64) -> Coordinator {
    Coordinator::open(
        Box::new(MemoryStore::new()),
        engine,
        clock,
        CoordinatorConfig {
            lease: Duration::from_millis(lease_ms),
            allowed_callers: vec![ALICE.to_string(), BOB.to_string()],
            require_decision: false,
        },
    )
    .unwrap()
}

fn pending_commit_record(tx: &str) -> IntegrationRecord {
    let intent = intent();
    IntegrationRecord {
        tx: tx.to_string(),
        caller: ALICE.to_string(),
        fingerprint: Some(intent.fingerprint()),
        intent: Some(intent),
        state: IntegrationState::Committed,
        created_at_ms: T0,
        expires_at_ms: Some(T0 + 60_000),
        transition_at_ms: T0,
        disposition: BrowserDisposition::CancelledForIntegration,
        engine_task_id: None,
        association_pending: true,
        outcome: Some("commitment recorded".to_string()),
        decision: None,
        materialize_error: None,
        context_expected: false,
    }
}

#[test]
fn schema_version_is_five_for_the_managed_queue_fence() {
    // v3 was the integration-marker fence; v4 adds ui_preferences.v1 (A3);
    // v5 adds queues.v1, queue_members.v1, run_ledger.v1 and speed_policies.v1.
    assert_eq!(SCHEMA_VERSION, 5);
}

#[test]
fn prepare_persists_and_replay_returns_original_deadline() {
    let clock = Arc::new(ManualClock::new());
    let c = coordinator(Arc::new(FakeEngine::default()), clock.clone(), 60_000);
    let first = c.prepare(ALICE, "tx-1", intent(), false).unwrap();
    assert_eq!(first.status, IntegrationStatus::Prepared);
    assert_eq!(first.expires_at_ms, Some(T0 + 60_000));

    clock.advance(10_000);
    let replay = c.prepare(ALICE, "tx-1", intent(), false).unwrap();
    assert_eq!(replay.status, IntegrationStatus::Prepared);
    // The original deadline, never renewed by a retry (freeze §3).
    assert_eq!(replay.expires_at_ms, Some(T0 + 60_000));
}

#[test]
fn prepare_conflicts_on_changed_intent_even_after_termination() {
    let clock = Arc::new(ManualClock::new());
    let c = coordinator(Arc::new(FakeEngine::default()), clock, 60_000);
    c.prepare(ALICE, "tx-2", intent(), false).unwrap();
    let mut changed = intent();
    changed.size_hint = Some(1);
    let reply = c.prepare(ALICE, "tx-2", changed.clone(), false).unwrap();
    assert_eq!(reply.status, IntegrationStatus::Conflict);

    c.abort(ALICE, "tx-2", true).unwrap();
    let reply = c.prepare(ALICE, "tx-2", changed, false).unwrap();
    assert_eq!(reply.status, IntegrationStatus::Conflict);
    // The identical intent after termination reports the terminal state.
    let reply = c.prepare(ALICE, "tx-2", intent(), false).unwrap();
    assert_eq!(reply.status, IntegrationStatus::Aborted);
}

#[test]
fn caller_namespace_is_isolated() {
    let clock = Arc::new(ManualClock::new());
    let c = coordinator(Arc::new(FakeEngine::default()), clock, 60_000);
    c.prepare(ALICE, "tx-3", intent(), false).unwrap();
    // For another caller the transaction does not exist (freeze §3).
    assert_eq!(
        c.query(BOB, "tx-3").unwrap().status,
        IntegrationStatus::NotFound
    );
    assert_eq!(
        c.commit(BOB, "tx-3", true, None).unwrap().status,
        IntegrationStatus::NotFound
    );
    // An unapproved caller is refused outright.
    assert!(c.query("chrome:stranger", "tx-3").is_err());
}

#[test]
fn commit_happy_path_adds_exactly_once() {
    let clock = Arc::new(ManualClock::new());
    let engine = Arc::new(FakeEngine::default());
    let c = coordinator(engine.clone(), clock, 60_000);
    c.prepare(ALICE, "tx-4", intent(), false).unwrap();
    let reply = c.commit(ALICE, "tx-4", true, None).unwrap();
    assert_eq!(reply.status, IntegrationStatus::Committed);
    assert_eq!(reply.task_ref.as_deref(), Some("1001"));
    assert_eq!(engine.add_calls(), 1);

    let dup = c.commit(ALICE, "tx-4", true, None).unwrap();
    assert_eq!(dup.status, IntegrationStatus::Committed);
    assert_eq!(dup.task_ref.as_deref(), Some("1001"));
    assert_eq!(engine.add_calls(), 1, "duplicate commit must not re-Add");
}

#[test]
fn commit_requires_the_cancellation_confirmation() {
    let clock = Arc::new(ManualClock::new());
    let engine = Arc::new(FakeEngine::default());
    let c = coordinator(engine.clone(), clock, 60_000);
    c.prepare(ALICE, "tx-5", intent(), false).unwrap();
    let reply = c.commit(ALICE, "tx-5", false, None).unwrap();
    assert_eq!(reply.status, IntegrationStatus::Conflict);
    assert_eq!(engine.add_calls(), 0);
    assert_eq!(
        c.query(ALICE, "tx-5").unwrap().status,
        IntegrationStatus::Prepared
    );
    // The real confirmation still lands afterwards.
    assert_eq!(
        c.commit(ALICE, "tx-5", true, None).unwrap().status,
        IntegrationStatus::Committed
    );
}

#[test]
fn commit_unknown_is_not_found_and_aborted_conflicts() {
    let clock = Arc::new(ManualClock::new());
    let c = coordinator(Arc::new(FakeEngine::default()), clock, 60_000);
    assert_eq!(
        c.commit(ALICE, "nope", true, None).unwrap().status,
        IntegrationStatus::NotFound
    );
    c.prepare(ALICE, "tx-6", intent(), false).unwrap();
    c.abort(ALICE, "tx-6", true).unwrap();
    assert_eq!(
        c.commit(ALICE, "tx-6", true, None).unwrap().status,
        IntegrationStatus::Conflict
    );
}

#[test]
fn expired_commit_is_recovery_required_and_never_adds() {
    let clock = Arc::new(ManualClock::new());
    let engine = Arc::new(FakeEngine::default());
    let c = coordinator(engine.clone(), clock.clone(), 1_000);
    c.prepare(ALICE, "tx-7", intent(), false).unwrap();
    clock.advance(1_001);
    let reply = c.commit(ALICE, "tx-7", true, None).unwrap();
    assert_eq!(reply.status, IntegrationStatus::RecoveryRequired);
    assert_eq!(reply.state, Some(IntegrationState::Expired));
    assert_eq!(
        engine.add_calls(),
        0,
        "an expired lease must not auto-start"
    );
    assert_eq!(
        c.query(ALICE, "tx-7").unwrap().status,
        IntegrationStatus::Expired
    );
}

#[test]
fn crash_gap_with_marker_present_heals_without_second_add() {
    // The engine Add landed durably before the crash; only the
    // journal's association write was lost (freeze §5 crash table).
    let engine = Arc::new(FakeEngine::with_task("tx-8", 4242));
    let clock = Arc::new(ManualClock::new());
    let c = Coordinator::open(
        Box::new(MemoryStore::with_records(vec![pending_commit_record(
            "tx-8",
        )])),
        engine.clone(),
        clock,
        CoordinatorConfig {
            lease: Duration::from_millis(60_000),
            allowed_callers: vec![ALICE.to_string()],
            require_decision: false,
        },
    )
    .unwrap();
    let reply = c.query(ALICE, "tx-8").unwrap();
    assert_eq!(reply.status, IntegrationStatus::Committed);
    assert_eq!(reply.task_ref.as_deref(), Some("4242"));
    assert_eq!(
        engine.add_calls(),
        0,
        "marker found: recovery must not re-Add"
    );
}

#[test]
fn crash_gap_without_marker_adds_exactly_once() {
    let engine = Arc::new(FakeEngine::default());
    let clock = Arc::new(ManualClock::new());
    let c = Coordinator::open(
        Box::new(MemoryStore::with_records(vec![pending_commit_record(
            "tx-9",
        )])),
        engine.clone(),
        clock,
        CoordinatorConfig {
            lease: Duration::from_millis(60_000),
            allowed_callers: vec![ALICE.to_string()],
            require_decision: false,
        },
    )
    .unwrap();
    let reply = c.query(ALICE, "tx-9").unwrap();
    assert_eq!(reply.status, IntegrationStatus::Committed);
    assert_eq!(engine.add_calls(), 1);
    let dup = c.commit(ALICE, "tx-9", true, None).unwrap();
    assert_eq!(dup.task_ref, reply.task_ref);
    assert_eq!(engine.add_calls(), 1);
}

#[test]
fn commit_while_engine_down_stays_pending_then_heals() {
    let clock = Arc::new(ManualClock::new());
    let engine = Arc::new(FakeEngine::default());
    let c = coordinator(engine.clone(), clock, 60_000);
    c.prepare(ALICE, "tx-10", intent(), false).unwrap();
    engine.set_down(true);
    let reply = c.commit(ALICE, "tx-10", true, None).unwrap();
    assert_eq!(reply.status, IntegrationStatus::RecoveryRequired);
    engine.set_down(false);
    let reply = c.commit(ALICE, "tx-10", true, None).unwrap();
    assert_eq!(reply.status, IntegrationStatus::Committed);
    assert_eq!(engine.add_calls(), 1);
    assert_eq!(engine.task_count(), 1);
}

#[test]
fn abort_tombstone_blocks_a_delayed_prepare() {
    let clock = Arc::new(ManualClock::new());
    let c = coordinator(Arc::new(FakeEngine::default()), clock, 60_000);
    let reply = c.abort(ALICE, "tx-11", false).unwrap();
    assert_eq!(reply.status, IntegrationStatus::Aborted);
    let reply = c.prepare(ALICE, "tx-11", intent(), false).unwrap();
    assert_eq!(reply.status, IntegrationStatus::Conflict);
}

#[test]
fn abort_after_commit_leaves_the_task_alone() {
    let clock = Arc::new(ManualClock::new());
    let engine = Arc::new(FakeEngine::default());
    let c = coordinator(engine.clone(), clock, 60_000);
    c.prepare(ALICE, "tx-12", intent(), false).unwrap();
    c.commit(ALICE, "tx-12", true, None).unwrap();
    let reply = c.abort(ALICE, "tx-12", true).unwrap();
    assert_eq!(reply.status, IntegrationStatus::Committed);
    assert_eq!(engine.task_count(), 1);
}

#[test]
fn abort_prepared_requires_the_retains_confirmation() {
    let clock = Arc::new(ManualClock::new());
    let c = coordinator(Arc::new(FakeEngine::default()), clock, 60_000);
    c.prepare(ALICE, "tx-13", intent(), false).unwrap();
    // Without the confirmation the recovery intent is retained.
    let reply = c.abort(ALICE, "tx-13", false).unwrap();
    assert_eq!(reply.status, IntegrationStatus::Prepared);
    let reply = c.abort(ALICE, "tx-13", true).unwrap();
    assert_eq!(reply.status, IntegrationStatus::Aborted);
}

#[test]
fn lookup_failure_keeps_the_association_pending_and_never_adds() {
    let clock = Arc::new(ManualClock::new());
    let engine = Arc::new(FakeEngine::default());
    let c = coordinator(engine.clone(), clock, 60_000);
    c.prepare(ALICE, "tx-find-fail", intent(), false).unwrap();
    engine.set_fail_find(true);
    let reply = c.commit(ALICE, "tx-find-fail", true, None).unwrap();
    assert_eq!(reply.status, IntegrationStatus::RecoveryRequired);
    assert_eq!(engine.add_calls(), 0, "a lookup error must not Add");
    assert_eq!(engine.task_count(), 0);
    engine.set_fail_find(false);
    let reply = c.commit(ALICE, "tx-find-fail", true, None).unwrap();
    assert_eq!(reply.status, IntegrationStatus::Committed);
    assert_eq!(engine.add_calls(), 1);
}

#[test]
fn duplicate_commit_after_task_removal_never_recreates() {
    let clock = Arc::new(ManualClock::new());
    let engine = Arc::new(FakeEngine::default());
    let c = coordinator(engine.clone(), clock, 60_000);
    c.prepare(ALICE, "tx-14", intent(), false).unwrap();
    let first = c.commit(ALICE, "tx-14", true, None).unwrap();
    // The user removes the engine task; the tombstone still answers.
    engine.tasks.lock().unwrap().clear();
    let replay = c.commit(ALICE, "tx-14", true, None).unwrap();
    assert_eq!(replay.status, IntegrationStatus::Committed);
    assert_eq!(replay.task_ref, first.task_ref);
    assert_eq!(engine.add_calls(), 1, "removal must not resurrect the task");
}

#[test]
fn journal_file_round_trips_records_and_tombstones() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("integration").join("records.json");
    let clock = Arc::new(ManualClock::new());
    {
        let c = Coordinator::open(
            Box::new(FileStore::new(path.clone())),
            Arc::new(FakeEngine::default()),
            clock.clone(),
            CoordinatorConfig {
                lease: Duration::from_millis(60_000),
                allowed_callers: vec![ALICE.to_string()],
                require_decision: false,
            },
        )
        .unwrap();
        c.prepare(ALICE, "tx-15", intent(), false).unwrap();
        c.abort(ALICE, "tx-16", true).unwrap();
    }
    let c = Coordinator::open(
        Box::new(FileStore::new(path)),
        Arc::new(FakeEngine::default()),
        clock,
        CoordinatorConfig {
            lease: Duration::from_millis(60_000),
            allowed_callers: vec![ALICE.to_string()],
            require_decision: false,
        },
    )
    .unwrap();
    assert_eq!(
        c.query(ALICE, "tx-15").unwrap().status,
        IntegrationStatus::Prepared
    );
    // The intent-less tombstone survived the round trip.
    assert_eq!(
        c.prepare(ALICE, "tx-16", intent(), false).unwrap().status,
        IntegrationStatus::Conflict
    );
}

#[test]
fn fingerprint_is_stable_and_sensitive_to_every_field() {
    let base = intent().fingerprint();
    assert_eq!(base, intent().fingerprint());
    let mut variants = Vec::new();
    let mut v = intent();
    v.url = "https://example.com/other.bin".into();
    variants.push(v);
    let mut v = intent();
    v.filename_hint = None;
    variants.push(v);
    let mut v = intent();
    v.size_hint = None;
    variants.push(v);
    let mut v = intent();
    v.browser_download_id = "browser-dl-2".into();
    variants.push(v);
    let mut v = intent();
    v.dest_dir = Some("D:\\elsewhere".into());
    variants.push(v);
    let mut v = intent();
    v.referrer = Some("https://example.com/start".into());
    variants.push(v);
    for variant in variants {
        assert_ne!(variant.fingerprint(), base);
    }
    // Method case is normalized before fingerprinting.
    let mut lower = intent();
    lower.method = "get".into();
    lower.validate_and_normalize().unwrap();
    assert_eq!(lower.fingerprint(), base);
}

#[test]
fn legacy_task_record_json_has_no_marker() {
    let record =
        usagi::store::TaskRecord::new(7, "https://example.com/x.bin", Path::new("/tmp"), None);
    let mut value = serde_json::to_value(&record).unwrap();
    value
        .as_object_mut()
        .unwrap()
        .remove("integration_tx")
        .expect("serialized record carries the marker field");
    let back: usagi::store::TaskRecord = serde_json::from_value(value).unwrap();
    assert_eq!(back.integration_tx, None);
}

#[test]
fn engine_marker_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("downloads")).unwrap();
    let paths = Paths {
        root: root.into(),
        db_file: root.join("test.redb"),
        log_file: root.join("logs/test.log"),
        temp_dir: root.join("tmp"),
        default_download_dir: root.join("downloads"),
        portable: true,
        exe_dir: Some(root.into()),
    };
    let settings = Settings {
        use_system_proxy: false,
        verify_checksums: false,
        default_download_dir: root.join("downloads").to_string_lossy().into(),
        ..Settings::default()
    };
    let engine = Arc::new(
        EngineBuilder::new()
            .paths(paths)
            .settings(settings)
            .build()
            .unwrap(),
    );
    let clock: Arc<dyn IntegrationClock> = Arc::new(usagi::integration::SystemClock);
    let c = Coordinator::open(
        Box::new(MemoryStore::new()),
        Arc::new(EngineAdapter::new(engine.clone())),
        clock,
        CoordinatorConfig {
            lease: Duration::from_millis(60_000),
            allowed_callers: vec![ALICE.to_string()],
            require_decision: false,
        },
    )
    .unwrap();
    let mut intent = intent();
    // Loopback discard port: the task row is what matters here; its
    // probe fails fast and harmlessly.
    intent.url = "http://127.0.0.1:9/integration.bin".to_string();
    c.prepare(ALICE, "tx-real", intent, false).unwrap();
    let reply = c.commit(ALICE, "tx-real", true, None).unwrap();
    assert_eq!(reply.status, IntegrationStatus::Committed);
    let task_ref = reply.task_ref.expect("associated task");
    let id: u64 = task_ref.parse().unwrap();
    assert!(engine.task(id).is_some());
    assert_eq!(engine.task_by_integration("tx-real").unwrap(), Some(id));
    let dup = c.commit(ALICE, "tx-real", true, None).unwrap();
    assert_eq!(dup.task_ref.as_deref(), Some(task_ref.as_str()));
}

#[test]
fn concurrent_duplicate_commits_add_exactly_once() {
    // condition (2026-11-09): at-most-one-task must hold not only for
    // sequential crash recovery but also against concurrent materialization.
    // The coordinator serializes every operation under its single lock, so
    // two racing commits for the same transaction Add exactly once and both
    // observe the same recorded association.
    let engine = Arc::new(FakeEngine::default());
    let clock = Arc::new(ManualClock::new());
    let coord = Arc::new(coordinator(engine.clone(), clock, 60_000));
    coord.prepare(ALICE, "tx-race", intent(), false).unwrap();
    let mut handles = Vec::new();
    for _ in 0..2 {
        let c = coord.clone();
        handles.push(std::thread::spawn(move || {
            c.commit(ALICE, "tx-race", true, None).map(|r| r.task_ref)
        }));
    }
    let mut refs = Vec::new();
    for h in handles {
        refs.push(
            h.join()
                .expect("commit thread panicked")
                .expect("commit ok"),
        );
    }
    assert_eq!(
        engine.add_calls(),
        1,
        "concurrent commits must Add exactly once"
    );
    assert_eq!(
        refs[0], refs[1],
        "both callers see the recorded association"
    );
    assert_eq!(refs[0].as_deref(), Some("1001"));
}

/// G5-closing package (owner decision 2026-11-09): the GUI recovery
/// rows read exactly the set `query` answers `recovery_required` for.
/// Presentation only - listing must not mutate or materialize anything.
#[test]
fn recovery_entries_list_exactly_the_pending_associations() {
    let clock = Arc::new(ManualClock::new());
    let engine = Arc::new(FakeEngine::default());
    let c = coordinator(engine.clone(), clock, 60_000);
    assert!(c.recovery_entries().is_empty());
    // A healthy commit associates immediately: never listed.
    c.prepare(ALICE, "tx-ok", intent(), false).unwrap();
    assert_eq!(
        c.commit(ALICE, "tx-ok", true, None).unwrap().status,
        IntegrationStatus::Committed
    );
    assert!(c.recovery_entries().is_empty());
    // Engine down: the commitment persists, association stays pending.
    engine.set_down(true);
    c.prepare(ALICE, "tx-lost", intent(), false).unwrap();
    assert_eq!(
        c.commit(ALICE, "tx-lost", true, None).unwrap().status,
        IntegrationStatus::RecoveryRequired
    );
    assert_eq!(engine.add_calls(), 1, "only the healthy commit Added");
    let entries = c.recovery_entries();
    assert_eq!(entries.len(), 1);
    let e = &entries[0];
    assert_eq!(e.tx, "tx-lost");
    assert_eq!(e.caller, ALICE);
    assert_eq!(e.url.as_deref(), Some("https://example.com/file.bin"));
    assert_eq!(e.filename_hint.as_deref(), Some("file.bin"));
    assert_eq!(e.size_hint, Some(65_536));
    assert_eq!(e.committed_at_ms, T0);
    // Listing is a pure read: the pending record is untouched.
    assert_eq!(c.recovery_entries().len(), 1);
    assert_eq!(
        c.query(ALICE, "tx-lost").unwrap().status,
        IntegrationStatus::RecoveryRequired
    );
    // An aborted transaction is never a recovery row.
    engine.set_down(false);
    c.prepare(ALICE, "tx-ab", intent(), false).unwrap();
    c.abort(ALICE, "tx-ab", true).unwrap();
    let entries = c.recovery_entries();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].tx, "tx-lost");
}

/// Browser integration item 1: a running-session register/unregister
/// replaces the allow-list on the live coordinator, and pairing
/// (check_caller) reads the replaced list from the coordinator mutex.
#[test]
fn set_allowed_callers_replaces_the_live_allow_list() {
    let engine = Arc::new(FakeEngine::default());
    let clock = Arc::new(ManualClock::new());
    let c = coordinator(engine, clock, 60_000);
    // ALICE and BOB start allowed (see `coordinator` above).
    assert!(c.caller_allowed(ALICE));
    assert!(c.caller_allowed(BOB));
    assert!(c.prepare(ALICE, "tx-1", intent(), false).is_ok());

    // Unregister ALICE: the GUI hands the freshly read callers.json.
    c.set_allowed_callers(vec![BOB.to_string()]);
    assert!(!c.caller_allowed(ALICE));
    assert!(c.caller_allowed(BOB));
    assert!(c.prepare(ALICE, "tx-2", intent(), false).is_err());
    assert!(c.prepare(BOB, "tx-3", intent(), false).is_ok());

    // Register ALICE again: the list is replaced, not appended to a
    // stale snapshot, and the previously prepared record is unaffected.
    c.set_allowed_callers(vec![ALICE.to_string(), BOB.to_string()]);
    assert!(c.caller_allowed(ALICE));
    assert!(c.prepare(ALICE, "tx-4", intent(), false).is_ok());
}

/// Browser integration item 2: the status light reads the newest
/// journal row for one browser directly (no coordinator involved).
#[test]
fn last_connection_ms_reads_the_newest_row_for_one_browser() {
    let dir = std::env::temp_dir().join(format!("udm-integration-journal-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let paths = Paths {
        root: dir.clone(),
        db_file: dir.join("udm.redb"),
        log_file: dir.join("udm.log"),
        temp_dir: dir.join("tmp"),
        default_download_dir: dir.clone(),
        portable: true,
        exe_dir: None,
    };
    let _ = std::fs::create_dir_all(dir.join("integration"));
    std::fs::write(
        dir.join("integration").join("records.json"),
        r#"[{"tx":"a","caller":"chrome:ext-a","intent":null,"fingerprint":null,"state":"prepared","created_at_ms":1000,"expires_at_ms":null,"transition_at_ms":1000,"disposition":"unresolved","engine_task_id":null,"association_pending":false,"outcome":null},{"tx":"b","caller":"chrome:ext-a","intent":null,"fingerprint":null,"state":"prepared","created_at_ms":3000,"expires_at_ms":null,"transition_at_ms":3000,"disposition":"unresolved","engine_task_id":null,"association_pending":false,"outcome":null},{"tx":"c","caller":"firefox:ext-b","intent":null,"fingerprint":null,"state":"prepared","created_at_ms":2000,"expires_at_ms":null,"transition_at_ms":2000,"disposition":"unresolved","engine_task_id":null,"association_pending":false,"outcome":null}]"#,
    )
    .unwrap();
    assert_eq!(
        usagi::integration::last_connection_ms(&paths, "chrome"),
        Some(3000)
    );
    assert_eq!(
        usagi::integration::last_connection_ms(&paths, "firefox"),
        Some(2000)
    );
    assert_eq!(usagi::integration::last_connection_ms(&paths, "edge"), None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Browser integration item 3: the relocation repair repoints the
/// manifest `path` field at the sibling host exe; a missing manifest
/// fails so the caller leaves the registry key alone.
#[test]
fn repoint_manifest_sets_the_path_field_and_fails_when_absent() {
    let dir = std::env::temp_dir().join(format!("udm-integration-manifest-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let paths = Paths {
        root: dir.clone(),
        db_file: dir.join("udm.redb"),
        log_file: dir.join("udm.log"),
        temp_dir: dir.join("tmp"),
        default_download_dir: dir.clone(),
        portable: true,
        exe_dir: None,
    };
    let _ = std::fs::create_dir_all(dir.join("integration"));
    assert!(usagi::integration::repoint_manifest(
        &paths,
        "chrome",
        std::path::Path::new(r"C:\udm\udm-host.exe")
    )
    .is_err());
    std::fs::write(
        dir.join("integration").join("host-manifest-chrome.json"),
        r#"{"name":"pw.cino.udm.integration.chrome","description":"UDM browser integration host","path":"D:\\old\\udm-host.exe","type":"stdio","allowed_origins":["chrome-extension://abc/"]}"#,
    )
    .unwrap();
    let out = usagi::integration::repoint_manifest(
        &paths,
        "chrome",
        std::path::Path::new(r"C:\udm\udm-host.exe"),
    )
    .unwrap();
    assert_eq!(out, dir.join("integration").join("host-manifest-chrome.json"));
    let text = std::fs::read_to_string(&out).unwrap();
    assert!(text.contains(r#""path": "C:\\udm\\udm-host.exe""#));
    assert!(text.contains("chrome-extension://abc/"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A missing manifest is recreated, then repoint keeps the caller list.
#[test]
fn write_host_manifest_then_repoint_keeps_the_caller_list() {
    let dir =
        std::env::temp_dir().join(format!("udm-integration-write-manifest-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let paths = Paths {
        root: dir.clone(),
        db_file: dir.join("udm.redb"),
        log_file: dir.join("udm.log"),
        temp_dir: dir.join("tmp"),
        default_download_dir: dir.clone(),
        portable: true,
        exe_dir: None,
    };
    let exe = std::path::Path::new(r"C:\udm\udm-host.exe");
    assert!(usagi::integration::repoint_manifest(&paths, "firefox", exe).is_err());
    usagi::integration::write_host_manifest(
        &paths,
        "firefox",
        "pw.cino.udm.integration.firefox",
        exe,
        "udm-integration@cino.pw",
    )
    .unwrap();
    usagi::integration::write_host_manifest(
        &paths,
        "chrome",
        "pw.cino.udm.integration.chrome",
        exe,
        "abcdefghijklmnopabcdefghijklmnop",
    )
    .unwrap();
    let firefox = usagi::integration::repoint_manifest(&paths, "firefox", exe).unwrap();
    let chrome = usagi::integration::repoint_manifest(&paths, "chrome", exe).unwrap();
    let firefox_text = std::fs::read_to_string(&firefox).unwrap();
    let chrome_text = std::fs::read_to_string(&chrome).unwrap();
    assert!(firefox_text.contains("allowed_extensions"));
    assert!(firefox_text.contains("udm-integration@cino.pw"));
    assert!(chrome_text.contains("allowed_origins"));
    assert!(chrome_text.contains("chrome-extension://abcdefghijklmnopabcdefghijklmnop/"));
    // write_host_manifest writes the full chromium list: the registered
    // id plus every published store id, deduplicated.
    let chrome_json: serde_json::Value = serde_json::from_str(&chrome_text).unwrap();
    let origins = chrome_json["allowed_origins"].as_array().unwrap();
    assert_eq!(
        *origins,
        usagi::integration::chromium_allowed_origins("abcdefghijklmnopabcdefghijklmnop")
            .iter()
            .map(|o| serde_json::Value::String(o.clone()))
            .collect::<Vec<_>>()
    );
    let _ = std::fs::remove_dir_all(&dir);
}
