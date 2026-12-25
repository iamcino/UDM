//! A download that ran when UDM closed waits for the user's word at the next
//! start, and one that lost its server carries on by itself.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use usagi::store::TaskState;
use usagi::{AddRequest, Engine, EngineBuilder, Paths, Settings, TaskSnapshot};

const SIZE: usize = 4 * 1024 * 1024;

fn payload() -> Vec<u8> {
    (0..SIZE).map(|i| (i % 251) as u8).collect()
}

/// Serves one file with ranges: slowly while `slow`, not at all while `down`.
struct Origin {
    port: u16,
    slow: AtomicBool,
    down: AtomicBool,
}

impl Origin {
    fn start() -> Arc<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = Arc::new(Self {
            port: listener.local_addr().unwrap().port(),
            slow: AtomicBool::new(true),
            down: AtomicBool::new(false),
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

    fn serve(&self, mut out: TcpStream) -> std::io::Result<()> {
        if self.down.load(Ordering::SeqCst) {
            return Ok(());
        }
        let mut reader = BufReader::new(out.try_clone()?);
        let (mut line, mut from, mut to, mut ranged) = (String::new(), 0, SIZE - 1, false);
        reader.read_line(&mut line)?;
        let head = line.starts_with("HEAD");
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header)? <= 2 {
                break;
            }
            let lower = header.trim().to_ascii_lowercase();
            if let Some((a, b)) = lower
                .strip_prefix("range: bytes=")
                .and_then(|r| r.split_once('-'))
            {
                ranged = true;
                from = a.parse().unwrap();
                to = b.parse::<usize>().unwrap_or(to).min(to);
            }
        }
        if ranged {
            write!(
                out,
                "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {from}-{to}/{SIZE}\r\n"
            )?;
        } else {
            write!(out, "HTTP/1.1 200 OK\r\n")?;
        }
        write!(
            out,
            "ETag: \"same\"\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            to - from + 1
        )?;
        if head {
            return Ok(());
        }
        for chunk in payload()[from..=to].chunks(32 * 1024) {
            if self.down.load(Ordering::SeqCst) {
                return Ok(());
            }
            out.write_all(chunk)?;
            if self.slow.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(20));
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
            max_retries: 0,
            default_download_dir: root.join("downloads").to_string_lossy().into(),
            ..Settings::default()
        })
        .build()
        .unwrap()
}

fn until(e: &Engine, id: u64, what: &str, done: impl Fn(&TaskSnapshot) -> bool) -> TaskSnapshot {
    let started = Instant::now();
    loop {
        let task = e.task(id).unwrap();
        if done(&task) {
            return task;
        }
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "{what}: {task:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn begin(e: &Engine, origin: &Origin) -> u64 {
    let url = format!("http://127.0.0.1:{}/f.bin", origin.port);
    let id = e.add(AddRequest::new(url)).unwrap();
    until(e, id, "never began", |t| t.received > 0);
    id
}

fn assert_finishes(e: &Engine, origin: &Origin, id: u64) {
    origin.slow.store(false, Ordering::SeqCst);
    let task = until(e, id, "never finished", |t| t.state.is_terminal());
    assert_eq!(task.state, TaskState::Completed, "{task:?}");
    assert!(std::fs::read(&task.final_path).unwrap() == payload());
}

#[test]
fn a_running_download_is_asked_about_after_a_restart_and_goes_on() {
    let root = tempfile::tempdir().unwrap();
    let origin = Origin::start();
    let e = engine(root.path());
    let id = begin(&e, &origin);
    let by_hand = begin(&e, &origin);
    e.pause(by_hand).unwrap();
    until(&e, by_hand, "never paused", |t| {
        t.state == TaskState::Paused
    });
    assert!(e.interrupted().is_empty());
    e.shutdown();
    drop(e);

    let e = engine(root.path());
    assert_eq!(
        e.interrupted(),
        vec![id],
        "the one the user paused is not asked about"
    );
    let task = e.task(id).unwrap();
    assert_eq!(task.state, TaskState::Paused);
    assert_eq!(task.error.as_deref(), Some(usagi::store::INTERRUPTED));
    assert_eq!(e.resume_interrupted(), 1);
    assert_finishes(&e, &origin, id);
    assert!(e.interrupted().is_empty());
    e.shutdown();
}

#[test]
fn leaving_them_is_remembered_and_the_file_can_still_go_on() {
    let root = tempfile::tempdir().unwrap();
    let origin = Origin::start();
    let e = engine(root.path());
    let id = begin(&e, &origin);
    e.shutdown();
    drop(e);

    let e = engine(root.path());
    e.leave_interrupted();
    assert!(e.interrupted().is_empty());
    e.shutdown();
    drop(e);

    let e = engine(root.path());
    assert!(e.interrupted().is_empty(), "asked once, not at every start");
    e.resume(id).unwrap();
    assert_finishes(&e, &origin, id);
    e.shutdown();
}

#[test]
fn a_file_that_waits_for_the_network_is_asked_about_after_a_restart() {
    let root = tempfile::tempdir().unwrap();
    let origin = Origin::start();
    let e = engine(root.path());
    let id = begin(&e, &origin);
    origin.down.store(true, Ordering::SeqCst);
    let task = until(&e, id, "never failed", |t| t.state == TaskState::Failed);
    assert!(task.retry_in.is_some(), "{task:?}");
    e.shutdown();
    drop(e);

    origin.down.store(false, Ordering::SeqCst);
    let e = engine(root.path());
    assert_eq!(e.interrupted(), vec![id]);
    e.resume_interrupted();
    assert_finishes(&e, &origin, id);
    e.shutdown();
}
