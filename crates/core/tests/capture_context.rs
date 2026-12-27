//! UDM 0.7.0 capture I3: request-context carriage (D4.5).
//! A22 (POST body over the cap -> leave not-replayable), A28 (secrets never
//! in the journal; a restart before commit loses the context and the task
//! commits without it), A29 (the task row holds the context DPAPI-sealed,
//! the engine applies it to every request, and a completed row drops it).

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use usagi::engine::{AddRequest, Engine, EngineBuilder};
use usagi::error::Result;
use usagi::integration::{
    Coordinator, CoordinatorConfig, EnginePort, FileStore, IntegrationClock, IntegrationIntent,
    IntegrationStatus, UserDecision,
};
use usagi::integration_wire::dispatch;
use usagi::paths::Paths;
use usagi::capture::CaptureContext;
use usagi::request_context::{PostBody, RequestContext};
use usagi::{Settings, TaskState};

const CALLER: &str = "chromium:abcdefghijklmnopabcdefghijklmnop";
const COOKIE: &str = "session=c00kie-s3cret";
const AUTH: &str = "Bearer t0ken-s3cret";

#[derive(Default)]
struct RecordingEngine {
    adds: Mutex<Vec<(String, Option<RequestContext>)>>,
}

impl EnginePort for RecordingEngine {
    fn add_integration_task(
        &self,
        _: &IntegrationIntent,
        tx: &str,
        _: Option<&UserDecision>,
    ) -> Result<u64> {
        self.adds.lock().unwrap().push((tx.to_string(), None));
        Ok(1)
    }
    fn find_integration_task(&self, tx: &str) -> Result<Option<u64>> {
        Ok(self
            .adds
            .lock()
            .unwrap()
            .iter()
            .any(|(t, _)| t == tx)
            .then_some(1))
    }
    fn add_integration_task_with_context(
        &self,
        _: &IntegrationIntent,
        tx: &str,
        _: Option<&UserDecision>,
        context: Option<&RequestContext>,
    ) -> Result<u64> {
        self.adds
            .lock()
            .unwrap()
            .push((tx.to_string(), context.cloned()));
        Ok(1)
    }
}

struct FixedClock;
impl IntegrationClock for FixedClock {
    fn now_ms(&self) -> i64 {
        1_700_000_000_000
    }
}

struct MutableClock(AtomicI64);
impl IntegrationClock for MutableClock {
    fn now_ms(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }
}

fn open(journal: &Path, engine: Arc<RecordingEngine>) -> Coordinator {
    Coordinator::open(
        Box::new(FileStore::new(journal.to_path_buf())),
        engine,
        Arc::new(FixedClock),
        CoordinatorConfig {
            lease: Duration::from_secs(60),
            allowed_callers: vec![CALLER.to_string()],
            require_decision: false,
        },
    )
    .unwrap()
}

fn open_with_clock(
    journal: &Path,
    engine: Arc<RecordingEngine>,
    clock: Arc<MutableClock>,
) -> Coordinator {
    Coordinator::open(
        Box::new(FileStore::new(journal.to_path_buf())),
        engine,
        clock,
        CoordinatorConfig {
            lease: Duration::from_secs(60),
            allowed_callers: vec![CALLER.to_string()],
            require_decision: false,
        },
    )
    .unwrap()
}

fn offer(tx: &str) -> Value {
    json!({"v": 2, "op": "offer", "id": 1, "tx": tx,
           "source": {"engine": "chromium", "trigger": "download", "download_id": "5"},
           "request": {"url": "https://files.example.com/a.zip", "method": "GET",
                       "user_agent": "BrowserUA/1.0",
                       "headers": [["Accept", "*/*"], ["Authorization", AUTH],
                                   ["Host", "evil"], ["Cookie", "dup=1"]],
                       "cookies": COOKIE}})
}

fn take_and_release(c: &Coordinator, tx: &str) {
    assert_eq!(dispatch(c, CALLER, &offer(tx))["verdict"], "take");
    let released = dispatch(
        c,
        CALLER,
        &json!({"v": 2, "op": "release", "tx": tx, "browser_cancelled": true}),
    );
    assert_eq!(released["status"], "prepared");
}

