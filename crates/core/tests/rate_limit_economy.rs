//! Unit 2 (rate-limit 429 resilience): request economy on the
//! handoff path. One probe per handoff: the engine admission reuses
//! the probe the handoff dialog just ran on the same net stack, and
//! retries of the task never re-probe. Non-handoff adds keep the old
//! behavior (the engine probes for itself, every attempt).
//!
//! The loopback server records every request as (method, ranged?).
//! Against this server a probe costs a HEAD plus a ranged GET, and a
//! no-ranges download is one plain GET - so the counts below separate
//! probes from downloads exactly.

use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use usagi::{
    config::TransportPref,
    engine::{AddRequest, Engine, EngineBuilder},
    Settings, TaskState,
};

const TOTAL: usize = 64 * 1024;

fn body() -> Vec<u8> {
    (0..TOTAL).map(|i| (i % 251) as u8).collect()
}

#[derive(Clone, Debug, PartialEq)]
enum Req {
    Head,
    GetRanged,
    Get,
}

struct Server {
    url: String,
    requests: Arc<Mutex<Vec<Req>>>,
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Server {
    /// `fail_download_gets`: the first N plain (download) GETs are
    /// answered 429 without Retry-After; ranged probe GETs always
    /// serve. HEAD never advertises Accept-Ranges, so a download is
    /// exactly one plain GET.
    fn start(fail_download_gets: usize) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/file.bin", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (log, s) = (requests.clone(), stop.clone());
        let failed = Arc::new(AtomicUsize::new(0));
        let payload = body();
        let thread = thread::spawn(move || {
            while !s.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let log = log.clone();
                        let failed = failed.clone();
                        let payload = payload.clone();
                        thread::spawn(move || {
                            let _ = serve(stream, &payload, &log, &failed, fail_download_gets);
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                    }
                    Err(e) => panic!("{e}"),
                }
            }
        });
        Self {
            url,
            requests,
            stop,
            thread: Some(thread),
        }
    }

    fn log(&self) -> Vec<Req> {
        self.requests.lock().unwrap().clone()
    }

    fn heads(&self) -> usize {
        self.log().iter().filter(|r| **r == Req::Head).count()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn serve(
    mut stream: std::net::TcpStream,
    payload: &[u8],
    log: &Mutex<Vec<Req>>,
    failed_downloads: &AtomicUsize,
    fail_download_gets: usize,
) -> std::io::Result<()> {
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
    if text.starts_with("HEAD ") {
        log.lock().unwrap().push(Req::Head);
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nETag: \"eco-v1\"\r\nConnection: close\r\n\r\n",
            payload.len()
        )?;
        return Ok(());
    }
    let range = text.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        if name.trim().eq_ignore_ascii_case("range") {
            Some(value.trim().to_string())
        } else {
            None
        }
    });
    if range.as_deref() == Some("bytes=0-0") {
        log.lock().unwrap().push(Req::GetRanged);
    } else {
        log.lock().unwrap().push(Req::Get);
        let n = failed_downloads.fetch_add(1, Ordering::SeqCst) + 1;
        if n <= fail_download_gets {
            write!(
                stream,
                "HTTP/1.1 429 Too Many Requests\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            )?;
            return Ok(());
        }
    }
    // Range is ignored on purpose: a 200 with the full body keeps the
    // probe's accept_ranges false, so a download is one GET.
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nETag: \"eco-v1\"\r\nConnection: close\r\n\r\n",
        payload.len()
    )?;
    stream.write_all(payload)?;
    let _ = stream.flush();
    Ok(())
}

