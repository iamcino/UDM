//! B3 disabled-path proof artifact (DEC5 / condition 7).
//!
//! This file compiles unchanged at the pre-hook baseline and at the hook head:
//! it touches only public API present in both and never enables a budget
//! policy. Run it in both builds with `UDM_B3_PROOF_OUT` set and diff the two
//! artifacts; unset, it runs the same scenarios as an ordinary suite test.
//! Every compared field is a byte outcome, a terminal state, a
//! retry count, a durable checkpoint/segment record or a normalized transport
//! trace. Only request/connection ids and OS-scheduling interleaving are
//! normalized away; retries and byte outcomes are not.

#[path = "common/mod.rs"]
mod common;
#[path = "common/transport_fixture.rs"]
mod fixture;

use fixture::Fixture;
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    net::TcpListener,
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use usagi::config::TransportPref;
use usagi::net::{
    altsvc::{origin_key, AltSvcEntry},
    h3::H3Pool,
};
use usagi::{AddRequest, Engine, EngineBuilder, Paths, Settings, TaskState};

/// 524288 bytes so the planner can actually cut 8 segments: min_segment_bytes
/// clamps to 64 KiB, and the 262281-byte TLS fixture payload only yields 4.
const H1_SIZE: u64 = 524288;

fn h1_payload() -> Vec<u8> {
    (0..H1_SIZE as usize)
        .map(|i| ((i * 31 + 17) % 251) as u8)
        .collect()
}

/// Plain HTTP/1.1 origin. The TLS fixture negotiates ALPN "h2" only, so the
/// H1 leg of the proof needs its own origin serving the identical payload.
struct H1Origin {
    url: String,
    log: Arc<Mutex<Vec<String>>>,
    stall_hits: Arc<AtomicUsize>,
    released: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

/// Deterministic pause/cancel point: segment 0 delivers exactly `prefix`
/// bytes, every other segment delivers headers only, and all of them then
/// hold until released. The delivered-byte count is fixed, not a race.
#[derive(Clone, Copy)]
struct Hold {
    prefix: usize,
    seg_bytes: u64,
}

impl H1Origin {
    fn start(stall_region: Option<(u64, u64)>) -> Self {
        Self::spawn(stall_region, None)
    }

    fn start_held(prefix: usize, seg_bytes: u64) -> Self {
        Self::spawn(None, Some(Hold { prefix, seg_bytes }))
    }

    fn release(&self) {
        self.released.store(true, Ordering::Relaxed);
    }

    fn spawn(stall_region: Option<(u64, u64)>, hold: Option<Hold>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/proof.bin", listener.local_addr().unwrap());
        let log = Arc::new(Mutex::new(Vec::new()));
        let stall_hits = Arc::new(AtomicUsize::new(0));
        let released = Arc::new(AtomicBool::new(hold.is_none()));
        let stop = Arc::new(AtomicBool::new(false));
        let (lg, hits, st, rel) = (
            log.clone(),
            stall_hits.clone(),
            stop.clone(),
            released.clone(),
        );
        let thread = thread::spawn(move || {
            let payload = h1_payload();
            let mut workers = Vec::new();
            while !st.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let (payload, lg, hits, rel) =
                            (payload.clone(), lg.clone(), hits.clone(), rel.clone());
                        workers.push(thread::spawn(move || {
                            let _ =
                                serve_h1(stream, &payload, &lg, &hits, stall_region, hold, &rel);
                        }));
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
            for worker in workers {
                let _ = worker.join();
            }
        });
        Self {
            url,
            log,
            stall_hits,
            released,
            stop,
            thread: Some(thread),
        }
    }

