//! Characterization of today's admission behaviour, written before B1 changes
//! it. Every assertion here is a fact about the CURRENT engine, not a B1
//! requirement: global cap only, FIFO by insertion, no preemption. B1 must keep
//! all of these true for tasks that belong to no queue.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use usagi::config::TransportPref;
use usagi::{AddRequest, Engine, EngineBuilder, Paths, Settings, TaskState};

const SIZE: usize = 65_536;

fn payload() -> Vec<u8> {
    (0..SIZE).map(|i| ((i * 31 + 17) % 251) as u8).collect()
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

/// One gate per URL path, so a test can hold a specific task's body open and
/// release it independently of its siblings.
struct GatedOrigin {
    url: String,
    gates: Vec<Arc<AtomicBool>>,
    gets: Vec<Arc<AtomicUsize>>,
    stop: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl GatedOrigin {
    fn start(lanes: usize) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let gates: Vec<_> = (0..lanes)
            .map(|_| Arc::new(AtomicBool::new(false)))
            .collect();
        let gets: Vec<_> = (0..lanes).map(|_| Arc::new(AtomicUsize::new(0))).collect();
        let stop = Arc::new(AtomicBool::new(false));
        let (g, c, s) = (gates.clone(), gets.clone(), stop.clone());
        let worker = std::thread::spawn(move || loop {
            if s.load(Ordering::SeqCst) {
                return;
            }
            match listener.accept() {
                Ok((stream, _)) => {
                    let (g, c, s) = (g.clone(), c.clone(), s.clone());
                    std::thread::spawn(move || {
                        let _ = serve(stream, &g, &c, &s);
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(2));
                }
                // A transient accept error (e.g. WSAECONNRESET from a pending
                // connection reset under load) must not kill the origin.
                Err(_) => {
                    std::thread::sleep(Duration::from_millis(2));
                }
            }
        });
        Self {
            url: format!("http://127.0.0.1:{port}"),
            gates,
            gets,
            stop,
            worker: Some(worker),
        }
    }

    fn lane_url(&self, lane: usize) -> String {
        format!("{}/{lane}", self.url)
    }

    fn release(&self, lane: usize) {
        self.gates[lane].store(true, Ordering::SeqCst);
    }

    fn release_all(&self) {
        for g in &self.gates {
            g.store(true, Ordering::SeqCst);
        }
    }

    fn gets(&self, lane: usize) -> usize {
        self.gets[lane].load(Ordering::SeqCst)
    }
}

impl Drop for GatedOrigin {
    fn drop(&mut self) {
        self.release_all();
        self.stop.store(true, Ordering::SeqCst);
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

fn serve(
    mut stream: TcpStream,
    gates: &[Arc<AtomicBool>],
    gets: &[Arc<AtomicUsize>],
    stop: &AtomicBool,
) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(120)))?;
    stream.set_nodelay(true).ok();
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        if stream.read(&mut byte)? == 0 {
            return Ok(());
        }
        buf.push(byte[0]);
        if buf.ends_with(b"\r\n\r\n") || buf.len() > 65_536 {
            break;
        }
    }
    let text = String::from_utf8_lossy(&buf).to_string();
    let head = text.lines().next().unwrap_or_default().to_string();
    let mut parts = head.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let target = parts.next().unwrap_or("/").to_string();
    let lane: usize = target
        .trim_start_matches('/')
        .split('/')
        .next()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let head_only = method.eq_ignore_ascii_case("HEAD");

    let range = text
        .lines()
        .find(|l| l.to_ascii_lowercase().starts_with("range:"))
        .and_then(|l| l.split_once('='))
        .map(|(_, v)| v.trim().to_string());
    let (lo, hi) = match range {
        Some(r) => {
            let (a, b) = r.split_once('-').unwrap_or(("0", ""));
            let lo: usize = a.trim().parse().unwrap_or(0);
            let hi: usize = b.trim().parse().unwrap_or(SIZE - 1);
            (lo, hi.min(SIZE - 1))
        }
        None => (0, SIZE - 1),
    };
    let body = &payload()[lo..=hi];
    // A tiny range is the transport's byte-0 probe, not a transfer lane; it must
    // never be gated or the task would sit in Probing instead of Downloading.
    let gated = !head_only && body.len() > 4096 && lane < gates.len();
    let status = if lo != 0 || hi != SIZE - 1 {
        "206 Partial Content"
    } else {
        "200 OK"
    };
    let mut headers = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nETag: \"b1\"\r\nConnection: close\r\n",
        body.len()
    );
    if status.starts_with("206") {
        headers.push_str(&format!("Content-Range: bytes {lo}-{hi}/{SIZE}\r\n"));
    }
    headers.push_str("\r\n");
    stream.write_all(headers.as_bytes())?;
    if head_only {
        return Ok(());
    }
    if gated {
        gets[lane].fetch_add(1, Ordering::SeqCst);
        let deadline = Instant::now() + Duration::from_secs(300);
        while !gates[lane].load(Ordering::SeqCst) && !stop.load(Ordering::SeqCst) {
            if Instant::now() > deadline {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    for slice in body.chunks(16 * 1024) {
        stream.write_all(slice)?;
    }
    stream.flush()
}

fn engine(root: &Path, cap: u32) -> Engine {
    let s = Settings {
        http3_enabled: false,
        dual_stack_paths: false,
        use_system_proxy: false,
        learn_alt_svc: false,
        transport_pref: TransportPref::NoHttp3,
        segments_per_task: 1,
        min_segment_bytes: 65_536,
        write_buffer_bytes: 16_384,
        // Gates hold bodies open on purpose; this is not a stall test.
        // Under parallel test load the wall-clock guards must outlast CPU
        // starvation, and a slower flush cadence keeps fsync pressure off
        // the supervisor. No assertion here depends on either value.
        stall_timeout_secs: 300,
        connect_timeout_secs: 120,
        // A transient connect reset on the gated origin (GET dies before
        // request delivery) must not terminally fail a task whose admission
        // is under characterization; segment retry keeps it running.
        max_retries: 2,
        persist_interval_ms: 1000,
        verify_checksums: false,
        max_concurrent_tasks: cap,
        default_download_dir: root.join("downloads").to_string_lossy().into_owned(),
        ..Settings::default()
    };
    EngineBuilder::new()
        .paths(paths(root))
        .settings(s)
        // Eight concurrent test engines each defaulting to one worker per
        // core oversubscribe the box; two workers per engine are plenty for
        // a single gated transfer.
        .worker_threads(2)
        .build()
        .unwrap()
}

async fn until<F: Fn() -> bool>(what: &str, f: F) {
    let deadline = Instant::now() + Duration::from_secs(120);
    while !f() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn settled(e: &Engine, ids: &[u64]) {
    until("all tasks terminal", || {
        ids.iter()
            .all(|id| e.task(*id).map(|t| t.state.is_terminal()).unwrap_or(false))
    })
    .await;
}

fn running(e: &Engine, ids: &[u64]) -> Vec<u64> {
    ids.iter()
        .copied()
        .filter(|id| {
            e.task(*id)
                .map(|t| {
                    matches!(
                        t.state,
                        TaskState::Probing | TaskState::Downloading | TaskState::Verifying
                    )
                })
                .unwrap_or(false)
        })
        .collect()
}

fn add_paused(e: &Engine, origin: &GatedOrigin, lane: usize) -> u64 {
    e.add(
        AddRequest::new(origin.lane_url(lane))
            .filename(format!("lane-{lane}.bin"))
            .segments(1)
            .start_paused(true),
    )
    .unwrap()
}

/// `resume` is not a queue append: `resume_task` calls `admit_queued` itself,
/// so the first resume claims a free slot on the spot even though three older
/// tasks are resumed afterwards. Only the tasks that were already Queued when
/// the slot freed are ordered FIFO.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_explicit_resume_pumps_admission_immediately_and_jumps_the_queue() {
    let origin = GatedOrigin::start(4);
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path(), 1);
    let ids: Vec<u64> = (0..4).map(|i| add_paused(&e, &origin, i)).collect();
    for id in ids.iter().rev() {
        e.resume(*id).unwrap();
    }
    let order = drain_one_at_a_time(&e, &origin, &ids).await;
    assert_eq!(
        order,
        vec![3, 0, 1, 2],
        "the first resume wins the slot, then the rest are oldest-add first"
    );
    settled(&e, &ids).await;
    e.shutdown();
}

/// With the immediate-pump effect removed, a freed slot goes to the oldest
/// INSERTION, not the oldest resume: `order` is newest-first and `admit_queued`
/// reverses it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_freed_slot_goes_to_the_oldest_queued_task_not_the_oldest_resume() {
    let origin = GatedOrigin::start(4);
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path(), 1);
    let ids: Vec<u64> = (0..4).map(|i| add_paused(&e, &origin, i)).collect();
    e.resume(ids[0]).unwrap();
    until("holder claims the only slot", || {
        running(&e, &ids) == vec![ids[0]]
    })
    .await;
    for id in ids[1..].iter().rev() {
        e.resume(*id).unwrap();
    }
    until("three waiters are Queued", || {
        ids[1..]
            .iter()
            .all(|id| e.task(*id).unwrap().state == TaskState::Queued)
    })
    .await;
    let order = drain_one_at_a_time(&e, &origin, &ids).await;
    assert_eq!(
        order,
        vec![0, 1, 2, 3],
        "waiters must be admitted oldest-add first"
    );
    settled(&e, &ids).await;
    e.shutdown();
}

