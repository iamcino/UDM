//! L7 regression: origin sends the full declared Content-Length body but
//! holds the connection open without EOF/terminator. The segment must
//! complete at the declared length instead of stall-timing-out.

use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
use usagi::{
    engine::{AddRequest, EngineBuilder},
    Settings, TaskState,
};

const TOTAL: usize = 64 * 1024;

fn body() -> Vec<u8> {
    (0..TOTAL).map(|i| (i % 251) as u8).collect()
}

#[test]
fn segment_completes_at_declared_length_without_eof() {
    run_case(false);
}

#[test]
fn chunked_segment_completes_after_stall_at_declared_length() {
    // No terminator and no extra chunk: stall after exact length completes.
    // (Extra chunk before the stall is the integrity_boundaries failure.)
    run_case(true);
}

fn run_case(chunked: bool) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}/file.bin", listener.local_addr().unwrap());
    let stop = Arc::new(AtomicBool::new(false));
    let s = stop.clone();
    let payload = body();
    let server = thread::spawn(move || {
        while !s.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let payload = payload.clone();
                    thread::spawn(move || {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                        let mut request = Vec::new();
                        let mut byte = [0u8; 1];
                        while !request.ends_with(b"\r\n\r\n") {
                            if stream.read_exact(&mut byte).is_err() {
                                return;
                            }
                            request.push(byte[0]);
                        }
                        let text = String::from_utf8_lossy(&request);
                        if text.starts_with("HEAD ") {
                            let _ = write!(
                                stream,
                                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nETag: \"eof-v1\"\r\n\r\n",
                                payload.len()
                            );
                            return;
                        }
                        // Full declared body, then hold the connection open
                        // well past the client stall timeout: no EOF.
                        if chunked {
                            let _ = write!(
                                stream,
                                "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nAccept-Ranges: bytes\r\nETag: \"eof-v1\"\r\n\r\n{:x}\r\n",
                                payload.len()
                            );
                            let _ = stream.write_all(&payload);
                            let _ = stream.write_all(b"\r\n");
                        } else {
                            let _ = write!(
                                stream,
                                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nETag: \"eof-v1\"\r\n\r\n",
                                payload.len()
                            );
                            let _ = stream.write_all(&payload);
                        }
                        let _ = stream.flush();
                        thread::sleep(Duration::from_secs(30));
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(2));
                }
                Err(e) => panic!("{e}"),
            }
        }
    });

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = EngineBuilder::new()
        .paths(usagi::paths::Paths {
            root: root.into(),
            db_file: root.join("test.redb"),
            log_file: root.join("logs/test.log"),
            temp_dir: root.join("tmp"),
            default_download_dir: root.join("downloads"),
            portable: true,
            exe_dir: Some(root.into()),
        })
        .settings(Settings {
            http3_enabled: false,
            use_system_proxy: false,
            learn_alt_svc: false,
            segments_per_task: 1,
            stall_timeout_secs: 5,
            max_retries: 2,
            default_download_dir: root.join("downloads").to_string_lossy().into_owned(),
            ..Settings::default()
        })
        .build()
        .unwrap();
    let id = engine.add(AddRequest::new(url)).unwrap();
    let start = Instant::now();
    loop {
        let task = engine.task(id).unwrap();
        if task.state == TaskState::Completed {
            assert_eq!(std::fs::read(&task.final_path).unwrap(), body());
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "task did not complete at declared length without EOF; state={:?} error={:?}",
            task.state,
            task.error
        );
        thread::sleep(Duration::from_millis(10));
    }
    engine.shutdown();
    stop.store(true, Ordering::Relaxed);
    let _ = server.join();
}
