//! The two engine halves of the Settings > Downloads additions: the total
//! speed limit (stored with the other speed caps, live at once) and the
//! automatic retry after a network failure.

use std::net::TcpListener;
use std::path::Path;
use std::time::{Duration, Instant};

use usagi::config::TransportPref;
use usagi::engine::auto_retry::{AUTO_RETRY_DELAY, MAX_AUTO_RETRIES};
use usagi::engine::budget::Cap;
use usagi::store::TaskState;
use usagi::{AddRequest, Engine, EngineBuilder, Paths, Settings};

fn paths(root: &Path) -> Paths {
    Paths {
        root: root.into(),
        db_file: root.join("udm.redb"),
        log_file: root.join("logs/udm.log"),
        temp_dir: root.join("tmp"),
        default_download_dir: root.join("downloads"),
        portable: true,
        exe_dir: Some(root.into()),
    }
}

fn engine(root: &Path, auto_retry: bool) -> Engine {
    let s = Settings {
        http3_enabled: false,
        dual_stack_paths: false,
        use_system_proxy: false,
        learn_alt_svc: false,
        transport_pref: TransportPref::NoHttp3,
        connect_timeout_secs: 3,
        max_retries: 0,
        auto_retry,
        default_download_dir: root.join("downloads").to_string_lossy().into_owned(),
        ..Settings::default()
    };
    EngineBuilder::new()
        .paths(paths(root))
        .settings(s)
        .worker_threads(2)
        .build()
        .unwrap()
}

fn until(what: &str, mut ok: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while Instant::now() < deadline {
        if ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("timed out waiting for {what}");
}

/// A loopback port nobody listens on: connecting is refused at once.
fn refused_url() -> String {
    let port = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    format!("http://127.0.0.1:{port}/file.bin")
}

#[test]
fn the_total_speed_limit_applies_at_once_and_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    {
        let engine = engine(dir.path(), false);
        assert_eq!(engine.speed_limit(), None);
        assert!(engine.set_speed_limit(Some(0)).is_err(), "zero is not a limit");

        engine.set_speed_limit(Some(512 * 1024)).unwrap();
        assert_eq!(engine.speed_limit(), Some(512 * 1024));
        assert_eq!(engine.budget().policies().app, Cap::capped(512 * 1024).unwrap());
        assert!(engine.budget().is_active());
        engine.shutdown();
    }
    {
        let engine = engine(dir.path(), false);
        assert_eq!(engine.speed_limit(), Some(512 * 1024));
        assert_eq!(engine.budget().policies().app, Cap::capped(512 * 1024).unwrap());

        engine.set_speed_limit(None).unwrap();
        assert_eq!(engine.speed_limit(), None);
        assert_eq!(engine.budget().policies().app, Cap::Disabled);
        engine.shutdown();
    }
    let engine = engine(dir.path(), false);
    assert_eq!(engine.speed_limit(), None);
    engine.shutdown();
}

#[test]
fn a_network_failure_is_tried_again_by_itself_until_the_user_acts() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path(), true);
    let id = engine
        .add(AddRequest::new(refused_url()).filename("file.bin"))
        .unwrap();
    until("the first run fails", || {
        engine.task(id).is_some_and(|t| t.state == TaskState::Failed)
    });
    until("an automatic retry is armed", || engine.auto_retry_in(id).is_some());
    let wait = engine.auto_retry_in(id).unwrap();
    assert!(wait <= AUTO_RETRY_DELAY && wait > AUTO_RETRY_DELAY - Duration::from_secs(10));
    assert_eq!(MAX_AUTO_RETRIES, 3);

    // The user's own Retry takes over: the pending automatic retry is
    // dropped, the run fails again at once (nothing listens), and a fresh
    // automatic retry is armed from that new failure, later than the first.
    let first_due = Instant::now() + wait;
    std::thread::sleep(Duration::from_millis(1500));
    engine.retry(id).unwrap();
    until("a fresh automatic retry is armed after the user's retry", || {
        engine
            .auto_retry_in(id)
            .is_some_and(|w| Instant::now() + w > first_due + Duration::from_secs(1))
    });

    // Cancel drops it for good.
    engine.cancel(id).unwrap();
    until("cancel lands", || {
        engine.task(id).is_some_and(|t| t.state == TaskState::Canceled)
    });
    assert!(engine.auto_retry_in(id).is_none());
    engine.shutdown();
}

#[test]
fn with_the_setting_off_a_network_failure_stays_failed() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path(), false);
    let id = engine
        .add(AddRequest::new(refused_url()).filename("file.bin"))
        .unwrap();
    until("the run fails", || {
        engine.task(id).is_some_and(|t| t.state == TaskState::Failed)
    });
    std::thread::sleep(Duration::from_millis(500));
    assert!(engine.auto_retry_in(id).is_none());
    engine.shutdown();
}
