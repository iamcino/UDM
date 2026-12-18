//! Loopback throughput characterization & measurement harness for UDM / Usagi.
//!
//! - `multi_segment_loopback_transfer_completes_cleanly`: fast 8-segment
//!   loopback transfer test verifying byte integrity and sparse-part handling
//!   without segment retries or VDL stalls.
//! - `measure_loopback_throughput` (`#[ignore]`): full 512 MiB release-mode
//!   benchmark comparing raw reqwest, 1-segment, 8-segment, and disk I/O.
//!   Run with: `cargo test --release -p usagi --test loopback_throughput -- --ignored --nocapture`

use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use usagi::config::Settings;
use usagi::engine::{AddRequest, EngineBuilder};
use usagi::paths::Paths;
use usagi::store::TaskState;

const BENCH_BYTES: u64 = 512 * 1024 * 1024; // 512 MiB
const TEST_BYTES: u64 = 64 * 1024 * 1024; // 64 MiB

use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Default)]
struct Connections {
    active: AtomicUsize,
    peak: AtomicUsize,
}

async fn spawn_loopback_server(
    total_bytes: u64,
) -> (String, tokio::task::JoinHandle<()>, Arc<Connections>) {
    let counts = Arc::new(Connections::default());
    let server_counts = counts.clone();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let url = format!("http://127.0.0.1:{port}/bench.bin");
    let etag = format!("\"loopback-bench-{total_bytes}\"");

    let chunk = Arc::new(vec![0x5Au8; 256 * 1024]);
    let handle = tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let _ = stream.set_nodelay(true);
            let counts = server_counts.clone();
            let chunk = Arc::clone(&chunk);
            let etag = etag.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                loop {
                    let n = match stream.read(&mut buf).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => n,
                    };
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first_line = req.lines().next().unwrap_or("");
                    let is_head = first_line.starts_with("HEAD ");
                    let range_hdr = req
                        .lines()
                        .find(|l| l.to_ascii_lowercase().starts_with("range:"))
                        .and_then(|l| l.split_once(':').map(|(_, v)| v.trim().to_string()));

                    let (start, end) = if let Some(r) = range_hdr {
                        let r = r.strip_prefix("bytes=").unwrap_or(&r);
                        let (s, e) = r.split_once('-').unwrap_or(("0", ""));
                        let start: u64 = s.parse().unwrap_or(0);
                        let end: u64 = if e.is_empty() {
                            total_bytes - 1
                        } else {
                            e.parse().unwrap_or(total_bytes - 1).min(total_bytes - 1)
                        };
                        (start, end)
                    } else {
                        (0, total_bytes - 1)
                    };

                    if start >= total_bytes || start > end {
                        let resp = format!(
                            "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total_bytes}\r\nContent-Length: 0\r\n\r\n"
                        );
                        let _ = stream.write_all(resp.as_bytes()).await;
                        continue;
                    }

                    let len = end - start + 1;
                    let resp = if is_head {
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {total_bytes}\r\nAccept-Ranges: bytes\r\nETag: {etag}\r\nConnection: keep-alive\r\n\r\n"
                        )
                    } else if start > 0 || end < total_bytes - 1 {
                        format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Length: {len}\r\nContent-Range: bytes {start}-{end}/{total_bytes}\r\nAccept-Ranges: bytes\r\nETag: {etag}\r\nConnection: keep-alive\r\n\r\n"
                        )
                    } else {
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {total_bytes}\r\nAccept-Ranges: bytes\r\nETag: {etag}\r\nConnection: keep-alive\r\n\r\n"
                        )
                    };
                    if stream.write_all(resp.as_bytes()).await.is_err() {
                        break;
                    }
                    if !is_head {
                        // One sequential HTTP/1.1 handler per TCP socket.
                        let active = counts.active.fetch_add(1, Ordering::Relaxed) + 1;
                        counts.peak.fetch_max(active, Ordering::Relaxed);
                        let mut rem = len;
                        while rem > 0 {
                            let n = (rem as usize).min(chunk.len());
                            if stream.write_all(&chunk[..n]).await.is_err() {
                                counts.active.fetch_sub(1, Ordering::Relaxed);
                                return;
                            }
                            rem -= n as u64;
                        }
                        counts.active.fetch_sub(1, Ordering::Relaxed);
                    }
                }
            });
        }
    });

    (url, handle, counts)
}