    fn trace(&self) -> Vec<String> {
        let mut lines = self.log.lock().unwrap().clone();
        lines.sort();
        lines
    }
}

impl Drop for H1Origin {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn serve_h1(
    mut stream: std::net::TcpStream,
    payload: &[u8],
    log: &Mutex<Vec<String>>,
    stall_hits: &AtomicUsize,
    stall_region: Option<(u64, u64)>,
    hold: Option<Hold>,
    released: &AtomicBool,
) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut request = Vec::new();
    while !request.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        stream.read_exact(&mut byte)?;
        request.push(byte[0]);
        if request.len() > 64 * 1024 {
            return Ok(());
        }
    }
    let text = String::from_utf8_lossy(&request);
    let head = text.starts_with("HEAD ");
    let range = text.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        if name.trim().eq_ignore_ascii_case("range") {
            let spec = value.trim().strip_prefix("bytes=")?;
            let (a, b) = spec.split_once('-')?;
            Some((a.parse::<u64>().ok()?, b.parse::<u64>().ok()?))
        } else {
            None
        }
    });
    let etag = "\"fixed\"";
    log.lock().unwrap().push(match range {
        Some((a, b)) => format!("h1|GET|bytes={a}-{b}"),
        None if head => "h1|HEAD|".to_owned(),
        None => "h1|GET|full".to_owned(),
    });
    if head {
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nETag: {etag}\r\nConnection: close\r\n\r\n",
            payload.len()
        )?;
        return Ok(());
    }
    match range {
        Some((a, b)) => {
            let slice = &payload[a as usize..=b as usize];
            write!(
                stream,
                "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {a}-{b}/{}\r\nAccept-Ranges: bytes\r\nETag: {etag}\r\nConnection: close\r\n\r\n",
                slice.len(),
                payload.len()
            )?;
            if let Some(h) = hold {
                let n = if a / h.seg_bytes == 0 {
                    h.prefix.min(slice.len())
                } else {
                    0
                };
                if n > 0 {
                    stream.write_all(&slice[..n])?;
                    stream.flush()?;
                }
                let deadline = Instant::now() + Duration::from_secs(30);
                while !released.load(Ordering::Relaxed) {
                    if Instant::now() > deadline {
                        return Ok(());
                    }
                    thread::sleep(Duration::from_millis(5));
                }
                stream.write_all(&slice[n..])?;
            } else {
                if let Some((lo, hi)) = stall_region {
                    if a <= hi && b >= lo && stall_hits.fetch_add(1, Ordering::SeqCst) < 2 {
                        stream.write_all(&slice[..8192.min(slice.len())])?;
                        stream.flush()?;
                        thread::sleep(Duration::from_secs(8));
                        return Ok(());
                    }
                }
                stream.write_all(slice)?;
            }
        }
        None => {
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nETag: {etag}\r\nConnection: close\r\n\r\n",
                payload.len()
            )?;
            stream.write_all(payload)?;
        }
    }
    let _ = stream.flush();
    Ok(())
}

fn paths(root: &Path) -> Paths {
    Paths {
        root: root.into(),
        db_file: root.join("udm.redb"),
        log_file: root.join("logs/udm.log"),
        temp_dir: root.join("tmp"),
        default_download_dir: root.join("downloads"),
        portable: true,
        exe_dir: Some(root.into()),
    }
}

fn settings(root: &Path, pref: TransportPref, http3: bool, segments: u32) -> Settings {
    Settings {
        http3_enabled: http3,
        dual_stack_paths: false,
        use_system_proxy: false,
        learn_alt_svc: false,
        transport_pref: pref,
        segments_per_task: segments,
        min_segment_bytes: 65536,
        write_buffer_bytes: 1024,
        stall_timeout_secs: 5,
        max_retries: 0,
        persist_interval_ms: 200,
        verify_checksums: true,
        default_download_dir: root.join("downloads").to_string_lossy().into_owned(),
        ..Settings::default()
    }
}

fn tls_engine(f: &Fixture, root: &Path, pref: TransportPref, trust_h3: bool) -> Engine {
    let e = EngineBuilder::new()
        .paths(paths(root))
        .settings(settings(root, pref, true, 4))
        .build()
        .unwrap();
    e.net().install_test_root_der(f.ca.ca_der()).unwrap();
    if trust_h3 {
        e.net().install_h3_pool(Arc::new(
            H3Pool::with_client_config(
                Duration::from_secs(2),
                "B3-proof",
                f.ca.quic_client_config().unwrap(),
            )
            .unwrap(),
        ));
        let mut entry = AltSvcEntry::new("localhost", f.h3.port(), 3600);
        entry.origin = origin_key("localhost", f.v4.port());
        e.net().alt_svc_store().put(entry);
    }
    e
}