/// A28: cookies and Authorization never reach the plaintext journal; the
/// context is held in memory and carried to the engine at commit; after a
/// restart between `prepared` and commit it is gone and the commit
/// proceeds without it.
#[test]
fn a28_journal_has_no_secrets_and_restart_loses_context() {
    let dir = tempfile::tempdir().unwrap();
    let journal = dir.path().join("records.json");
    let engine = Arc::new(RecordingEngine::default());

    // Live path: context held, filtered, and carried at commit.
    let c = open(&journal, engine.clone());
    take_and_release(&c, "t-live");
    let q = dispatch(&c, CALLER, &json!({"v": 2, "op": "query", "tx": "t-live"}));
    assert_eq!(q["context_held"], true);
    let committed = dispatch(
        &c,
        CALLER,
        &json!({"v": 2, "op": "commit", "tx": "t-live", "confirm": {"browser_cancelled": true}}),
    );
    assert_eq!(committed["status"], "committed");
    {
        let adds = engine.adds.lock().unwrap();
        let ctx = adds[0].1.clone().expect("context carried to the engine");
        assert_eq!(ctx.cookies.as_deref(), Some(COOKIE));
        assert_eq!(ctx.user_agent.as_deref(), Some("BrowserUA/1.0"));
        assert!(ctx
            .headers
            .iter()
            .any(|(n, v)| n == "Authorization" && v == AUTH));
        assert!(!ctx
            .headers
            .iter()
            .any(|(n, _)| n.eq_ignore_ascii_case("host") || n.eq_ignore_ascii_case("cookie")));
    }
    assert!(!c.context_held(CALLER, "t-live"), "consumed at commit");

    // Restart path: prepared, then the app restarts.
    take_and_release(&c, "t-restart");
    let before_restart = c.discovery(CALLER).unwrap();
    assert!(before_restart.iter().find(|e| e.tx == "t-restart").unwrap().context_expected);
    let bytes = std::fs::read(&journal).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    for secret in ["c00kie-s3cret", "t0ken-s3cret", "BrowserUA"] {
        assert!(!text.contains(secret), "journal leaks {secret}");
    }
    drop(c);
    let c = open(&journal, engine.clone());
    let q = dispatch(
        &c,
        CALLER,
        &json!({"v": 2, "op": "query", "tx": "t-restart"}),
    );
    assert_eq!(q["status"], "prepared");
    assert_eq!(q["context_held"], false, "context lost on restart");
    let after_restart = c.discovery(CALLER).unwrap();
    assert!(after_restart.iter().find(|e| e.tx == "t-restart").unwrap().context_expected,
        "the dialog can distinguish an expected-but-lost context");
    let committed = dispatch(
        &c,
        CALLER,
        &json!({"v": 2, "op": "commit", "tx": "t-restart", "confirm": {"browser_cancelled": true}}),
    );
    assert_eq!(committed["status"], "committed");
    let adds = engine.adds.lock().unwrap();
    assert_eq!(adds[1].0, "t-restart");
    assert!(adds[1].1.is_none(), "committed without context");
}

#[test]
fn terminal_transitions_drop_held_context() {
    let dir = tempfile::tempdir().unwrap();
    let journal = dir.path().join("records.json");
    let engine = Arc::new(RecordingEngine::default());
    let start = 1_700_000_000_000;
    let clock = Arc::new(MutableClock(AtomicI64::new(start)));
    let c = open_with_clock(&journal, engine, clock.clone());

    for tx in [
        "t-terminal-expire",
        "t-terminal-discard",
        "t-terminal-abort",
    ] {
        take_and_release(&c, tx);
        assert!(c.context_held(CALLER, tx), "context held before {tx} ends");
    }

    let discarded = c.discard(CALLER, "t-terminal-discard").unwrap();
    assert_eq!(discarded.status, IntegrationStatus::Discarded);
    assert!(!c.context_held(CALLER, "t-terminal-discard"));

    let aborted = c.abort(CALLER, "t-terminal-abort", true).unwrap();
    assert_eq!(aborted.status, IntegrationStatus::Aborted);
    assert!(!c.context_held(CALLER, "t-terminal-abort"));

    clock.0.store(start + 60_001, Ordering::SeqCst);
    let expired = c.query(CALLER, "t-terminal-expire").unwrap();
    assert_eq!(expired.status, IntegrationStatus::Expired);
    assert!(!c.context_held(CALLER, "t-terminal-expire"));
}

