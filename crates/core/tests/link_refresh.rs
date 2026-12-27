//! A link that expires part way through must not cost the bytes already on
//! disk: UDM asks the original URL again, or takes a new link from the user.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use usagi::store::TaskState;
use usagi::{AddRequest, Engine, EngineBuilder, Paths, Settings, TaskSnapshot};

const SIZE: usize = 4 * 1024 * 1024;

fn payload(seed: u8) -> Vec<u8> {
    (0..SIZE).map(|i| (i % 251) as u8 ^ seed).collect()
}

/// `/file` redirects to `/signed/<n>`, `n` being the current signature.
/// `/signed/<n>` answers 403 once `n` is not current. `/direct/*` never
/// expires, and `/other` has another ETag.
struct Origin {
    port: u16,
    signature: AtomicUsize,
    /// Body bytes `/signed` still serves before its signature expires.
    budget: AtomicU64,
    /// The redirect itself is gone too.
    redirect_gone: AtomicBool,
    /// The redirect answers with a page to sign in on.
    sign_in: AtomicBool,
    /// An expired signature answers with that page too, not with 403.
    page_when_expired: AtomicBool,
    /// Paths asked for with a cookie.
    cookies: Mutex<Vec<String>>,
    /// Body bytes sent by `/direct`.
    direct_sent: AtomicU64,
}

impl Origin {
    fn start(budget: u64) -> Arc<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = Arc::new(Self {
            port: listener.local_addr().unwrap().port(),
            signature: AtomicUsize::new(1),
            budget: AtomicU64::new(budget),
            redirect_gone: AtomicBool::new(false),
            sign_in: AtomicBool::new(false),
            page_when_expired: AtomicBool::new(false),
            cookies: Mutex::new(Vec::new()),
            direct_sent: AtomicU64::new(0),
        });
        let shared = origin.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let origin = shared.clone();
                std::thread::spawn(move || {
                    let _ = origin.serve(stream);
                });
            }
        });
        origin
    }

    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    fn serve(&self, stream: TcpStream) -> std::io::Result<()> {
        let mut reader = BufReader::new(stream.try_clone()?);
        let mut out = stream;
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let mut words = line.split_whitespace();
        let head = words.next() == Some("HEAD");
        let path = words.next().unwrap_or("/").to_string();
        let mut range = None;
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header)? <= 2 {
                break;
            }
            let lower = header.trim().to_ascii_lowercase();
            if lower.starts_with("cookie:") {
                self.cookies.lock().unwrap().push(path.clone());
            }
            if let Some(spec) = lower.strip_prefix("range: bytes=") {
                let (from, to) = spec.split_once('-').unwrap();
                let from: usize = from.parse().unwrap();
                range = Some((from, to.parse::<usize>().unwrap_or(SIZE - 1).min(SIZE - 1)));
            }
        }
        let status = |out: &mut TcpStream, text: &str| {
            write!(
                out,
                "HTTP/1.1 {text}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            )
        };
        let signature = self.signature.load(Ordering::SeqCst);
        let signed = path.starts_with("/signed/");
        let expired = signed && path != format!("/signed/{signature}");
        if path == "/file" && self.sign_in.load(Ordering::SeqCst)
            || expired && self.page_when_expired.load(Ordering::SeqCst)
        {
            return write!(
                out,
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 7\r\nConnection: close\r\n\r\nsign in"
            );
        }
        if path == "/file" {
            if self.redirect_gone.load(Ordering::SeqCst) {
                return status(&mut out, "403 Forbidden");
            }
            return write!(
                out,
                "HTTP/1.1 302 Found\r\nLocation: /signed/{signature}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
        }
        if expired {
            return status(&mut out, "403 Forbidden");
        }
        let direct = path.starts_with("/direct");
        let (body, etag) = match path.as_str() {
            "/other" => (payload(0x55), "ETag: \"other\"\r\n"),
            _ => (payload(0), "ETag: \"same\"\r\n"),
        };
        let (from, to) = range.unwrap_or((0, SIZE - 1));
        match range {
            Some(_) => write!(
                out,
                "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {from}-{to}/{SIZE}\r\n"
            )?,
            None => write!(out, "HTTP/1.1 200 OK\r\n")?,
        }
        write!(
            out,
            "{etag}Accept-Ranges: bytes\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            to - from + 1
        )?;
        if head {
            return Ok(());
        }
        for chunk in body[from..=to].chunks(32 * 1024) {
            if signed {
                let left = self.budget.load(Ordering::SeqCst);
                if left < chunk.len() as u64 {
                    // Expired: this and every later request on it is refused.
                    self.signature.store(signature + 1, Ordering::SeqCst);
                    self.budget.store(u64::MAX, Ordering::SeqCst);
                    return Ok(());
                }
                self.budget.fetch_sub(chunk.len() as u64, Ordering::SeqCst);
            }
            out.write_all(chunk)?;
            if direct {
                self.direct_sent
                    .fetch_add(chunk.len() as u64, Ordering::SeqCst);
            }
        }
        Ok(())
    }
}

