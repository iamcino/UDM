//! GA5 measurement battery — condition 7, real-clock legs.
//!
//! Head-only: it uses `Engine::budget()`, which does not exist at the pre-hook
//! baseline. The fake-clock invariants live in `src/engine/budget.rs` tests and
//! the disabled-path identity proof lives in `b3_disabled_path.rs`; this file
//! measures the hook on real concurrent segmented transfers.
//!
//! Binding acceptance (b3-design-note.md):
//!   * real concurrent segmented H1, H2, H3, 3 tasks x 8 segments, each protocol
//!     independently verified so a silent fallback cannot pass an H3 case;
//!   * per-file, app aggregate and queue aggregate measured for >= 20 s after
//!     warmup, within `r*T + r + R` per scope (not R per segment);
//!   * atomic service commit counters for exact enforcement AND an independent
//!     sample of real delivered bytes;
//!   * warmup, monotonic sample times, counters, rates, buffer R and exact
//!     policy revisions recorded;
//!   * composed caps and separate labels; tiny limits, live cap up/down/off,
//!     repeated edits, Unlimited override under an enabled aggregate,
//!     cancellation while asleep and after grant, zero-ready-workers, a stalled
//!     origin while other tasks run, resume/retry and final hashes.
//!
//! Per-queue **Stop** is a B1 command that does not exist yet. The wake/cancel
//! contract it must honour is exercised here through pause, membership switch
//! and cap-disable; the command-level leg rides B1.
//!
//! Set `UDM_B3_BATTERY_OUT` to a path prefix to emit one JSON artifact per test
//! (`<prefix>.<test>.json`). Unset, every assertion still runs.

#[path = "common/b3_origin.rs"]
mod b3_origin;
#[path = "common/mod.rs"]
mod common;

use b3_origin::{payload, sha, PlainOrigin, Stall, TlsH2Origin};
use common::dev_tls::{FileQuic, HarnessCa};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use usagi::config::TransportPref;
use usagi::engine::budget::{Cap, FileLimit, Scope, SpeedPolicies, READ_QUANTUM};
use usagi::net::{
    altsvc::{origin_key, AltSvcEntry},
    h3::H3Pool,
};
use usagi::{
    AddRequest, Engine, EngineBuilder, ExpectedHash, HashAlgo, Paths, Settings, TaskState,
};

/// 1 MiB cuts exactly 8 segments at the 64 KiB `min_segment_bytes` floor.
const SIZE: usize = 1_048_576;
/// 512 KiB also cuts 8 segments; used by the short composed/override legs.
const SIZE_MID: usize = 524_288;
/// Battery-only payload, sized by the sizing law asserted in
/// real_segmented_measurement_battery: a transfer must outlive the
/// worst-case measurement exposure (MAX_WINDOW_ATTEMPTS warmup+window
/// cycles on the same live transfers). 6 MiB at the 40 KiB/s file rate
/// lives ~154 s against a 92 s four-attempt exposure (112 s with the
/// sizing-law invariant's extra window of margin); the previous 1 MiB
/// (25.6 s) was sized for a single window and a witness retry let the
/// transfer finish inside a later valid window (GL 3166003100).
const SIZE_BATTERY: usize = 6 * 1024 * 1024;

/// Workload size for the SIZE_MID tests that measure through
/// `measure_window` (composed, unlimited override). Worst-case exposure
/// before the last attempt closes: MAX_WINDOW_ATTEMPTS x (WARMUP + 8 s
/// window) + 8 s = 52 s of live drain. The fastest per-file drain any
/// of these tests allows is the unlimited test's app cap, 80 KiB/s
/// (the free file can draw the whole aggregate while its capped
/// siblings starve), so a file must hold 80 KiB/s x 52 s = 4160 KiB;
/// 5 MiB gives 64 s at that rate (23% headroom). SIZE_MID's 512 KiB
/// (6-13 s at these rates) died inside attempt 1-2 whenever an early
/// attempt invalidated under load - the round-7 gate failure. The
/// settle for these tests runs at the slowest sibling rate (24 KiB/s),
/// so they settle with settled_within(300 s), not settled().
const SIZE_MID_WINDOWED: usize = 5 * 1024 * 1024;
const SEGMENTS: u32 = 8;
const TASKS: usize = 3;
const FILE_RATE: u64 = 40 * 1024;
const AGG_RATE: u64 = 120 * 1024;
const WARMUP: Duration = Duration::from_secs(3);
const WINDOW: Duration = Duration::from_secs(20);
const R: u64 = READ_QUANTUM;
/// Stable queue id. B1 owns the command surface; the budget scope key is the
/// same stable id the queue aggregate will use once queues land.
const QUEUE_ID: u64 = 7;
/// A generous but still-capped rate: releasing a leg this way keeps every
/// delivered byte charged, so the scope accounting stays exact.
const RELEASE: u64 = 32 * 1024 * 1024;
/// Work-conservation floor as a percentage of the fair share's allowance.
///
/// The binding acceptance is the exact ceiling r*T + r + R; this floor is an
/// extra liveness check, so it must tolerate real-clock wake latency rather
/// than demand ideal refill. Every grant costs one timer wake, and on Windows
/// the default ~15.6 ms clock resolution makes that wake overshoot. At the
/// finest cadence measured here (16 KiB origin slices under a 40 KiB/s cap =
/// 0.4 s per grant) that alone costs ~8%, and sibling-test load pushed the
/// worst observed window to 74%. Half the allowance still catches a limiter
/// that idles away most of its budget. Measured efficiency is recorded per
/// window so the review can see the real number, not just the verdict.
const MIN_EFFICIENCY_PCT: u64 = 50;

fn expected_sha(size: usize) -> String {
    sha(&payload(size))
}

/// Real-clock rate floors must not be measured under sibling-test CPU
/// contention, so every test in this binary holds one lock at a time.
fn serial() -> &'static tokio::sync::Mutex<()> {
    static LOCK: std::sync::OnceLock<tokio::sync::Mutex<()>> = std::sync::OnceLock::new();
    LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