/// Context sending off (Settings): cookies and Authorization are dropped
/// before anything is held; other headers stay.
#[test]
fn send_context_off_holds_no_credentials() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Arc::new(RecordingEngine::default());
    let c = open(&dir.path().join("records.json"), engine.clone());
    c.set_capture_rules(usagi::capture_rules::CaptureRules {
        send_context: false,
        ..Default::default()
    });
    take_and_release(&c, "t-off");
    dispatch(
        &c,
        CALLER,
        &json!({"v": 2, "op": "commit", "tx": "t-off", "confirm": {"browser_cancelled": true}}),
    );
    let adds = engine.adds.lock().unwrap();
    let ctx = adds[0].1.clone().unwrap();
    assert_eq!(ctx.cookies, None);
    assert!(!ctx.headers.iter().any(|(n, _)| n == "Authorization"));
    assert!(ctx.headers.iter().any(|(n, _)| n == "Accept"));
}

/// A22: a POST whose body exceeded the 256 KiB cap is offered with
/// `body_truncated` and left to the browser.
#[test]
fn a22_truncated_post_is_left_to_the_browser() {
    let dir = tempfile::tempdir().unwrap();
    let c = open(
        &dir.path().join("records.json"),
        Arc::new(RecordingEngine::default()),
    );
    let reply = dispatch(
        &c,
        CALLER,
        &json!({"v": 2, "op": "offer", "tx": "t-a22", "source": {"trigger": "download"},
               "request": {"url": "https://x.example/export", "method": "POST",
                           "body": null, "body_truncated": true},
               "response": {"disposition_filename": "export.csv"}}),
    );
    assert_eq!(reply["verdict"], "leave");
    assert_eq!(reply["reason"], "not-replayable");
    assert!(c.live_offer(CALLER, "t-a22").is_none());
}

/// A21 wire half: a decodable POST body is taken, the plaintext intent carries
/// only its sha256, and the held context carried into the engine has the body.
#[test]
fn a21_post_offer_holds_body_and_intent_hash() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Arc::new(RecordingEngine::default());
    let c = open(&dir.path().join("records.json"), engine.clone());
    let body = b"a=1&b=hello+world".to_vec();
    let b64 = usagi::capture_ws::base64(&body);
    let offer = json!({"v": 2, "op": "offer", "tx": "t-a21-wire",
        "source": {"engine": "chromium", "trigger": "download", "download_id": "77"},
        "request": {"url": "https://x.example/export", "method": "POST",
                    "headers": [["Content-Type", "application/octet-stream"]],
                    "body": {"encoding": "raw-base64", "data": b64},
                    "body_truncated": false},
        "response": {"disposition_filename": "export.bin"}});
    let reply = dispatch(&c, CALLER, &offer);
    assert_eq!(reply["verdict"], "take", "{reply}");
    let released = dispatch(
        &c,
        CALLER,
        &json!({"v": 2, "op": "release", "tx": "t-a21-wire", "browser_cancelled": true}),
    );
    assert_eq!(released["status"], "prepared", "{released}");
    let entries = c.discovery(CALLER).unwrap();
    let intent = entries[0].intent.as_ref().unwrap();
    assert_eq!(intent.method, "POST");
    assert_eq!(
        intent.body_sha256.as_deref(),
        Some(PostBody::from_offer(&json!({"encoding":"raw-base64","data":usagi::capture_ws::base64(&body)}), Some("application/octet-stream")).unwrap().sha256_hex().as_str())
    );
    let journal = std::fs::read_to_string(dir.path().join("records.json")).unwrap();
    assert!(!journal.contains(&usagi::capture_ws::base64(&body)));
    let committed = dispatch(
        &c,
        CALLER,
        &json!({"v": 2, "op": "commit", "tx": "t-a21-wire", "confirm": {"browser_cancelled": true}}),
    );
    assert_eq!(committed["status"], "committed", "{committed}");
    let adds = engine.adds.lock().unwrap();
    let post = adds[0].1.as_ref().and_then(|ctx| ctx.post.as_ref()).unwrap();
    assert_eq!(post.bytes(), body);
}