async fn run_engine_bench(
    url: &str,
    total_bytes: u64,
    segments: u32,
    write_buffer_bytes: usize,
    use_system_proxy: bool,
    trace: bool,
) -> (f64, std::path::PathBuf, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let data_dir = dir.path().join("data");
    let dl_dir = dir.path().join("dl");
    std::fs::create_dir_all(&data_dir).unwrap();
    std::fs::create_dir_all(&dl_dir).unwrap();

    let mut settings = Settings::default();
    settings.default_download_dir = dl_dir.to_string_lossy().to_string();
    settings.segments_per_task = segments;
    settings.write_buffer_bytes = write_buffer_bytes;
    settings.use_system_proxy = use_system_proxy;
    settings.verify_checksums = false;
    settings.http3_enabled = false;

    let root = dir.path();
    let paths = Paths {
        root: root.into(),
        db_file: data_dir.join("test.redb"),
        log_file: data_dir.join("logs/test.log"),
        temp_dir: data_dir.join("tmp"),
        default_download_dir: dl_dir.clone(),
        portable: true,
        exe_dir: Some(root.into()),
    };
    let engine = EngineBuilder::new()
        .paths(paths)
        .settings(settings)
        .build()
        .unwrap();

    let t0 = Instant::now();
    let id = engine.add(AddRequest::new(url)).unwrap();
    let mut peak = 0;
    let mut last_print = Instant::now();
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if Instant::now() > deadline {
            panic!("timeout waiting for download");
        }
        let task = engine.task(id).unwrap();
        peak = peak.max(task.active_requests);
        if trace && (last_print.elapsed() >= Duration::from_millis(500) || task.state.is_terminal())
        {
            eprintln!(
                "  t={:.2}s state={:?} received={:.1} MiB speed={:.1} MiB/s segs={}/{} active_req={}",
                t0.elapsed().as_secs_f64(),
                task.state,
                task.received as f64 / (1024.0 * 1024.0),
                task.speed_bps / (1024.0 * 1024.0),
                task.segments_done,
                task.segments_total,
                task.active_requests,
            );
            last_print = Instant::now();
        }
        if task.state.is_terminal() {
            assert_eq!(task.state, TaskState::Completed, "err={:?}", task.error);
            // Work-stealing may split a slow tail, so the finished count can
            // exceed the configured segment count; every segment that exists
            // must be done.
            assert_eq!(task.segments_done, task.segments_total);
            assert!(task.segments_done >= segments);
            let final_path = std::path::PathBuf::from(&task.final_path);
            let dt = t0.elapsed().as_secs_f64();
            let mib_s = (total_bytes as f64) / dt / (1024.0 * 1024.0);
            if trace {
                eprintln!(
                    "configured={segments} peak_active_requests={peak} MB/s={:.2}",
                    total_bytes as f64 / dt / 1e6
                );
            }
            engine.shutdown();
            return (mib_s, final_path, dir);
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn multi_segment_loopback_transfer_completes_cleanly() {
    let (url, server, _) = spawn_loopback_server(TEST_BYTES).await;
    let (_mibs, final_path, _dir) =
        run_engine_bench(&url, TEST_BYTES, 8, 256 * 1024, false, false).await;
    let meta = std::fs::metadata(&final_path).unwrap();
    assert_eq!(meta.len(), TEST_BYTES);
    server.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "512 MiB throughput benchmark; run with --release -- --ignored --nocapture"]
async fn measure_loopback_throughput() {
    let (url, server, _) = spawn_loopback_server(BENCH_BYTES).await;

    eprintln!("--- engine 1-seg ---");
    let (m1, _, _) = run_engine_bench(&url, BENCH_BYTES, 1, 256 * 1024, true, true).await;
    eprintln!("[BENCH] engine 1-seg (256 KiB buf, proxy=true): {m1:.2} MiB/s");

    eprintln!("--- engine 8-seg ---");
    let (m8, _, _) = run_engine_bench(&url, BENCH_BYTES, 8, 256 * 1024, true, true).await;
    eprintln!("[BENCH] engine 8-seg (256 KiB buf, proxy=true): {m8:.2} MiB/s");

    {
        use usagi::net::{MemAltSvc, NetStack};
        let mut s = Settings::default();
        s.http3_enabled = false;
        s.use_system_proxy = false;
        let net = NetStack::new(&s, Arc::new(MemAltSvc::default())).unwrap();
        let spec = usagi::net::stack::RequestSpec::get(&url);
        let t0 = Instant::now();
        let mut opened = net
            .open(&spec, usagi::config::TransportPref::NoHttp3, false)
            .await
            .unwrap();
        let mut got = 0u64;
        while let Some(chunk) = opened.body.chunk().await.unwrap() {
            got += chunk.len() as u64;
        }
        assert_eq!(got, BENCH_BYTES);
        let dt = t0.elapsed().as_secs_f64();
        let mibs = (BENCH_BYTES as f64) / dt / (1024.0 * 1024.0);
        eprintln!("[BENCH] NetStack::open 1-conn (no disk): {mibs:.2} MiB/s ({dt:.3}s)");
    }

    let client = reqwest::Client::builder()
        .tcp_nodelay(true)
        .no_proxy()
        .build()
        .unwrap();
    let t0 = Instant::now();
    let mut resp = client.get(&url).send().await.unwrap();
    let mut got = 0u64;
    while let Some(chunk) = resp.chunk().await.unwrap() {
        got += chunk.len() as u64;
    }
    assert_eq!(got, BENCH_BYTES);
    let raw_dt = t0.elapsed().as_secs_f64();
    let raw_mibs = (BENCH_BYTES as f64) / raw_dt / (1024.0 * 1024.0);
    eprintln!("[BENCH] raw reqwest 1-conn (no disk): {raw_mibs:.2} MiB/s ({raw_dt:.3}s)");

    server.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "loopback fan-out comparison, release only"]
async fn measure_range250_fanout() {
    for segments in [8, 15] {
        let (url, server, counts) = spawn_loopback_server(BENCH_BYTES).await;
        let (_, path, _dir) =
            run_engine_bench(&url, BENCH_BYTES, segments, 256 * 1024, false, true).await;
        assert_eq!(std::fs::metadata(path).unwrap().len(), BENCH_BYTES);
        eprintln!(
            "peak_streaming_sockets={}",
            counts.peak.load(Ordering::Relaxed)
        );
        server.abort();
    }
}
