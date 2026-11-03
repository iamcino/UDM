// Regression tests for engine data integrity bugs identified in review-2026-11-04.md.
// All tests assert CORRECT, expected file content and recovery behavior.
use std::{io::{Read, Write}, net::TcpListener, path::Path, thread, time::{Duration, Instant}};
use udm_core::{config::Settings, engine::{AddRequest, Engine, EngineBuilder}, paths::Paths,
    store::{Store, TaskRecord, TaskState, SegmentState}};

fn engine(root: &Path) -> Engine {
    let paths = Paths { root: root.into(), db_file: root.join("test.redb"),
        log_file: root.join("logs/test.log"), temp_dir: root.join("tmp"),
        default_download_dir: root.join("downloads"), portable: true, exe_dir: Some(root.into()) };
    let settings = Settings { http3_enabled: false, use_system_proxy: false,
        segments_per_task: 1, max_retries: 2,
        default_download_dir: root.join("downloads").to_string_lossy().into(), ..Settings::default() };
    EngineBuilder::new().paths(paths).settings(settings).build().unwrap()
}

fn wait(engine: &Engine, id: u64) -> udm_core::engine::TaskSnapshot {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let task = engine.task(id).unwrap();
        if task.state.is_terminal() { return task; }
        assert!(Instant::now() < deadline, "timed out: {:?}", task.state);
        thread::sleep(Duration::from_millis(20));
    }
}

fn server(total: usize, first: usize, body: Vec<u8>, status: &str) -> (String, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/file.bin", listener.local_addr().unwrap());
    let status = status.to_string();
    let handle = thread::spawn(move || {
        listener.set_nonblocking(true).unwrap();
        let deadline = Instant::now() + Duration::from_secs(15);
        for index in 0..2 {
            let mut stream = loop {
                match listener.accept() {
                    Ok((s, _)) => break s,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(Instant::now() < deadline, "server accept timed out");
                        thread::sleep(Duration::from_millis(10));
                    }
                    Err(e) => panic!("{e}"),
                }
            };
            stream.set_nonblocking(false).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                let mut byte = [0];
                match stream.read(&mut byte) {
                    Ok(1) => request.push(byte[0]),
                    Ok(_) => break,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(e) => panic!("{e}"),
                }
            }
            let request = String::from_utf8(request).unwrap();
            if index == 0 {
                assert!(request.starts_with("HEAD "));
                write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n").unwrap();
            } else {
                assert!(request.starts_with("GET "));
                let range = if status.starts_with("206") {
                    format!("Content-Range: bytes {first}-{}/{total}\r\n", first + body.len() - 1)
                } else { String::new() };
                write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\n{range}Connection: close\r\n\r\n", body.len()).unwrap();
                stream.write_all(&body).unwrap();
            }
        }
    });
    (url, handle)
}

fn seed(root: &Path, url: &str) -> u64 {
    std::fs::create_dir_all(root.join("downloads")).unwrap();
    let store = Store::open(root.join("test.redb")).unwrap();
    let id = store.next_task_id().unwrap();
    let mut task = TaskRecord::new(id, url, &root.join("downloads"), Some("file.bin".into()));
    task.state = TaskState::Paused;
    task.total_size = Some(8);
    let mut segment = SegmentState::new(0, 0, 7);
    segment.done = 4;
    store.save(&[task], &[(id, vec![segment])], true).unwrap();
    id
}

#[test]
fn regression_missing_part_resets_progress_to_zero() {
    let dir = tempfile::tempdir().unwrap();
    // Missing .part must restart from byte 0, requesting 0-7 instead of 4-7
    let (url, server) = server(8, 0, b"ABCDEFGH".to_vec(), "206 Partial Content");
    let id = seed(dir.path(), &url);
    let engine = engine(dir.path());
    engine.resume(id).unwrap();
    let task = wait(&engine, id);
    println!("TASK ERROR ON FALLBACK: {:?}", task.error);
    assert_eq!(task.state, TaskState::Completed);
    let bytes = std::fs::read(&task.final_path).unwrap();
    // Must NOT contain zero bytes from stale resume
    assert_eq!(bytes, b"ABCDEFGH");
    engine.shutdown();
    server.join().unwrap();
}

#[test]
fn regression_range_ignored_falls_back_to_single_connection_and_completes() {
    let dir = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/range_fallback.bin", listener.local_addr().unwrap());
    let server = thread::spawn(move || {
        listener.set_nonblocking(true).unwrap();
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut _head_count = 0;
        let mut get_count = 0;
        while get_count < 2 {
            let mut stream = loop {
                match listener.accept() {
                    Ok((s, _)) => break s,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(Instant::now() < deadline, "server accept timed out");
                        thread::sleep(Duration::from_millis(10));
                    }
                    Err(e) => panic!("{e}"),
                }
            };
            stream.set_nonblocking(false).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                let mut byte = [0];
                match stream.read(&mut byte) {
                    Ok(1) => request.push(byte[0]),
                    Ok(_) => break,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(e) => panic!("{e}"),
                }
            }
            let request = String::from_utf8(request).unwrap();
            if request.starts_with("HEAD ") {
                _head_count += 1;
                write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: 8\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n").unwrap();
            } else if request.starts_with("GET ") {
                get_count += 1;
                if get_count == 1 {
                    // First GET sends range=4- but server returns 200 OK whole body
                    write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: 8\r\nConnection: close\r\n\r\nABCDEFGH").unwrap();
                } else {
                    // Fallback attempt restarted from 0
                    assert!(request.to_ascii_lowercase().contains("range: bytes=0-") || !request.to_ascii_lowercase().contains("range:"));
                    write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: 8\r\nConnection: close\r\n\r\nABCDEFGH").unwrap();
                }
            }
        }
    });
    let id = seed(dir.path(), &url);
    std::fs::write(dir.path().join("downloads/file.bin.udm.part"), b"ABCD\0\0\0\0").unwrap();
    let engine = engine(dir.path());
    engine.resume(id).unwrap();
    let task = wait(&engine, id);
    println!("TASK ERROR ON FALLBACK: {:?}", task.error);
    assert_eq!(task.state, TaskState::Completed);
    let bytes = std::fs::read(&task.final_path).unwrap();
    assert_eq!(bytes, b"ABCDEFGH");
    engine.shutdown();
    server.join().unwrap();
}

#[test]
fn regression_body_larger_than_planned_file_is_clamped_to_exact_planned_size() {
    let dir = tempfile::tempdir().unwrap();
    // Server advertises 8 bytes but sends 12 bytes in body
    let (url, server) = server(8, 0, b"ABCDEFGHIJKL".to_vec(), "200 OK");
    let engine = engine(dir.path());
    let id = engine.add(AddRequest::new(url)).unwrap();
    let task = wait(&engine, id);
    println!("TASK ERROR ON FALLBACK: {:?}", task.error);
    assert_eq!(task.state, TaskState::Completed);
    assert_eq!(task.total_size, Some(8));
    let bytes = std::fs::read(&task.final_path).unwrap();
    // File must be strictly clamped to the planned 8 bytes
    assert_eq!(bytes, b"ABCDEFGH");
    assert_eq!(std::fs::metadata(&task.final_path).unwrap().len(), 8);
    engine.shutdown();
    server.join().unwrap();
}
