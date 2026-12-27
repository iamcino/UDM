//! A server that knows the size and the ETag of its file but sends it only
//! whole, like the one behind Cloudflare WARP's download link.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use usagi::store::TaskState;
use usagi::{AddRequest, EngineBuilder, Paths, Settings};

const SIZE: usize = 6 * 1024 * 1024;

fn payload() -> Vec<u8> {
    (0..SIZE).map(|i| (i % 251) as u8).collect()
}

/// `claims_ranges`: says `Accept-Ranges: bytes` and still sends the whole file.
/// `cuts`: how many answers end half way through the file.
fn serve(claims_ranges: bool, cuts: usize) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let claim = if claims_ranges {
        "Accept-Ranges: bytes\r\n"
    } else {
        ""
    };
    let cuts = Arc::new(AtomicUsize::new(cuts));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let cuts = cuts.clone();
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut out = stream;
                let mut line = String::new();
                let mut first = String::new();
                while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                    if first.is_empty() {
                        first = line.clone();
                    }
                    line.clear();
                }
                let _ = write!(
                    out,
                    "HTTP/1.1 200 OK\r\nETag: \"one\"\r\n{claim}Content-Length: {SIZE}\r\nConnection: close\r\n\r\n"
                );
                if first.starts_with("HEAD") {
                    return;
                }
                let body = payload();
                if out.write_all(&body[..SIZE / 2]).is_err() {
                    return;
                }
                let left = |n: usize| n.checked_sub(1);
                if cuts
                    .fetch_update(Ordering::SeqCst, Ordering::SeqCst, left)
                    .is_err()
                {
                    let _ = out.write_all(&body[SIZE / 2..]);
                }
            });
        }
    });
    port
}

fn download(claims_ranges: bool, cuts: usize) {
    let port = serve(claims_ranges, cuts);
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = EngineBuilder::new()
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
        .unwrap();
    assert!(engine.settings().dual_stack_paths, "as people have it");
    // A name, not an address: only a name can have IPv4 and IPv6 paths.
    let id = engine
        .add(AddRequest::new(format!("http://localhost:{port}/f.msi")).filename("f.msi"))
        .unwrap();
    let started = Instant::now();
    let task = loop {
        let task = engine.task(id).unwrap();
        if matches!(task.state, TaskState::Completed | TaskState::Failed) {
            break task;
        }
        assert!(started.elapsed() < Duration::from_secs(60), "{task:?}");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(task.state, TaskState::Completed, "{:?}", task.error);
    assert!(std::fs::read(&task.final_path).unwrap() == payload());
}

#[test]
fn a_server_without_ranges_sends_the_file_whole() {
    download(false, 0);
}

#[test]
fn a_server_that_only_claims_ranges_still_gives_the_file() {
    download(true, 0);
}

/// It cannot go on from the middle, so each try starts over, as often as any
/// other download tries.
#[test]
fn a_cut_connection_starts_over_until_the_file_is_there() {
    download(false, 3);
}
