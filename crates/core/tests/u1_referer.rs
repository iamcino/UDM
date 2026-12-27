//! U1 stage a: browser Referer carriage to probes and segment requests.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use usagi::engine::{AddRequest, Engine, EngineBuilder};
use usagi::integration::{
    Coordinator, CoordinatorConfig, EngineAdapter, IntegrationIntent, IntegrationStatus,
    MemoryStore, SystemClock,
};
use usagi::net::stack::NetStack;
use usagi::net::MemAltSvc;
use usagi::paths::Paths;
use usagi::{Settings, TaskState};

const SIZE: usize = 96 * 1024;
const REFERER: &str = "https://send.now/";

fn payload(size: usize) -> Vec<u8> {
    (0..size).map(|i| ((i * 31 + 17) % 251) as u8).collect()
}

#[derive(Clone)]
struct Hold {
    prefix: usize,
    released: Arc<AtomicBool>,
    hits: Arc<AtomicUsize>,
}

impl Hold {
    fn new(prefix: usize) -> Self {
        Self {
            prefix,
            released: Arc::new(AtomicBool::new(false)),
            hits: Arc::new(AtomicUsize::new(0)),
        }
    }

    fn release(&self) {
        self.released.store(true, Ordering::SeqCst);
    }
}

struct RefererOrigin {
    url: String,
    unauthorized: Arc<AtomicUsize>,
    accepted: Arc<AtomicUsize>,
    requests: Arc<Mutex<Vec<(String, Option<String>)>>>,
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl RefererOrigin {
    fn start(size: usize, expected_referer: Option<&str>) -> Self {
        Self::spawn(size, expected_referer, None)
    }

    fn redirect_url(&self) -> String {
        self.url.replace("/file.bin", "/redirect.bin")
    }

    fn start_held(size: usize, expected_referer: Option<&str>, hold: Hold) -> Self {
        Self::spawn(size, expected_referer, Some(hold))
    }

    fn spawn(size: usize, expected_referer: Option<&str>, hold: Option<Hold>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/file.bin", listener.local_addr().unwrap());
        let unauthorized = Arc::new(AtomicUsize::new(0));
        let accepted = Arc::new(AtomicUsize::new(0));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (un, ac, rq, st) = (
            unauthorized.clone(),
            accepted.clone(),
            requests.clone(),
            stop.clone(),
        );
        let expected = expected_referer.map(str::to_string);
        let thread = thread::spawn(move || {
            let body = Arc::new(payload(size));
            let mut workers = Vec::new();
            while !st.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let (body, un, ac, rq, st2) = (
                            body.clone(),
                            un.clone(),
                            ac.clone(),
                            rq.clone(),
                            st.clone(),
                        );
                        let (expected, hold) = (expected.clone(), hold.clone());
                        workers.push(thread::spawn(move || {
                            let _ = serve_referer(
                                stream,
                                &body,
                                expected.as_deref(),
                                &un,
                                &ac,
                                &rq,
                                hold,
                                &st2,
                            );
                        }));
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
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
            unauthorized,
            accepted,
            requests,
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for RefererOrigin {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}


struct Redirector {
    url: String,
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Redirector {
    fn start(location: &str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/redirect.bin", listener.local_addr().unwrap());
        let stop = Arc::new(AtomicBool::new(false));
        let st = stop.clone();
        let location = location.to_string();
        let thread = thread::spawn(move || {
            let mut workers = Vec::new();
            while !st.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let location = location.clone();
                        workers.push(thread::spawn(move || {
                            let mut byte = [0];
                            let mut request = Vec::new();
                            while !request.ends_with(b"\r\n\r\n")
                                && stream.read_exact(&mut byte).is_ok()
                            {
                                request.push(byte[0]);
                                if request.len() > 64 * 1024 {
                                    return;
                                }
                            }
                            let response = format!(
                                "HTTP/1.1 307 Temporary Redirect\r\nlocation: {location}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                            );
                            let _ = stream.write_all(response.as_bytes());
                        }));
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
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

impl Drop for Redirector {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn header_value(request: &str, wanted: &str) -> Option<String> {
    request.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.trim()
            .eq_ignore_ascii_case(wanted)
            .then(|| value.trim().to_string())
    })
}

fn byte_range(request: &str, len: usize) -> Option<(usize, usize)> {
    let spec = header_value(request, "range")?;
    let spec = spec.trim().strip_prefix("bytes=")?;
    let (start, end) = spec.split_once('-')?;
    let start: usize = start.trim().parse().ok()?;
    let end = if end.trim().is_empty() {
        len.checked_sub(1)?
    } else {
        end.trim().parse().ok()?
    };
    (start <= end && end < len).then_some((start, end))
}

fn serve_referer(
    mut stream: std::net::TcpStream,
    body: &[u8],
    expected_referer: Option<&str>,
    unauthorized: &AtomicUsize,
    accepted: &AtomicUsize,
    requests: &Mutex<Vec<(String, Option<String>)>>,
    hold: Option<Hold>,
    stop: &AtomicBool,
) -> std::io::Result<()> {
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
    let request = String::from_utf8_lossy(&request).to_string();
    let referer = header_value(&request, "referer");
    if let Some(first_line) = request.lines().next() {
        requests
            .lock()
            .unwrap()
            .push((first_line.to_string(), referer.clone()));
    }
    if referer.as_deref() != expected_referer {
        unauthorized.fetch_add(1, Ordering::SeqCst);
        stream.write_all(b"HTTP/1.1 403 Forbidden\r\ncontent-length: 0\r\nconnection: close\r\n\r\n")?;
        return Ok(());
    }
    accepted.fetch_add(1, Ordering::SeqCst);
    if request.starts_with("HEAD /redirect.bin ") || request.starts_with("GET /redirect.bin ") {
        stream.write_all(
            b"HTTP/1.1 307 Temporary Redirect\r\nlocation: /file.bin\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
        )?;
        return Ok(());
    }
    if request.starts_with("HEAD ") {
        stream.write_all(b"HTTP/1.1 200 OK\r\nconnection: close\r\n\r\n")?;
        return Ok(());
    }

    let (start, end, status) = match byte_range(&request, body.len()) {
        Some((start, end)) => (start, end, "206 Partial Content"),
        None => (0, body.len() - 1, "200 OK"),
    };
    let part = &body[start..=end];
    let mut headers = format!(
        "HTTP/1.1 {status}\r\ncontent-length: {}\r\naccept-ranges: bytes\r\nconnection: close\r\n",
        part.len()
    );
    if status.starts_with("206") {
        headers += &format!("content-range: bytes {start}-{end}/{}\r\n", body.len());
    }
    headers += "\r\n";

    let hold_now = hold.as_ref().is_some_and(|hold| {
        start == 0 && part.len() > hold.prefix && hold.hits.fetch_add(1, Ordering::SeqCst) == 0
    });
    if hold_now {
        let hold = hold.as_ref().unwrap();
        let mut response = headers.into_bytes();
        response.extend_from_slice(&part[..hold.prefix]);
        stream.write_all(&response)?;
        stream.flush()?;
        while !hold.released.load(Ordering::SeqCst) && !stop.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(5));
        }
        stream.write_all(&part[hold.prefix..])?;
    } else {
        let mut response = headers.into_bytes();
        response.extend_from_slice(part);
        stream.write_all(&response)?;
    }
    Ok(())
}

fn make_engine(root: &Path) -> Engine {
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
        http3_enabled: false,
        use_system_proxy: false,
        segments_per_task: 1,
        min_segment_bytes: 64 * 1024,
        write_buffer_bytes: 16 * 1024,
        auto_categorize: false,
        verify_checksums: false,
        default_download_dir: root.join("downloads").to_string_lossy().into(),
        ..Settings::default()
    };
    EngineBuilder::new()
        .paths(paths)
        .settings(settings)
        .build()
        .unwrap()
}

fn fixture() -> (tempfile::TempDir, std::path::PathBuf, Engine) {
    let dir = tempfile::tempdir().unwrap();
    let downloads = dir.path().join("downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    let engine = make_engine(dir.path());
    (dir, downloads, engine)
}

fn add(engine: &Engine, url: &str, downloads: &Path, referer: Option<&str>) -> u64 {
    let mut request = AddRequest::new(url).dest_dir(downloads).filename("file.bin");
    if let Some(referer) = referer {
        request = request.referer(referer);
    }
    engine.add(request).unwrap()
}

fn add_referer_segments(engine: &Engine, url: &str, downloads: &Path, segments: u32) -> u64 {
    engine
        .add(
            AddRequest::new(url)
                .dest_dir(downloads)
                .filename("file.bin")
                .referer(REFERER)
                .segments(segments),
        )
        .unwrap()
}

fn wait_terminal(engine: &Engine, id: u64) -> usagi::TaskSnapshot {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let task = engine.task(id).unwrap();
        if task.state.is_terminal() {
            return task;
        }
        assert!(Instant::now() < deadline, "task {id} stuck: {task:?}");
        thread::sleep(Duration::from_millis(15));
    }
}

fn wait_state(engine: &Engine, id: u64, state: TaskState) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while engine.task(id).unwrap().state != state {
        assert!(Instant::now() < deadline, "task {id} did not reach {state:?}");
        thread::sleep(Duration::from_millis(10));
    }
}

fn net() -> NetStack {
    NetStack::new(&Settings::default(), Arc::new(MemAltSvc::new())).unwrap()
}

fn block_on<T>(future: impl std::future::Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(future)
}

#[test]
fn missing_referer_fails_probe_and_task_with_the_http_error() {
    let origin = RefererOrigin::start(SIZE, Some(REFERER));
    let stack = net();
    let result = block_on(stack.probe_with_headers(&origin.url, usagi::config::TransportPref::Auto, &[]));
    let error = result.unwrap_err().to_string();
    assert!(error.starts_with("server returned HTTP 403"), "unexpected error: {error}");

    let (_tmp, downloads, engine) = fixture();
    let id = add(&engine, &origin.url, &downloads, None);
    let task = wait_terminal(&engine, id);
    assert_eq!(task.state, TaskState::Failed);
    assert!(
        task.error.as_deref().is_some_and(|text| text.starts_with("server returned HTTP 403")),
        "unexpected task error: {:?}",
        task.error
    );
    engine.shutdown();
}

#[test]
fn referer_reaches_probe_and_segments_and_completes_byte_exact() {
    let origin = RefererOrigin::start(SIZE, Some(REFERER));
    let (_tmp, downloads, engine) = fixture();
    let id = add(&engine, &origin.url, &downloads, Some(REFERER));
    let task = wait_terminal(&engine, id);
    assert_eq!(task.state, TaskState::Completed, "unexpected error: {:?}", task.error);
    assert_eq!(std::fs::read(downloads.join("file.bin")).unwrap(), payload(SIZE));
    assert_eq!(origin.unauthorized.load(Ordering::SeqCst), 0, "a task request omitted Referer");
    assert!(origin.accepted.load(Ordering::SeqCst) >= 2);
    engine.shutdown();
}

#[test]
fn cross_origin_redirect_drops_referer_on_every_segment_request() {
    let size = 256 * 1024;
    let target = RefererOrigin::start(size, None);
    let redirect = Redirector::start(&target.url);
    let (_tmp, downloads, engine) = fixture();
    let id = add_referer_segments(&engine, &redirect.url, &downloads, 4);
    let task = wait_terminal(&engine, id);
    assert_eq!(task.state, TaskState::Completed, "unexpected error: {:?}", task.error);
    assert!(task.segments_total >= 2, "test did not exercise multiple segments: {}", task.segments_total);
    assert_eq!(std::fs::read(downloads.join("file.bin")).unwrap(), payload(size));
    assert_eq!(
        target.unauthorized.load(Ordering::SeqCst),
        0,
        "a cross-origin segment request carried the original Referer"
    );
    let requests = target.requests.lock().unwrap();
    assert!(
        requests.iter().any(|(line, _)| line.starts_with("GET /file.bin ")),
        "target saw no segment request: {requests:?}"
    );
    assert!(
        requests.iter().all(|(_, referer)| referer.is_none()),
        "cross-origin target captured a Referer header: {requests:?}"
    );
    drop(requests);
    assert!(target.accepted.load(Ordering::SeqCst) >= 3);
    engine.shutdown();
}

#[test]
fn same_origin_redirect_keeps_referer_on_segment_requests() {
    let origin = RefererOrigin::start(SIZE, Some(REFERER));
    let (_tmp, downloads, engine) = fixture();
    let id = add(&engine, &origin.redirect_url(), &downloads, Some(REFERER));
    let task = wait_terminal(&engine, id);
    assert_eq!(task.state, TaskState::Completed, "unexpected error: {:?}", task.error);
    assert_eq!(std::fs::read(downloads.join("file.bin")).unwrap(), payload(SIZE));
    assert_eq!(
        origin.unauthorized.load(Ordering::SeqCst),
        0,
        "a same-origin redirected request lost or changed Referer"
    );
    let requests = origin.requests.lock().unwrap();
    assert!(
        requests.iter().all(|(_, referer)| referer.as_deref() == Some(REFERER)),
        "same-origin target did not keep the full Referer on every request: {requests:?}"
    );
    drop(requests);
    assert!(origin.accepted.load(Ordering::SeqCst) >= 3);
    engine.shutdown();
}


#[test]
fn probe_cache_keys_include_the_referer() {
    let origin = RefererOrigin::start(SIZE, Some(REFERER));
    let stack = net();
    let headers = vec![("Referer".to_string(), REFERER.to_string())];
    let info = block_on(stack.probe_with_headers(&origin.url, usagi::config::TransportPref::Auto, &headers)).unwrap();
    assert_eq!(info.status, 206);
    assert!(
        stack
            .probe_cached(&origin.url, usagi::config::TransportPref::Auto, Duration::from_secs(60))
            .is_none(),
        "a referer probe became visible to a refererless caller"
    );
    assert!(
        stack
            .probe_cached_with_referer(
                &origin.url,
                usagi::config::TransportPref::Auto,
                Duration::from_secs(60),
                Some(REFERER),
            )
            .is_some(),
        "the referer probe was not cached under its referer"
    );
}

#[test]
fn referer_survives_pause_engine_reopen_and_resume() {
    let hold = Hold::new(32 * 1024);
    let origin = RefererOrigin::start_held(SIZE, Some(REFERER), hold.clone());
    let (tmp, downloads, engine) = fixture();
    let id = add(&engine, &origin.url, &downloads, Some(REFERER));
    let part = downloads.join("file.bin.udm.part");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !(part.exists() && std::fs::metadata(&part).unwrap().len() >= 4096) {
        assert!(Instant::now() < deadline, "partial never received the held prefix");
        thread::sleep(Duration::from_millis(10));
    }
    engine.pause(id).unwrap();
    wait_state(&engine, id, TaskState::Paused);
    hold.release();
    engine.shutdown();
    drop(engine);

    let engine = make_engine(tmp.path());
    engine.resume(id).unwrap();
    let task = wait_terminal(&engine, id);
    assert_eq!(task.state, TaskState::Completed, "unexpected error: {:?}", task.error);
    assert_eq!(std::fs::read(downloads.join("file.bin")).unwrap(), payload(SIZE));
    assert_eq!(origin.unauthorized.load(Ordering::SeqCst), 0, "a resumed request omitted Referer");
    engine.shutdown();
}

fn integration_intent(url: &str, referrer: Option<&str>) -> IntegrationIntent {
    IntegrationIntent {
        url: url.to_string(),
        method: "GET".to_string(),
        filename_hint: Some("file.bin".to_string()),
        size_hint: Some(SIZE as u64),
        browser_download_id: "browser-1".to_string(),
        dest_dir: None,
        referrer: referrer.map(str::to_string),
        body_sha256: None,
        original_url: None,
        media: false,
    }
}

fn prepare_commit(engine: Arc<Engine>, tx: &str, intent: IntegrationIntent) -> u64 {
    let coordinator = Coordinator::open(
        Box::new(MemoryStore::new()),
        Arc::new(EngineAdapter::new(engine)),
        Arc::new(SystemClock),
        CoordinatorConfig {
            lease: Duration::from_secs(60),
            allowed_callers: vec!["chrome:test".to_string()],
            require_decision: false,
        },
    )
    .unwrap();
    coordinator.prepare("chrome:test", tx, intent, false).unwrap();
    let reply = coordinator.commit("chrome:test", tx, true, None).unwrap();
    assert_eq!(reply.status, IntegrationStatus::Committed);
    reply.task_ref.unwrap().parse().unwrap()
}

#[test]
fn integration_intent_referer_reaches_the_engine_task() {
    let origin = RefererOrigin::start(SIZE, Some(REFERER));
    let (_tmp, _downloads, engine) = fixture();
    let engine = Arc::new(engine);
    let id = prepare_commit(
        engine.clone(),
        "tx-referer",
        integration_intent(&origin.url, Some(REFERER)),
    );
    let task = wait_terminal(&engine, id);
    assert_eq!(task.state, TaskState::Completed, "unexpected error: {:?}", task.error);
    assert_eq!(origin.unauthorized.load(Ordering::SeqCst), 0);
    engine.shutdown();
}

#[test]
fn integration_intent_without_referer_fails_against_the_gated_origin() {
    let origin = RefererOrigin::start(SIZE, Some(REFERER));
    let (_tmp, _downloads, engine) = fixture();
    let engine = Arc::new(engine);
    let id = prepare_commit(
        engine.clone(),
        "tx-no-referer",
        integration_intent(&origin.url, None),
    );
    let task = wait_terminal(&engine, id);
    assert_eq!(task.state, TaskState::Failed);
    assert!(
        task.error.as_deref().is_some_and(|text| text.starts_with("server returned HTTP 403")),
        "unexpected task error: {:?}",
        task.error
    );
    engine.shutdown();
}

#[test]
fn fingerprint_without_referer_matches_the_pre_change_value() {
    let mut intent = integration_intent("https://example.com/file.bin", None);
    intent.browser_download_id = "browser-dl-1".to_string();
    intent.size_hint = Some(65_536);
    assert_eq!(
        intent.fingerprint(),
        "326ebf8b0179dbe597b0e03ead55d471e4b868ea616bd61335fa111e83a00215"
    );
    let mut with = integration_intent("https://example.com/file.bin", Some(REFERER));
    with.browser_download_id = "browser-dl-1".to_string();
    with.size_hint = Some(65_536);
    assert_ne!(with.fingerprint(), intent.fingerprint());
}


#[test]
fn cross_origin_redirect_drops_the_referer_header() {
    let target = RefererOrigin::start(SIZE, None);
    let redirect = Redirector::start(&target.url);
    let stack = net();
    let headers = vec![("Referer".to_string(), REFERER.to_string())];
    let info = block_on(stack.probe_with_headers(&redirect.url, usagi::config::TransportPref::Auto, &headers))
        .unwrap_or_else(|error| panic!("cross-origin probe failed: {error}"));
    assert_eq!(
        info.status,
        206,
        "unexpected probe status; target requests: {:?}",
        target.requests.lock().unwrap()
    );
    assert_eq!(info.final_url, target.url);
    assert_eq!(
        target.unauthorized.load(Ordering::SeqCst),
        0,
        "the cross-origin redirect target received the original Referer"
    );
}

#[test]
fn invalid_referer_normalizes_out_instead_of_rejecting_the_intent() {
    let mut intent = integration_intent("https://example.com/file.bin", Some("javascript:alert(1)"));
    intent.validate_and_normalize().unwrap();
    assert_eq!(intent.referrer, None);
    assert_eq!(
        intent.fingerprint(),
        integration_intent("https://example.com/file.bin", None).fingerprint()
    );
}