#[test]
fn empty_post_body_is_held_as_zero_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Arc::new(RecordingEngine::default());
    let c = open(&dir.path().join("records.json"), engine.clone());
    let offer = json!({"v": 2, "op": "offer", "tx": "t-a21-empty",
        "source": {"engine": "chromium", "trigger": "download", "download_id": "78"},
        "request": {"url": "https://x.example/post", "method": "POST",
                    "headers": [["Content-Type", "application/octet-stream"]],
                    "body": {"encoding": "raw-base64", "data": ""},
                    "body_truncated": false},
        "response": {"disposition_filename": "post.bin"}});
    assert_eq!(dispatch(&c, CALLER, &offer)["verdict"], "take");
    assert_eq!(
        dispatch(
            &c,
            CALLER,
            &json!({"v": 2, "op": "release", "tx": "t-a21-empty", "browser_cancelled": true}),
        )["status"],
        "prepared"
    );
    assert_eq!(
        dispatch(
            &c,
            CALLER,
            &json!({"v": 2, "op": "commit", "tx": "t-a21-empty", "confirm": {"browser_cancelled": true}}),
        )["status"],
        "committed"
    );
    let adds = engine.adds.lock().unwrap();
    let post = adds[0].1.as_ref().and_then(|ctx| ctx.post.as_ref()).unwrap();
    assert_eq!(post.bytes(), Vec::<u8>::new());
    assert_eq!(
        post.sha256_hex(),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}

/// A direct prepare for POST has no held body and is refused as not replayable.
#[test]
fn post_without_held_body_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let c = open(&dir.path().join("records.json"), Arc::new(RecordingEngine::default()));
    let mut intent = IntegrationIntent {
        url: "https://x.example/export".into(),
        method: "POST".into(),
        filename_hint: None,
        size_hint: None,
        browser_download_id: "dl-post".into(),
        dest_dir: None,
        referrer: None,
        body_sha256: Some("0".repeat(64)),
        original_url: None,
        media: false,
    };
    assert!(c.prepare(CALLER, "t-direct-post", intent.clone(), true).is_err());
    intent.method = "PUT".into();
    assert!(c.prepare(CALLER, "t-direct-put", intent, true).is_err());
}

// ---------------------------------------------------------------- A29

fn header_value(request: &str, wanted: &str) -> Option<String> {
    request.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.trim()
            .eq_ignore_ascii_case(wanted)
            .then(|| value.trim().to_string())
    })
}