fn engine(root: &Path) -> Engine {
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
            use_system_proxy: false,
            segments_per_task: 1,
            max_retries: 2,
            auto_retry: false,
            default_download_dir: root.join("downloads").to_string_lossy().into(),
            ..Settings::default()
        })
        .build()
        .unwrap()
}

fn wait_end(e: &Engine, id: u64) -> TaskSnapshot {
    let started = Instant::now();
    loop {
        let task = e.task(id).unwrap();
        if matches!(task.state, TaskState::Completed | TaskState::Failed) {
            return task;
        }
        assert!(started.elapsed() < Duration::from_secs(60), "{task:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn assert_payload(task: &TaskSnapshot) {
    assert_eq!(task.state, TaskState::Completed, "{:?}", task.error);
    assert!(std::fs::read(&task.final_path).unwrap() == payload(0));
}

/// Only the missing part was sent again, give or take one write buffer.
fn assert_resumed(origin: &Origin, received: u64) {
    let sent = origin.direct_sent.load(Ordering::SeqCst);
    assert!(
        sent <= SIZE as u64 - received + 256 * 1024,
        "sent {sent} after {received}"
    );
}

/// A download whose link and redirect are both gone after `SIZE / 2`.
fn expired(e: &Engine, origin: &Origin) -> (u64, u64) {
    origin.redirect_gone.store(false, Ordering::SeqCst);
    let id = e
        .add(AddRequest::new(origin.url("/file")).filename("f.bin"))
        .unwrap();
    let started = Instant::now();
    while e.task(id).unwrap().received == 0 {
        assert!(started.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(1));
    }
    origin.redirect_gone.store(true, Ordering::SeqCst);
    let task = wait_end(e, id);
    assert_eq!(task.state, TaskState::Failed, "{task:?}");
    assert!(task.received > 0 && task.received < SIZE as u64, "{task:?}");
    (id, task.received)
}

#[test]
fn an_expired_redirect_target_is_renewed_from_the_original_link() {
    let root = tempfile::tempdir().unwrap();
    let origin = Origin::start(SIZE as u64 / 2);
    let e = engine(root.path());
    let id = e
        .add(AddRequest::new(origin.url("/file")).filename("f.bin"))
        .unwrap();
    assert_payload(&wait_end(&e, id));
    assert_eq!(
        origin.signature.load(Ordering::SeqCst),
        2,
        "the link did expire"
    );
}

#[test]
fn a_new_link_continues_from_the_bytes_on_disk() {
    let root = tempfile::tempdir().unwrap();
    let origin = Origin::start(SIZE as u64 / 2);
    let e = engine(root.path());
    let (id, received) = expired(&e, &origin);
    e.replace_url(id, &origin.url("/direct/f.bin")).unwrap();
    let task = wait_end(&e, id);
    assert_payload(&task);
    assert_eq!(task.url, origin.url("/direct/f.bin"));
    assert_resumed(&origin, received);
}

#[test]
fn a_link_to_another_file_keeps_the_partial_for_the_right_one() {
    let root = tempfile::tempdir().unwrap();
    let origin = Origin::start(SIZE as u64 / 2);
    let e = engine(root.path());
    let (id, received) = expired(&e, &origin);
    e.replace_url(id, &origin.url("/other")).unwrap();
    let task = wait_end(&e, id);
    assert_eq!(task.state, TaskState::Failed);
    assert!(task.error.unwrap().contains("different file"));
    assert_eq!(task.received, received);
    e.replace_url(id, &origin.url("/direct/f.bin")).unwrap();
    assert_payload(&wait_end(&e, id));
    assert_resumed(&origin, received);
}

#[test]
fn a_finished_or_unknown_task_takes_no_new_link() {
    let root = tempfile::tempdir().unwrap();
    let origin = Origin::start(u64::MAX);
    let e = engine(root.path());
    let id = e
        .add(AddRequest::new(origin.url("/direct/a")).filename("a.bin"))
        .unwrap();
    assert_payload(&wait_end(&e, id));
    assert!(e.replace_url(id, &origin.url("/direct/b")).is_err());
    assert!(e.replace_url(id + 100, &origin.url("/direct/b")).is_err());
    assert!(e.replace_url(id, "not a link").is_err());
}

/// What the browser hands over: the signed address it was sent to, and the
/// link it started from, which is on another site.
fn from_browser(origin: &Origin) -> AddRequest {
    let mut request = AddRequest::new(origin.url("/signed/1"))
        .filename("f.bin")
        .integration_tx("tx-1");
    request.original_url = Some(origin.url("/file").replace("127.0.0.1", "localhost"));
    request
}

#[test]
fn a_browser_download_goes_back_to_the_link_that_was_clicked() {
    let root = tempfile::tempdir().unwrap();
    let origin = Origin::start(SIZE as u64 / 2);
    let e = engine(root.path());
    let id = e.add(from_browser(&origin)).unwrap();
    let task = wait_end(&e, id);
    assert_payload(&task);
    assert_eq!(origin.signature.load(Ordering::SeqCst), 2, "it did expire");
    assert!(task.url.ends_with("/file"), "Copy URL gives a link that lasts");
}

#[test]
fn a_browser_download_that_waited_too_long_still_starts() {
    let root = tempfile::tempdir().unwrap();
    let origin = Origin::start(u64::MAX);
    origin.signature.store(5, Ordering::SeqCst);
    let e = engine(root.path());
    let id = e.add(from_browser(&origin)).unwrap();
    assert_payload(&wait_end(&e, id));
}

#[test]
fn a_page_to_sign_in_on_is_not_saved_as_the_file() {
    let root = tempfile::tempdir().unwrap();
    let origin = Origin::start(SIZE as u64 / 2);
    origin.sign_in.store(true, Ordering::SeqCst);
    let e = engine(root.path());
    let id = e.add(from_browser(&origin)).unwrap();
    let task = wait_end(&e, id);
    assert_eq!(task.state, TaskState::Failed);
    assert!(task.received > 0, "the bytes on disk are kept");
    e.replace_url(id, &origin.url("/direct/f.bin")).unwrap();
    let done = wait_end(&e, id);
    assert_payload(&done);
    assert_resumed(&origin, task.received);
}

/// No link to go back to: the page must not replace what is on disk, and the
/// file goes on once the site gives it again.
#[test]
fn a_page_in_the_middle_of_a_download_costs_nothing() {
    for segments in [1, 4] {
        let root = tempfile::tempdir().unwrap();
        let origin = Origin::start(SIZE as u64 / 2);
        origin.page_when_expired.store(true, Ordering::SeqCst);
        let e = engine(root.path());
        let mut settings = e.settings();
        settings.segments_per_task = segments;
        e.update_settings(settings).unwrap();
        let id = e
            .add(AddRequest::new(origin.url("/signed/1")).filename("f.bin"))
            .unwrap();
        let task = wait_end(&e, id);
        assert_eq!(task.state, TaskState::Failed, "{segments} segments");
        assert!(task.error.unwrap().contains("web page"));
        assert!(task.received > 0, "the bytes on disk are kept");
        // Asking again while the page is still there changes nothing.
        e.resume(id).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(wait_end(&e, id).received, task.received);
        origin.signature.store(1, Ordering::SeqCst);
        e.resume(id).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        assert_payload(&wait_end(&e, id));
    }
}

/// A site can move a signed link to a page without ever saying 403.
#[test]
fn a_page_sends_the_download_back_to_its_own_link() {
    let root = tempfile::tempdir().unwrap();
    let origin = Origin::start(SIZE as u64 / 2);
    origin.page_when_expired.store(true, Ordering::SeqCst);
    let e = engine(root.path());
    let id = e
        .add(AddRequest::new(origin.url("/file")).filename("f.bin"))
        .unwrap();
    assert_payload(&wait_end(&e, id));
    assert_eq!(origin.signature.load(Ordering::SeqCst), 2, "it did expire");
}

#[cfg(windows)]
#[test]
fn cookies_of_the_signed_address_never_reach_the_other_site() {
    let root = tempfile::tempdir().unwrap();
    let origin = Origin::start(SIZE as u64 / 2);
    let e = engine(root.path());
    let context = usagi::request_context::RequestContext {
        cookies: Some("session=1".into()),
        ..Default::default()
    };
    let id = e.add(from_browser(&origin).context(context)).unwrap();
    assert_payload(&wait_end(&e, id));
    let seen = origin.cookies.lock().unwrap().clone();
    assert!(seen.iter().any(|path| path == "/signed/1"), "{seen:?}");
    assert!(!seen.iter().any(|path| path == "/file"), "{seen:?}");
}
