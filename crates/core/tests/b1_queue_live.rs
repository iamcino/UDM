//! Live B1 queue admission. Ordinary tasks keep the characterized path until a
//! queue is created; after that the coordinator owns the pump.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use usagi::config::TransportPref;
use usagi::engine::admission::{Coordinator, Phase, Snapshot, TaskFacts};
use usagi::engine::managed::offline_add;
use usagi::engine::queue::{QueueTable, TaskId};
use usagi::store::managed::{SpeedPolicyRecord, StoredCap};
use usagi::store::{Store, TaskState};
use usagi::{AddRequest, Engine, EngineBuilder, Paths, Settings};

const SIZE: usize = 65_536;

fn payload() -> Vec<u8> {
    (0..SIZE).map(|i| ((i * 31 + 17) % 251) as u8).collect()
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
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

fn engine(root: &Path, cap: u32) -> Engine {
    let s = Settings {
        http3_enabled: false,
        dual_stack_paths: false,
        use_system_proxy: false,
        learn_alt_svc: false,
        transport_pref: TransportPref::NoHttp3,
        // Gates hold bodies open on purpose; this is not a stall test.
        // Under parallel test load the wall-clock guards must outlast CPU
        // starvation, and a slower flush cadence keeps fsync pressure off
        // the supervisor.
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
        // Parallel test engines each defaulting to one worker per core
        // oversubscribe the box; two workers per engine are plenty for a
        // single gated transfer.
        .worker_threads(2)
        .build()
        .unwrap()
}

struct Origin {
    url: String,
    gates: Vec<Arc<AtomicBool>>,
    gets: Vec<Arc<AtomicUsize>>,
    stop: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Origin {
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

    fn lane(&self, lane: usize) -> String {
        format!("{}/{lane}", self.url)
    }

    fn release_all(&self) {
        for gate in &self.gates {
            gate.store(true, Ordering::SeqCst);
        }
    }

    fn gets(&self, lane: usize) -> usize {
        self.gets[lane].load(Ordering::SeqCst)
    }
}

impl Drop for Origin {
    fn drop(&mut self) {
        self.release_all();
        self.stop.store(true, Ordering::SeqCst);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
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
    let text = String::from_utf8_lossy(&buf);
    let mut parts = text.lines().next().unwrap_or_default().split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let target = parts.next().unwrap_or("/").to_string();
    let lane: usize = target
        .trim_start_matches('/')
        .split('/')
        .next()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let range = text
        .lines()
        .find(|line| line.to_ascii_lowercase().starts_with("range:"))
        .and_then(|line| line.split_once('='))
        .map(|(_, value)| value.trim().to_string());
    let (lo, hi) = match range {
        Some(spec) => {
            let (a, b) = spec.split_once('-').unwrap_or(("0", ""));
            let lo: usize = a.trim().parse().unwrap_or(0);
            let hi: usize = b.trim().parse().unwrap_or(SIZE - 1);
            (lo, hi.min(SIZE - 1))
        }
        None => (0, SIZE - 1),
    };
    let body = &payload()[lo..=hi];
    let gated = !method.eq_ignore_ascii_case("HEAD") && body.len() > 4096 && lane < gates.len();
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
    if method.eq_ignore_ascii_case("HEAD") {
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

async fn until(what: &str, f: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(120);
    while !f() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn active(state: TaskState) -> bool {
    matches!(
        state,
        TaskState::Probing | TaskState::Downloading | TaskState::Verifying
    )
}

fn request(origin: &Origin, root: &Path, lane: usize) -> AddRequest {
    AddRequest::new(origin.lane(lane))
        .filename(format!("lane-{lane}.bin"))
        .dest_dir(root.join("downloads"))
        .segments(1)
        .start_paused(true)
}

#[test]
fn a_stale_snapshot_does_not_admit_or_drop_the_reservation() {
    let mut coord = Coordinator::new(1);
    let table = QueueTable::default();
    let snap = Snapshot {
        seq: 2,
        tasks: vec![TaskFacts {
            id: TaskId(1),
            phase: Phase::Queued,
            insertion: 0,
        }],
    };
    assert_eq!(coord.plan(&table, &snap, None).len(), 1);
    let stale = Snapshot {
        seq: 1,
        tasks: snap.tasks.clone(),
    };
    assert!(
        coord.plan(&table, &stale, None).is_empty(),
        "a stale snapshot admitted work"
    );
    assert!(
        coord.is_pending(TaskId(1)),
        "a stale snapshot dropped the reservation"
    );
    assert!(
        coord.plan(&table, &snap, None).is_empty(),
        "repeating the same snapshot started a second copy"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_queues_share_a_raised_cap_by_ordinal_and_finish_once() {
    let origin = Origin::start(5);
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = engine(root, 1);
    let queue_a = engine.queue_create("A", None).unwrap();
    let queue_b = engine.queue_create("B", None).unwrap();
    let ordinary = engine.add(request(&origin, root, 0)).unwrap();
    let a1 = engine
        .queue_add(queue_a, request(&origin, root, 1))
        .unwrap();
    let a2 = engine
        .queue_add(queue_a, request(&origin, root, 2))
        .unwrap();
    let b1 = engine
        .queue_add(queue_b, request(&origin, root, 3))
        .unwrap();
    let b2 = engine
        .queue_add(queue_b, request(&origin, root, 4))
        .unwrap();
    engine.queue_reorder(queue_a, &[a2, a1]).unwrap();
    engine
        .replace_speed_policy(SpeedPolicyRecord {
            revision: 4,
            default_file: StoredCap::Disabled,
            app: StoredCap::Disabled,
            queue: Default::default(),
            file: Default::default(),
        })
        .unwrap();

    engine.resume(ordinary).unwrap();
    until("ordinary holds the only slot", || {
        engine.task(ordinary).unwrap().state == TaskState::Downloading
            || engine.task(ordinary).unwrap().state == TaskState::Probing
    })
    .await;
    for id in [a1, a2, b1, b2] {
        engine.resume(id).unwrap();
    }
    until("managed members are queued behind the holder", || {
        [a1, a2, b1, b2]
            .iter()
            .all(|id| engine.task(*id).unwrap().state == TaskState::Queued)
    })
    .await;

    let mut settings = engine.settings();
    settings.max_concurrent_tasks = 3;
    engine.update_settings(settings).unwrap();
    until(
        "ordinal head and the other queue share the new slots",
        || {
            active(engine.task(a2).unwrap().state)
                && active(engine.task(b1).unwrap().state)
                && engine.task(a1).unwrap().state == TaskState::Queued
                && engine.task(b2).unwrap().state == TaskState::Queued
        },
    )
    .await;
    // `active` includes Probing, so the wait above can pass before the
    // transfer GETs are even opened; wait for the lane counters instead of
    // racing a fixed sleep under load. The settle sleep below only gives
    // the negative assertions (no duplicate, no early ordinal) time to fail.
    until("the admitted transfers opened their lanes", || {
        origin.gets(0) >= 1 && origin.gets(2) >= 1 && origin.gets(3) >= 1
    })
    .await;
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert_eq!(origin.gets(0), 1, "ordinary transfer was duplicated");
    assert_eq!(
        origin.gets(2),
        1,
        "reordered head was duplicated or skipped"
    );
    assert_eq!(origin.gets(3), 1, "second queue was starved");
    assert_eq!(origin.gets(1), 0, "a later ordinal ran before the head");
    assert_eq!(
        origin.gets(4),
        0,
        "a second member of B ran before the rotation"
    );
    assert!(
        active(engine.task(ordinary).unwrap().state),
        "raising the cap preempted the holder"
    );

    let mut settings = engine.settings();
    settings.max_concurrent_tasks = 1;
    engine.update_settings(settings).unwrap();
    until("cap drop is stored", || {
        engine.settings().max_concurrent_tasks == 1
    })
    .await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert!(active(engine.task(a2).unwrap().state));
    assert!(active(engine.task(b1).unwrap().state));
    assert_eq!(origin.gets(2), 1);
    assert_eq!(origin.gets(3), 1);

    engine.pause(a1).unwrap();
    until("user pause is stored", || {
        engine.task(a1).unwrap().state == TaskState::Paused
    })
    .await;
    origin.release_all();
    until("the admitted tasks finish", || {
        [ordinary, a2, b1]
            .iter()
            .all(|id| engine.task(*id).unwrap().state == TaskState::Completed)
    })
    .await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(engine.task(a1).unwrap().state, TaskState::Paused);
    assert_eq!(origin.gets(1), 0, "a user-paused member opened a transfer");
    let want = sha256_hex(&payload());
    for lane in [0usize, 2, 3] {
        let file = root.join("downloads").join(format!("lane-{lane}.bin"));
        let bytes = std::fs::read(&file).unwrap();
        assert_eq!(sha256_hex(&bytes), want, "lane {lane} hash");
    }
    engine.shutdown();
    drop(engine);
    let store = Store::open(&root.join("udm.redb")).unwrap();
    assert_eq!(store.load_managed().unwrap().speed.unwrap().revision, 4);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn queue_stop_pauses_only_coordinator_owned_work() {
    let origin = Origin::start(2);
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let queue = {
        let engine = engine(root, 2);
        let queue = engine.queue_create("A", None).unwrap();
        let owned = engine.queue_add(queue, request(&origin, root, 0)).unwrap();
        let user = engine.queue_add(queue, request(&origin, root, 1)).unwrap();
        engine.shutdown();
        drop(engine);
        let store = Store::open(&root.join("udm.redb")).unwrap();
        let mut record = store.get_task(owned).unwrap().unwrap();
        record.state = TaskState::Queued;
        store.put_task(&record).unwrap();
        drop(store);
        (queue, owned, user)
    };
    let (queue, owned, user) = queue;
    let engine = engine(root, 2);
    until("owned member was admitted by the pump", || {
        active(engine.task(owned).unwrap().state)
    })
    .await;
    engine.resume(user).unwrap();
    until("user resume is transferring", || {
        active(engine.task(user).unwrap().state)
    })
    .await;
    engine.queue_stop(queue).unwrap();
    until("owned member is paused", || {
        engine.task(owned).unwrap().state == TaskState::Paused
    })
    .await;
    // Paused becomes visible before the supervisor's next pump pass acks
    // and prunes the Stop intent. Wait for the persisted resolution so
    // shutdown cannot strand an Issued intent under load.
    until("the owned Stop intent is resolved in the store", || {
        engine
            .store()
            .load_managed()
            .unwrap()
            .intents
            .values()
            .all(|intent| {
                !(intent.task == owned
                    && intent.kind == usagi::store::managed::StoredIntentKind::Stop
                    && matches!(
                        intent.state,
                        usagi::store::managed::StoredIntentState::Pending
                            | usagi::store::managed::StoredIntentState::Issued
                    ))
            })
    })
    .await;
    assert!(
        active(engine.task(user).unwrap().state),
        "a user-started member was paused"
    );
    let listed = engine.queue_list();
    let row = listed.iter().find(|q| q.id == queue).unwrap();
    assert!(!row.admitting, "stop left admission open");
    engine.shutdown();
    drop(engine);
    let store = Store::open(&root.join("udm.redb")).unwrap();
    let snap = store.load_managed().unwrap();
    assert!(!snap.queues.get(&queue).unwrap().admitting);
    assert_eq!(
        snap.members.get(&owned).unwrap().hold,
        usagi::store::managed::HoldProvenance::QueueStop
    );
    assert_eq!(
        snap.members.get(&user).unwrap().hold,
        usagi::store::managed::HoldProvenance::None
    );
    assert!(snap.high_water > 0, "stop did not journal an intent");
    assert!(
        snap.intents.values().all(|intent| {
            !(intent.task == owned
                && intent.kind == usagi::store::managed::StoredIntentKind::Stop
                && matches!(
                    intent.state,
                    usagi::store::managed::StoredIntentState::Pending
                        | usagi::store::managed::StoredIntentState::Issued
                ))
        }),
        "the owned pause left an unresolved Stop intent"
    );
}

#[test]
fn deleting_a_queue_does_not_delete_the_download_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = engine(root, 1);
    let queue = engine.queue_create("A", None).unwrap();
    let id = engine
        .queue_add(
            queue,
            AddRequest::new("http://127.0.0.1/unused")
                .filename("keep.bin")
                .dest_dir(root.join("downloads"))
                .start_paused(true),
        )
        .unwrap();
    let file = root.join("downloads").join("keep.bin");
    std::fs::write(&file, b"keep-me").unwrap();
    engine.queue_delete(queue, true).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), b"keep-me");
    assert_eq!(engine.task(id).unwrap().state, TaskState::Paused);
    engine.shutdown();
    drop(engine);
    let store = Store::open(&root.join("udm.redb")).unwrap();
    let snap = store.load_managed().unwrap();
    assert!(snap.queues.get(&queue).is_none());
    assert_eq!(
        snap.members.get(&id).unwrap().hold,
        usagi::store::managed::HoldProvenance::AfterDelete
    );
    assert!(snap.members.get(&id).unwrap().queue.is_none());
}

fn child() -> bool {
    std::env::var("UDM_B1_ROLE").ok().as_deref() == Some("child")
}

fn child_status(test: &str, dir: &Path, extra: &[(&str, &str)]) -> std::process::ExitStatus {
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.arg("--exact")
        .arg(test)
        .env("UDM_B1_ROLE", "child")
        .env("UDM_B1_DIR", dir);
    for (key, value) in extra {
        cmd.env(key, value);
    }
    cmd.status().unwrap()
}

fn assert_cut(status: std::process::ExitStatus) {
    assert_eq!(
        status.code(),
        Some(77),
        "child did not stop at the crash cut"
    );
}

#[test]
fn crash_after_managed_add_leaves_one_paused_member() {
    if child() {
        let dir = PathBuf::from(std::env::var("UDM_B1_DIR").unwrap());
        let queue = std::env::var("UDM_B1_QUEUE").unwrap();
        let store = Store::open(&dir.join("udm.redb")).unwrap();
        let request = AddRequest::new("http://127.0.0.1/crash")
            .filename("crash.bin")
            .dest_dir(&dir);
        offline_add(&store, &queue, &request).unwrap();
        panic!("after_add cut did not fire");
    }
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("udm.redb")).unwrap();
    let queue = usagi::engine::managed::offline_create(&store, "A", None).unwrap();
    drop(store);
    let status = child_status(
        "crash_after_managed_add_leaves_one_paused_member",
        dir.path(),
        &[
            ("UDM_B1_CUT", "after_add"),
            ("UDM_B1_QUEUE", &queue.to_string()),
        ],
    );
    assert_cut(status);
    let store = Store::open(&dir.path().join("udm.redb")).unwrap();
    let snap = store.load_managed().unwrap();
    assert_eq!(snap.members.len(), 1);
    let id = *snap.members.keys().next().unwrap();
    assert_eq!(
        store.get_task(id).unwrap().unwrap().state,
        TaskState::Paused
    );
}

#[test]
fn crash_cuts_around_the_start_journal() {
    if child() {
        let dir = PathBuf::from(std::env::var("UDM_B1_DIR").unwrap());
        let engine = engine(&dir, 1);
        // The cuts exit at start-journal boundaries; the last fires before
        // prune. A spawned task plus a pruned Start intent proves every
        // boundary is past, so still being alive means no cut fired. The
        // spawned check closes the pre-journal window with no intent yet.
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            let snap = engine.store().load_managed().unwrap();
            let spawned = engine
                .snapshot()
                .iter()
                .any(|task| task.state != TaskState::Queued);
            let pruned = snap
                .intents
                .values()
                .all(|intent| intent.kind != usagi::store::managed::StoredIntentKind::Start);
            if spawned && pruned {
                panic!("start cut did not fire");
            }
            assert!(Instant::now() < deadline, "start cut did not fire");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    let origin = Origin::start(1);
    for step in [
        "after_plan_before_pending",
        "after_pending_before_issued",
        "after_issued_before_command",
        "after_command_before_ack",
        "after_ack_before_prune",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("udm.redb")).unwrap();
        let queue = usagi::engine::managed::offline_create(&store, "A", None).unwrap();
        let request = AddRequest::new(origin.lane(0))
            .filename("lane-0.bin")
            .dest_dir(dir.path().join("downloads"))
            .segments(1);
        let id = offline_add(&store, &queue.to_string(), &request).unwrap();
        let mut record = store.get_task(id).unwrap().unwrap();
        record.state = TaskState::Queued;
        store.put_task(&record).unwrap();
        drop(store);
        let status = child_status(
            "crash_cuts_around_the_start_journal",
            dir.path(),
            &[("UDM_B1_CUT", step)],
        );
        assert_cut(status);
        let store = Store::open(&dir.path().join("udm.redb")).unwrap();
        let snap = store.load_managed().unwrap();
        match step {
            "after_plan_before_pending" => {
                assert!(snap.intents.is_empty(), "{step}");
                assert_eq!(
                    store.get_task(id).unwrap().unwrap().state,
                    TaskState::Queued
                );
            }
            "after_pending_before_issued" => {
                let intent = snap.intents.values().next().unwrap();
                assert_eq!(
                    intent.state,
                    usagi::store::managed::StoredIntentState::Pending
                );
                assert_eq!(intent.task, id);
                assert_eq!(
                    store.get_task(id).unwrap().unwrap().state,
                    TaskState::Queued
                );
            }
            "after_issued_before_command" => {
                let intent = snap.intents.values().next().unwrap();
                assert_eq!(
                    intent.state,
                    usagi::store::managed::StoredIntentState::Issued
                );
                assert_eq!(
                    store.get_task(id).unwrap().unwrap().state,
                    TaskState::Queued
                );
            }
            "after_command_before_ack" => {
                let intent = snap.intents.values().next().unwrap();
                assert_eq!(
                    intent.state,
                    usagi::store::managed::StoredIntentState::Issued
                );
            }
            "after_ack_before_prune" => {
                let intent = snap.intents.values().next().unwrap();
                assert_eq!(
                    intent.state,
                    usagi::store::managed::StoredIntentState::Acknowledged
                );
                assert_eq!(snap.high_water, intent.revision);
            }
            _ => unreachable!(),
        }
    }
}

#[test]
fn crash_cuts_around_queue_stop() {
    if child() {
        let dir = PathBuf::from(std::env::var("UDM_B1_DIR").unwrap());
        let queue: u64 = std::env::var("UDM_B1_QUEUE").unwrap().parse().unwrap();
        let id: u64 = std::env::var("UDM_B1_TASK").unwrap().parse().unwrap();
        let engine = engine(&dir, 1);
        let deadline = Instant::now() + Duration::from_secs(120);
        while !engine.task(id).is_some_and(|task| active(task.state)) {
            if Instant::now() > deadline {
                panic!("owned member did not start");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = engine.queue_stop(queue);
        // queue_stop returns after the Stop intent is journaled Issued; the
        // supervisor acks and prunes it in a later pump pass, strictly after
        // the last stop cut. No unresolved Stop intent while still alive
        // means no cut fired.
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            let snap = engine.store().load_managed().unwrap();
            let resolved = snap.intents.values().all(|intent| {
                !(intent.task == id
                    && intent.kind == usagi::store::managed::StoredIntentKind::Stop
                    && matches!(
                        intent.state,
                        usagi::store::managed::StoredIntentState::Pending
                            | usagi::store::managed::StoredIntentState::Issued
                    ))
            });
            if resolved {
                panic!("stop cut did not fire");
            }
            assert!(Instant::now() < deadline, "stop cut did not fire");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    let origin = Origin::start(1);
    for step in [
        "stop_after_journal_before_pause",
        "stop_after_issued_before_pause",
        "stop_after_pause",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("udm.redb")).unwrap();
        let queue = usagi::engine::managed::offline_create(&store, "A", None).unwrap();
        let id = offline_add(
            &store,
            &queue.to_string(),
            &AddRequest::new(origin.lane(0))
                .filename("lane-0.bin")
                .dest_dir(dir.path().join("downloads"))
                .segments(1),
        )
        .unwrap();
        let mut record = store.get_task(id).unwrap().unwrap();
        record.state = TaskState::Queued;
        store.put_task(&record).unwrap();
        drop(store);
        let status = child_status(
            "crash_cuts_around_queue_stop",
            dir.path(),
            &[
                ("UDM_B1_CUT", step),
                ("UDM_B1_QUEUE", &queue.to_string()),
                ("UDM_B1_TASK", &id.to_string()),
            ],
        );
        assert_cut(status);
        let store = Store::open(&dir.path().join("udm.redb")).unwrap();
        let snap = store.load_managed().unwrap();
        assert!(
            !snap.queues.get(&queue).unwrap().admitting,
            "{step} left admission open"
        );
        let stop = snap
            .intents
            .values()
            .find(|intent| intent.kind == usagi::store::managed::StoredIntentKind::Stop)
            .unwrap_or_else(|| panic!("{step} wrote no Stop intent"));
        match step {
            "stop_after_journal_before_pause" => {
                assert_eq!(
                    stop.state,
                    usagi::store::managed::StoredIntentState::Pending
                );
                assert_ne!(
                    store.get_task(id).unwrap().unwrap().state,
                    TaskState::Paused
                );
            }
            "stop_after_issued_before_pause" => {
                assert_eq!(stop.state, usagi::store::managed::StoredIntentState::Issued);
                assert_ne!(
                    store.get_task(id).unwrap().unwrap().state,
                    TaskState::Paused
                );
            }
            "stop_after_pause" => {
                assert_eq!(
                    store.get_task(id).unwrap().unwrap().state,
                    TaskState::Paused
                );
                assert_eq!(
                    snap.members.get(&id).unwrap().hold,
                    usagi::store::managed::HoldProvenance::QueueStop
                );
            }
            _ => unreachable!(),
        }
    }
}

// ---------------------------------------------------------------------------
// queues that wait, run by a plan and close again
// ---------------------------------------------------------------------------

use usagi::engine::queue_run::{QueuePlan, QueueView};
use usagi::engine::schedule::{LocalTime, WeekdaySet};

fn view(engine: &Engine, queue: u64) -> QueueView {
    engine
        .queue_views()
        .into_iter()
        .find(|view| view.id == queue)
        .unwrap()
}

fn state_of(engine: &Engine, id: u64) -> TaskState {
    engine.task(id).unwrap().state
}

fn every_day(start: &str, stop: Option<&str>) -> QueuePlan {
    QueuePlan {
        enabled: true,
        days: WeekdaySet::from_days(0..7).unwrap(),
        start: start.parse::<LocalTime>().unwrap(),
        stop: stop.map(|text| text.parse().unwrap()),
    }
}

/// Seconds to add to the wall clock so the plans read `time` today (UTC here:
/// other systems than Windows run plans in UTC).
#[cfg(not(windows))]
fn skew_to(time: &str) -> i64 {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let time: LocalTime = time.parse().unwrap();
    i64::from(time.hour * 3600 + time.minute * 60) + 5 - now.rem_euclid(86_400)
}

#[cfg(not(windows))]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plan_starts_waiting_files_and_stops_them_at_its_end() {
    let origin = Origin::start(3);
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = engine(root, 3);
    engine.skew_queue_clock(skew_to("22:00"));
    let queue = engine.queue_open_new(None).unwrap();
    assert_eq!(engine.queue_open_new(None).unwrap(), queue);

    let waits = engine
        .add(request(&origin, root, 0).start_paused(true))
        .unwrap();
    let mine = engine
        .add(request(&origin, root, 1).start_paused(true))
        .unwrap();
    assert_eq!(engine.queue_assign(queue, &[waits, mine]).unwrap(), 2);
    assert!(engine.queue_waiting().contains(&waits));
    // The person pauses a queued file: the plan must leave that one alone.
    engine.pause(mine).unwrap();
    until("the pause took the file off the waiting list", || {
        !engine.queue_waiting().contains(&mine)
    })
    .await;

    engine
        .queue_set_plan(queue, every_day("23:00", Some("06:00")))
        .unwrap();
    let (next, end) = view(&engine, queue).next.unwrap();
    assert_eq!(next.1.to_string(), "23:00");
    assert_eq!(end.unwrap().1.to_string(), "06:00");
    assert_eq!(state_of(&engine, waits), TaskState::Paused);

    engine.skew_queue_clock(skew_to("23:00"));
    until("the plan started the waiting file", || {
        active(state_of(&engine, waits))
    })
    .await;
    let running = view(&engine, queue);
    assert!(running.running);
    assert_eq!(running.until.unwrap().1.to_string(), "06:00");
    assert_eq!(state_of(&engine, mine), TaskState::Paused);

    engine.skew_queue_clock(skew_to("06:00") + 86_400);
    until("the end of the window stopped it", || {
        state_of(&engine, waits) == TaskState::Paused
    })
    .await;
    assert!(!view(&engine, queue).running);
    until("it waits for the next night", || {
        engine.queue_waiting().contains(&waits)
    })
    .await;
    engine.shutdown();
}

#[cfg(not(windows))]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_restart_inside_the_window_goes_on_and_after_it_does_not() {
    let origin = Origin::start(1);
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (queue, id) = {
        let engine = engine(root, 2);
        engine.skew_queue_clock(skew_to("22:00"));
        let queue = engine.queue_open_new(None).unwrap();
        let id = engine
            .add(request(&origin, root, 0).start_paused(true))
            .unwrap();
        engine.queue_assign(queue, &[id]).unwrap();
        engine
            .queue_set_plan(queue, every_day("23:00", Some("06:00")))
            .unwrap();
        engine.skew_queue_clock(skew_to("23:00"));
        until("the plan started the file", || {
            active(state_of(&engine, id))
        })
        .await;
        engine.shutdown();
        (queue, id)
    };
    // Opened again hours after the end: nothing starts, the file still waits.
    // The stored run is over, so the queue is closed.
    let store = Store::open(&root.join("udm.redb")).unwrap();
    let mut plan = store.load_schedules().unwrap().remove(&queue).unwrap();
    let ran = plan.running.clone().expect("the run was recorded");
    plan.running = Some("2020-01-01T23:00".into());
    plan.last_started = plan.running.clone();
    plan.start = "00:00".into();
    plan.stop = Some("00:01".into());
    plan.days = vec![];
    plan.date = Some("2020-01-01".into());
    store.save_schedule(queue, Some(&plan)).unwrap();
    drop(store);
    assert!(ran.ends_with("T23:00"));
    let engine = engine(root, 2);
    until("the old run was closed", || !view(&engine, queue).running).await;
    assert_eq!(state_of(&engine, id), TaskState::Paused);
    assert!(engine.queue_waiting().contains(&id));

    // A window that is open right now picks the file up again.
    engine.skew_queue_clock(skew_to("12:00"));
    engine
        .queue_set_plan(queue, every_day("11:00", Some("13:00")))
        .unwrap();
    until("an open window starts the file", || {
        active(state_of(&engine, id))
    })
    .await;
    engine.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_queue_without_an_end_closes_after_its_last_file() {
    let origin = Origin::start(3);
    origin.release_all();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = engine(root, 1);
    let queue = engine.queue_open_new(None).unwrap();
    let first = engine
        .add(request(&origin, root, 0).start_paused(true))
        .unwrap();
    engine.queue_assign(queue, &[first]).unwrap();
    // A plan without an end does not take yesterday's start for its own.
    engine
        .queue_set_plan(queue, every_day("00:00", None))
        .unwrap();
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert_eq!(state_of(&engine, first), TaskState::Paused);

    engine.queue_start(queue).unwrap();
    until("the file finished", || {
        state_of(&engine, first) == TaskState::Completed
    })
    .await;
    until("the queue closed", || !view(&engine, queue).running).await;

    // Added afterwards: it waits.
    let second = engine
        .add(request(&origin, root, 1).start_paused(true))
        .unwrap();
    engine.queue_assign(queue, &[second]).unwrap();
    assert!(engine.queue_waiting().contains(&second));

    // Resumed by hand it runs now, outside the queue.
    engine.resume(second).unwrap();
    until("the file ran at once", || {
        state_of(&engine, second) == TaskState::Completed
    })
    .await;
    assert!(!view(&engine, queue).members.contains(&second));
    assert!(!view(&engine, queue).running);
    engine.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn moving_leaving_and_deleting_never_start_a_file() {
    let origin = Origin::start(2);
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let engine = engine(root, 2);
    let main = engine.queue_open_new(None).unwrap();
    let night = engine.queue_open_new(Some("Night".into())).unwrap();
    let a = engine
        .add(request(&origin, root, 0).start_paused(true))
        .unwrap();
    let b = engine
        .add(request(&origin, root, 1).start_paused(false))
        .unwrap();
    until("b is transferring", || active(state_of(&engine, b))).await;

    engine.queue_assign(main, &[a, b]).unwrap();
    assert!(active(state_of(&engine, b)), "a running file goes on");
    engine.queue_assign(night, &[a, b]).unwrap();
    assert!(view(&engine, main).members.is_empty());
    assert_eq!(view(&engine, night).members, vec![a, b]);

    engine.queue_start(night).unwrap();
    until("the queue runs a", || active(state_of(&engine, a))).await;
    engine.queue_stop(night).unwrap();
    until("the stop paused both members", || {
        [a, b]
            .iter()
            .all(|id| state_of(&engine, *id) == TaskState::Paused)
    })
    .await;

    engine.queue_unassign(&[a]).unwrap();
    assert_eq!(state_of(&engine, a), TaskState::Paused);
    assert!(!engine.queue_waiting().contains(&a));

    engine
        .queue_set_plan(night, every_day("23:00", None))
        .unwrap();
    engine.queue_rename(night, "Late").unwrap();
    assert!(engine.queue_rename(main, "Other").is_err());
    until("nothing of the run is left in the journal", || {
        engine.store().load_managed().unwrap().intents.is_empty()
    })
    .await;
    engine.queue_delete(night, false).unwrap();
    assert_eq!(state_of(&engine, b), TaskState::Paused);
    assert!(engine.queue_delete(main, false).is_err());
    assert!(engine.store().load_schedules().unwrap().is_empty());
    engine.shutdown();
}