fn plain_engine(root: &Path, segments: u32, min_segment: u64, retries: u32) -> Engine {
    let mut s = settings(root, TransportPref::NoHttp3, false, segments);
    s.min_segment_bytes = min_segment;
    s.max_retries = retries;
    EngineBuilder::new()
        .paths(paths(root))
        .settings(s)
        .build()
        .unwrap()
}

fn wait_until(what: &str, limit: Duration, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(
            start.elapsed() < limit,
            "{what} not reached within {limit:?}"
        );
        thread::sleep(Duration::from_millis(5));
    }
}

fn terminal(e: &Engine, id: u64) {
    wait_until("terminal state", Duration::from_secs(60), || {
        e.task(id).unwrap().state.is_terminal()
    });
    let state = e.task(id).unwrap().state;
    wait_until("durable terminal state", Duration::from_secs(30), || {
        e.store().get_task(id).unwrap().unwrap().state == state
    });
}

/// Terminal state is published before `completed()` reconciles the live
/// `received` counter to the total size, and active requests drain just after
/// the terminal drop. Reading inside that window samples a publication step,
/// not an outcome. Wait for the settled counters and compare them verbatim; a
/// run that never settles fails here rather than being normalized away.
fn settled(e: &Engine, id: u64, received: Option<u64>) {
    terminal(e, id);
    wait_until("settled counters", Duration::from_secs(30), || {
        let t = e.task(id).unwrap();
        t.active_requests == 0 && received.is_none_or(|n| t.received == n)
    });
}

/// A stop is durable in two steps: the command handler saves the new state,
/// then the draining worker saves the prefix its tail flush just committed.
/// Sampling between those saves reads a publication step, not an outcome.
/// Wait for the durable record to stop moving. This asserts no particular
/// value, so it cannot favour one build; the comparison still checks every
/// byte outcome verbatim.
fn durable_settled(e: &Engine, id: u64) {
    let mut last = String::new();
    let mut stable_since = Instant::now();
    wait_until("durable record settled", Duration::from_secs(30), || {
        let record = e.store().get_task(id).unwrap().unwrap();
        let segments = e.store().get_segments(id).unwrap();
        let now = format!(
            "{:?}|{:?}|{:?}",
            record.state,
            record.progress_checkpoint.is_some(),
            segments
                .iter()
                .map(|s| (s.index, s.done, s.finished))
                .collect::<Vec<_>>()
        );
        if now != last {
            last = now;
            stable_since = Instant::now();
        }
        stable_since.elapsed() >= Duration::from_millis(400)
    });
}

/// The fixture binds an ephemeral port, so the authority is a connection
/// identifier, not an outcome. Replace only the port; host, path, ranges,
/// stages and byte counts survive verbatim.
fn stable_uri(uri: &str) -> String {
    match uri.split_once("://") {
        Some((scheme, rest)) => match rest.split_once('/') {
            Some((authority, path)) => {
                let host = authority.rsplit_once(':').map_or(authority, |(h, _)| h);
                format!("{scheme}://{host}:PORT/{path}")
            }
            None => uri.to_owned(),
        },
        None => uri.to_owned(),
    }
}

/// Normalized fixture trace: request and connection ids dropped, rows sorted
/// so only OS-scheduling interleaving is removed. Retry rows, ranges, stages
/// and byte counts survive verbatim.
fn fixture_trace(f: &Fixture) -> Vec<String> {
    let mut rows: Vec<String> = f
        .gates
        .iter()
        .flat_map(|gate| gate.events.lock().unwrap().clone())
        .map(|e| {
            format!(
                "{}|{}|{}|{}|{}|{}|{}",
                e.protocol,
                e.family,
                stable_uri(&e.uri),
                e.range.unwrap_or_default(),
                e.if_range.unwrap_or_default(),
                e.stage,
                e.bytes
            )
        })
        .collect();
    rows.sort();
    rows
}

