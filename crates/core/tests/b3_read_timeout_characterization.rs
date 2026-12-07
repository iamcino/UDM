//! Permanent H1 characterization for the `read_timeout` ruling.
//!
//! A continuously capped response must use the client without reqwest's read
//! guard: budget waits are not origin silence. The off-to-on leg separately
//! proves that a response opened while every policy was disabled is reopened
//! exactly once onto that unguarded client when a cap appears.

#[allow(dead_code)]
#[path = "common/b3_origin.rs"]
mod b3_origin;
#[path = "common/mod.rs"]
mod common;

use b3_origin::{payload, sha, Gate, PlainOrigin};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use usagi::config::TransportPref;
use usagi::engine::budget::{Cap, SpeedPolicies};
use usagi::{
    AddRequest, Engine, EngineBuilder, ExpectedHash, HashAlgo, Paths, Settings, TaskState,
};

const TINY_SIZE: usize = 16 * 1024;
const OFF_TO_ON_SIZE: usize = 16 * 1024 * 1024;
const TINY_RATE: u64 = 1024;
const RELEASE_RATE: u64 = 32 * 1024 * 1024;

fn engine(root: &Path, stall_timeout_secs: u64, max_retries: u32) -> Engine {
    EngineBuilder::new()
        .paths(Paths {
            root: root.into(),
            db_file: root.join("udm.redb"),
            log_file: root.join("logs/udm.log"),
            temp_dir: root.join("tmp"),
            default_download_dir: root.join("downloads"),
            portable: true,
            exe_dir: Some(root.into()),
        })
        .settings(Settings {
            http3_enabled: false,
            dual_stack_paths: false,
            use_system_proxy: false,
            learn_alt_svc: false,
            transport_pref: TransportPref::NoHttp3,
            segments_per_task: 1,
            min_segment_bytes: 64 * 1024,
            write_buffer_bytes: 1024,
            stall_timeout_secs,
            max_retries,
            persist_interval_ms: 200,
            verify_checksums: true,
            default_download_dir: root.join("downloads").to_string_lossy().into_owned(),
            ..Settings::default()
        })
        .build()
        .unwrap()
}

async fn wait_for(what: &str, limit: Duration, mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(
            started.elapsed() < limit,
            "{what} not reached within {limit:?}"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

async fn finish(engine: &Engine, id: u64, size: usize, expected_sha: &str) {
    // The 60 s stall leg uses the same generous outer wait as the 5 s leg;
    // run_tiny separately enforces the required sub-60 s completion bound.
    wait_for("terminal state", Duration::from_secs(120), || {
        engine.task(id).unwrap().state.is_terminal()
    })
    .await;
    let terminal = engine.task(id).unwrap();
    assert_eq!(terminal.state, TaskState::Completed, "{terminal:?}");

    // Completed is published just before the live received counter is
    // reconciled, so wait for the final value rather than sampling that window.
    wait_for("settled received counter", Duration::from_secs(30), || {
        engine.task(id).unwrap().received == size as u64
    })
    .await;
    let task = engine.task(id).unwrap();
    let actual_sha = sha(&std::fs::read(&task.final_path).unwrap());
    assert_eq!(actual_sha, expected_sha, "final payload hash mismatch");
    assert_eq!(task.received, size as u64, "{task:?}");
    assert_eq!(
        task.attempts, 0,
        "budget wait spent a task attempt: {task:?}"
    );
    assert!(task.segment_retry.is_none(), "{task:?}");
    assert!(
        engine.budget().throttle_wait(id) > Duration::ZERO,
        "the cap never recorded a throttle wait"
    );
}

async fn run_tiny(stall_timeout_secs: u64) {
    let dir = tempfile::tempdir().unwrap();
    let origin = PlainOrigin::start(TINY_SIZE);
    let engine = engine(dir.path(), stall_timeout_secs, 0);
    let expected_sha = sha(&payload(TINY_SIZE));
    let expected_hash = ExpectedHash::new(HashAlgo::Sha256, expected_sha.clone()).unwrap();
    let id = engine
        .add(
            AddRequest::new(origin.url.clone())
                .filename(format!("tiny-stall{stall_timeout_secs}.bin"))
                .segments(1)
                .expected_hash(expected_hash)
                .start_paused(true),
        )
        .unwrap();

    engine.budget().set_policies(SpeedPolicies {
        default_file: Cap::capped(TINY_RATE).unwrap(),
        ..SpeedPolicies::default()
    });
    let started = Instant::now();
    engine.resume(id).unwrap();
    finish(&engine, id, TINY_SIZE, &expected_sha).await;
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "stall={stall_timeout_secs} tiny capped transfer did not complete in under 60s: {:?}",
        started.elapsed()
    );

    engine.shutdown();
    drop(origin);
}

/// Former stall=5 failure: the 1 KiB/s credit wait used to trip reqwest's
/// 5 s read timeout. It must now finish intact without spending retry budget.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn h1_tiny_cap_stall5_former_read_timeout_failure() {
    run_tiny(5).await;
}

