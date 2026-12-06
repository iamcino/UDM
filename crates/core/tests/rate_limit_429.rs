//! Unit 1 (rate-limit 429 resilience): a server that rate-limits the
//! first K requests must not kill the task. The field failure was a
//! per-IP limiter with no Retry-After: UDM multiplied requests
//! (dialog probe + engine probe + GET + generic retries) and the
//! whole 5-retry generic budget spanned ~43s inside the limiter
//! window, so tasks failed, then worked a minute later.
//!
//! Here a loopback server 429s (or 503s) the first K requests it
//! sees, with and without a Retry-After header, and the engine must
//! wait the server out inside the unit 1 rules: a carried
//! Retry-After is waited exactly; a headerless 429 takes the ladder
//! floor (5s for the first retry) and the 10-retry 429 budget; a 503
//! with a header waits the header but stays on the generic budget;
//! a fatal status is untouched.

use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
use usagi::{
    engine::{AddRequest, Engine, EngineBuilder, Event},
    error::Error,
    util::{parse_retry_after, rate_limit_floor},
    Settings, TaskState,
};

const TOTAL: usize = 64 * 1024;

fn body() -> Vec<u8> {
    (0..TOTAL).map(|i| (i % 251) as u8).collect()
}

#[derive(Clone, Copy)]
struct Fail {
    /// Requests (any method) answered with the error status before
    /// the server starts serving. usize::MAX = fail forever.
    first_k: usize,
    status: u16,
    retry_after: Option<&'static str>,
}

