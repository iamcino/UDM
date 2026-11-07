// Garen verification probe (scratch harness, NOT repo source):
// measures engine.cancel() issued during the finalize checksum-verify pass.
// Trial flow per run: 2 GiB loopback download, segments=1, supplied sha256.
// Poll the snapshot at ~2 ms; the verify phase is observable via verify_bps > 0
// (fallback: received == total for > 300 ms). Fire cancel once, then record
// the terminal state, who won the race, and the cancel-to-terminal latency.
use std::{
    io::{Read, Write},
    net::TcpListener,
    thread,
    time::{Duration, Instant},
};
use sha2::Digest;
use udm_core::{
    config::Settings,
    engine::{AddRequest, EngineBuilder},
    hash::ExpectedHash,
    paths::Paths,
    store::TaskState,
};

fn serve(listener: TcpListener, payload: std::sync::Arc<Vec<u8>>) {
    let deadline = Instant::now() + Duration::from_secs(240);
    while Instant::now() < deadline {
        match listener.accept() {
            Ok((mut stream, _)) => {
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(30)))
                    .unwrap();
                let mut req = Vec::new();
                let mut byte = [0u8; 1];
                loop {
                    match stream.read_exact(&mut byte) {
                        Ok(()) => {
                            req.push(byte[0]);
                            if req.ends_with(b"\r\n\r\n") {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                let req_str = String::from_utf8_lossy(&req);
                if req_str.starts_with("HEAD ") {
                    let _ = write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        payload.len()
                    );
                } else if req_str.starts_with("GET ") {
                    let _ = write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        payload.len()
                    );
                    let _ = stream.write_all(&payload);
                    let _ = stream.flush();
                }
            }
            Err(_) => thread::sleep(Duration::from_millis(10)),
        }
    }
}

#[test]
fn cancel_during_verify_pass_probe() {
    for trial in 1..=3u32 {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let url = format!("http://127.0.0.1:{port}/payload.bin");

        let payload = std::sync::Arc::new(vec![0x4Eu8; 2 * 1024 * 1024 * 1024]);
        let digest_hex = hex::encode(sha2::Sha256::digest(&payload[..]));
        let expected_hash = ExpectedHash::parse(&format!("sha256:{digest_hex}")).unwrap();

        let server_payload = payload.clone();
        let server = thread::spawn(move || serve(listener, server_payload));

        let paths = Paths {
            root: root.clone().into(),
            db_file: root.join("test.redb"),
            log_file: root.join("logs/test.log"),
            temp_dir: root.join("tmp"),
            default_download_dir: root.join("downloads"),
            portable: true,
            exe_dir: Some(root.clone().into()),
        };
        let settings = Settings {
            http3_enabled: false,
            use_system_proxy: false,
            segments_per_task: 1,
            verify_checksums: true,
            default_download_dir: root.join("downloads").to_string_lossy().into(),
            ..Settings::default()
        };
        let engine = EngineBuilder::new()
            .paths(paths)
            .settings(settings)
            .build()
            .unwrap();
        let started = Instant::now();
        let id = engine
            .add(AddRequest::new(url).expected_hash(expected_hash))
            .unwrap();

        let total = payload.len() as u64;
        let mut t_full: Option<Duration> = None;
        let mut t_verify: Option<Duration> = None;
        let mut t_cancel: Option<Duration> = None;
        let mut cancel_result = String::new();
        let mut final_state = String::new();
        let mut t_term: Option<Duration> = None;
        let deadline = Instant::now() + Duration::from_secs(300);
        loop {
            let task = engine.task(id).unwrap();
            let now = started.elapsed();
            if t_full.is_none() && task.received >= total {
                t_full = Some(now);
            }
            if t_verify.is_none() && task.verify_bps > 0.0 {
                t_verify = Some(now);
            }
            if t_cancel.is_none() {
                let in_verify = task.verify_bps > 0.0;
                let fallback = matches!(t_full, Some(f) if now - f > Duration::from_millis(300));
                if in_verify || fallback {
                    let r = engine.cancel(id);
                    cancel_result = match &r {
                        Ok(()) => "Ok".to_string(),
                        Err(e) => format!("Err: {e}"),
                    };
                    t_cancel = Some(now);
                }
            }
            if task.state.is_terminal() {
                final_state = format!("{:?}", task.state);
                t_term = Some(now);
                let final_exists = std::path::Path::new(&task.final_path).exists();
                let part_exists =
                    std::path::Path::new(&format!("{}.udm.part", task.final_path)).exists();
                println!(
                    "PROBE trial={} state={} t_full_ms={:?} t_verify_ms={:?} t_cancel_ms={:?} t_term_ms={:?} cancel_to_term_ms={:?} cancel={} final_exists={} part_exists={} error={:?} computed_hash={:?}",
                    trial,
                    final_state,
                    t_full.map(|d| d.as_millis()),
                    t_verify.map(|d| d.as_millis()),
                    t_cancel.map(|d| d.as_millis()),
                    t_term.map(|d| d.as_millis()),
                    match (t_cancel, t_term) {
                        (Some(c), Some(t)) => Some((t - c).as_millis()),
                        _ => None,
                    },
                    cancel_result,
                    final_exists,
                    part_exists,
                    task.error,
                    task.computed_hash,
                );
                assert!(t_cancel.is_some(), "cancel was never issued");
                break;
            }
            assert!(Instant::now() < deadline, "probe deadline exceeded");
            thread::sleep(Duration::from_millis(2));
        }
        engine.shutdown();
        drop(server);
    }
}