fn engine(root: &std::path::Path) -> Engine {
    let paths = usagi::paths::Paths {
        root: root.into(),
        db_file: root.join("test.redb"),
        log_file: root.join("logs/test.log"),
        temp_dir: root.join("tmp"),
        default_download_dir: root.join("downloads"),
        portable: true,
        exe_dir: Some(root.into()),
    };
    EngineBuilder::new()
        .paths(paths)
        .settings(Settings {
            http3_enabled: false,
            use_system_proxy: false,
            learn_alt_svc: false,
            segments_per_task: 1,
            min_segment_bytes: TOTAL as u64,
            stall_timeout_secs: 5,
            verify_checksums: true,
            max_retries: 5,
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
        thread::sleep(Duration::from_millis(10));
    }
}

/// What the handoff dialog does before the user confirms: one probe
/// on the engine's own net stack.
fn dialog_probe(engine: &Engine, url: &str) {
    // The real dialog probes with the engine settings transport pref
    // (handoff_dialog.rs start_probe); the task record carries that
    // same pref, so the cache key lines up on both sides.
    let net = engine.net();
    let pref = engine.settings().transport_pref;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let info = runtime.block_on(net.probe(url, pref)).unwrap();
    assert_eq!(info.status, 200);
    assert_eq!(info.size, Some(TOTAL as u64));
}

#[test]
fn handoff_admission_reuses_the_dialog_probe() {
    let dir = tempfile::tempdir().unwrap();
    let server = Server::start(0);
    let engine = engine(dir.path());
    dialog_probe(&engine, &server.url);
    let after_probe = server.log();
    assert_eq!(
        server.heads(),
        1,
        "the dialog probe probes once: {after_probe:?}"
    );

    let id = engine
        .add(AddRequest::new(server.url.clone()).integration_tx("tx-economy"))
        .unwrap();
    wait_until("task completed", Duration::from_secs(60), || {
        engine.task(id).unwrap().state == TaskState::Completed
    });
    assert_eq!(
        std::fs::read(&engine.task(id).unwrap().final_path).unwrap(),
        body()
    );
    let log = server.log();
    assert_eq!(server.heads(), 1, "admission must not re-probe: {log:?}");
    assert_eq!(
        log.len(),
        after_probe.len() + 1,
        "after the dialog probe, exactly one request (the GET) may follow: {log:?}"
    );
    assert_eq!(
        log.last(),
        Some(&Req::Get),
        "the one request is the download GET: {log:?}"
    );
    engine.shutdown();
}

#[test]
fn handoff_retries_never_reprobe() {
    let dir = tempfile::tempdir().unwrap();
    // The first two download GETs are rate-limited; the task must
    // wait them out (unit 1 ladder) and still run on the one probe.
    let server = Server::start(2);
    let engine = engine(dir.path());
    dialog_probe(&engine, &server.url);

    let id = engine
        .add(AddRequest::new(server.url.clone()).integration_tx("tx-retry"))
        .unwrap();
    wait_until("task completed", Duration::from_secs(120), || {
        engine.task(id).unwrap().state == TaskState::Completed
    });
    assert_eq!(
        std::fs::read(&engine.task(id).unwrap().final_path).unwrap(),
        body()
    );
    let log = server.log();
    assert_eq!(server.heads(), 1, "no attempt may re-probe: {log:?}");
    let gets = log.iter().filter(|r| **r == Req::Get).count();
    assert!(gets >= 3, "two 429s then the serving GET: {log:?}");
    engine.shutdown();
}

#[test]
fn non_handoff_add_still_probes_for_itself() {
    let dir = tempfile::tempdir().unwrap();
    let server = Server::start(0);
    let engine = engine(dir.path());
    // A manual probe happened (quick-add style), but the add carries
    // no handoff marker: the engine must probe as it always did.
    dialog_probe(&engine, &server.url);

    let id = engine.add(AddRequest::new(server.url.clone())).unwrap();
    wait_until("task completed", Duration::from_secs(60), || {
        engine.task(id).unwrap().state == TaskState::Completed
    });
    assert_eq!(
        server.heads(),
        2,
        "a non-handoff add re-probes: {:?}",
        server.log()
    );
    engine.shutdown();
}

#[test]
fn probe_cache_is_bounded_by_age_url_and_pref() {
    let dir = tempfile::tempdir().unwrap();
    let server = Server::start(0);
    let engine = engine(dir.path());
    let net = engine.net();
    let pref = engine.settings().transport_pref;
    assert!(
        net.probe_cached(&server.url, pref, Duration::from_secs(60))
            .is_none(),
        "nothing is cached before the first probe"
    );
    dialog_probe(&engine, &server.url);
    let hit = net
        .probe_cached(&server.url, pref, Duration::from_secs(60))
        .expect("the dialog probe is cached");
    assert_eq!(hit.size, Some(TOTAL as u64));
    assert!(
        net.probe_cached("http://127.0.0.1:9/other", pref, Duration::from_secs(60))
            .is_none(),
        "a different URL misses"
    );
    let other_pref = if pref == TransportPref::Auto {
        TransportPref::PreferHttp3
    } else {
        TransportPref::Auto
    };
    assert!(
        net.probe_cached(&server.url, other_pref, Duration::from_secs(60))
            .is_none(),
        "a different pref misses"
    );
    thread::sleep(Duration::from_millis(30));
    assert!(
        net.probe_cached(&server.url, pref, Duration::from_millis(1))
            .is_none(),
        "an entry older than max_age is refused (the lease bound)"
    );
    engine.shutdown();
}
