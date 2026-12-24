//! B3 enabled-path contrast (DEC5 / condition 7). Head-only: it uses
//! `Engine::budget()`, which does not exist at the pre-hook baseline.
//!
//! The disabled-path proof shows byte-for-byte identity; this file shows the
//! hook actually engages when a policy is present, so "identical" cannot mean
//! "the adapter never ran". The full GA5 measurement battery is separate.

#[path = "common/mod.rs"]
mod common;
#[path = "common/transport_fixture.rs"]
mod fixture;

use fixture::Fixture;
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    net::TcpListener,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
use usagi::config::TransportPref;
use usagi::engine::budget::{Cap, FileLimit, Scope, SpeedPolicies};
use usagi::{AddRequest, Engine, EngineBuilder, Paths, Settings, TaskState};

const SIZE: usize = 524288;

fn payload() -> Vec<u8> {
    (0..SIZE).map(|i| ((i * 31 + 17) % 251) as u8).collect()
}

fn payload_sha() -> String {
    hex::encode(Sha256::digest(payload()))
}

struct Origin {
    url: String,
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Origin {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/proof.bin", listener.local_addr().unwrap());
        let stop = Arc::new(AtomicBool::new(false));
        let st = stop.clone();
        let thread = thread::spawn(move || {
            let body = payload();
            let mut workers = Vec::new();
            while !st.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let body = body.clone();
                        workers.push(thread::spawn(move || {
                            let _ = serve(stream, &body);
                        }));
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
            for worker in workers {
                let _ = worker.join();
            }
        });
        Self {
            url,
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for Origin {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn serve(mut stream: std::net::TcpStream, body: &[u8]) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut request = Vec::new();
    while !request.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        stream.read_exact(&mut byte)?;
        request.push(byte[0]);
        if request.len() > 64 * 1024 {
            return Ok(());
        }
    }
    let text = String::from_utf8_lossy(&request);
    let range = text.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        if name.trim().eq_ignore_ascii_case("range") {
            let spec = value.trim().strip_prefix("bytes=")?;
            let (a, b) = spec.split_once('-')?;
            Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?))
        } else {
            None
        }
    });
    let head = text.starts_with("HEAD ");
    let headers = |status: &str, len: usize, extra: String| {
        format!(
            "HTTP/1.1 {status}\r\nContent-Length: {len}\r\nAccept-Ranges: bytes\r\nETag: \"fixed\"\r\n{extra}Connection: close\r\n\r\n"
        )
    };
    if head {
        stream.write_all(headers("200 OK", body.len(), String::new()).as_bytes())?;
        return Ok(());
    }
    match range {
        Some((a, b)) => {
            let slice = &body[a..=b];
            let extra = format!("Content-Range: bytes {a}-{b}/{}\r\n", body.len());
            stream.write_all(headers("206 Partial Content", slice.len(), extra).as_bytes())?;
            stream.write_all(slice)?;
        }
        None => {
            stream.write_all(headers("200 OK", body.len(), String::new()).as_bytes())?;
            stream.write_all(body)?;
        }
    }
    let _ = stream.flush();
    Ok(())
}

fn plain_engine(root: &Path) -> Engine {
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
            segments_per_task: 4,
            min_segment_bytes: 65536,
            write_buffer_bytes: 1024,
            stall_timeout_secs: 5,
            max_retries: 0,
            verify_checksums: true,
            default_download_dir: root.join("downloads").to_string_lossy().into_owned(),
            ..Settings::default()
        })
        .build()
        .unwrap()
}

fn wait_until(what: &str, limit: Duration, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(
            start.elapsed() < limit,
            "{what} not reached within {limit:?}"
        );
        thread::sleep(Duration::from_millis(5));
    }
}

fn finish(e: &Engine, id: u64) -> usagi::TaskSnapshot {
    wait_until("terminal", Duration::from_secs(120), || {
        e.task(id).unwrap().state.is_terminal()
    });
    let task = e.task(id).unwrap();
    assert_eq!(task.state, TaskState::Completed, "{task:?}");
    assert_eq!(
        hex::encode(Sha256::digest(std::fs::read(&task.final_path).unwrap())),
        payload_sha()
    );
    // A limit-induced wait must never spend retry allowance.
    assert_eq!(task.attempts, 0, "{task:?}");
    assert!(task.segment_retry.is_none(), "{task:?}");
    task
}

/// App aggregate cap: one bucket shared by every segment of the task.
#[test]
fn app_cap_throttles_the_real_read_path() {
    let origin = Origin::start();
    let dir = tempfile::tempdir().unwrap();
    let e = plain_engine(dir.path());
    let rate = 128 * 1024u64;
    e.budget().set_policies(SpeedPolicies {
        app: Cap::capped(rate).unwrap(),
        ..SpeedPolicies::default()
    });
    assert!(e.budget().is_active());
    let started = Instant::now();
    let id = e
        .add(AddRequest::new(origin.url.clone()).filename("proof.bin"))
        .unwrap();
    let task = finish(&e, id);
    let elapsed = started.elapsed();
    assert_eq!(task.received, SIZE as u64);
    assert_eq!(e.budget().committed_bytes(Scope::App), SIZE as u64);
    // No file policy applies, so no file bucket is charged.
    assert_eq!(e.budget().committed_bytes(Scope::File(id)), 0);
    let wait = e.budget().throttle_wait(id);
    assert!(
        wait > Duration::from_millis(500),
        "hook never waited: {wait:?}"
    );
    // r*T + C allowance: T >= SIZE/r - 1s.
    let floor = Duration::from_secs(SIZE as u64 / rate - 1);
    assert!(elapsed >= floor, "not throttled: {elapsed:?} < {floor:?}");
    e.shutdown();
}