fn emit(name: &str, value: serde_json::Value) {
    if let Ok(base) = std::env::var("UDM_B3_BATTERY_OUT") {
        let path = format!("{base}.{name}.json");
        std::fs::write(&path, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
    }
}

async fn wait_for(what: &str, limit: Duration, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(
            start.elapsed() < limit,
            "{what} not reached within {limit:?}"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// Terminal state is published before `completed()` reconciles the live
/// `received` counter, and active requests drain just after the terminal drop.
/// Wait for the settled counters rather than sampling a publication step.
async fn settled(e: &Engine, id: u64, received: Option<u64>) {
    settled_within(e, id, received, Duration::from_secs(120)).await;
}

/// settled() with an explicit terminal-state budget. The measurement
/// battery's post-window drain runs at measurement rates, so its
/// budget must cover the sized workload's remainder (see SIZE_BATTERY).
async fn settled_within(e: &Engine, id: u64, received: Option<u64>, limit: Duration) {
    wait_for("terminal state", limit, || {
        e.task(id).unwrap().state.is_terminal()
    })
    .await;
    let state = e.task(id).unwrap().state;
    wait_for("durable terminal state", Duration::from_secs(30), || {
        e.store().get_task(id).unwrap().unwrap().state == state
    })
    .await;
    let settled_counters = tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let t = e.task(id).unwrap();
            if t.active_requests == 0 && received.is_none_or(|n| t.received == n) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    assert!(
        settled_counters.is_ok(),
        "settled counters not reached within 30s: {}",
        task_outcome(e, id)
    );
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Proto {
    H1,
    H2,
    H3,
}

impl Proto {
    fn label(self) -> &'static str {
        match self {
            Proto::H1 => "H1",
            Proto::H2 => "H2",
            Proto::H3 => "H3",
        }
    }

    fn transport(self) -> &'static str {
        match self {
            Proto::H1 => "Some(Http11)",
            Proto::H2 => "Some(Http2)",
            Proto::H3 => "Some(Http3)",
        }
    }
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

fn settings(root: &Path, proto: Proto) -> Settings {
    Settings {
        http3_enabled: proto == Proto::H3,
        dual_stack_paths: false,
        use_system_proxy: false,
        learn_alt_svc: false,
        // Http3Only so a fallback cannot quietly pass an H3 measurement.
        transport_pref: match proto {
            Proto::H3 => TransportPref::Http3Only,
            _ => TransportPref::NoHttp3,
        },
        segments_per_task: SEGMENTS,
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

struct Rig {
    dir: tempfile::TempDir,
    engine: Engine,
    ids: Vec<u64>,
    proto: Proto,
    plain: Option<PlainOrigin>,
    tls: Option<TlsH2Origin>,
    quic: Option<FileQuic>,
}

impl Rig {
    /// Tasks are added paused so the policy revision is published before any
    /// payload byte can be delivered; `launch` starts them under the cap.
    async fn start(
        proto: Proto,
        size: usize,
        tasks: usize,
        stall: Option<Stall>,
        tweak: impl FnOnce(&mut Settings),
    ) -> Rig {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut s = settings(root, proto);
        tweak(&mut s);

        let mut plain = None;
        let mut tls = None;
        let mut quic = None;
        let url;
        let mut ca_der = None;
        let mut quic_cfg = None;
        let mut tls_port = 0u16;
        let mut quic_port = 0u16;
        match proto {
            Proto::H1 => {
                let o = match stall {
                    Some(st) => PlainOrigin::start_stalled(size, st),
                    None => PlainOrigin::start(size),
                };
                url = o.url.clone();
                plain = Some(o);
            }
            Proto::H2 | Proto::H3 => {
                let ca = HarnessCa::generate().unwrap();
                let t = TlsH2Origin::start(&ca, size).await.unwrap();
                url = t.url.clone();
                tls_port = t.port;
                ca_der = Some(ca.ca_der().to_vec());
                if proto == Proto::H3 {
                    let q = ca.spawn_h3_file(payload(size), false).await.unwrap();
                    quic_port = q.addr.port();
                    quic_cfg = Some(ca.quic_client_config().unwrap());
                    quic = Some(q);
                }
                tls = Some(t);
            }
        }

        let engine = EngineBuilder::new()
            .paths(paths(root))
            .settings(s)
            .build()
            .unwrap();
        if let Some(der) = ca_der {
            engine.net().install_test_root_der(&der).unwrap();
        }
        if let Some(cfg) = quic_cfg {
            engine.net().install_h3_pool(Arc::new(
                H3Pool::with_client_config(Duration::from_secs(2), "B3-battery", cfg).unwrap(),
            ));
            let mut entry = AltSvcEntry::new("localhost", quic_port, 3600);
            entry.origin = origin_key("localhost", tls_port);
            engine.net().alt_svc_store().put(entry);
        }

        let hash = ExpectedHash::new(HashAlgo::Sha256, expected_sha(size)).unwrap();
        let mut ids = Vec::new();
        for i in 0..tasks {
            let id = engine
                .add(
                    AddRequest::new(url.clone())
                        .filename(format!("battery-{i}.bin"))
                        .segments(SEGMENTS)
                        .expected_hash(hash.clone())
                        .start_paused(true),
                )
                .unwrap();
            ids.push(id);
        }
        Rig {
            dir,
            engine,
            ids,
            proto,
            plain,
            tls,
            quic,
        }
    }

    fn budget(&self) -> Arc<usagi::engine::budget::PayloadBudgetService> {
        self.engine.budget()
    }

    fn launch(&self) {
        for id in &self.ids {
            self.engine.resume(*id).unwrap();
        }
    }

    /// Origin request counts prove which protocol actually carried the payload.
    fn origin_requests(&self) -> usize {
        match self.proto {
            Proto::H1 => self
                .plain
                .as_ref()
                .unwrap()
                .requests
                .load(std::sync::atomic::Ordering::SeqCst),
            Proto::H2 => self
                .tls
                .as_ref()
                .unwrap()
                .requests
                .load(std::sync::atomic::Ordering::SeqCst),
            Proto::H3 => self.quic.as_ref().unwrap().requests(),
        }
    }

    async fn close(mut self) {
        self.engine.shutdown();
        if let Some(q) = self.quic.take() {
            q.shutdown().await;
        }
        if let Some(t) = self.tls.take() {
            t.shutdown().await;
        }
        drop(self.plain.take());
        drop(self.dir);
    }
}

fn per_file_policy() -> SpeedPolicies {
    SpeedPolicies {
        default_file: Cap::capped(FILE_RATE).unwrap(),
        ..Default::default()
    }
}

fn app_policy() -> SpeedPolicies {
    SpeedPolicies {
        app: Cap::capped(AGG_RATE).unwrap(),
        ..Default::default()
    }
}

fn queue_policy(ids: &[u64]) -> SpeedPolicies {
    SpeedPolicies {
        queue: HashMap::from([(QUEUE_ID, Cap::capped(AGG_RATE).unwrap())]),
        membership: ids.iter().map(|id| (*id, QUEUE_ID)).collect(),
        ..Default::default()
    }
}

struct Group {
    label: String,
    scopes: Vec<Scope>,
    tasks: Vec<u64>,
    /// Configured cap: the enforcement ceiling for this scope.
    rate: u64,
    /// Expected sustainable share: the work-conservation floor. Equal to `rate`
    /// for a binding scope, lower when a second cap composed on top binds first.
    share: u64,
}

fn committed(b: &usagi::engine::budget::PayloadBudgetService, scopes: &[Scope]) -> u64 {
    scopes.iter().map(|s| b.committed_bytes(*s)).sum()
}

fn received(e: &Engine, ids: &[u64]) -> u64 {
    ids.iter().map(|id| e.task(*id).unwrap().received).sum()
}

/// Host-starvation witness (SUP2020). The work-conservation floor
/// judges the engine by progress inside a wall-clock window, which
/// silently assumes the host scheduled the measured tasks during that
/// window. On a saturated CI runner that assumption failed for a full
/// 20 s window (GL 3164122261: committed 0 at 99-100% efficiency in
/// every isolated rerun) and the floor reported a product regression
/// that did not exist. This witness is a plain OS thread - not a tokio
/// task - ticking every 5 ms and recording its worst scheduling gap.
/// It shares the host's fate but not the engine's: an engine stall
/// leaves it ticking (window valid, floor assert fires as before),
/// while host descheduling starves it too (window invalid). An
/// invalid window is re-measured, never failed as a floor breach; if
/// no valid window can be obtained, the test fails with a distinct
/// host-starvation verdict instead of a floor verdict.
struct StarvationWitness {
    ticks: Arc<AtomicU64>,
    max_gap_ns: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

const WITNESS_TICK: Duration = Duration::from_millis(5);
const MAX_WINDOW_ATTEMPTS: u32 = 4;
/// Absolute duty anchor for window validity (round 6): the witness
/// must sustain at least 25% of its design cadence (200 ticks/s at
/// the 5 ms quantum) - 50 ticks/s. Baseline-relative duty alone
/// certifies whatever the host's current normal happens to be: on
/// the reference machine's deepest load night the baseline was captured inside
/// the degradation and windows passed validity while the same call's
/// printed witness rate was 18.2/s, producing a floor verdict
/// (committed 0) the environment, not the product, owned. The
/// anchor is an integrated rate term - it prices sustained
/// degradation in the assertion's own units and does not
/// reintroduce any per-freeze (fixed-gap) term. Calibration against
/// the recorded nights: every reference-machine witness rate except round
/// 4's two best attempts (76/97 per s) falls below it; LXC and
/// Viktor windows sit near design cadence.
const MIN_ABSOLUTE_TPS: f64 = 50.0;

impl StarvationWitness {
    fn start() -> Self {
        let ticks = Arc::new(AtomicU64::new(0));
        let max_gap_ns = Arc::new(AtomicU64::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (t2, g2, s2) = (ticks.clone(), max_gap_ns.clone(), stop.clone());
        let handle = std::thread::spawn(move || {
            let mut prev = Instant::now();
            while !s2.load(Ordering::Relaxed) {
                std::thread::sleep(WITNESS_TICK);
                let now = Instant::now();
                let gap = now.duration_since(prev).as_nanos() as u64;
                g2.fetch_max(gap, Ordering::Relaxed);
                t2.fetch_add(1, Ordering::Relaxed);
                prev = now;
            }
        });
        Self {
            ticks,
            max_gap_ns,
            stop,
            handle: Some(handle),
        }
    }

    fn ticks(&self) -> u64 {
        self.ticks.load(Ordering::Relaxed)
    }

    fn max_gap_ns(&self) -> u64 {
        self.max_gap_ns.load(Ordering::Relaxed)
    }

    fn reset_max_gap(&self) {
        self.max_gap_ns.store(0, Ordering::Relaxed);
    }

    /// A window is a valid measurement only if the witness kept its
    /// cadence through it. The cadence is judged against the rate this
    /// host demonstrated in this call's warmups (the running maximum),
    /// NOT against the ideal tick rate: on a loaded Windows host the
    /// witness's natural cadence is 25-45 ms per tick even with no
    /// scheduling gap at all (reference machine, round 1: ticks 908/817/530 per
    /// 20 s window, max gaps only 138-175 ms), so the old
    /// >= 50%-of-ideal bar sat above the witness's healthy operating
    /// band and made validity a load-weighted coin flip. The relative
    /// term (>= 60% of the demonstrated baseline) detects degradation
    /// from the host's own normal; the absolute anchor
    /// (MIN_ABSOLUTE_TPS, 25% of design cadence) keeps a degraded
    /// baseline from certifying absolutely-degraded windows (round 5).
    ///
    /// There is deliberately NO fixed max-gap term (round 5): the tick
    /// deficit against the baseline already IS the integrated frozen
    /// fraction of the window - it prices one 2.5 s freeze as 12.5% of
    /// a 20 s window and a train of small stalls as their sum, in
    /// exactly the units the floor assertion cares about (the floor
    /// tolerates a 50% loss). A fixed gap ceiling prices the same
    /// freeze as total invalidity below it and as nothing above it:
    /// at 5 s it let the reference machine's 2.5 s freezes pass (round 3), at 1 s
    /// it discarded four judgeable windows whose duty had already
    /// priced the freezes correctly (round 4: gaps 1322-3097 ms, all
    /// invalidated on the gap term alone). max_gap is still recorded
    /// in every row and log line as evidence; it no longer gates.
    fn window_valid(ticks: u64, _max_gap_ns: u64, window_ns: u64, baseline_tps: f64) -> bool {
        let rate = ticks as f64 * 1e9 / (window_ns.max(1)) as f64;
        rate >= MIN_ABSOLUTE_TPS && rate >= baseline_tps * 0.6
    }
}

impl Drop for StarvationWitness {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

/// One >= 20 s steady-state window per group, measured monotonically after
/// warmup. `committed` is the service's atomic enforcement counter; `received`
/// is an independent sample of bytes the consumer actually published.
async fn measure_window(
    e: &Engine,
    groups: &[Group],
    warmup: Duration,
    window: Duration,
) -> Vec<serde_json::Value> {
    let b = e.budget();
    let revision_start = b.policies().revision;
    let epoch = Instant::now();
    let witness = StarvationWitness::start();
    let mut attempt = 0u32;
    // The host's demonstrated witness cadence for this call: the best
    // warmup tick rate seen so far. Judged against this, never against
    // the ideal tick rate (see window_valid).
    let mut baseline_tps: f64 = 0.0;
    let (t0, t1, r0, r1, c0, c1, witness_ticks, witness_max_gap_ns) = loop {
        attempt += 1;
        let warm_ticks0 = witness.ticks();
        let warm_start = Instant::now();
        tokio::time::sleep(warmup).await;
        let warm_ns = warm_start.elapsed().as_nanos() as u64;
        if warm_ns > 0 {
            let rate = (witness.ticks() - warm_ticks0) as f64 * 1e9 / warm_ns as f64;
            if rate > baseline_tps {
                baseline_tps = rate;
            }
        }
        witness.reset_max_gap();
        let ticks0 = witness.ticks();
        let t0 = Instant::now();
        let r0: Vec<u64> = groups.iter().map(|g| received(e, &g.tasks)).collect();
        let c0: Vec<u64> = groups.iter().map(|g| committed(&b, &g.scopes)).collect();
        tokio::time::sleep(window).await;
        let t1 = Instant::now();
        let r1: Vec<u64> = groups.iter().map(|g| received(e, &g.tasks)).collect();
        let c1: Vec<u64> = groups.iter().map(|g| committed(&b, &g.scopes)).collect();
        let ticks = witness.ticks() - ticks0;
        let max_gap_ns = witness.max_gap_ns();
        let span_ns = t1.duration_since(t0).as_nanos() as u64;
        if StarvationWitness::window_valid(ticks, max_gap_ns, span_ns, baseline_tps) {
            // Asymmetric starvation (T4, reference machine, 2026-12-08): the witness
            // thread can keep ticking while the engine's worker threads
            // are descheduled, so a witness-valid window can still show a
            // work-conservation floor breach that is the host's, not the
            // limiter's. A floor breach is therefore re-measured on the
            // same attempt budget instead of failing on first sight; a
            // limiter that truly idles its budget breaches every window,
            // and the row builder's floor assert then fires on the final
            // attempt with its canonical message. The ceiling is never
            // excused this way: over-delivery is not a starvation artifact.
            let floor_breach = groups.iter().enumerate().find_map(|(i, g)| {
                let dc = c1[i] - c0[i];
                let share_allowance = g.share * span_ns / 1_000_000_000;
                let floor = (share_allowance * MIN_EFFICIENCY_PCT / 100).saturating_sub(g.rate + R);
                (dc < floor).then_some((g.label.clone(), dc, floor))
            });
            match floor_breach {
                None => break (t0, t1, r0, r1, c0, c1, ticks, max_gap_ns),
                Some((label, dc, floor)) if attempt < MAX_WINDOW_ATTEMPTS => {
                    eprintln!(
                        "measure_window: attempt {attempt} floor-suspect ({label}: committed {dc} below floor {floor}; witness ticks {ticks}, rate {:.1}/s vs baseline {:.1}/s) - re-measuring",
                        ticks as f64 * 1e9 / (span_ns.max(1)) as f64,
                        baseline_tps
                    );
                    continue;
                }
                Some(_) => break (t0, t1, r0, r1, c0, c1, ticks, max_gap_ns),
            }
        }
        // A floor breach in a duty-degraded window also lands here: the
        // breach is attributed to the host, never to the limiter. Only a
        // breach in a duty-healthy window (above) counts toward the
        // floor verdict.
        eprintln!(
            "measure_window: attempt {attempt} invalidated by host starvation              (witness ticks {ticks}, max gap {}ms over {}s) - re-measuring",
            max_gap_ns / 1_000_000,
            span_ns / 1_000_000_000
        );
        assert!(
            attempt < MAX_WINDOW_ATTEMPTS,
            "host starvation: no valid measurement window in              {MAX_WINDOW_ATTEMPTS} attempts (last: witness ticks {ticks},              max gap {max_gap_ns}ns over {span_ns}ns) - the environment              cannot judge work conservation"
        );
    };
    let revision_end = b.policies().revision;

    let t_ns = t1.duration_since(t0).as_nanos() as u64;
    assert!(
        t_ns >= window.as_nanos() as u64,
        "measurement window {t_ns}ns shorter than {window:?}"
    );
    assert_eq!(revision_start, revision_end, "policy changed mid-window");

    let mut rows = Vec::new();
    for (i, g) in groups.iter().enumerate() {
        let dc = c1[i] - c0[i];
        let dr = r1[i] - r0[i];
        let allowance = g.rate * t_ns / 1_000_000_000;
        let ceiling = allowance + g.rate + R;
        let share_allowance = g.share * t_ns / 1_000_000_000;
        let floor = (share_allowance * MIN_EFFICIENCY_PCT / 100).saturating_sub(g.rate + R);
        assert!(
            dc <= ceiling,
            "{}: committed {dc} exceeds ceiling {ceiling} (r={} T={t_ns}ns R={R})",
            g.label,
            g.rate
        );
        assert!(
            dc >= floor,
            "{}: committed {dc} below work-conservation floor {floor} (share={} T={t_ns}ns R={R}, {}% of allowance)",
            g.label,
            g.share,
            if share_allowance == 0 { 0 } else { dc * 100 / share_allowance }
        );
        // Commit and publication are separate, and a group contains several
        // independently updated task counters. Live dc/dr deltas therefore
        // include grant/publication skew and are not an atomic consistency
        // snapshot. Exact charged-vs-delivered equality is asserted below only
        // after every task settles; here the independent delivered sample gets
        // the same rate-ceiling check as the atomic committed counter.
        assert!(
            dr <= ceiling,
            "{}: independently sampled delivered {dr} exceeds ceiling {ceiling}",
            g.label
        );
        let total: u64 = g
            .tasks
            .iter()
            .map(|id| e.task(*id).unwrap().total_size.unwrap_or(0))
            .sum();
        assert!(
            r1[i] < total,
            "{}: transfer finished inside the window; not a steady-state measurement",
            g.label
        );
        for id in &g.tasks {
            let t = e.task(*id).unwrap();
            assert!(
                !t.state.is_terminal(),
                "{}: task {id} terminal inside the window: state={} error={:?} received={} throttle_wait_ns={}",
                g.label,
                t.state.as_str(),
                t.error,
                t.received,
                e.budget().throttle_wait(*id).as_nanos()
            );
        }
        rows.push(serde_json::json!({
            "label": g.label,
            "scopes": g.scopes.iter().map(|s| format!("{s:?}")).collect::<Vec<_>>(),
            "tasks": g.tasks,
            "rate_bytes_per_sec": g.rate,
            "read_quantum_R": R,
            "warmup_ns": warmup.as_nanos() as u64,
            "t0_ns_since_epoch": t0.duration_since(epoch).as_nanos() as u64,
            "t1_ns_since_epoch": t1.duration_since(epoch).as_nanos() as u64,
            "window_ns": t_ns,
            "window_attempt": attempt,
            "witness_ticks": witness_ticks,
            "witness_max_gap_ns": witness_max_gap_ns,
            "revision_start": revision_start,
            "revision_end": revision_end,
            "committed_start": c0[i],
            "committed_end": c1[i],
            "committed_delta": dc,
            "received_start": r0[i],
            "received_end": r1[i],
            "received_delta": dr,
            "integrated_allowance": allowance,
            "ceiling": ceiling,
            "expected_share_bytes_per_sec": g.share,
            "work_conservation_floor": floor,
            "min_efficiency_pct": MIN_EFFICIENCY_PCT,
            "measured_efficiency_pct": if share_allowance == 0 { 0 } else { dc * 100 / share_allowance },
            "measured_bytes_per_sec": (dc as f64) * 1e9 / (t_ns as f64),
            "independent_bytes_per_sec": (dr as f64) * 1e9 / (t_ns as f64),
        }));
    }
    rows
}

fn task_outcome(e: &Engine, id: u64) -> serde_json::Value {
    let t = e.task(id).unwrap();
    let stored = e.store().get_task(id).unwrap().unwrap();
    let file = Path::new(&t.final_path);
    let (file_len, file_sha256) = if file.exists() {
        let bytes = std::fs::read(file).unwrap();
        (Some(bytes.len()), Some(sha(&bytes)))
    } else {
        (None, None)
    };
    serde_json::json!({
        "id": id,
        "state": t.state.as_str(),
        "error": t.error,
        "attempts": t.attempts,
        "segment_retry": t.segment_retry.as_ref().map(|r| r.attempt),
        "segments_done": t.segments_done,
        "segments_total": t.segments_total,
        "received": t.received,
        "total_size": t.total_size,
        "transport": format!("{:?}", t.transport),
        "transport_summary": format!("{:?}", t.transport_summary),
        "computed_hash": t.computed_hash,
        "expected_hash": t.expected_hash,
        "file_len": file_len,
        "file_sha256": file_sha256,
        "durable_state": stored.state.as_str(),
        "throttle_wait_ns": e.budget().throttle_wait(id).as_nanos() as u64,
    })
}

/// The planner cuts at most `segments_per_task` pieces and never below the
/// 64 KiB `min_segment_bytes` floor, so a small payload is a single segment.
fn planned_segments(size: usize) -> u32 {
    ((size as u64 / 65536).max(1).min(SEGMENTS as u64)) as u32
}

fn expect_complete(v: &serde_json::Value, size: usize, transport: &str) {
    assert_eq!(v["state"], "completed", "{v}");
    assert_eq!(v["durable_state"], "completed", "{v}");
    assert_eq!(v["file_len"], serde_json::json!(size), "{v}");
    assert_eq!(
        v["file_sha256"],
        serde_json::json!(expected_sha(size)),
        "{v}"
    );
    assert_eq!(
        v["computed_hash"],
        serde_json::json!(expected_sha(size)),
        "{v}"
    );
    assert_eq!(v["received"], serde_json::json!(size as u64), "{v}");
    assert_eq!(v["transport"], transport, "{v}");
    let segs = serde_json::json!(planned_segments(size));
    assert_eq!(v["segments_total"], segs, "{v}");
    assert_eq!(v["segments_done"], segs, "{v}");
}

// ---------------------------------------------------------------------------
// 3 protocols x 3 scopes, 3 tasks x 8 segments, >= 20 s after warmup.
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn real_segmented_measurement_battery() {
    let _guard = serial().lock().await;
    let mut windows = Vec::new();

    for proto in [Proto::H1, Proto::H2, Proto::H3] {
        for scope in ["per_file", "app_aggregate", "queue_aggregate"] {
            let rig = Rig::start(proto, SIZE_BATTERY, TASKS, None, |_| {}).await;
            let b = rig.budget();
            let groups: Vec<Group> = match scope {
                "per_file" => rig
                    .ids
                    .iter()
                    .enumerate()
                    .map(|(i, id)| Group {
                        label: format!("{}:{scope}:file{i}", proto.label()),
                        scopes: vec![Scope::File(*id)],
                        tasks: vec![*id],
                        rate: FILE_RATE,
                        share: FILE_RATE,
                    })
                    .collect(),
                "app_aggregate" => vec![Group {
                    label: format!("{}:{scope}", proto.label()),
                    scopes: vec![Scope::App],
                    tasks: rig.ids.clone(),
                    rate: AGG_RATE,
                    share: AGG_RATE,
                }],
                _ => vec![Group {
                    label: format!("{}:{scope}", proto.label()),
                    scopes: vec![Scope::Queue(QUEUE_ID)],
                    tasks: rig.ids.clone(),
                    rate: AGG_RATE,
                    share: AGG_RATE,
                }],
            };
            let policy = match scope {
                "per_file" => per_file_policy(),
                "app_aggregate" => app_policy(),
                _ => queue_policy(&rig.ids),
            };
            b.set_policies(policy);
            let revision = b.policies().revision;
            assert!(b.is_active(), "{scope} policy did not activate the service");
            // Sizing law (T4 completion race): the workload must outlive
            // the worst-case measurement exposure - every witness retry
            // re-measures on the same live transfers, so the budget is
            // MAX_WINDOW_ATTEMPTS full warmup+window cycles plus one
            // window of margin. A fixture that breaks this law fails
            // here, named as a fixture error, instead of letting the
            // steady-state assert blame the engine for a transfer that
            // simply finished.
            let exposure_s = (MAX_WINDOW_ATTEMPTS as u64) * ((WARMUP + WINDOW).as_secs()) + WINDOW.as_secs();
            for g in &groups {
                let total = (g.tasks.len() as u64) * (SIZE_BATTERY as u64);
                assert!(
                    total > g.rate * exposure_s,
                    "{}: fixture mis-sized: workload {total}B drains in {}s at rate {} but worst-case measurement exposure is {exposure_s}s",
                    g.label,
                    total / g.rate,
                    g.rate
                );
            }
            rig.launch();

            let rows = measure_window(&rig.engine, &groups, WARMUP, WINDOW).await;

            for id in &rig.ids {
                // Settle law: the post-window remainder drains at the
                // measurement rate (~5.1 MiB at 40 KiB/s is ~127 s),
                // past the shared 120 s settle budget; this battery
                // waits 300 s. What is asserted after settling - the
                // exact charged-vs-delivered accounting - is unchanged.
                settled_within(&rig.engine, *id, Some(SIZE_BATTERY as u64), Duration::from_secs(300)).await;
            }
            // Sample final counters only after every task settles. Sampling at
            // the measurement-window boundary would compare a partial charged
            // total with the final delivered total now that transfers survive.
            // Separate labels: a disabled scope must never be charged.
            let app_total = b.committed_bytes(Scope::App);
            let queue_total = b.committed_bytes(Scope::Queue(QUEUE_ID));
            let file_total: u64 = rig
                .ids
                .iter()
                .map(|id| b.committed_bytes(Scope::File(*id)))
                .sum();
            match scope {
                "per_file" => {
                    assert_eq!(app_total, 0, "disabled app scope charged");
                    assert_eq!(queue_total, 0, "disabled queue scope charged");
                    assert!(file_total > 0);
                }
                "app_aggregate" => {
                    assert_eq!(file_total, 0, "disabled file scope charged");
                    assert_eq!(queue_total, 0, "disabled queue scope charged");
                    assert!(app_total > 0);
                }
                _ => {
                    assert_eq!(app_total, 0, "disabled app scope charged");
                    assert_eq!(file_total, 0, "disabled file scope charged");
                    assert!(queue_total > 0);
                }
            }
            let mut outcomes = Vec::new();
            for id in &rig.ids {
                let v = task_outcome(&rig.engine, *id);
                expect_complete(&v, SIZE_BATTERY, proto.transport());
                assert_eq!(v["attempts"], serde_json::json!(0), "{v}");
                assert_eq!(v["segment_retry"], serde_json::Value::Null, "{v}");
                outcomes.push(v);
            }
            // The payload really travelled on the asserted protocol: at least
            // one origin request per segment, counted by that origin alone.
            let origin_requests = rig.origin_requests();
            assert!(
                origin_requests >= SEGMENTS as usize,
                "{} {scope}: only {origin_requests} origin requests for {SEGMENTS} segments",
                proto.label()
            );
            let grand: u64 = rig
                .ids
                .iter()
                .map(|id| rig.engine.task(*id).unwrap().received)
                .sum();
            assert_eq!(grand, (SIZE_BATTERY * TASKS) as u64);
            assert_eq!(app_total + queue_total + file_total, grand);

            windows.push(serde_json::json!({
                "protocol": proto.label(),
                "scope": scope,
                "policy_revision": revision,
                "tasks": TASKS,
                "segments_per_task": SEGMENTS,
                "payload_bytes": SIZE_BATTERY,
                "origin_requests": origin_requests,
                "windows": rows,
                "outcomes": outcomes,
                "committed_app": app_total,
                "committed_queue": queue_total,
                "committed_file_total": file_total,
                "delivered_total": grand,
            }));
            rig.close().await;
        }
    }
    assert_eq!(windows.len(), 9);
    emit("measurement", serde_json::json!({ "windows": windows }));
}

// ---------------------------------------------------------------------------
// Composed caps: one delivery charged once to each distinct applicable scope.
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn composed_caps_charge_each_scope_once() {
    let _guard = serial().lock().await;
    let rig = Rig::start(Proto::H1, SIZE_MID_WINDOWED, TASKS, None, |_| {}).await;
    let b = rig.budget();
    b.set_policies(SpeedPolicies {
        default_file: Cap::capped(64 * 1024).unwrap(),
        app: Cap::capped(AGG_RATE).unwrap(),
        ..Default::default()
    });
    let revision = b.policies().revision;
    rig.launch();

    let groups = vec![
        Group {
            label: "composed:app".into(),
            scopes: vec![Scope::App],
            tasks: rig.ids.clone(),
            rate: AGG_RATE,
            share: AGG_RATE,
        },
        Group {
            label: "composed:file0".into(),
            scopes: vec![Scope::File(rig.ids[0])],
            tasks: vec![rig.ids[0]],
            rate: 64 * 1024,
            // The app cap binds first, so the fair share is a third of it.
            share: AGG_RATE / TASKS as u64,
        },
    ];
    let rows = measure_window(&rig.engine, &groups, WARMUP, Duration::from_secs(8)).await;

    for id in &rig.ids {
        settled_within(&rig.engine, *id, Some(SIZE_MID_WINDOWED as u64), Duration::from_secs(300)).await;
    }
    let app = b.committed_bytes(Scope::App);
    let files: Vec<u64> = rig
        .ids
        .iter()
        .map(|id| b.committed_bytes(Scope::File(*id)))
        .collect();
    let file_sum: u64 = files.iter().sum();
    let delivered: u64 = rig
        .ids
        .iter()
        .map(|id| rig.engine.task(*id).unwrap().received)
        .sum();
    assert_eq!(delivered, (SIZE_MID_WINDOWED * TASKS) as u64);
    // Each byte is charged exactly once per distinct scope, never twice to the
    // same scope: the file budgets and the app budget see the same delivery.
    assert_eq!(app, delivered, "app scope did not see every delivered byte");
    assert_eq!(
        file_sum, delivered,
        "file scopes did not see every delivered byte"
    );
    assert_eq!(b.committed_bytes(Scope::Queue(QUEUE_ID)), 0);
    let mut outcomes = Vec::new();
    for id in &rig.ids {
        let v = task_outcome(&rig.engine, *id);
        expect_complete(&v, SIZE_MID_WINDOWED, Proto::H1.transport());
        outcomes.push(v);
    }
    emit(
        "composed",
        serde_json::json!({
            "policy_revision": revision,
            "windows": rows,
            "committed_app": app,
            "committed_files": files,
            "delivered": delivered,
            "outcomes": outcomes,
        }),
    );
    rig.close().await;
}

// ---------------------------------------------------------------------------
// Unlimited file override bypasses only the file default, never the aggregate.
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn unlimited_file_override_obeys_app_cap() {
    let _guard = serial().lock().await;
    let rig = Rig::start(Proto::H1, SIZE_MID_WINDOWED, TASKS, None, |_| {}).await;
    let b = rig.budget();
    let free = rig.ids[0];
    // Two capped members demand 48 KiB/s, so the unlimited one draws the
    // remaining ~32 KiB/s: faster than the default, still bound by the app cap,
    // and slow enough that no task finishes inside the measurement window.
    const FILE_DEFAULT: u64 = 24 * 1024;
    const APP: u64 = 80 * 1024;
    b.set_policies(SpeedPolicies {
        default_file: Cap::capped(FILE_DEFAULT).unwrap(),
        app: Cap::capped(APP).unwrap(),
        file: HashMap::from([(free, FileLimit::Unlimited)]),
        ..Default::default()
    });
    let revision = b.policies().revision;
    rig.launch();

    let rows = measure_window(
        &rig.engine,
        &[Group {
            label: "override:app".into(),
            scopes: vec![Scope::App],
            tasks: rig.ids.clone(),
            rate: APP,
            share: APP,
        }],
        WARMUP,
        Duration::from_secs(8),
    )
    .await;

    // The override really freed the file default, and the aggregate still bit.
    let free_received = rig.engine.task(free).unwrap().received;
    for id in &rig.ids[1..] {
        assert!(
            free_received > rig.engine.task(*id).unwrap().received,
            "Unlimited override did not outrun the file default"
        );
    }
    assert!(
        b.throttle_wait(free) > Duration::ZERO,
        "Unlimited task never waited on the aggregate cap"
    );

    for id in &rig.ids {
        settled_within(&rig.engine, *id, Some(SIZE_MID_WINDOWED as u64), Duration::from_secs(300)).await;
    }
    let delivered: u64 = rig
        .ids
        .iter()
        .map(|id| rig.engine.task(*id).unwrap().received)
        .sum();
    assert_eq!(delivered, (SIZE_MID_WINDOWED * TASKS) as u64);
    assert_eq!(b.committed_bytes(Scope::App), delivered);
    // Unlimited selects no file bucket at all; the other two keep the default.
    assert_eq!(
        b.committed_bytes(Scope::File(free)),
        0,
        "Unlimited task was charged a file budget"
    );
    for id in &rig.ids[1..] {
        assert_eq!(b.committed_bytes(Scope::File(*id)), SIZE_MID_WINDOWED as u64);
    }
    let mut outcomes = Vec::new();
    for id in &rig.ids {
        let v = task_outcome(&rig.engine, *id);
        expect_complete(&v, SIZE_MID_WINDOWED, Proto::H1.transport());
        outcomes.push(v);
    }
    emit(
        "override",
        serde_json::json!({
            "policy_revision": revision,
            "windows": rows,
            "unlimited_task": free,
            "file_default_rate": FILE_DEFAULT,
            "app_rate": APP,
            "unlimited_received_in_window": free_received,
            "unlimited_throttle_wait_ns": b.throttle_wait(free).as_nanos() as u64,
            "delivered": delivered,
            "outcomes": outcomes,
        }),
    );
    rig.close().await;
}

// ---------------------------------------------------------------------------
// Sizing-law regression: a windowed workload must outlive the FULL
// attempt budget at its fastest allowed drain. This pins the round-7
// gate failure (the old SIZE_MID exhausted during an attempt-2 retry)
// as a sizing invariant. With the capped siblings pinned to 1 KiB/s,
// the unlimited file draws ~the whole 80 KiB/s app aggregate for the
// entire worst-case exposure E = MAX_WINDOW_ATTEMPTS x (WARMUP +
// window) + window, and still must not finish. On the old 512 KiB
// sizing the free file completed in ~7 s (RED); on SIZE_MID_WINDOWED
// it reaches ~4160 KiB of 5120 KiB (GREEN). Deterministic by design:
// invalidation itself is environmental and cannot be forced from
// inside a test, so the case pins the invariant that makes
// invalidation harmless.
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn windowed_workloads_survive_full_attempt_exposure() {
    let _guard = serial().lock().await;
    let rig = Rig::start(Proto::H1, SIZE_MID_WINDOWED, TASKS, None, |_| {}).await;
    let b = rig.budget();
    let free = rig.ids[0];
    const APP: u64 = 80 * 1024;
    let mut files = HashMap::from([(free, FileLimit::Unlimited)]);
    for id in &rig.ids[1..] {
        files.insert(*id, FileLimit::capped(1024).unwrap());
    }
    b.set_policies(SpeedPolicies {
        default_file: Cap::capped(24 * 1024).unwrap(),
        app: Cap::capped(APP).unwrap(),
        file: files,
        ..Default::default()
    });
    rig.launch();
    // The full worst-case exposure, expressed from the law's own
    // constants: every attempt's warmup + window, plus the last window.
    let window = Duration::from_secs(8);
    let exposure = Duration::from_secs(
        MAX_WINDOW_ATTEMPTS as u64 * (WARMUP.as_secs() + window.as_secs())
            + window.as_secs(),
    );
    tokio::time::sleep(exposure).await;
    let free_received = rig.engine.task(free).unwrap().received;
    // Vacuity guard: the drain really ran near the worst case (load can
    // only slow delivery, never push it past the cap).
    assert!(
        free_received >= APP * exposure.as_secs() / 2,
        "exposure drain too slow to prove the sizing law: {} bytes in {:?}",
        free_received,
        exposure
    );
    for id in &rig.ids {
        let received = rig.engine.task(*id).unwrap().received;
        assert!(
            received < SIZE_MID_WINDOWED as u64,
            "task {} exhausted its workload inside the full attempt exposure ({} >= {})",
            id,
            received,
            SIZE_MID_WINDOWED
        );
    }
    rig.close().await;
}

// ---------------------------------------------------------------------------
// Live cap up/down/off and repeated edits integrate the piecewise rate; no edit
// mints a fresh burst.
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn live_cap_edits_integrate_piecewise_rate() {
    let _guard = serial().lock().await;
    let rig = Rig::start(Proto::H1, SIZE, 1, None, |_| {}).await;
    let id = rig.ids[0];
    let b = rig.budget();
    let scope = Scope::File(id);

    // (rate, hold) phases. The first hold includes the warmup so the cumulative
    // integral covers every delivered byte from launch. After the last phase the
    // cap is disabled and the remainder must drain unthrottled.
    let phases: [(u64, Duration); 3] = [
        (32 * 1024, WARMUP + Duration::from_secs(4)),
        (96 * 1024, Duration::from_secs(4)),
        (16 * 1024, Duration::from_secs(4)),
    ];
    b.set_policies(SpeedPolicies {
        default_file: Cap::capped(phases[0].0).unwrap(),
        ..Default::default()
    });
    let start = Instant::now();
    rig.launch();

    let mut last = 0u64;
    let mut integrated = 0u64;
    let mut marks = Vec::new();
    let mut revisions = vec![b.policies().revision];
    for (i, (rate, hold)) in phases.iter().enumerate() {
        if i > 0 {
            // Repeated rapid edits at one boundary must not mint credit either.
            for _ in 0..3 {
                b.set_policies(SpeedPolicies {
                    default_file: Cap::capped(*rate).unwrap(),
                    ..Default::default()
                });
                revisions.push(b.policies().revision);
            }
        }
        let t0 = Instant::now();
        tokio::time::sleep(*hold).await;
        let t1 = Instant::now();
        let now = b.committed_bytes(scope);
        let dt = t1.duration_since(t0).as_nanos() as u64;
        let delta = now - last;
        let allowance = rate * dt / 1_000_000_000;
        // An edit clamps credit to the NEW capacity, so a phase carries at most
        // its own rate, never a fresh full bucket from the edit.
        let ceiling = allowance + rate + R;
        assert!(
            delta <= ceiling,
            "phase r={rate}: delivered {delta} over {dt}ns exceeds {ceiling}"
        );
        integrated += allowance;
        marks.push(serde_json::json!({
            "rate": rate,
            "hold_ns": dt,
            "committed_delta": delta,
            "integrated_allowance": allowance,
            "phase_ceiling": ceiling,
            "revision": b.policies().revision,
        }));
        last = now;
    }
    // Cumulative bound over the whole piecewise run: integral of the rate plus
    // at most one current capacity plus one read buffer. No per-edit reset.
    let elapsed = start.elapsed().as_nanos() as u64;
    let final_rate = phases.last().unwrap().0;
    let cumulative_ceiling = integrated + final_rate + R;
    let cumulative = b.committed_bytes(scope);
    assert!(
        cumulative <= cumulative_ceiling,
        "cumulative {cumulative} exceeds piecewise ceiling {cumulative_ceiling} over {elapsed}ns"
    );

    b.set_policies(SpeedPolicies::default());
    let off_revision = b.policies().revision;
    assert!(
        !b.is_active(),
        "disabling every scope left the service active"
    );
    settled(&rig.engine, id, Some(SIZE as u64)).await;
    let v = task_outcome(&rig.engine, id);
    expect_complete(&v, SIZE, Proto::H1.transport());
    assert_eq!(v["attempts"], serde_json::json!(0), "{v}");
    assert_eq!(v["segment_retry"], serde_json::Value::Null, "{v}");
    // Cap-off is a real bypass, not an accounting rewrite: bytes delivered
    // before disable stay charged, while the unthrottled remainder is not
    // retroactively added to the disabled scope.
    let committed_after_off = b.committed_bytes(scope);
    assert!(
        committed_after_off >= cumulative,
        "{committed_after_off} < {cumulative}"
    );
    assert!(
        committed_after_off < SIZE as u64,
        "cap-off remainder was charged after the service was disabled"
    );
    emit(
        "live_edits",
        serde_json::json!({
            "phases": marks,
            "revisions": revisions,
            "off_revision": off_revision,
            "integrated_allowance": integrated,
            "cumulative_committed": cumulative,
            "cumulative_ceiling": cumulative_ceiling,
            "committed_after_off": committed_after_off,
            "uncharged_after_off": SIZE as u64 - committed_after_off,
            "elapsed_ns": elapsed,
            "outcome": v,
        }),
    );
    rig.close().await;
}

// ---------------------------------------------------------------------------
// A tiny real limit still progresses: a 1-byte-scale grant must never wait for
// an impossible 64 KiB permit.
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn tiny_real_limit_progresses() {
    let _guard = serial().lock().await;
    const TINY: usize = 16 * 1024;
    const RATE: u64 = 1024;
    let rig = Rig::start(Proto::H1, TINY, 1, None, |_| {}).await;
    let id = rig.ids[0];
    let b = rig.budget();
    b.set_policies(SpeedPolicies {
        default_file: Cap::capped(RATE).unwrap(),
        ..Default::default()
    });
    let revision = b.policies().revision;
    rig.launch();

    // First delivery is awaited, not assumed at a fixed 3 s: on a loaded
    // host the engine's workers can be descheduled past any fixed sleep
    // (T4 asymmetric starvation, reference machine, 2026-12-08). The burst ceiling
    // uses the measured elapsed time (never less than the original 3 s
    // observation period), so the check keeps its strength on an honest
    // clock.
    let t_start = Instant::now();
    wait_for("first tiny-cap delivery", Duration::from_secs(30), || {
        rig.engine.task(id).unwrap().received > 0
    })
    .await;
    let elapsed_s = t_start.elapsed().as_secs().max(3);
    let early = rig.engine.task(id).unwrap().received;
    assert!(early > 0, "tiny cap delivered nothing after {elapsed_s} s");
    assert!(
        early <= RATE * elapsed_s + RATE + R,
        "tiny cap burst {early} exceeds allowance"
    );
    let waited = b.throttle_wait(id);
    assert!(
        waited > Duration::ZERO,
        "tiny cap never recorded a throttle wait"
    );

    settled(&rig.engine, id, Some(TINY as u64)).await;
    let v = task_outcome(&rig.engine, id);
    expect_complete(&v, TINY, Proto::H1.transport());
    assert_eq!(
        v["attempts"],
        serde_json::json!(0),
        "limit wait spent a retry: {v}"
    );
    assert_eq!(v["segment_retry"], serde_json::Value::Null, "{v}");
    assert_eq!(b.committed_bytes(Scope::File(id)), TINY as u64);
    emit(
        "tiny",
        serde_json::json!({
            "policy_revision": revision,
            "rate": RATE,
            "payload_bytes": TINY,
            "received_early": early,
            "first_delivery_elapsed_s": elapsed_s,
            "throttle_wait_ns": waited.as_nanos() as u64,
            "outcome": v,
        }),
    );
    rig.close().await;
}

// ---------------------------------------------------------------------------
// Queue membership switch, pause and cap-disable wake budget sleepers without
// spinning or false retries. Per-queue Stop itself rides B1.
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn queue_membership_and_pause_wake_budget_sleepers() {
    let _guard = serial().lock().await;
    let rig = Rig::start(Proto::H1, SIZE_MID, TASKS, None, |_| {}).await;
    let b = rig.budget();
    b.set_policies(SpeedPolicies {
        queue: HashMap::from([(QUEUE_ID, Cap::capped(4096).unwrap())]),
        membership: rig.ids.iter().map(|id| (*id, QUEUE_ID)).collect(),
        ..Default::default()
    });
    rig.launch();
    wait_for("budget sleepers", Duration::from_secs(20), || {
        b.waiter_count() > 0
    })
    .await;
    let asleep = b.waiter_count();
    wait_for("pre-switch queue charged", Duration::from_secs(30), || {
        b.committed_bytes(Scope::Queue(QUEUE_ID)) > 0
    })
    .await;

    // Pause every member: the waiters must drain, not spin.
    for id in &rig.ids {
        rig.engine.pause(*id).unwrap();
    }
    wait_for("waiters drained on pause", Duration::from_secs(20), || {
        b.waiter_count() == 0
    })
    .await;
    for id in &rig.ids {
        wait_for("paused state", Duration::from_secs(20), || {
            rig.engine.task(*id).unwrap().state == TaskState::Paused
        })
        .await;
    }
    let paused_committed = b.committed_bytes(Scope::Queue(QUEUE_ID));
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(
        b.committed_bytes(Scope::Queue(QUEUE_ID)),
        paused_committed,
        "paused tasks kept consuming credit"
    );
    assert_eq!(b.waiter_count(), 0);

    // Membership switch to a second queue publishes atomically and wakes.
    const OTHER: u64 = 9;
    b.set_policies(SpeedPolicies {
        queue: HashMap::from([
            (QUEUE_ID, Cap::capped(4096).unwrap()),
            (OTHER, Cap::capped(4096).unwrap()),
        ]),
        membership: rig.ids.iter().map(|id| (*id, OTHER)).collect(),
        ..Default::default()
    });
    let switch_revision = b.policies().revision;
    for id in &rig.ids {
        rig.engine.resume(*id).unwrap();
    }
    wait_for("sleepers after switch", Duration::from_secs(20), || {
        b.waiter_count() > 0
    })
    .await;
    let switched = b.waiter_count();
    wait_for("post-switch queue charged", Duration::from_secs(30), || {
        b.committed_bytes(Scope::Queue(OTHER)) > 0
    })
    .await;

    // Raise both caps: the sleepers wake and the remainder drains promptly.
    // The scopes stay capped, so every byte is still charged exactly once and
    // the accounting below is exact. Cap-disable wake is proven by live_edits.
    b.set_policies(SpeedPolicies {
        queue: HashMap::from([
            (QUEUE_ID, Cap::capped(RELEASE).unwrap()),
            (OTHER, Cap::capped(RELEASE).unwrap()),
        ]),
        membership: rig.ids.iter().map(|id| (*id, OTHER)).collect(),
        ..Default::default()
    });
    let release_revision = b.policies().revision;
    wait_for(
        "waiters drained on release",
        Duration::from_secs(20),
        || b.waiter_count() == 0,
    )
    .await;
    for id in &rig.ids {
        settled(&rig.engine, *id, Some(SIZE_MID as u64)).await;
    }
    let mut outcomes = Vec::new();
    for id in &rig.ids {
        let v = task_outcome(&rig.engine, *id);
        expect_complete(&v, SIZE_MID, Proto::H1.transport());
        assert_eq!(
            v["attempts"],
            serde_json::json!(0),
            "wake spent a retry: {v}"
        );
        assert_eq!(v["segment_retry"], serde_json::Value::Null, "{v}");
        outcomes.push(v);
    }
    // Every delivered byte was charged to exactly one queue bucket: the old one
    // before the atomic membership switch, the new one after it.
    let q_old = b.committed_bytes(Scope::Queue(QUEUE_ID));
    let q_new = b.committed_bytes(Scope::Queue(OTHER));
    assert_eq!(
        q_old + q_new,
        (SIZE_MID * TASKS) as u64,
        "queue scopes did not account for every delivered byte"
    );
    assert!(q_old > 0, "the pre-switch queue was never charged");
    assert!(q_new > 0, "the post-switch queue was never charged");
    emit(
        "queue_wake",
        serde_json::json!({
            "waiters_asleep": asleep,
            "waiters_after_switch": switched,
            "switch_revision": switch_revision,
            "release_revision": release_revision,
            "committed_at_pause": paused_committed,
            "committed_queue_old": q_old,
            "committed_queue_new": q_new,
            "outcomes": outcomes,
        }),
    );
    rig.close().await;
}

// ---------------------------------------------------------------------------
// Cancellation while asleep on a budget wait, and after a grant was committed.
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cancel_while_asleep_and_after_grant() {
    let _guard = serial().lock().await;
    let rig = Rig::start(Proto::H1, SIZE_MID, TASKS, None, |_| {}).await;
    let b = rig.budget();
    b.set_policies(SpeedPolicies {
        default_file: Cap::capped(1024).unwrap(),
        ..Default::default()
    });
    rig.launch();
    wait_for("budget sleepers", Duration::from_secs(20), || {
        b.waiter_count() > 0
    })
    .await;

    let asleep_id = rig.ids[0];
    rig.engine.cancel(asleep_id).unwrap();
    wait_for("cancel while asleep", Duration::from_secs(30), || {
        rig.engine.task(asleep_id).unwrap().state == TaskState::Canceled
    })
    .await;
    let asleep_received = rig.engine.task(asleep_id).unwrap().received;

    // Let a second task actually commit a grant, then cancel it.
    let granted_id = rig.ids[1];
    wait_for("committed grant", Duration::from_secs(30), || {
        b.committed_bytes(Scope::File(granted_id)) > 0
    })
    .await;
    let granted = b.committed_bytes(Scope::File(granted_id));
    rig.engine.cancel(granted_id).unwrap();
    wait_for("cancel after grant", Duration::from_secs(30), || {
        rig.engine.task(granted_id).unwrap().state == TaskState::Canceled
    })
    .await;

    // The survivor keeps running; raise the cap so it finishes promptly while
    // every remaining byte is still charged to its file scope.
    b.set_policies(SpeedPolicies {
        default_file: Cap::capped(RELEASE).unwrap(),
        ..Default::default()
    });
    let survivor = rig.ids[2];
    settled(&rig.engine, survivor, Some(SIZE_MID as u64)).await;
    wait_for("waiters released", Duration::from_secs(20), || {
        b.waiter_count() == 0
    })
    .await;

    let mut outcomes = Vec::new();
    for id in &rig.ids {
        let v = task_outcome(&rig.engine, *id);
        outcomes.push(v);
    }
    assert_eq!(outcomes[0]["state"], "canceled", "{}", outcomes[0]);
    assert_eq!(outcomes[1]["state"], "canceled", "{}", outcomes[1]);
    assert_eq!(outcomes[2]["state"], "completed", "{}", outcomes[2]);
    assert_eq!(
        outcomes[2]["file_sha256"],
        serde_json::json!(expected_sha(SIZE_MID))
    );
    for v in &outcomes {
        assert_eq!(
            v["attempts"],
            serde_json::json!(0),
            "cancel spent a retry: {v}"
        );
        assert_eq!(v["segment_retry"], serde_json::Value::Null, "{v}");
    }
    // A committed grant stays charged; an uncommitted one is refunded, never
    // double-counted.
    assert!(b.committed_bytes(Scope::File(granted_id)) >= granted);
    assert_eq!(b.committed_bytes(Scope::File(survivor)), SIZE_MID as u64);
    emit(
        "cancel",
        serde_json::json!({
            "asleep_received": asleep_received,
            "granted_before_cancel": granted,
            "outcomes": outcomes,
        }),
    );
    rig.close().await;
}

// ---------------------------------------------------------------------------
// A genuinely stalled origin still times out while other tasks are throttled;
// limit-induced waits never spend retry allowance.
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn stalled_origin_fails_while_throttled_tasks_complete() {
    let _guard = serial().lock().await;
    let mut leg_attempt = 0u32;
    loop {
        leg_attempt += 1;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let healthy_a = PlainOrigin::start(SIZE_MID);
    let healthy_b = PlainOrigin::start(SIZE_MID);
    let stalled = PlainOrigin::start_stalled(
        SIZE_MID,
        Stall {
            lo: 0,
            hi: SIZE_MID as u64 - 1,
            hold: Duration::from_secs(9),
            limit: 64,
        },
    );
    let mut s = settings(root, Proto::H1);
    s.max_retries = 0;
    let engine = EngineBuilder::new()
        .paths(paths(root))
        .settings(s)
        .build()
        .unwrap();
    let b = engine.budget();
    b.set_policies(app_policy());
    let hash = ExpectedHash::new(HashAlgo::Sha256, expected_sha(SIZE_MID)).unwrap();
    let mut ids = Vec::new();
    for (i, url) in [
        healthy_a.url.clone(),
        healthy_b.url.clone(),
        stalled.url.clone(),
    ]
    .into_iter()
    .enumerate()
    {
        ids.push(
            engine
                .add(
                    AddRequest::new(url)
                        .filename(format!("stall-{i}.bin"))
                        .segments(SEGMENTS)
                        .expected_hash(hash.clone())
                        .start_paused(true),
                )
                .unwrap(),
        );
    }
    // Host-attribution witness (T4 round 4): a 3 s pre-roll measures
    // this host's witness cadence. If the leg then overruns its stall
    // deadline while the witness's duty is degraded, the overrun is
    // attributed to the host and the leg re-runs on the shared attempt
    // budget instead of asserting on host time; on a duty-healthy leg
    // the deadline assert below fires at full strength.
    let witness = StarvationWitness::start();
    let preroll_ticks0 = witness.ticks();
    let preroll_start = Instant::now();
    tokio::time::sleep(Duration::from_secs(3)).await;
    let preroll_tps = (witness.ticks() - preroll_ticks0) as f64 * 1e9
        / (preroll_start.elapsed().as_nanos() as u64).max(1) as f64;
    witness.reset_max_gap();
    let leg_ticks0 = witness.ticks();
    let leg_start = Instant::now();
    for id in &ids {
        engine.resume(*id).unwrap();
    }

    let fail_id = ids[2];
    let t0 = Instant::now();
    settled(&engine, fail_id, None).await;
    let fail_elapsed = t0.elapsed();
    let failed = task_outcome(&engine, fail_id);
    assert_eq!(failed["state"], "failed", "{failed}");
    let error = failed["error"].as_str().unwrap_or_default().to_string();
    // All payload opens are budget-active and use the no-read-timeout client:
    // the engine's per-chunk guard is now the sole H1/H2 read guard on this
    // budgeted path, so its stall error is the only valid wording.
    assert!(
        error.contains("no data received"),
        "expected the engine per-chunk stall, got {error:?}"
    );
    // The stall timeout is 5 s; a throttle wait must not extend or mask it.
    let leg_ticks = witness.ticks() - leg_ticks0;
    let leg_ns = leg_start.elapsed().as_nanos() as u64;
    if fail_elapsed >= Duration::from_secs(20)
        && !StarvationWitness::window_valid(leg_ticks, witness.max_gap_ns(), leg_ns, preroll_tps)
        && leg_attempt < MAX_WINDOW_ATTEMPTS
    {
        eprintln!(
            "stalled_origin: leg attempt {leg_attempt} overran with degraded witness duty (ticks {leg_ticks}, max gap {}ms over {}s) - re-running leg",
            witness.max_gap_ns() / 1_000_000,
            leg_ns / 1_000_000_000
        );
        engine.shutdown();
        continue;
    }
    assert!(
        fail_elapsed < Duration::from_secs(20),
        "stalled origin took {fail_elapsed:?} to fail; budget wait masked the stall"
    );

    for id in &ids[..2] {
        settled(&engine, *id, Some(SIZE_MID as u64)).await;
    }
    let mut outcomes = vec![failed];
    for id in &ids[..2] {
        let v = task_outcome(&engine, *id);
        expect_complete(&v, SIZE_MID, Proto::H1.transport());
        assert_eq!(
            v["attempts"],
            serde_json::json!(0),
            "throttle wait spent a retry: {v}"
        );
        assert_eq!(v["segment_retry"], serde_json::Value::Null, "{v}");
        assert!(
            b.throttle_wait(*id) > Duration::ZERO,
            "healthy task {id} was never throttled"
        );
        outcomes.push(v);
    }
    assert!(stalled.stall_hits.load(std::sync::atomic::Ordering::SeqCst) > 0);
    emit(
        "stalled",
        serde_json::json!({
            "fail_elapsed_ns": fail_elapsed.as_nanos() as u64,
            "stall_error": error,
            "stall_hits": stalled.stall_hits.load(std::sync::atomic::Ordering::SeqCst),
            "outcomes": outcomes,
        }),
    );
    engine.shutdown();
        break;
    }
}

// ---------------------------------------------------------------------------
// Resume and segment retry under a cap keep the final hash and mint no burst.
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn resume_and_retry_keep_hashes_under_cap() {
    let _guard = serial().lock().await;
    // Only the last segment stalls, so the byte-0 probe and the other seven
    // segments never consume a stall hit. The first hit is the pre-pause GET,
    // which the pause aborts; the second is the post-resume GET, which times
    // out and retries; the third succeeds.
    let stall = Stall {
        lo: (SIZE_MID - SIZE_MID / SEGMENTS as usize) as u64,
        hi: SIZE_MID as u64 - 1,
        hold: Duration::from_secs(8),
        limit: 2,
    };
    let rig = Rig::start(Proto::H1, SIZE_MID, 1, Some(stall), |s| {
        s.max_retries = 3;
    })
    .await;
    let id = rig.ids[0];
    let b = rig.budget();
    b.set_policies(SpeedPolicies {
        default_file: Cap::capped(128 * 1024).unwrap(),
        ..Default::default()
    });
    let revision = b.policies().revision;
    let run_start = Instant::now();
    rig.launch();

    // Pause mid-transfer, then resume: the bucket survives, so no fresh burst.
    wait_for("progress", Duration::from_secs(30), || {
        rig.engine.task(id).unwrap().received > 65536
    })
    .await;
    let before_pause = b.committed_bytes(Scope::File(id));
    rig.engine.pause(id).unwrap();
    wait_for("paused", Duration::from_secs(30), || {
        rig.engine.task(id).unwrap().state == TaskState::Paused
    })
    .await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let while_paused = b.committed_bytes(Scope::File(id));
    assert!(while_paused >= before_pause);
    rig.engine.resume(id).unwrap();

    // Observe the retry while it is in flight; the field clears on completion.
    let mut max_segment_retry = 0u32;
    let mut max_attempts = 0u32;
    wait_for("terminal after retry", Duration::from_secs(120), || {
        let t = rig.engine.task(id).unwrap();
        if let Some(retry) = &t.segment_retry {
            max_segment_retry = max_segment_retry.max(retry.attempt);
        }
        max_attempts = max_attempts.max(t.attempts);
        t.state.is_terminal()
    })
    .await;
    settled(&rig.engine, id, Some(SIZE_MID as u64)).await;
    let elapsed = run_start.elapsed().as_nanos() as u64;
    let v = task_outcome(&rig.engine, id);
    expect_complete(&v, SIZE_MID, Proto::H1.transport());
    let committed = b.committed_bytes(Scope::File(id));
    // Retransmitted payload is charged again, so committed >= delivered; the
    // ceiling still holds over the whole run including the pause and the retry.
    assert!(committed >= SIZE_MID as u64);
    let ceiling = 128 * 1024 * elapsed / 1_000_000_000 + 128 * 1024 + R;
    assert!(
        committed <= ceiling,
        "retry minted a burst: committed {committed} over {elapsed}ns exceeds {ceiling}"
    );
    assert!(
        rig.plain
            .as_ref()
            .unwrap()
            .stall_hits
            .load(std::sync::atomic::Ordering::SeqCst)
            > 0,
        "the stalled region was never hit; the retry leg did not run"
    );
    assert!(
        max_segment_retry >= 1 || max_attempts >= 1,
        "stall hit but no retry was observed (segment_retry={max_segment_retry}, attempts={max_attempts})"
    );
    emit(
        "resume_retry",
        serde_json::json!({
            "policy_revision": revision,
            "committed_before_pause": before_pause,
            "committed_while_paused": while_paused,
            "committed_total": committed,
            "ceiling": ceiling,
            "elapsed_ns": elapsed,
            "max_segment_retry": max_segment_retry,
            "max_attempts": max_attempts,
            "outcome": v,
        }),
    );
    rig.close().await;
}

// ---------------------------------------------------------------------------
// Zero ready workers: no refill task, no poll loop, no spinning waiters.
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn zero_ready_workers_do_not_spin() {
    let _guard = serial().lock().await;
    let rig = Rig::start(Proto::H1, SIZE_MID, 1, None, |_| {}).await;
    let id = rig.ids[0];
    let b = rig.budget();
    b.set_policies(SpeedPolicies {
        default_file: Cap::capped(AGG_RATE).unwrap(),
        ..Default::default()
    });
    rig.launch();
    settled(&rig.engine, id, Some(SIZE_MID as u64)).await;
    wait_for("waiters released", Duration::from_secs(20), || {
        b.waiter_count() == 0
    })
    .await;

    let c0 = b.committed_bytes(Scope::File(id));
    let w0 = b.throttle_wait(id);
    let rev0 = b.policies().revision;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(
        b.waiter_count(),
        0,
        "a waiter survived with no ready worker"
    );
    assert_eq!(
        b.committed_bytes(Scope::File(id)),
        c0,
        "credit was consumed while idle"
    );
    assert_eq!(b.throttle_wait(id), w0, "throttle wait accrued while idle");
    assert_eq!(b.policies().revision, rev0);

    // An idle enabled service must also leave the hot path bypassable.
    b.set_policies(SpeedPolicies::default());
    assert!(!b.is_active());
    let v = task_outcome(&rig.engine, id);
    expect_complete(&v, SIZE_MID, Proto::H1.transport());
    emit(
        "idle",
        serde_json::json!({
            "committed_idle": c0,
            "throttle_wait_idle_ns": w0.as_nanos() as u64,
            "outcome": v,
        }),
    );
    rig.close().await;
}
