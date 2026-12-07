//! Filename resolution across redirects (field report 2026-12-05,
//! buzzheavier): the integration dialog seeds the filename from the original
//! URL's token basename, the download redirects to a path carrying the
//! real name, and the final response serves no Content-Disposition. The
//! task must land under the post-redirect name, not the token.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use usagi::config::Settings;
use usagi::engine::{AddRequest, Engine, EngineBuilder};
use usagi::paths::Paths;
use usagi::store::TaskState;

fn make_engine(tmp: &Path) -> Engine {
    let paths = Paths {
        root: tmp.into(),
        db_file: tmp.join("test.redb"),
        log_file: tmp.join("logs/test.log"),
        temp_dir: tmp.join("tmp"),
        default_download_dir: tmp.join("downloads"),
        portable: true,
        exe_dir: Some(tmp.into()),
    };
    let settings = Settings {
        http3_enabled: false,
        use_system_proxy: false,
        segments_per_task: 1,
        auto_categorize: true,
        default_download_dir: tmp.join("downloads").to_string_lossy().into(),
        ..Settings::default()
    };
    EngineBuilder::new()
        .paths(paths)
        .settings(settings)
        .build()
        .unwrap()
}

/// Serve `requests` connections: any request to `/d/...` gets a 302 to
/// `/files/The.Perfect.Lie.S01E01.mkv`; that path serves the payload with
/// no Content-Disposition. HEAD gets headers only.
fn serve_redirect(payload: Vec<u8>, requests: usize) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for _ in 0..requests {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let mut req = Vec::new();
            let mut byte = [0u8; 1];
            while !req.ends_with(b"\r\n\r\n") {
                match stream.read(&mut byte) {
                    Ok(0) => break,
                    Ok(_) => req.push(byte[0]),
                    Err(_) => break,
                }
            }
            let req_str = String::from_utf8_lossy(&req);
            if req_str.contains("/d/") {
                let _ = write!(
                    stream,
                    "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{port}/files/The.Perfect.Lie.S01E01.mkv\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
            } else if req_str.starts_with("HEAD ") {
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                    payload.len()
                );
            } else {
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    payload.len()
                );
                let _ = stream.write_all(&payload);
            }
        }
    });
    port
}

fn wait_terminal(engine: &Engine, id: u64) -> usagi::TaskSnapshot {
    // 60s is a stall budget, not a total budget: fail only when the task
    // shows no observable progress for that long (see representation_gates).
    let stall = Duration::from_secs(60);
    let mut last_progress = std::time::Instant::now();
    let mut seen = None;
    loop {
        let task = engine.task(id).unwrap();
        if task.state.is_terminal() {
            return task;
        }
        let progress = (
            task.state.as_str(),
            task.received,
            task.segments_done,
            task.attempts,
        );
        if seen != Some(progress) {
            seen = Some(progress);
            last_progress = std::time::Instant::now();
        }
        assert!(
            last_progress.elapsed() < stall,
            "task {id} did not finish; state={:?} error={:?}",
            task.state,
            task.error
        );
        thread::sleep(Duration::from_millis(25));
    }
}

#[test]
fn redirect_basename_replaces_the_seeded_token_name() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("downloads");
    let engine = make_engine(dir.path());
    let payload = vec![0x42u8; 8192];
    let port = serve_redirect(payload.clone(), 12);
    // The dialog decision seeds the record filename with the original
    // URL's basename; the user did not type it.
    let id = engine
        .add(
            AddRequest::new(format!("http://127.0.0.1:{port}/d/qq0wouv0npp1?v=token"))
                .filename("qq0wouv0npp1"),
        )
        .unwrap();
    let task = wait_terminal(&engine, id);
    assert_eq!(task.state, TaskState::Completed, "error: {:?}", task.error);
    let landed = root.join("Videos").join("The.Perfect.Lie.S01E01.mkv");
    assert_eq!(PathBuf::from(&task.final_path), landed);
    assert_eq!(std::fs::read(&landed).unwrap(), payload);
    engine.shutdown();
}

#[test]
fn user_typed_name_survives_the_redirect() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("downloads");
    let engine = make_engine(dir.path());
    let payload = vec![0x24u8; 8192];
    let port = serve_redirect(payload.clone(), 12);
    let id = engine
        .add(
            AddRequest::new(format!("http://127.0.0.1:{port}/d/qq0wouv0npp1?v=token"))
                .filename("my-copy.mkv"),
        )
        .unwrap();
    let task = wait_terminal(&engine, id);
    assert_eq!(task.state, TaskState::Completed, "error: {:?}", task.error);
    let landed = root.join("Videos").join("my-copy.mkv");
    assert_eq!(PathBuf::from(&task.final_path), landed);
    assert_eq!(std::fs::read(&landed).unwrap(), payload);
    engine.shutdown();
}
