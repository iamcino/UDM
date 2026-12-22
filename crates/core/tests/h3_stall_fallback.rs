//! An HTTP/3 path that goes silent must not hold a download: it has to move
//! to TCP, soon when no headers came, on the retry when the body stopped.
#[path = "common/mod.rs"]
mod common;
#[path = "common/transport_fixture.rs"]
mod fixture;
use fixture::{Fixture, SIZE};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};
use usagi::net::altsvc::{origin_key, AltSvcEntry};
use usagi::net::h3::H3Pool;
use usagi::store::TaskState;
use usagi::{AddRequest, Engine, EngineBuilder, Paths, Settings};

fn engine(f: &Fixture, root: &std::path::Path) -> Engine {
    let e = EngineBuilder::new()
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
            http3_enabled: true,
            use_system_proxy: false,
            segments_per_task: 1,
            stall_timeout_secs: 5,
            // One retry: a second HTTP/3 attempt would fail the task.
            max_retries: 1,
            default_download_dir: root.join("downloads").to_string_lossy().into(),
            ..Settings::default()
        })
        .build()
        .unwrap();
    e.net().install_test_root_der(f.ca.ca_der()).unwrap();
    // The production connect timeout, which is also its header timeout.
    e.net().install_h3_pool(Arc::new(
        H3Pool::with_client_config(
            Duration::from_secs(20),
            "h3-stall",
            f.ca.quic_client_config().unwrap(),
        )
        .unwrap(),
    ));
    let mut entry = AltSvcEntry::new("localhost", f.h3.port(), 3600);
    entry.origin = origin_key("localhost", f.v4.port());
    e.net().alt_svc_store().put(entry);
    e
}

/// Download the fixture file, check its bytes, and return the time it took.
async fn download(e: &Engine, f: &Fixture, name: &str) -> Duration {
    let started = Instant::now();
    let id = e.add(AddRequest::new(f.url()).filename(name)).unwrap();
    let task = loop {
        let tasks = e.snapshot();
        let task = tasks.iter().find(|t| t.id == id).unwrap().clone();
        if matches!(task.state, TaskState::Completed | TaskState::Failed) {
            break task;
        }
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "still {:?}",
            task.state
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!(task.state, TaskState::Completed, "{:?}", task.error);
    let file = std::fs::read(&task.final_path).unwrap();
    assert_eq!(file.len(), SIZE);
    assert!(file == fixture::payload());
    started.elapsed()
}

fn h3_requests(f: &Fixture) -> usize {
    f.gates[2].events.lock().unwrap().len()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_silent_h3_body_is_retried_over_tcp() {
    let f = Fixture::start().await.expect("fixture unavailable");
    f.gates[2].hold();
    let dir = tempfile::tempdir().unwrap();
    let e = engine(&f, dir.path());
    download(&e, &f, "proof.bin").await;
    assert!(h3_requests(&f) > 0, "the first attempt must use HTTP/3");
    e.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn h3_without_headers_moves_to_tcp_soon_and_is_remembered() {
    // Owner report 2026-12-22: "Downloading", 0%, 0 connections, HTTP/3, and
    // the file came only after a wait.
    let f = Fixture::start().await.expect("fixture unavailable");
    f.gates[2].mute_get.store(true, Ordering::Relaxed);
    let dir = tempfile::tempdir().unwrap();
    let e = engine(&f, dir.path());
    let first = download(&e, &f, "first.bin").await;
    assert!(first < Duration::from_secs(12), "waited {first:?} on HTTP/3");
    let used = h3_requests(&f);
    assert!(used > 0, "the first attempt must use HTTP/3");

    download(&e, &f, "second.bin").await;
    assert_eq!(h3_requests(&f), used, "the next download must skip HTTP/3");
    e.shutdown();
}