/// An origin that serves only requests carrying the session cookie, the
/// Authorization header and the browser's User-Agent.
struct CookieOrigin {
    url: String,
    refused: Arc<AtomicUsize>,
    served: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl CookieOrigin {
    fn start(body: Vec<u8>) -> CookieOrigin {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/a.bin", listener.local_addr().unwrap());
        let refused = Arc::new(AtomicUsize::new(0));
        let served = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (re, se, st) = (refused.clone(), served.clone(), stop.clone());
        let thread = thread::spawn(move || {
            let body = Arc::new(body);
            while !st.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let (body, re, se) = (body.clone(), re.clone(), se.clone());
                        thread::spawn(move || {
                            let _ = stream.set_nonblocking(false);
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                            let mut req = Vec::new();
                            let mut b = [0u8; 1];
                            while !req.ends_with(b"\r\n\r\n") {
                                if stream.read_exact(&mut b).is_err() {
                                    return;
                                }
                                req.push(b[0]);
                            }
                            let req = String::from_utf8_lossy(&req).to_string();
                            let ok = header_value(&req, "cookie").as_deref() == Some(COOKIE)
                                && header_value(&req, "authorization").as_deref() == Some(AUTH)
                                && header_value(&req, "user-agent").as_deref()
                                    == Some("BrowserUA/1.0");
                            if !ok {
                                re.fetch_add(1, Ordering::SeqCst);
                                let _ = stream.write_all(
                                    b"HTTP/1.1 403 Forbidden\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
                                );
                                return;
                            }
                            se.fetch_add(1, Ordering::SeqCst);
                            let head = format!(
                                "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                                body.len()
                            );
                            let _ = stream.write_all(head.as_bytes());
                            if !req.starts_with("HEAD ") {
                                let _ = stream.write_all(&body);
                            }
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        CookieOrigin {
            url,
            refused,
            served,
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for CookieOrigin {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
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

struct PostOrigin {
    url: String,
    connections: Arc<AtomicUsize>,
    posts: Arc<AtomicUsize>,
    heads: Arc<AtomicUsize>,
    gets: Arc<AtomicUsize>,
    bodies: Arc<Mutex<Vec<Vec<u8>>>>,
    heads_text: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl PostOrigin {
    fn start(payload: Vec<u8>) -> PostOrigin {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/post.bin", listener.local_addr().unwrap());
        let connections = Arc::new(AtomicUsize::new(0));
        let posts = Arc::new(AtomicUsize::new(0));
        let heads = Arc::new(AtomicUsize::new(0));
        let gets = Arc::new(AtomicUsize::new(0));
        let bodies = Arc::new(Mutex::new(Vec::new()));
        let heads_text = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (co, po, he, ge, bo, ht, st) = (
            connections.clone(), posts.clone(), heads.clone(), gets.clone(), bodies.clone(), heads_text.clone(), stop.clone(),
        );
        let thread = thread::spawn(move || {
            let payload = Arc::new(payload);
            while !st.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let (payload, co, po, he, ge, bo, ht) = (payload.clone(), co.clone(), po.clone(), he.clone(), ge.clone(), bo.clone(), ht.clone());
                        thread::spawn(move || {
                            co.fetch_add(1, Ordering::SeqCst);
                            let _ = stream.set_nonblocking(false);
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                            let mut head = Vec::new();
                            let mut b = [0u8; 1];
                            while !head.ends_with(b"\r\n\r\n") {
                                if stream.read_exact(&mut b).is_err() { return; }
                                head.push(b[0]);
                            }
                            let text = String::from_utf8_lossy(&head).to_string();
                            ht.lock().unwrap().push(text.clone());
                            let method = text.split_whitespace().next().unwrap_or("").to_string();
                            match method.as_str() {
                                "POST" => { po.fetch_add(1, Ordering::SeqCst); }
                                "HEAD" => { he.fetch_add(1, Ordering::SeqCst); }
                                "GET" => { ge.fetch_add(1, Ordering::SeqCst); }
                                _ => {}
                            }
                            let body = if let Some(len) = header_value(&text, "content-length").and_then(|v| v.parse::<usize>().ok()) {
                                let mut body = vec![0u8; len];
                                if stream.read_exact(&mut body).is_err() { return; }
                                body
                            } else if header_value(&text, "transfer-encoding").is_some_and(|v| v.eq_ignore_ascii_case("chunked")) {
                                let mut body = Vec::new();
                                loop {
                                    let mut line = Vec::new();
                                    let mut b = [0u8; 1];
                                    while !line.ends_with(b"\r\n") {
                                        if stream.read_exact(&mut b).is_err() { return; }
                                        line.push(b[0]);
                                    }
                                    let size_text = String::from_utf8_lossy(&line[..line.len() - 2]).trim().to_string();
                                    let size = usize::from_str_radix(&size_text, 16).unwrap_or(0);
                                    if size == 0 {
                                        // Consume the terminating CRLF after the last-chunk line.
                                        let mut end = [0u8; 2];
                                        let _ = stream.read_exact(&mut end);
                                        break;
                                    }
                                    let at = body.len();
                                    body.resize(at + size, 0);
                                    if stream.read_exact(&mut body[at..]).is_err() { return; }
                                    let mut crlf = [0u8; 2];
                                    if stream.read_exact(&mut crlf).is_err() { return; }
                                }
                                body
                            } else {
                                Vec::new()
                            };
                            bo.lock().unwrap().push(body);
                            let head = format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\ncontent-type: application/octet-stream\r\ncontent-disposition: attachment; filename=post.bin\r\nconnection: close\r\n\r\n", payload.len());
                            let _ = stream.write_all(head.as_bytes());
                            if method != "HEAD" {
                                let _ = stream.write_all(&payload);
                            }
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(2)),
                    Err(_) => break,
                }
            }
        });
        PostOrigin { url, connections, posts, heads, gets, bodies, heads_text, stop, thread: Some(thread) }
    }
}

impl Drop for PostOrigin {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() { let _ = t.join(); }
    }
}

/// A21 loopback leg: one POST connection, same body sha256, no HEAD/probe.
/// DPAPI is the owner-approved at-rest seal (Q2), so this production-path
/// proof is Windows-only; the CI Windows leg runs it on a clean loopback.
#[cfg(windows)]
#[test]
fn a21_post_replays_one_connection_same_body_no_probe() {
    let dir = tempfile::tempdir().unwrap();
    let downloads = dir.path().join("downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    let payload: Vec<u8> = (0..32 * 1024).map(|i| (i % 239) as u8).collect();
    let origin = PostOrigin::start(payload.clone());
    let engine = make_engine(dir.path());
    let post_plain = b"field=value&second=hello+world".to_vec();
    let post = PostBody::from_offer(
        &json!({"encoding":"raw-base64","data":usagi::capture_ws::base64(&post_plain)}),
        Some("application/octet-stream"),
    ).unwrap();
    let post_sha = post.sha256_hex();
    let mut context = RequestContext::default();
    context.post = Some(post);
    let id = engine.add(
        AddRequest::new(origin.url.clone())
            .dest_dir(&downloads)
            .filename("post.bin")
            .context(context),
    ).unwrap();
    let deadline = Instant::now() + Duration::from_secs(12);
    loop {
        let task = engine.task(id).unwrap();
        if task.state.is_terminal() {
            assert_eq!(task.state, TaskState::Completed, "{task:?}");
            break;
        }
        assert!(
            Instant::now() < deadline,
            "stuck: {task:?}; connections={} posts={} heads={} gets={} bodies={}",
            origin.connections.load(Ordering::SeqCst),
            origin.posts.load(Ordering::SeqCst),
            origin.heads.load(Ordering::SeqCst),
            origin.gets.load(Ordering::SeqCst),
            origin.bodies.lock().unwrap().len()
        );
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(std::fs::read(downloads.join("post.bin")).unwrap(), payload);
    assert_eq!(origin.connections.load(Ordering::SeqCst), 1, "POST must use one connection");
    assert_eq!(origin.posts.load(Ordering::SeqCst), 1);
    assert_eq!(origin.heads.load(Ordering::SeqCst), 0, "no HEAD probe");
    assert_eq!(origin.gets.load(Ordering::SeqCst), 0, "no GET probe or range stream");
    let bodies = origin.bodies.lock().unwrap();
    assert_eq!(bodies.len(), 1);
    use sha2::{Digest, Sha256};
    assert_eq!(hex::encode(Sha256::digest(&bodies[0])), post_sha);
    assert_eq!(bodies[0], post_plain);
    let task = engine.task(id).unwrap();
    assert_eq!(task.segments_total, 1, "POST plans exactly one segment");
    engine.shutdown();
}

/// A29: the task row stores the context sealed (no plaintext cookie or
/// token), the engine sends it on every request so a cookie-gated origin
/// serves the file, and the completed row no longer carries it.
#[cfg(windows)]
#[test]
fn a29_sealed_context_is_applied_and_wiped_on_completion() {
    let dir = tempfile::tempdir().unwrap();
    let downloads = dir.path().join("downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    let body: Vec<u8> = (0..48 * 1024).map(|i| (i % 251) as u8).collect();
    let origin = CookieOrigin::start(body.clone());
    let engine = make_engine(dir.path());
    let context = RequestContext::from_offer(
        &[("Authorization".into(), AUTH.into())],
        Some(COOKIE),
        Some("BrowserUA/1.0"),
        true,
    )
    .unwrap();

    // Paused first: inspect the stored row before any transfer.
    let id = engine
        .add(
            AddRequest::new(origin.url.clone())
                .dest_dir(&downloads)
                .filename("a.bin")
                .start_paused(true)
                .context(context),
        )
        .unwrap();
    let row = engine.store().get_task(id).unwrap().unwrap();
    let sealed = row.context_sealed.clone().expect("sealed context stored");
    let row_json = serde_json::to_string(&row).unwrap();
    for secret in ["c00kie-s3cret", "t0ken-s3cret", "BrowserUA"] {
        assert!(!row_json.contains(secret), "task row leaks {secret}");
    }
    assert!(RequestContext::unseal(&sealed).is_some());

    engine.resume(id).unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let task = engine.task(id).unwrap();
        if task.state.is_terminal() {
            assert_eq!(task.state, TaskState::Completed, "{task:?}");
            break;
        }
        assert!(Instant::now() < deadline, "stuck: {task:?}");
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(std::fs::read(downloads.join("a.bin")).unwrap(), body);
    assert!(origin.served.load(Ordering::SeqCst) >= 1);
    assert_eq!(
        origin.refused.load(Ordering::SeqCst),
        0,
        "every request carried the context"
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let row = engine.store().get_task(id).unwrap().unwrap();
        if row.context_sealed.is_none() {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "completed row still carries the context"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

/// Lux P1-1 (PR47 delta): the DPAPI capture store is wired into task
/// execution, not just stored. A GET capture's cookie/header/UA ride
/// the probe and the segment request, so a cookie-gated origin serves
/// the file and refuses nothing. Windows-only: DPAPI seal (Q2).
#[cfg(windows)]
#[test]
fn capture_store_context_is_applied_to_probe_and_segment() {
    let dir = tempfile::tempdir().unwrap();
    let downloads = dir.path().join("downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    let body: Vec<u8> = (0..48 * 1024).map(|i| (i % 251) as u8).collect();
    let origin = CookieOrigin::start(body.clone());
    let engine = make_engine(dir.path());
    let capture = CaptureContext {
        cookie: Some(COOKIE.to_string()),
        headers: vec![("Authorization".to_string(), AUTH.to_string())],
        user_agent: Some("BrowserUA/1.0".to_string()),
        post_body: None,
        post_content_type: None,
    };
    let id = engine
        .add(
            AddRequest::new(origin.url.clone())
                .dest_dir(&downloads)
                .filename("a.bin")
                .capture(capture),
        )
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let task = engine.task(id).unwrap();
        if task.state.is_terminal() {
            assert_eq!(task.state, TaskState::Completed, "{task:?}");
            break;
        }
        assert!(Instant::now() < deadline, "stuck: {task:?}");
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(std::fs::read(downloads.join("a.bin")).unwrap(), body);
    assert!(origin.served.load(Ordering::SeqCst) >= 1);
    assert_eq!(
        origin.refused.load(Ordering::SeqCst),
        0,
        "every probe/segment request carried the capture context"
    );
    engine.shutdown();
}

/// Lux P1-1 (PR47 delta): a capture-store POST replays exactly once
/// through SingleShotPost + RequestSpec::post, with cookie/header/UA/
/// content-type on that one connection and no probe. Windows-only.
#[cfg(windows)]
#[test]
fn capture_store_post_replays_once_with_context() {
    let dir = tempfile::tempdir().unwrap();
    let downloads = dir.path().join("downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    let payload: Vec<u8> = (0..32 * 1024).map(|i| (i % 239) as u8).collect();
    let origin = PostOrigin::start(payload.clone());
    let engine = make_engine(dir.path());
    let post_plain = b"field=value&second=hello+world".to_vec();
    let capture = CaptureContext {
        cookie: Some(COOKIE.to_string()),
        headers: vec![("Authorization".to_string(), AUTH.to_string())],
        user_agent: Some("BrowserUA/1.0".to_string()),
        post_body: Some(post_plain.clone()),
        post_content_type: Some("application/x-www-form-urlencoded".to_string()),
    };
    let id = engine
        .add(
            AddRequest::new(origin.url.clone())
                .dest_dir(&downloads)
                .filename("post.bin")
                .capture(capture),
        )
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(12);
    loop {
        let task = engine.task(id).unwrap();
        if task.state.is_terminal() {
            assert_eq!(task.state, TaskState::Completed, "{task:?}");
            break;
        }
        assert!(Instant::now() < deadline, "stuck: {task:?}");
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(std::fs::read(downloads.join("post.bin")).unwrap(), payload);
    assert_eq!(origin.posts.load(Ordering::SeqCst), 1, "one POST replay");
    assert_eq!(origin.heads.load(Ordering::SeqCst), 0, "no HEAD probe");
    assert_eq!(origin.gets.load(Ordering::SeqCst), 0, "no GET probe");
    assert_eq!(origin.bodies.lock().unwrap().as_slice(), [post_plain]);
    let heads = origin.heads_text.lock().unwrap();
    assert_eq!(heads.len(), 1);
    let head = &heads[0];
    assert_eq!(header_value(head, "cookie").as_deref(), Some(COOKIE));
    assert_eq!(header_value(head, "authorization").as_deref(), Some(AUTH));
    assert_eq!(
        header_value(head, "user-agent").as_deref(),
        Some("BrowserUA/1.0")
    );
    assert_eq!(
        header_value(head, "content-type").as_deref(),
        Some("application/x-www-form-urlencoded")
    );
    engine.shutdown();
}