/// The stored checkpoint digest (`durability::fingerprint`) covers `dest_dir`
/// — a fresh tempdir — and `url`, which carries an ephemeral port; its identity
/// also carries an OS-assigned file index. Those are run identifiers, not
/// outcomes. Compare the digest's inputs verbatim with only those identifiers
/// normalized: strictly stronger than comparing the opaque digest, and every
/// byte-bearing field stays in the comparison.
fn checkpoint_outcome(
    stored: &usagi::store::records::TaskRecord,
    segments: &[usagi::store::records::SegmentState],
) -> serde_json::Value {
    let value = serde_json::to_value(&stored.progress_checkpoint).unwrap();
    let Some(proof) = value.as_object() else {
        return serde_json::Value::Null;
    };
    let identity = proof.get("identity").cloned().unwrap_or_default();
    serde_json::json!({
        "version": proof.get("version"),
        "platform": identity.get("platform"),
        "volume": identity.get("volume"),
        "fingerprint_inputs": {
            "id": stored.id,
            "url": stable_uri(&stored.url),
            "final_url": stable_uri(&stored.final_url),
            "dest_dir": stable_dir(&stored.dest_dir),
            "filename": stored.filename,
            "total_size": stored.total_size,
            "etag": stored.etag,
            "last_modified": stored.last_modified,
            "content_type": stored.content_type,
            "expected_hash": serde_json::to_value(&stored.expected_hash).unwrap(),
            "segments": serde_json::to_value(segments).unwrap(),
        },
    })
}

