//! Unit 3 (rate-limit 429 resilience): per-host cooldown. When a
//! host answers 429, the engine records a cooldown until the computed
//! retry instant; other tasks targeting the same host (scheme + host
//! + port) wait it out instead of issuing requests into the limit. A
//! later 429 extends the cooldown; a successful task clears it. The
//! map is in-memory and bounded.
//!
//! The loopback server timestamps every request, so the engine test
//! can prove the second task's first request left only after the
//! cooldown the first task's 429 created (first ladder floor: 5 s).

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
    requests: Arc<Mutex<Vec<(Instant, Req)>>>,
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Server {
    /// The first `fail_download_gets` download GETs are answered 429
    /// without Retry-After; everything else serves.
    fn start(fail_download_gets: usize) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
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

    fn log(&self) -> Vec<(Instant, Req)> {
        self.requests.lock().unwrap().clone()
    }

    /// The instant of the first download GET (the one the caller set
    /// up to be answered 429), once it has been seen.
    fn first_download_get_at(&self) -> Option<Instant> {
        self.log()
            .iter()
            .find(|(_, r)| *r == Req::Get)
            .map(|(at, _)| *at)
    }

    fn first_request_at(&self) -> Option<Instant> {
        self.log().first().map(|(at, _)| *at)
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
    log: &Mutex<Vec<(Instant, Req)>>,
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
    }
    let text = String::from_utf8_lossy(&request);
    let mut lines = text.lines();
    let first = lines.next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("");
    let range = text.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        if name.trim().eq_ignore_ascii_case("range") {
            Some(value.trim().to_string())
        } else {
            None
        }
    });
    let is_download_get = method == "GET" && range.as_deref() != Some("bytes=0-0");
    if method == "HEAD" {
        log.lock().unwrap().push((Instant::now(), Req::Head));
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n",
            payload.len()
        );
        stream.write_all(head.as_bytes())?;
        return Ok(());
    }
    if range.as_deref() == Some("bytes=0-0") {
        log.lock().unwrap().push((Instant::now(), Req::GetRanged));
    } else {
        log.lock().unwrap().push((Instant::now(), Req::Get));
    }
    if is_download_get && failed_downloads.fetch_add(1, Ordering::SeqCst) < fail_download_gets {
        stream.write_all(
            b"HTTP/1.1 429 Too Many Requests\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        )?;
        return Ok(());
    }
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n",
        payload.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(payload)?;
    Ok(())
}

fn engine(dir: &std::path::Path) -> Engine {
    let paths = usagi::paths::Paths {
        root: dir.into(),
        db_file: dir.join("test.redb"),
        log_file: dir.join("logs/test.log"),
        temp_dir: dir.join("tmp"),
        default_download_dir: dir.join("downloads"),
        portable: true,
        exe_dir: Some(dir.into()),
    };
    EngineBuilder::new()
        .paths(paths)
        .settings(Settings {
            segments_per_task: 1,
            min_segment_bytes: TOTAL as u64,
            http3_enabled: false,
            use_system_proxy: false,
            learn_alt_svc: false,
            default_download_dir: dir.join("downloads").to_string_lossy().into_owned(),
            ..Settings::default()
        })
        .build()
        .unwrap()
}

fn wait_for_task(engine: &Engine, id: u64, timeout: Duration) -> TaskState {
    let deadline = Instant::now() + timeout;
    loop {
        let state = engine.task(id).unwrap().state;
        if matches!(
            state,
            TaskState::Completed | TaskState::Failed | TaskState::Canceled
        ) {
            return state;
        }
        assert!(Instant::now() < deadline, "task {id} stuck in {state:?}");
        thread::sleep(Duration::from_millis(25));
    }
}