/// Releases whichever lane currently holds the slot, one at a time, and
/// returns the order the lanes ran in.
async fn drain_one_at_a_time(e: &Engine, origin: &GatedOrigin, ids: &[u64]) -> Vec<usize> {
    let mut order = Vec::new();
    for _ in 0..ids.len() {
        until("some lane holds the only slot", || {
            running(e, ids).len() == 1
        })
        .await;
        let id = running(e, ids)[0];
        let lane = ids.iter().position(|x| *x == id).unwrap();
        order.push(lane);
        origin.release(lane);
        until(&format!("lane {lane} completes"), || {
            e.task(id).unwrap().state == TaskState::Completed
        })
        .await;
    }
    order
}

/// A cap raise admits waiting tasks with no resume call: `SetSettings` pumps
/// `admit_queued` itself.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn raising_the_cap_admits_queued_tasks_without_a_resume() {
    let origin = GatedOrigin::start(3);
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path(), 1);
    let ids: Vec<u64> = (0..3).map(|i| add_paused(&e, &origin, i)).collect();
    for id in &ids {
        e.resume(*id).unwrap();
    }
    until("one running, two queued", || {
        running(&e, &ids).len() == 1
            && ids
                .iter()
                .filter(|id| e.task(**id).unwrap().state == TaskState::Queued)
                .count()
                == 2
    })
    .await;
    let mut s = e.settings();
    s.max_concurrent_tasks = 3;
    e.update_settings(s).unwrap();
    until("cap raise admits the rest", || running(&e, &ids).len() == 3).await;
    origin.release_all();
    settled(&e, &ids).await;
    assert!(ids
        .iter()
        .all(|id| e.task(*id).unwrap().state == TaskState::Completed));
    e.shutdown();
}