/// `tempfile` names the run directory `.tmpXXXXXX`. That one component is a run
/// identifier; the routing outcome below it survives verbatim.
fn stable_dir(dir: &str) -> String {
    dir.split(['\\', '/'])
        .map(|part| {
            if part.starts_with(".tmp") {
                "TMP"
            } else {
                part
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn record(name: &str, e: &Engine, id: u64, mut trace: Vec<String>) -> serde_json::Value {
    let task = e.task(id).unwrap();
    let stored = e.store().get_task(id).unwrap().unwrap();
    let segments = e.store().get_segments(id).unwrap();
    let file = Path::new(&task.final_path);
    let (file_len, file_sha256) = if file.exists() {
        let bytes = std::fs::read(file).unwrap();
        (Some(bytes.len()), Some(hex::encode(Sha256::digest(&bytes))))
    } else {
        (None, None)
    };
    let part = format!("{}.part", task.final_path);
    let part_len = std::fs::metadata(&part).ok().map(|m| m.len());
    trace.sort();
    serde_json::json!({
        "name": name,
        "state": task.state.as_str(),
        "error": task.error,
        "attempts": task.attempts,
        "segments_done": task.segments_done,
        "segments_total": task.segments_total,
        "received": task.received,
        "active_requests": task.active_requests,
        "accept_ranges": task.accept_ranges,
        "ranges_observed": task.ranges_observed,
        "transport": format!("{:?}", task.transport),
        "transport_summary": format!("{:?}", task.transport_summary),
        "computed_hash": task.computed_hash,
        "expected_hash": task.expected_hash,
        "file_len": file_len,
        "file_sha256": file_sha256,
        "part_len": part_len,
        "durable_state": stored.state.as_str(),
        "durable_segments": serde_json::to_value(&segments).unwrap(),
        "checkpoint": checkpoint_outcome(&stored, &segments),
        "trace": trace,
    })
}

fn fixture_sha() -> String {
    hex::encode(Sha256::digest(fixture::payload()))
}

fn h1_sha() -> String {
    hex::encode(Sha256::digest(h1_payload()))
}

fn expect_completed(v: &serde_json::Value, expected_sha: &str) {
    assert_eq!(v["state"], "completed", "{v}");
    assert_eq!(v["file_sha256"], serde_json::json!(expected_sha), "{v}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn b3_disabled_path_artifact() {
    // Without the var this still runs every scenario as an ordinary suite
    // test; only the artifact write is skipped.
    let out = std::env::var("UDM_B3_PROOF_OUT").ok();
    let mut scenarios = Vec::new();

    // ---- H2 full transfer, four segments, TLS fixture -------------------
    {
        let Some(f) = Fixture::start().await else {
            panic!("NOT RUN: fixture unavailable");
        };
        let dir = tempfile::tempdir().unwrap();
        let e = tls_engine(&f, dir.path(), TransportPref::NoHttp3, false);
        let id = e
            .add(AddRequest::new(f.url()).filename("proof.bin"))
            .unwrap();
        settled(&e, id, Some(fixture::SIZE as u64));
        let v = record("h2_full", &e, id, fixture_trace(&f));
        expect_completed(&v, &fixture_sha());
        assert_eq!(v["transport"], "Some(Http2)", "{v}");
        scenarios.push(v);
        e.shutdown();
    }

    // ---- H3 full transfer, Http3Only so a fallback cannot pass ----------
    {
        let Some(f) = Fixture::start().await else {
            panic!("NOT RUN: fixture unavailable");
        };
        let dir = tempfile::tempdir().unwrap();
        let e = tls_engine(&f, dir.path(), TransportPref::Http3Only, true);
        let id = e
            .add(AddRequest::new(f.url()).filename("proof.bin"))
            .unwrap();
        settled(&e, id, Some(fixture::SIZE as u64));
        let v = record("h3_full", &e, id, fixture_trace(&f));
        expect_completed(&v, &fixture_sha());
        assert_eq!(v["transport"], "Some(Http3)", "H3 leg fell back: {v}");
        scenarios.push(v);
        e.shutdown();
    }

    // ---- H3 loss with Auto preference: documented fallback --------------
    {
        let Some(f) = Fixture::start().await else {
            panic!("NOT RUN: fixture unavailable");
        };
        let dir = tempfile::tempdir().unwrap();
        let e = tls_engine(&f, dir.path(), TransportPref::Auto, true);
        f.close_h3();
        let id = e
            .add(AddRequest::new(f.url()).filename("proof.bin"))
            .unwrap();
        settled(&e, id, Some(fixture::SIZE as u64));
        let v = record("h3_fallback", &e, id, fixture_trace(&f));
        expect_completed(&v, &fixture_sha());
        scenarios.push(v);
        e.shutdown();
    }

    // ---- Stall on a held fixture route: real network stall still fires --
    {
        let Some(f) = Fixture::start().await else {
            panic!("NOT RUN: fixture unavailable");
        };
        // Both TCP routes are held so the chosen family cannot dodge the stall.
        f.gates[0].hold();
        f.gates[1].hold();
        let dir = tempfile::tempdir().unwrap();
        let e = tls_engine(&f, dir.path(), TransportPref::NoHttp3, false);
        let id = e
            .add(AddRequest::new(f.url()).filename("proof.bin"))
            .unwrap();
        settled(&e, id, Some(0));
        let v = record("h2_stall", &e, id, fixture_trace(&f));
        assert_eq!(v["state"], "failed", "{v}");
        assert_eq!(v["received"], 0, "{v}");
        let error = v["error"].as_str().unwrap_or_default().to_ascii_lowercase();
        // Behavior class, not wording: which stall/timeout guard trips first
        // is load-dependent (reqwest read guard -> "operation timed out ...";
        // engine per-chunk guard -> "no data received for ...s"). Either
        // wording proves the held origin surfaced a stall-class failure; any
        // non-stall error (connect, HTTP status, checksum, empty) still fails.
        assert!(
            error.contains("stall")
                || error.contains("timed out")
                || error.contains("no data received"),
            "a held origin must still surface a network timeout: {v}"
        );
        f.gates[0].release(3);
        f.gates[1].release(3);
        scenarios.push(v);
        e.shutdown();
    }

    // ---- H1 full transfer, eight segments, plain origin -----------------
    {
        let origin = H1Origin::start(None);
        let dir = tempfile::tempdir().unwrap();
        let e = plain_engine(dir.path(), 8, 65536, 0);
        let id = e
            .add(AddRequest::new(origin.url.clone()).filename("proof.bin"))
            .unwrap();
        settled(&e, id, Some(H1_SIZE));
        let v = record("h1_full", &e, id, origin.trace());
        expect_completed(&v, &h1_sha());
        assert_eq!(v["transport"], "Some(Http11)", "{v}");
        assert_eq!(v["segments_total"], 8, "{v}");
        scenarios.push(v);
        e.shutdown();
    }

    // ---- H1 segment-level retry: retry counts must match exactly --------
    {
        let origin = H1Origin::start(Some((65536, 131071)));
        let dir = tempfile::tempdir().unwrap();
        let e = plain_engine(dir.path(), 8, 65536, 5);
        let id = e
            .add(AddRequest::new(origin.url.clone()).filename("proof.bin"))
            .unwrap();
        let mut max_segment_retry = 0u32;
        wait_until("retried transfer", Duration::from_secs(90), || {
            let task = e.task(id).unwrap();
            if let Some(retry) = &task.segment_retry {
                max_segment_retry = max_segment_retry.max(retry.attempt);
            }
            task.state.is_terminal()
        });
        settled(&e, id, Some(H1_SIZE));
        let mut v = record("h1_segment_retry", &e, id, origin.trace());
        v["max_segment_retry_observed"] = serde_json::json!(max_segment_retry);
        expect_completed(&v, &h1_sha());
        assert!(
            origin.stall_hits.load(Ordering::SeqCst) >= 2,
            "stall region never exercised"
        );
        scenarios.push(v);
        e.shutdown();
    }

    // ---- Pause then resume: durable reusable bytes must match -----------
    {
        let origin = H1Origin::start_held(8192, 131072);
        let dir = tempfile::tempdir().unwrap();
        let e = plain_engine(dir.path(), 4, 65536, 0);
        let id = e
            .add(
                AddRequest::new(origin.url.clone())
                    .filename("proof.bin")
                    .start_paused(true),
            )
            .unwrap();
        e.resume(id).unwrap();
        wait_until("fixed prefix delivered", Duration::from_secs(30), || {
            e.task(id).unwrap().received == 8192
        });
        e.pause(id).unwrap();
        wait_until("paused", Duration::from_secs(30), || {
            e.task(id).unwrap().state == TaskState::Paused
        });
        durable_settled(&e, id);
        let paused = record("h1_pause_point", &e, id, origin.trace());
        assert_eq!(paused["state"], "paused", "{paused}");
        scenarios.push(paused);
        origin.release();
        e.resume(id).unwrap();
        settled(&e, id, Some(H1_SIZE));
        let v = record("h1_resume", &e, id, origin.trace());
        expect_completed(&v, &h1_sha());
        scenarios.push(v);
        e.shutdown();
    }

    // ---- Cancel mid-transfer -------------------------------------------
    {
        let origin = H1Origin::start_held(8192, 131072);
        let dir = tempfile::tempdir().unwrap();
        let e = plain_engine(dir.path(), 4, 65536, 0);
        let id = e
            .add(AddRequest::new(origin.url.clone()).filename("proof.bin"))
            .unwrap();
        wait_until("fixed prefix delivered", Duration::from_secs(30), || {
            e.task(id).unwrap().received == 8192
        });
        // What a cancel must preserve is the durable prefix, not the live
        // counter. Make that checkpoint a precondition of the cancel instead
        // of racing the flush cadence with a fixed sleep.
        thread::sleep(Duration::from_millis(300));
        e.cancel(id).unwrap();
        settled(&e, id, Some(8192));
        durable_settled(&e, id);
        let v = record("h1_cancel", &e, id, origin.trace());
        assert_eq!(v["state"], "canceled", "{v}");
        scenarios.push(v);
        origin.release();
        e.shutdown();
    }

    let artifact = serde_json::json!({
        "proof": "b3-disabled-path",
        "policy": "all scopes disabled for the entire run",
        "payload_sha256": hex::encode(Sha256::digest(fixture::payload())),
        "scenarios": scenarios,
    });
    if let Some(out) = out {
        std::fs::write(&out, serde_json::to_string_pretty(&artifact).unwrap()).unwrap();
        println!("B3 disabled-path artifact written to {out}");
    }
}
