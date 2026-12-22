//! An HTTP/3 body that goes silent after its headers must not hold the
//! download on QUIC: the retry has to go out over TCP.
#[path = "common/mod.rs"]
mod common;
#[path = "common/transport_fixture.rs"]
mod fixture;
use fixture::{Fixture, SIZE};
use std::sync::Arc;
use std::time::Duration;
use usagi::net::altsvc::{origin_key, AltSvcEntry};
use usagi::net::h3::H3Pool;
use usagi::store::TaskState;
use usagi::{AddRequest, EngineBuilder, Paths, Settings};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_silent_h3_body_is_retried_over_tcp() {
    let f = Fixture::start().await.expect("fixture unavailable");
    f.gates[2].hold();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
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
    e.net().install_h3_pool(Arc::new(
        H3Pool::with_client_config(
            Duration::from_secs(2),
            "h3-stall",
            f.ca.quic_client_config().unwrap(),
        )
        .unwrap(),
    ));
    let mut entry = AltSvcEntry::new("localhost", f.h3.port(), 3600);
    entry.origin = origin_key("localhost", f.v4.port());
    e.net().alt_svc_store().put(entry);

    let id = e
        .add(AddRequest::new(f.url()).filename("proof.bin"))
        .unwrap();
    let started = std::time::Instant::now();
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
    assert!(
        !f.gates[2].events.lock().unwrap().is_empty(),
        "the first attempt must have used HTTP/3"
    );
    let file = std::fs::read(&task.final_path).unwrap();
    assert_eq!(file.len(), SIZE);
    assert!(file == fixture::payload());
    e.shutdown();
}