/// Lowering the cap never preempts a running task. The cap is an admission
/// gate, not a scheduler quota.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn lowering_the_cap_does_not_preempt_running_tasks() {
    let origin = GatedOrigin::start(4);
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path(), 3);
    let ids: Vec<u64> = (0..4).map(|i| add_paused(&e, &origin, i)).collect();
    for id in &ids {
        e.resume(*id).unwrap();
    }
    until("three running", || running(&e, &ids).len() == 3).await;
    let mut s = e.settings();
    s.max_concurrent_tasks = 1;
    e.update_settings(s).unwrap();
    until("cap setting applied", || {
        e.settings().max_concurrent_tasks == 1
    })
    .await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(running(&e, &ids).len(), 3, "a cap drop must not preempt");
    assert_eq!(e.task(ids[3]).unwrap().state, TaskState::Queued);
    origin.release_all();
    settled(&e, &ids).await;
    e.shutdown();
}

/// Pausing a running task releases its slot, and the next queued task is
/// admitted by the supervisor tick without any explicit resume.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pausing_a_running_task_frees_its_slot_for_the_next_queued_task() {
    let origin = GatedOrigin::start(2);
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path(), 1);
    let first = add_paused(&e, &origin, 0);
    let second = add_paused(&e, &origin, 1);
    e.resume(first).unwrap();
    e.resume(second).unwrap();
    until("first holds the slot", || {
        running(&e, &[first, second]) == vec![first]
    })
    .await;
    until("second is queued behind the slot holder", || {
        e.task(second).unwrap().state == TaskState::Queued
    })
    .await;
    e.pause(first).unwrap();
    until("pause publishes Paused", || {
        e.task(first).unwrap().state == TaskState::Paused
    })
    .await;
    until("second is admitted into the freed slot", || {
        running(&e, &[first, second]) == vec![second]
    })
    .await;
    assert_eq!(
        e.task(first).unwrap().state,
        TaskState::Paused,
        "a user pause is not auto-resumed"
    );
    origin.release_all();
    until("second completes", || {
        e.task(second).unwrap().state == TaskState::Completed
    })
    .await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(e.task(first).unwrap().state, TaskState::Paused);
    e.shutdown();
}