#[test]
fn cooldown_map_semantics() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path());
    let net = engine.net();
    let url = "http://example.test/file.bin";

    assert!(net.cooldown_until(url).is_none(), "no cooldown initially");

    let now = Instant::now();
    net.note_rate_limited(url, now + Duration::from_secs(60));
    let until = net.cooldown_until(url).expect("cooldown recorded");
    assert!(until >= now + Duration::from_secs(59));

    // An earlier instant never shortens; a later one extends.
    net.note_rate_limited(url, now + Duration::from_secs(10));
    assert_eq!(net.cooldown_until(url), Some(until), "no shortening");
    net.note_rate_limited(url, now + Duration::from_secs(90));
    assert_eq!(
        net.cooldown_until(url),
        Some(now + Duration::from_secs(90)),
        "a later 429 extends"
    );

    // Keying: default port folds in, scheme and non-default port do not.
    assert!(
        net.cooldown_until("http://example.test:80/other").is_some(),
        "explicit default port is the same key"
    );
    assert!(
        net.cooldown_until("https://example.test/file.bin").is_none(),
        "a different scheme is a different key"
    );
    assert!(
        net.cooldown_until("http://example.test:8080/file.bin").is_none(),
        "a different port is a different key"
    );

    // A successful response clears the host's cooldown.
    net.clear_cooldown(url);
    assert!(net.cooldown_until(url).is_none(), "cleared on success");

    // Expiry: a past deadline is no cooldown.
    net.note_rate_limited(url, Instant::now() + Duration::from_millis(30));
    thread::sleep(Duration::from_millis(60));
    assert!(net.cooldown_until(url).is_none(), "expired entry is gone");

    // The map is bounded: flooding it with hosts cannot grow it past
    // the cap, and the most recent entries survive.
    for i in 0..300 {
        net.note_rate_limited(
            &format!("http://host-{i}.test/file.bin"),
            Instant::now() + Duration::from_secs(120),
        );
    }
    let live = (0..300)
        .filter(|i| net.cooldown_until(&format!("http://host-{i}.test/file.bin")).is_some())
        .count();
    assert!(live <= 256, "map stays bounded, saw {live} live entries");
    assert!(
        net.cooldown_until("http://host-299.test/file.bin").is_some(),
        "the newest entry survives eviction"
    );
    engine.shutdown();
}

#[test]
fn second_task_waits_out_the_first_tasks_cooldown() {
    let dir = tempfile::tempdir().unwrap();
    let server = Server::start(1);
    let other = Server::start(0);
    let engine = engine(dir.path());

    // Task A runs first and eats the 429 on its download GET.
    // Distinct filenames per task: the engine hard-fails a second task
    // whose .part already exists, which is orthogonal to cooldown.
    let a = engine
        .add(AddRequest::new(format!("{}/a.bin", server.url)))
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    let t429 = loop {
        if let Some(at) = server.first_download_get_at() {
            break at;
        }
        assert!(Instant::now() < deadline, "task A never issued its GET");
        thread::sleep(Duration::from_millis(10));
    };
    // The engine records the cooldown in the error path, a hair after
    // the response; give it a cushion before B can race in.
    thread::sleep(Duration::from_millis(300));

    // B targets the same host; C targets a different host (port).
    let b = engine
        .add(AddRequest::new(format!("{}/b.bin", server.url)))
        .unwrap();
    let c_added = Instant::now();
    let c = engine
        .add(AddRequest::new(format!("{}/c.bin", other.url)))
        .unwrap();

    assert_eq!(wait_for_task(&engine, a, Duration::from_secs(30)), TaskState::Completed);
    assert_eq!(wait_for_task(&engine, b, Duration::from_secs(30)), TaskState::Completed);
    assert_eq!(wait_for_task(&engine, c, Duration::from_secs(30)), TaskState::Completed);

    // B issued nothing until the cooldown (first ladder floor, 5 s)
    // had nearly run out; its first request is its admission probe.
    let b_first = server
        .log()
        .iter()
        .filter(|(at, _)| *at > t429 + Duration::from_millis(300))
        .map(|(at, _)| *at)
        .min()
        .expect("B issued a request after the 429");
    assert!(
        b_first >= t429 + Duration::from_secs(4),
        "B's first request left {:?} after the 429; the cooldown is 5 s",
        b_first - t429
    );

    // C, on a different host key, was not delayed at all.
    let c_first = other.first_request_at().expect("C issued a request");
    assert!(
        c_first <= c_added + Duration::from_secs(2),
        "C's first request was delayed {:?}; a different host must not wait",
        c_first - c_added
    );
    engine.shutdown();
}
