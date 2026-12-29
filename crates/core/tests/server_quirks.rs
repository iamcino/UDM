//! Real servers bend the rules in many small ways. Each of these still has to
//! end with the right file, with the settings people have.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use usagi::engine::WorkerFault;
use usagi::store::TaskState;
use usagi::{AddRequest, Engine, EngineBuilder, Paths, Settings, TaskSnapshot};

const SIZE: usize = 6 * 1024 * 1024;

fn payload() -> Vec<u8> {
    (0..SIZE).map(|i| (i % 251) as u8).collect()
}

struct Request {
    head: bool,
    path: String,
    range: Option<(usize, usize)>,
    /// This request's number, from 0.
    number: usize,
    /// Requests being answered now, this one included.
    busy: usize,
}

type Answer = fn(&Request, &mut TcpStream) -> std::io::Result<()>;

fn serve(answer: Answer) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let number = Arc::new(AtomicUsize::new(0));
    let busy = Arc::new(AtomicUsize::new(0));
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let (number, busy) = (number.clone(), busy.clone());
            std::thread::spawn(move || {
                if let Some(mut request) = read(&stream) {
                    request.number = number.fetch_add(1, Ordering::SeqCst);
                    request.busy = busy.fetch_add(1, Ordering::SeqCst) + 1;
                    let _ = answer(&request, &mut stream);
                    busy.fetch_sub(1, Ordering::SeqCst);
                }
            });
        }
    });
    port
}

fn read(stream: &TcpStream) -> Option<Request> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut words = line.split_whitespace();
    let head = words.next()? == "HEAD";
    let path = words.next()?.to_string();
    let mut range = None;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).ok()? <= 2 {
            break;
        }
        let lower = header.trim().to_ascii_lowercase();
        if let Some(spec) = lower.strip_prefix("range: bytes=") {
            let (from, to) = spec.split_once('-')?;
            let to = to.parse().unwrap_or(SIZE - 1).min(SIZE - 1);
            range = Some((from.parse().ok()?, to));
        }
    }
    Some(Request {
        head,
        path,
        range,
        number: 0,
        busy: 0,
    })
}

/// An ordinary answer with `extra` headers.
fn file(r: &Request, out: &mut TcpStream, extra: &str) -> std::io::Result<()> {
    let (from, to) = r.range.unwrap_or((0, SIZE - 1));
    match r.range {
        Some(_) => write!(
            out,
            "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {from}-{to}/{SIZE}\r\n"
        )?,
        None => write!(out, "HTTP/1.1 200 OK\r\n")?,
    }
    write!(
        out,
        "{extra}Content-Length: {}\r\nConnection: close\r\n\r\n",
        to - from + 1
    )?;
    if !r.head {
        out.write_all(&payload()[from..=to])?;
    }
    Ok(())
}

fn status(out: &mut TcpStream, text: &str) -> std::io::Result<()> {
    write!(
        out,
        "HTTP/1.1 {text}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )
}

const RANGES: &str = "Accept-Ranges: bytes\r\nETag: \"one\"\r\n";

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
            use_system_proxy: false,
            default_download_dir: root.join("downloads").to_string_lossy().into(),
            ..Settings::default()
        })
        .build()
        .unwrap()
}

fn download(answer: Answer) -> TaskSnapshot {
    let port = serve(answer);
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path());
    let id = engine
        .add(AddRequest::new(format!("http://localhost:{port}/f.bin")))
        .unwrap();
    let task = ended(&engine, id);
    assert_eq!(task.state, TaskState::Completed, "{:?}", task.error);
    assert!(std::fs::read(&task.final_path).unwrap() == payload());
    task
}