/// `start_paused` is a durable veto: no tick, settings change or sibling
/// completion admits it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn start_paused_tasks_never_auto_admit() {
    let origin = GatedOrigin::start(2);
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path(), 3);
    let idle = add_paused(&e, &origin, 0);
    let active = add_paused(&e, &origin, 1);
    e.resume(active).unwrap();
    until("active running", || {
        running(&e, &[idle, active]) == vec![active]
    })
    .await;
    let mut s = e.settings();
    s.max_concurrent_tasks = 8;
    e.update_settings(s).unwrap();
    until("cap applied", || e.settings().max_concurrent_tasks == 8).await;
    origin.release_all();
    until("active completes", || {
        e.task(active).unwrap().state == TaskState::Completed
    })
    .await;
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(e.task(idle).unwrap().state, TaskState::Paused);
    assert_eq!(
        origin.gets(0),
        0,
        "a paused task must open no transfer lane"
    );
    e.shutdown();
}

/// Completed and Failed tasks hold no slot, so a full cap of terminal tasks
/// still admits new work.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn terminal_tasks_occupy_no_slot() {
    let origin = GatedOrigin::start(3);
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path(), 1);
    let done = add_paused(&e, &origin, 0);
    e.resume(done).unwrap();
    origin.release(0);
    until("first completes", || {
        e.task(done).unwrap().state == TaskState::Completed
    })
    .await;
    let canceled = add_paused(&e, &origin, 1);
    e.resume(canceled).unwrap();
    e.cancel(canceled).unwrap();
    until("second cancels", || {
        e.task(canceled).unwrap().state == TaskState::Canceled
    })
    .await;
    let next = add_paused(&e, &origin, 2);
    e.resume(next).unwrap();
    until("third admits despite two terminal siblings", || {
        running(&e, &[done, canceled, next]) == vec![next]
    })
    .await;
    origin.release_all();
    settled(&e, &[done, canceled, next]).await;
    e.shutdown();
}

/// The setting is clamped, not honoured verbatim: 0 becomes 1 and anything
/// above 32 becomes 32. A queue cap in B1 must compose with this clamp, never
/// rewrite it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_global_cap_is_clamped_to_one_through_thirty_two() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path(), 3);
    for (ask, want) in [(0u32, 1u32), (1, 1), (32, 32), (99, 32)] {
        let mut s = e.settings();
        s.max_concurrent_tasks = ask;
        e.update_settings(s).unwrap();
        until(&format!("cap {ask} applied"), || {
            e.settings().max_concurrent_tasks == want
        })
        .await;
        assert_eq!(e.settings().max_concurrent_tasks, want, "asked {ask}");
    }
    e.shutdown();
}