/// Former stall=60 control: the same tiny capped transfer already had enough
/// read-guard headroom. Both legs now characterize identical successful A/B
/// outcomes, while retaining the sub-60 s bound and zero retry accounting.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn h1_tiny_cap_stall60_read_timeout_control() {
    run_tiny(60).await;
}

/// Off-to-on amendment: the first response is opened on the guarded client
/// while policies are continuously disabled. Enabling the cap must reopen that
/// one guarded response onto the unguarded budget client, not re-probe the task
/// or spend a task attempt.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn h1_off_to_on_reopens_guarded_response_once() {
    let dir = tempfile::tempdir().unwrap();
    let gate = Gate::new(256 * 1024);
    let origin = PlainOrigin::start_gated(OFF_TO_ON_SIZE, gate.clone());
    let engine = engine(dir.path(), 5, 1);
    let expected_sha = sha(&payload(OFF_TO_ON_SIZE));
    let expected_hash = ExpectedHash::new(HashAlgo::Sha256, expected_sha.clone()).unwrap();
    let id = engine
        .add(
            AddRequest::new(origin.url.clone())
                .filename("off-to-on.bin")
                .segments(1)
                .expected_hash(expected_hash)
                .start_paused(true),
        )
        .unwrap();

    engine.budget().set_policies(SpeedPolicies::default());
    assert!(!engine.budget().is_active());
    engine.resume(id).unwrap();

    // Catch the initial guarded response while it is still downloading. A fast
    // loopback finish is a failed precondition, not permission to skip the leg.
    let progress_started = Instant::now();
    loop {
        let task = engine.task(id).unwrap();
        if task.received >= 64 * 1024 && task.state == TaskState::Downloading {
            break;
        }
        assert!(
            !task.state.is_terminal() && task.state != TaskState::Verifying,
            "transfer finished before the off-to-on cap could be enabled: {task:?}"
        );
        assert!(
            progress_started.elapsed() < Duration::from_secs(30),
            "active 64 KiB progress was not reached before cap enable: {task:?}"
        );
        tokio::time::sleep(Duration::from_millis(1)).await;
    }

    let requests_before = origin.requests.load(Ordering::SeqCst);
    engine.budget().set_policies(SpeedPolicies {
        default_file: Cap::capped(TINY_RATE).unwrap(),
        ..SpeedPolicies::default()
    });
    let at_enable = engine.task(id).unwrap();
    assert!(
        !at_enable.state.is_terminal() && at_enable.state != TaskState::Verifying,
        "transfer finished before cap enable could trigger the budget-client reopen: {at_enable:?}"
    );

    // This is exactly one BudgetClientReopen handled by the existing segment
    // supervisor: segment zero's sole retry, with no task-level attempt spent.
    let retry_started = Instant::now();
    let retry = loop {
        let task = engine.task(id).unwrap();
        if let Some(retry) = task.segment_retry {
            break retry;
        }
        assert!(
            !task.state.is_terminal(),
            "transfer reached a terminal state before the budget-client reopen was observed: {task:?}"
        );
        assert!(
            retry_started.elapsed() < Duration::from_secs(30),
            "budget-client reopen was not published within 30s: {task:?}"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    };
    assert_eq!(retry.segment, 0, "{retry:?}");
    assert_eq!(retry.attempt, 1, "{retry:?}");
    assert_eq!(retry.max, 1, "{retry:?}");
    assert_eq!(engine.task(id).unwrap().attempts, 0);

    // The reopen is published; the gated first response may go now
    // (the engine has abandoned it for the reopened one).
    gate.release();

    // Do not release the cap until the reopened response has actually waited
    // for credit; otherwise a fast finish would not characterize the new client.
    wait_for(
        "throttle wait on reopened response",
        Duration::from_secs(30),
        || engine.budget().throttle_wait(id) > Duration::ZERO,
    )
    .await;
    engine.budget().set_policies(SpeedPolicies {
        default_file: Cap::capped(RELEASE_RATE).unwrap(),
        ..SpeedPolicies::default()
    });

    finish(&engine, id, OFF_TO_ON_SIZE, &expected_sha).await;
    let requests_after = origin.requests.load(Ordering::SeqCst);
    assert_eq!(
        requests_after,
        requests_before + 1,
        "off-to-on must issue only the segment reopen, never a task re-probe"
    );

    engine.shutdown();
    drop(origin);
}