fn ended(engine: &Engine, id: u64) -> TaskSnapshot {
    let started = Instant::now();
    loop {
        let task = engine.task(id).unwrap();
        if matches!(task.state, TaskState::Completed | TaskState::Failed) {
            return task;
        }
        assert!(started.elapsed() < Duration::from_secs(50), "{task:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn head_is_not_allowed() {
    download(|r, out| match r.head {
        true => status(out, "405 Method Not Allowed"),
        false => file(r, out, RANGES),
    });
}

#[test]
fn head_is_forbidden() {
    download(|r, out| match r.head {
        true => status(out, "403 Forbidden"),
        false => file(r, out, RANGES),
    });
}

#[test]
fn head_answers_with_an_error_page_size() {
    download(|r, out| {
        match r.head {
        true => write!(
            out,
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        ),
        false => file(r, out, RANGES),
    }
    });
}

#[test]
fn chunked_without_a_size() {
    download(|r, out| {
        write!(
            out,
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n"
        )?;
        if r.head {
            return Ok(());
        }
        for part in payload().chunks(100_000) {
            write!(out, "{:x}\r\n", part.len())?;
            out.write_all(part)?;
            write!(out, "\r\n")?;
        }
        write!(out, "0\r\n\r\n")
    });
}

#[test]
fn http_1_0_that_ends_with_the_connection() {
    download(|r, out| {
        write!(out, "HTTP/1.0 200 OK\r\n\r\n")?;
        if !r.head {
            out.write_all(&payload())?;
        }
        Ok(())
    });
}

#[test]
fn only_a_weak_etag() {
    download(|r, out| file(r, out, "Accept-Ranges: bytes\r\nETag: W/\"one\"\r\n"));
}

#[test]
fn no_etag_at_all() {
    download(|r, out| file(r, out, "Accept-Ranges: bytes\r\n"));
}

/// A farm of servers that each make their own ETag for the same file.
#[test]
fn another_etag_on_every_answer() {
    download(|r, out| {
        let etag = format!("Accept-Ranges: bytes\r\nETag: \"{}\"\r\n", r.number % 3);
        file(r, out, &etag)
    });
}

#[test]
fn more_than_two_connections_are_refused() {
    download(|r, out| match r.busy > 2 {
        true => status(out, "503 Service Unavailable"),
        false => {
            std::thread::sleep(Duration::from_millis(100));
            file(r, out, RANGES)
        }
    });
}

#[test]
fn more_than_one_connection_is_forbidden() {
    download(|r, out| match r.busy > 1 {
        true => status(out, "403 Forbidden"),
        false => {
            std::thread::sleep(Duration::from_millis(100));
            file(r, out, RANGES)
        }
    });
}

#[test]
fn more_than_one_connection_is_dropped() {
    download(|r, out| match r.busy > 1 {
        true => Ok(()),
        false => {
            std::thread::sleep(Duration::from_millis(100));
            file(r, out, RANGES)
        }
    });
}

#[test]
fn a_range_without_the_whole_size() {
    download(|r, out| match r.range {
        Some((from, to)) => {
            write!(
                out,
                "HTTP/1.1 206 Partial Content\r\n{RANGES}Content-Range: bytes {from}-{to}/*\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                to - from + 1
            )?;
            out.write_all(&payload()[from..=to])
        }
        None => file(r, out, RANGES),
    });
}

/// Ranges past the first one get the whole file.
#[test]
fn ranges_only_from_the_start() {
    download(|r, out| match r.range {
        Some((from, _)) if from > 0 => file(
            &Request {
                range: None,
                path: r.path.clone(),
                ..*r
            },
            out,
            RANGES,
        ),
        _ => file(r, out, RANGES),
    });
}

#[test]
fn a_redirect_for_every_request() {
    download(|r, out| match r.path.as_str() {
        "/f.bin" => {
            let to = format!("302 Found\r\nLocation: /real/{}/f.bin", r.number);
            status(out, &to)
        }
        _ => file(r, out, RANGES),
    });
}

#[test]
fn compressed_unless_told_not_to() {
    download(|r, out| {
        file(
            r,
            out,
            "Accept-Ranges: bytes\r\nVary: Accept-Encoding, User-Agent\r\n",
        )
    });
}

#[test]
fn a_busy_server_that_answers_later() {
    download(|r, out| match r.number < 3 {
        true => status(out, "503 Service Unavailable"),
        false => file(r, out, RANGES),
    });
}

/// Bytes sent by [`slow`], for the one test that runs with it at a time.
static SENT: AtomicUsize = AtomicUsize::new(0);
static ONE: Mutex<()> = Mutex::new(());

/// [`file`], slow enough to be stopped halfway.
fn slow(r: &Request, out: &mut TcpStream, extra: &str) -> std::io::Result<()> {
    let (from, to) = r.range.unwrap_or((0, SIZE - 1));
    match r.range {
        Some(_) => write!(
            out,
            "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {from}-{to}/{SIZE}\r\n"
        )?,
        None => write!(out, "HTTP/1.1 200 OK\r\n")?,
    }
    write!(
        out,
        "{extra}Accept-Ranges: bytes\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        to - from + 1
    )?;
    if !r.head {
        for part in payload()[from..=to].chunks(64 * 1024) {
            out.write_all(part)?;
            SENT.fetch_add(part.len(), Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(30));
        }
    }
    Ok(())
}

/// Pause halfway and go on: what is already here is not fetched again.
fn goes_on(answer: Answer) {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    SENT.store(0, Ordering::SeqCst);
    let port = serve(answer);
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path());
    let id = engine
        .add(AddRequest::new(format!("http://localhost:{port}/f.bin")))
        .unwrap();
    let started = Instant::now();
    while engine.task(id).unwrap().received < SIZE as u64 / 2 {
        assert!(started.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(5));
    }
    engine.pause(id).unwrap();
    while engine.task(id).unwrap().state != TaskState::Paused {
        assert!(started.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(5));
    }
    engine.resume(id).unwrap();
    let task = ended(&engine, id);
    assert_eq!(task.state, TaskState::Completed, "{:?}", task.error);
    assert!(std::fs::read(&task.final_path).unwrap() == payload());
    let extra = SENT.load(Ordering::SeqCst).saturating_sub(SIZE);
    assert!(extra < SIZE / 3, "{extra} bytes came twice");
}

const DATES: &str =
    "Date: Mon, 28 Dec 2026 08:00:00 GMT\r\nLast-Modified: Wed, 21 Oct 2026 07:28:00 GMT\r\n";

#[test]
fn a_pause_goes_on_with_an_etag() {
    goes_on(|r, out| slow(r, out, "ETag: \"one\"\r\n"));
}

#[test]
fn a_pause_goes_on_with_only_a_date() {
    goes_on(|r, out| slow(r, out, DATES));
}

#[test]
fn a_pause_goes_on_with_a_weak_etag_and_a_date() {
    goes_on(|r, out| slow(r, out, &format!("{DATES}ETag: W/\"one\"\r\n")));
}

/// What storage services answer when they also serve web pages.
#[test]
fn a_pause_goes_on_when_the_answer_varies_by_origin() {
    goes_on(|r, out| {
        slow(
            r,
            out,
            "ETag: \"one\"\r\nVary: Origin, Access-Control-Request-Headers, Access-Control-Request-Method\r\n",
        )
    });
}

/// Seconds a full disk keeps a download waiting, and that it goes on by itself.
#[test]
fn a_full_disk_goes_on_once_there_is_room() {
    let port = serve(|r, out| file(r, out, RANGES));
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path());
    engine.pretend_room(Some(1024 * 1024));
    engine.arm_worker_fault(WorkerFault::StorageFull);
    let id = engine
        .add(AddRequest::new(format!("http://localhost:{port}/f.bin")))
        .unwrap();
    let task = ended(&engine, id);
    assert_eq!(task.state, TaskState::Failed);
    std::thread::sleep(Duration::from_secs(7));
    assert_eq!(engine.task(id).unwrap().state, TaskState::Failed);

    engine.pretend_room(Some(1024 * 1024 * 1024));
    let started = Instant::now();
    while engine.task(id).unwrap().state != TaskState::Completed {
        assert!(started.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(std::fs::read(&engine.task(id).unwrap().final_path).unwrap() == payload());
}