/// Unlimited file override bypasses only the file default, never the app cap.
#[test]
fn unlimited_override_still_obeys_the_app_cap() {
    let origin = Origin::start();
    let dir = tempfile::tempdir().unwrap();
    let e = plain_engine(dir.path());
    let rate = 128 * 1024u64;
    let id = e
        .add(
            AddRequest::new(origin.url.clone())
                .filename("proof.bin")
                .start_paused(true),
        )
        .unwrap();
    e.budget().set_policies(SpeedPolicies {
        default_file: Cap::capped(64 * 1024).unwrap(),
        app: Cap::capped(rate).unwrap(),
        file: [(id, FileLimit::Unlimited)].into_iter().collect(),
        ..SpeedPolicies::default()
    });
    let started = Instant::now();
    e.resume(id).unwrap();
    finish(&e, id);
    let elapsed = started.elapsed();
    assert_eq!(e.budget().committed_bytes(Scope::App), SIZE as u64);
    assert_eq!(e.budget().committed_bytes(Scope::File(id)), 0);
    let floor = Duration::from_secs(SIZE as u64 / rate - 1);
    assert!(elapsed >= floor, "app cap bypassed: {elapsed:?}");
    e.shutdown();
}

/// Live disable drains pending bytes and returns to the raw loop.
#[test]
fn live_disable_drains_and_bypasses() {
    let origin = Origin::start();
    let dir = tempfile::tempdir().unwrap();
    let e = plain_engine(dir.path());
    let rate = 16 * 1024u64;
    e.budget().set_policies(SpeedPolicies {
        app: Cap::capped(rate).unwrap(),
        ..SpeedPolicies::default()
    });
    let id = e
        .add(AddRequest::new(origin.url.clone()).filename("proof.bin"))
        .unwrap();
    wait_until("throttled progress", Duration::from_secs(30), || {
        e.task(id).unwrap().received >= 32 * 1024
    });
    let charged = e.budget().committed_bytes(Scope::App);
    assert!(charged >= 32 * 1024, "hook not engaged: {charged}");
    let disabled_at = Instant::now();
    e.budget().set_policies(SpeedPolicies::default());
    assert!(!e.budget().is_active());
    finish(&e, id);
    let drain = disabled_at.elapsed();
    // Against the time the limit would have taken, not a fixed one: a slow
    // disk on a build machine is no sign of a limit.
    let throttled = Duration::from_secs((SIZE as u64 - charged) / rate);
    assert!(
        drain < throttled / 2,
        "disable did not bypass the service: {drain:?} of {throttled:?}"
    );
    // Already committed delivery stays charged; the rest is unthrottled.
    assert_eq!(e.budget().committed_bytes(Scope::App), charged);
    e.shutdown();
}

/// The same hook engages on the TLS fixture's HTTP/2 read path.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn default_file_cap_throttles_h2() {
    let Some(f) = Fixture::start().await else {
        panic!("NOT RUN: fixture unavailable");
    };
    let dir = tempfile::tempdir().unwrap();
    let e = EngineBuilder::new()
        .paths(Paths {
            root: dir.path().into(),
            db_file: dir.path().join("udm.redb"),
            log_file: dir.path().join("logs/udm.log"),
            temp_dir: dir.path().join("tmp"),
            default_download_dir: dir.path().join("downloads"),
            portable: true,
            exe_dir: Some(dir.path().into()),
        })
        .settings(Settings {
            http3_enabled: false,
            dual_stack_paths: false,
            use_system_proxy: false,
            learn_alt_svc: false,
            transport_pref: TransportPref::NoHttp3,
            segments_per_task: 4,
            min_segment_bytes: 65536,
            write_buffer_bytes: 1024,
            stall_timeout_secs: 5,
            max_retries: 0,
            verify_checksums: true,
            default_download_dir: dir.path().join("downloads").to_string_lossy().into_owned(),
            ..Settings::default()
        })
        .build()
        .unwrap();
    e.net().install_test_root_der(f.ca.ca_der()).unwrap();
    let rate = 128 * 1024u64;
    e.budget().set_policies(SpeedPolicies {
        default_file: Cap::capped(rate).unwrap(),
        ..SpeedPolicies::default()
    });
    let started = Instant::now();
    let id = e
        .add(AddRequest::new(f.url()).filename("proof.bin"))
        .unwrap();
    wait_until("terminal", Duration::from_secs(60), || {
        e.task(id).unwrap().state.is_terminal()
    });
    let task = e.task(id).unwrap();
    assert_eq!(task.state, TaskState::Completed, "{task:?}");
    assert_eq!(std::fs::read(&task.final_path).unwrap(), fixture::payload());
    assert_eq!(task.attempts, 0);
    assert!(task.segment_retry.is_none());
    let size = fixture::SIZE as u64;
    // One file bucket shared by all four segments, not four buckets.
    assert_eq!(e.budget().committed_bytes(Scope::File(id)), size);
    assert_eq!(e.budget().committed_bytes(Scope::App), 0);
    assert!(e.budget().throttle_wait(id) > Duration::from_millis(300));
    let floor = Duration::from_millis((size * 1000 / rate).saturating_sub(1000));
    assert!(
        started.elapsed() >= floor,
        "not throttled: {:?}",
        started.elapsed()
    );
    e.shutdown();
}