struct Server {
    url: String,
    requests: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Server {
    fn start(fail: Fail) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/file.bin", listener.local_addr().unwrap());
        let requests = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (count, s) = (requests.clone(), stop.clone());
        let payload = body();
        let thread = thread::spawn(move || {
            while !s.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let count = count.clone();
                        let payload = payload.clone();
                        thread::spawn(move || {
                            let _ = serve(stream, &payload, &count, fail);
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
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        429 => "Too Many Requests",
        503 => "Service Unavailable",
        404 => "Not Found",
        _ => "Error",
    }
}

fn serve(
    mut stream: std::net::TcpStream,
    payload: &[u8],
    count: &AtomicUsize,
    fail: Fail,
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
    let seen = count.fetch_add(1, Ordering::SeqCst) + 1;
    if seen <= fail.first_k {
        let header = fail
            .retry_after
            .map(|v| format!("Retry-After: {v}\r\n"))
            .unwrap_or_default();
        write!(
            stream,
            "HTTP/1.1 {} {}\r\nContent-Length: 0\r\n{}Connection: close\r\n\r\n",
            fail.status,
            reason(fail.status),
            header
        )?;
        return Ok(());
    }
    let text = String::from_utf8_lossy(&request);
    if text.starts_with("HEAD ") {
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nETag: \"rl-v1\"\r\nConnection: close\r\n\r\n",
            payload.len()
        )?;
        return Ok(());
    }
    let range = text.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        if name.trim().eq_ignore_ascii_case("range") {
            let spec = value.trim().strip_prefix("bytes=")?;
            let (a, b) = spec.split_once('-')?;
            let a: u64 = a.parse().ok()?;
            let b: u64 = if b.is_empty() {
                payload.len() as u64 - 1
            } else {
                b.parse().ok()?
            };
            Some((a, b))
        } else {
            None
        }
    });
    match range {
        Some((a, b)) => {
            let slice = &payload[a as usize..=(b as usize)];
            write!(
                stream,
                "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nETag: \"rl-v1\"\r\nConnection: close\r\n\r\n",
                slice.len(),
                a,
                b,
                payload.len()
            )?;
            stream.write_all(slice)?;
        }
        None => {
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nETag: \"rl-v1\"\r\nConnection: close\r\n\r\n",
                payload.len()
            )?;
            stream.write_all(payload)?;
        }
    }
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

fn logs(engine: &Engine) -> Vec<String> {
    let mut out = Vec::new();
    loop {
        let batch = engine.drain_events(256);
        if batch.is_empty() {
            break;
        }
        for event in batch {
            if let Event::Log { message, .. } = event {
                out.push(message);
            }
        }
    }
    out
}

#[test]
fn retry_after_parsing_and_ladder_numbers() {
    // Delta-seconds, whitespace, and the 300s sanity cap.
    assert_eq!(parse_retry_after("0", 100), Some(Duration::from_secs(0)));
    assert_eq!(parse_retry_after(" 45 ", 100), Some(Duration::from_secs(45)));
    assert_eq!(
        parse_retry_after("9999", 100),
        Some(Duration::from_secs(300))
    );
    // IMF-fixdate: Sun, 06 Nov 1994 08:49:37 GMT is 784111777.
    assert_eq!(
        parse_retry_after("Sun, 06 Nov 1994 08:49:37 GMT", 784_111_717),
        Some(Duration::from_secs(60))
    );
    // A date in the past waits zero, never negative.
    assert_eq!(
        parse_retry_after("Sun, 06 Nov 1994 08:49:37 GMT", 784_111_900),
        Some(Duration::from_secs(0))
    );
    // Garbage is not a wait.
    assert_eq!(parse_retry_after("soon", 100), None);
    assert_eq!(parse_retry_after("06 Nov 1994", 100), None);
    assert_eq!(parse_retry_after("", 100), None);

    // The ladder floors, in order, then the 120s hold.
    let floors: Vec<u64> = (1..=7).map(|r| rate_limit_floor(r).as_secs()).collect();
    assert_eq!(floors, vec![5, 15, 30, 60, 120, 120, 120]);

    // Budgets and delays as the attempt loop reads them.
    let limited = Error::HttpStatus {
        status: 429,
        url: "http://x.test/f".into(),
        retry_after: None,
    };
    assert_eq!(limited.retry_budget(5), 10);
    assert_eq!(limited.retry_budget(50), 50);
    assert_eq!(limited.retry_delay(1), Some(Duration::from_secs(5)));
    assert_eq!(limited.retry_delay(4), Some(Duration::from_secs(60)));
    let paced = Error::HttpStatus {
        status: 429,
        url: "http://x.test/f".into(),
        retry_after: Some(Duration::from_secs(42)),
    };
    assert_eq!(paced.retry_delay(1), Some(Duration::from_secs(42)));
    let unavailable = Error::HttpStatus {
        status: 503,
        url: "http://x.test/f".into(),
        retry_after: Some(Duration::from_secs(7)),
    };
    assert_eq!(unavailable.retry_budget(5), 5);
    assert_eq!(unavailable.retry_delay(1), Some(Duration::from_secs(7)));
    let plain_503 = Error::HttpStatus {
        status: 503,
        url: "http://x.test/f".into(),
        retry_after: None,
    };
    assert_eq!(plain_503.retry_delay(1), None);
    // The UI surface: a 429 reads rate-limited, other statuses do not.
    assert!(limited.short().contains("rate limited"));
    assert!(unavailable.short().contains("HTTP 503"));
}

#[test]
fn retry_after_header_carries_the_task() {
    let dir = tempfile::tempdir().unwrap();
    let server = Server::start(Fail {
        first_k: 3,
        status: 429,
        retry_after: Some("0"),
    });
    let engine = engine(dir.path());
    let id = engine.add(AddRequest::new(server.url.clone())).unwrap();
    wait_until("task completed", Duration::from_secs(60), || {
        engine.task(id).unwrap().state == TaskState::Completed
    });
    let task = engine.task(id).unwrap();
    assert_eq!(std::fs::read(&task.final_path).unwrap(), body());
    let logs = logs(&engine);
    assert!(
        logs.iter()
            .any(|m| m.contains("rate limited") && m.contains("(retry 1/10")),
        "the retry surface must read rate-limited on the 429 budget; logs: {logs:?}"
    );
    engine.shutdown();
}

#[test]
fn headerless_429_takes_the_ladder_floor() {
    let dir = tempfile::tempdir().unwrap();
    // K=2: the probe's HEAD 429 alone never surfaces (the probe
    // falls through to its range GET), so the window must cover
    // both probe requests of the first attempt.
    let server = Server::start(Fail {
        first_k: 2,
        status: 429,
        retry_after: None,
    });
    let engine = engine(dir.path());
    let started = Instant::now();
    let id = engine.add(AddRequest::new(server.url.clone())).unwrap();
    wait_until("task completed", Duration::from_secs(60), || {
        engine.task(id).unwrap().state == TaskState::Completed
    });
    assert!(
        started.elapsed() >= Duration::from_millis(4_500),
        "the first headerless 429 retry must wait the 5s ladder floor, took {:?}",
        started.elapsed()
    );
    let logs = logs(&engine);
    assert!(
        logs.iter()
            .any(|m| m.contains("rate limited") && m.contains("(retry 1/10 in 5s)")),
        "the ladder wait must show on the retry line; logs: {logs:?}"
    );
    engine.shutdown();
}

#[test]
fn budget_for_429_is_ten_not_five() {
    let dir = tempfile::tempdir().unwrap();
    let server = Server::start(Fail {
        first_k: usize::MAX,
        status: 429,
        retry_after: Some("0"),
    });
    let engine = engine(dir.path());
    let id = engine.add(AddRequest::new(server.url.clone())).unwrap();
    wait_until("task failed", Duration::from_secs(60), || {
        engine.task(id).unwrap().state == TaskState::Failed
    });
    let logs = logs(&engine);
    assert!(
        logs.iter().any(|m| m.contains("(retry 10/10")),
        "a 429 task must spend all 10 of its retries; logs: {logs:?}"
    );
    assert!(
        server.requests.load(Ordering::SeqCst) >= 22,
        "11 attempts x probe HEAD+GET must have hit the server, saw {}",
        server.requests.load(Ordering::SeqCst)
    );
    engine.shutdown();
}

#[test]
fn service_unavailable_with_header_stays_on_the_generic_budget() {
    let dir = tempfile::tempdir().unwrap();
    let server = Server::start(Fail {
        first_k: 2,
        status: 503,
        retry_after: Some("0"),
    });
    let engine = engine(dir.path());
    let id = engine.add(AddRequest::new(server.url.clone())).unwrap();
    wait_until("task completed", Duration::from_secs(60), || {
        engine.task(id).unwrap().state == TaskState::Completed
    });
    let logs = logs(&engine);
    assert!(
        logs.iter().any(|m| m.contains("(retry 1/5")),
        "a 503 waits its header but counts on the generic budget; logs: {logs:?}"
    );
    engine.shutdown();
}

#[test]
fn not_found_is_still_fatal() {
    let dir = tempfile::tempdir().unwrap();
    let server = Server::start(Fail {
        first_k: usize::MAX,
        status: 404,
        retry_after: None,
    });
    let engine = engine(dir.path());
    let id = engine.add(AddRequest::new(server.url.clone())).unwrap();
    wait_until("task failed", Duration::from_secs(60), || {
        engine.task(id).unwrap().state == TaskState::Failed
    });
    let logs = logs(&engine);
    assert!(
        !logs.iter().any(|m| m.contains("(retry ")),
        "a fatal status must not be retried; logs: {logs:?}"
    );
    assert_eq!(
        server.requests.load(Ordering::SeqCst),
        2,
        "one attempt only: probe HEAD + probe GET"
    );
    engine.shutdown();
}
