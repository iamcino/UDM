//! UDM 0.7.0 capture I1: the single wire parser (`integration_wire`) and
//! the wire v2 envelope. Acceptance cases named per RESEARCH D9:
//! A1 (v1 compat), A12 (one dispatch, in-process half; the pipe half is
//! `integration_wire_a12_pipe.rs`), A13 (unknown fields), A14 (offer
//! lease expiry drops silently).

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use usagi::error::Result;
use usagi::integration::{
    Coordinator, CoordinatorConfig, EnginePort, IntegrationClock, IntegrationIntent, MemoryStore,
    UserDecision,
};
use usagi::integration_wire::{dispatch, Offer, V2_CAPS};

const ALICE: &str = "chrome:alice-ext";
const BOB: &str = "firefox:bob-ext";
const T0: i64 = 1_700_000_000_000;

#[derive(Default)]
struct FakeEngine {
    tasks: Mutex<Vec<(String, u64, IntegrationIntent)>>,
}

impl FakeEngine {
    fn adds(&self) -> usize {
        self.tasks.lock().unwrap().len()
    }
}

impl EnginePort for FakeEngine {
    fn add_integration_task(
        &self,
        intent: &IntegrationIntent,
        tx: &str,
        _decision: Option<&UserDecision>,
    ) -> Result<u64> {
        let mut tasks = self.tasks.lock().unwrap();
        let id = 1000 + tasks.len() as u64 + 1;
        tasks.push((tx.to_string(), id, intent.clone()));
        Ok(id)
    }

    fn find_integration_task(&self, tx: &str) -> Result<Option<u64>> {
        Ok(self
            .tasks
            .lock()
            .unwrap()
            .iter()
            .find(|(t, _, _)| t == tx)
            .map(|(_, id, _)| *id))
    }
}

struct StepClock(AtomicI64);
impl StepClock {
    fn advance(&self, ms: i64) {
        self.0.fetch_add(ms, Ordering::SeqCst);
    }
}
impl IntegrationClock for StepClock {
    fn now_ms(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }
}

struct Rig {
    coordinator: Coordinator,
    engine: Arc<FakeEngine>,
    clock: Arc<StepClock>,
}

fn rig() -> Rig {
    let engine = Arc::new(FakeEngine::default());
    let clock = Arc::new(StepClock(AtomicI64::new(T0)));
    let coordinator = Coordinator::open(
        Box::new(MemoryStore::new()),
        engine.clone(),
        clock.clone(),
        CoordinatorConfig {
            lease: Duration::from_secs(60),
            allowed_callers: vec![ALICE.to_string(), BOB.to_string()],
            require_decision: false,
        },
    )
    .unwrap();
    Rig {
        coordinator,
        engine,
        clock,
    }
}

fn v1_intent() -> Value {
    json!({
        "url": "https://example.com/file.bin",
        "method": "GET",
        "filename_hint": "file.bin",
        "size_hint": 65536,
        "browser_download_id": "browser-dl-1",
        "dest_dir": null,
    })
}

fn offer(tx: &str, id: u64) -> Value {
    json!({
        "v": 2, "op": "offer", "id": id, "tx": tx,
        "source": {"engine": "chromium", "ext_version": "0.7.0", "tab_id": 812,
                   "frame_id": 0, "request_id": "9341", "download_id": "55",
                   "trigger": "download", "hold": "determining-filename"},
        "request": {"url": "https://h.example/x?sig=1", "final_url": "https://cdn.example/x.zip",
                    "method": "GET", "referrer": "https://h.example/page",
                    "user_agent": "Mozilla/5.0", "headers": [["Accept", "*/*"]],
                    "redirects": ["https://h.example/x?sig=1"]},
        "response": {"status": 200, "content_type": "application/zip",
                     "content_length": 734003200, "disposition_filename": "x.zip",
                     "accept_ranges": true, "headers": [["ETag", "\"a1\""]]},
        "hints": {"filename": "x.zip", "size": 734003200}
    })
}

/// Field case 2026-12-16 (Firefox): form POST 302-redirects to a GET-only
/// file host. The POST body belongs to the original URL; replaying it
/// against `final_url` earns HTTP 405. A POST intent therefore targets
/// the original request URL and lets the engine follow the redirect
/// (301/302/303 convert to GET there). GET intents keep `final_url`.
#[test]
fn post_intent_targets_original_url_not_redirect_final() {
    let mut post = offer("t-post-302", 1);
    post["request"]["method"] = json!("POST");
    let parsed = Offer::parse(&post).expect("offer parses");
    let intent = parsed.intent("t-post-302");
    assert_eq!(intent.url, "https://h.example/x?sig=1");
    assert_eq!(intent.method, "POST");

    let get = Offer::parse(&offer("t-get", 2)).expect("offer parses");
    assert_eq!(get.intent("t-get").url, "https://cdn.example/x.zip");
    assert_eq!(
        get.intent("t-get").original_url.as_deref(),
        Some("https://h.example/x?sig=1"),
        "kept for the day the signed address expires"
    );
    assert_eq!(intent.original_url, None);
}

/// A1: a v0.6.x extension's v1 requests produce exactly the 0.6.x reply
/// shapes (golden objects; `v:1`, no `id`, no v2 fields).
#[test]
fn a1_v1_wire_is_unchanged() {
    let r = rig();
    let c = &r.coordinator;
    assert_eq!(
        dispatch(c, ALICE, &json!({"v":1,"op":"hello"})),
        json!({"v":1,"op":"hello","status":"ok"})
    );
    let tx = "a1-tx";
    let prepared = dispatch(
        c,
        ALICE,
        &json!({"v":1,"op":"prepare","tx":tx,"intent":v1_intent(),"browser_cancelled":true}),
    );
    assert_eq!(
        prepared,
        json!({"v":1,"op":"prepare","tx":tx,"status":"prepared","state":"prepared",
               "expires_at": T0 + 60_000})
    );
    let committed = dispatch(
        c,
        ALICE,
        &json!({"v":1,"op":"commit","tx":tx,"confirm":{"browser_cancelled":true}}),
    );
    assert_eq!(
        committed,
        json!({"v":1,"op":"commit","tx":tx,"status":"committed","state":"committed",
               "task_ref":"1001","expires_at": T0 + 60_000})
    );
    assert_eq!(
        dispatch(c, ALICE, &json!({"v":1,"op":"nope","tx":tx})),
        json!({"v":1,"op":"nope","tx":tx,"status":"conflict","detail":"unknown op"})
    );
    // A v2-only op stays unknown on v1.
    assert_eq!(
        dispatch(c, ALICE, &json!({"v":1,"op":"offer","tx":"x"})),
        json!({"v":1,"op":"offer","tx":"x","status":"conflict","detail":"unknown op"})
    );
    // An unknown version answers the v1 conflict, as 0.6.x did.
    assert_eq!(
        dispatch(c, ALICE, &json!({"v":3,"op":"hello"})),
        json!({"v":1,"op":"hello","tx":"","status":"conflict","detail":"unsupported wire version"})
    );
    // v1 ignores a stray `id` (no echo).
    let reply = dispatch(c, ALICE, &json!({"v":1,"op":"query","tx":tx,"id":5}));
    assert!(reply.get("id").is_none());
    assert_eq!(reply["status"], "committed");
}

/// A2 server half: a v2 `hello` lists `offer` among its caps; the
/// extension decides the flow from this list.
#[test]
fn v2_hello_advertises_caps_and_echoes_id() {
    let r = rig();
    let reply = dispatch(
        &r.coordinator,
        ALICE,
        &json!({"v":2,"op":"hello","id":1,"ext_version":"0.7.0","engine":"chromium","caps":["offer"]}),
    );
    assert_eq!(reply["v"], 2);
    assert_eq!(reply["id"], 1);
    assert_eq!(reply["status"], "ok");
    assert_eq!(reply["caps"], json!(V2_CAPS));
    assert!(V2_CAPS.contains(&"offer"));
    assert_eq!(
        r.coordinator.reported_ext_version(ALICE).as_deref(),
        Some("0.7.0")
    );
    // A non-integer id is refused without mutation.
    let bad = dispatch(&r.coordinator, ALICE, &json!({"v":2,"op":"hello","id":"x"}));
    assert_eq!(bad["status"], "conflict");
    assert_eq!(bad["detail"], "invalid id");
}

#[test]
fn v2_hello_includes_appearance_only_when_a_source_is_set() {
    let r = rig();
    let hello = json!({"v":2,"op":"hello","id":31});
    let without = dispatch(&r.coordinator, ALICE, &hello);
    assert!(without.get("appearance").is_none());

    let appearance =
        json!({"theme":"light","theme_name":"liquid glass","frosted":true,"accent":"purple"});
    r.coordinator
        .set_appearance_source(Box::new(move || appearance.clone()));
    let with = dispatch(&r.coordinator, ALICE, &hello);
    assert_eq!(
        with["appearance"],
        json!({"theme":"light","theme_name":"liquid glass","frosted":true,"accent":"purple"})
    );
}

/// The 20 s keepalive op: an `ok` echo with the id, no state change.
#[test]
fn v2_ping_keepalive() {
    let r = rig();
    let reply = dispatch(&r.coordinator, ALICE, &json!({"v":2,"op":"ping","id":9}));
    assert_eq!(reply["op"], "ping");
    assert_eq!(reply["status"], "ok");
    assert_eq!(reply["id"], 9);
}

/// v2 carries every v1 op with `v:2` and the echoed `id`.
#[test]
fn v2_carries_v1_ops() {
    let r = rig();
    let reply = dispatch(
        &r.coordinator,
        ALICE,
        &json!({"v":2,"op":"prepare","id":9,"tx":"t2","intent":v1_intent(),"browser_cancelled":true}),
    );
    assert_eq!(reply["v"], 2);
    assert_eq!(reply["id"], 9);
    assert_eq!(reply["status"], "prepared");
    let reply = dispatch(&r.coordinator, ALICE, &json!({"v":2,"op":"bogus","id":10}));
    assert_eq!(reply["status"], "conflict");
    assert_eq!(reply["detail"], "unknown op");
    assert_eq!(reply["id"], 10);
}

/// The full v2 path: offer -> take -> release -> prepared -> commit
/// creates exactly one task from the offer's intent.
#[test]
fn v2_offer_take_release_commit() {
    let r = rig();
    let c = &r.coordinator;
    let tx = "4b1c0000-0000-4000-8000-000000000001";
    let verdict = dispatch(c, ALICE, &offer(tx, 17));
    assert_eq!(verdict["id"], 17);
    assert_eq!(verdict["status"], "verdict");
    assert_eq!(verdict["verdict"], "take");
    assert_eq!(verdict["expires_at"], T0 + 10_000);
    assert!(verdict["rule"].is_string() && verdict["reason"].is_string());
    // Offered: visible to v2 query, absent from discovery and v1 query.
    let q = dispatch(c, ALICE, &json!({"v":2,"op":"query","tx":tx}));
    assert_eq!(q["status"], "offered");
    let q1 = dispatch(c, ALICE, &json!({"v":1,"op":"query","tx":tx}));
    assert_eq!(q1["status"], "not-found");
    assert!(c.discovery(ALICE).unwrap().is_empty());
    // Another caller cannot see or release it.
    let other = dispatch(
        c,
        BOB,
        &json!({"v":2,"op":"release","tx":tx,"browser_cancelled":true}),
    );
    assert_eq!(other["status"], "expired");
    // Release without the attestation changes nothing.
    let unattested = dispatch(c, ALICE, &json!({"v":2,"op":"release","tx":tx}));
    assert_eq!(unattested["status"], "conflict");
    assert!(c.live_offer(ALICE, tx).is_some());
    let released = dispatch(
        c,
        ALICE,
        &json!({"v":2,"op":"release","id":18,"tx":tx,"browser_cancelled":true,"how":"download-erased"}),
    );
    assert_eq!(released["id"], 18);
    assert_eq!(released["status"], "prepared");
    assert_eq!(released["expires_at"], T0 + 60_000);
    // Replaying release answers the record's state, idempotently.
    let replay = dispatch(
        c,
        ALICE,
        &json!({"v":2,"op":"release","tx":tx,"browser_cancelled":true}),
    );
    assert_eq!(replay["status"], "prepared");
    let entries = c.discovery(ALICE).unwrap();
    assert_eq!(entries.len(), 1);
    let intent = entries[0].intent.clone().unwrap();
    assert_eq!(intent.url, "https://cdn.example/x.zip");
    assert_eq!(intent.filename_hint.as_deref(), Some("x.zip"));
    assert_eq!(intent.size_hint, Some(734_003_200));
    assert_eq!(intent.browser_download_id, "55");
    assert_eq!(intent.referrer.as_deref(), Some("https://h.example/page"));
    let committed = dispatch(
        c,
        ALICE,
        &json!({"v":2,"op":"commit","tx":tx,"confirm":{"browser_cancelled":true}}),
    );
    assert_eq!(committed["status"], "committed");
    assert_eq!(r.engine.adds(), 1);
}

/// An identical offer replay keeps the original deadline; a different
/// intent under the same tx conflicts; an offer for a journaled tx
/// conflicts.
#[test]
fn v2_offer_replay_and_conflict() {
    let r = rig();
    let c = &r.coordinator;
    let first = dispatch(c, ALICE, &offer("t-replay", 1));
    r.clock.advance(3_000);
    let again = dispatch(c, ALICE, &offer("t-replay", 2));
    assert_eq!(again["verdict"], "take");
    assert_eq!(again["expires_at"], first["expires_at"]);
    let mut different = offer("t-replay", 3);
    different["request"]["final_url"] = json!("https://cdn.example/other.zip");
    let conflict = dispatch(c, ALICE, &different);
    assert_eq!(conflict["status"], "conflict");
    dispatch(
        c,
        ALICE,
        &json!({"v":1,"op":"prepare","tx":"t-journal","intent":v1_intent(),"browser_cancelled":true}),
    );
    let on_journal = dispatch(c, ALICE, &offer("t-journal", 4));
    assert_eq!(on_journal["status"], "conflict");
}

/// Leave verdicts create no state at all.
#[test]
fn v2_leave_verdicts_hold_nothing() {
    let r = rig();
    let c = &r.coordinator;
    let mut ftp = offer("t-ftp", 1);
    ftp["request"]["final_url"] = json!("ftp://h.example/x.zip");
    let reply = dispatch(c, ALICE, &ftp);
    assert_eq!(reply["verdict"], "leave");
    assert_eq!(reply["reason"], "scheme");
    assert!(reply.get("expires_at").is_none());
    let mut post = offer("t-post", 2);
    post["request"]["method"] = json!("POST");
    post["request"]["body_truncated"] = json!(true);
    let reply = dispatch(c, ALICE, &post);
    assert_eq!(reply["verdict"], "leave");
    assert_eq!(reply["reason"], "not-replayable");
    assert!(c.live_offer(ALICE, "t-ftp").is_none());
    assert!(c.live_offer(ALICE, "t-post").is_none());
    let malformed = dispatch(
        c,
        ALICE,
        &json!({"v":2,"op":"offer","tx":"t-bad","request":{}}),
    );
    assert_eq!(malformed["status"], "conflict");
    assert_eq!(malformed["detail"], "invalid offer");
}

/// A13: an offer with unknown fields at every level and `v:2` is accepted;
/// the unknown fields are ignored.
#[test]
fn a13_offer_unknown_fields_ignored() {
    let r = rig();
    let mut o = offer("t-a13", 7);
    o["future_top"] = json!({"anything": [1, 2, 3]});
    o["source"]["future_source"] = json!(true);
    o["request"]["future_request"] = json!("x");
    o["response"]["future_response"] = json!(null);
    o["hints"]["future_hint"] = json!(42);
    let reply = dispatch(&r.coordinator, ALICE, &o);
    assert_eq!(reply["verdict"], "take");
    let parsed = Offer::parse(&o).expect("unknown fields must not break parsing");
    assert_eq!(parsed.effective_url(), "https://cdn.example/x.zip");
}

/// A14: `take`, then `release` never arrives within the offer lease:
/// the offered record is dropped - no task, no journal record, no
/// discovery/recovery notice - and a late release is told `expired`.
#[test]
fn a14_unreleased_offer_expires_silently() {
    let r = rig();
    let c = &r.coordinator;
    let tx = "t-a14";
    let verdict = dispatch(c, ALICE, &offer(tx, 1));
    assert_eq!(verdict["verdict"], "take");
    r.clock.advance(10_000);
    assert!(c.live_offer(ALICE, tx).is_none());
    assert!(c.discovery(ALICE).unwrap().is_empty());
    assert!(c.recovery_entries().is_empty());
    let q = dispatch(c, ALICE, &json!({"v":2,"op":"query","tx":tx}));
    assert_eq!(q["status"], "not-found");
    let late = dispatch(
        c,
        ALICE,
        &json!({"v":2,"op":"release","tx":tx,"browser_cancelled":true}),
    );
    assert_eq!(late["status"], "expired");
    assert_eq!(r.engine.adds(), 0);
    assert!(c.discovery(ALICE).unwrap().is_empty());
}

/// `return` drops a live offer, or turns a prepared record into a
/// returned tombstone; it never touches a committed task.
#[test]
fn v2_return_to_browser() {
    let r = rig();
    let c = &r.coordinator;
    dispatch(c, ALICE, &offer("t-ret-offer", 1));
    let ret = dispatch(
        c,
        ALICE,
        &json!({"v":2,"op":"return","id":2,"tx":"t-ret-offer"}),
    );
    assert_eq!(ret["status"], "returned");
    assert_eq!(ret["id"], 2);
    assert!(c.live_offer(ALICE, "t-ret-offer").is_none());

    dispatch(c, ALICE, &offer("t-ret-prep", 3));
    dispatch(
        c,
        ALICE,
        &json!({"v":2,"op":"release","tx":"t-ret-prep","browser_cancelled":true}),
    );
    let show = dispatch(c, ALICE, &json!({"v":2,"op":"show","tx":"t-ret-prep"}));
    assert_eq!(show["status"], "prepared");
    assert_eq!(
        c.take_show_requests(),
        vec![(ALICE.to_string(), "t-ret-prep".to_string())]
    );
    assert!(
        c.take_show_requests().is_empty(),
        "the GUI drain consumes the request"
    );
    let ret = dispatch(c, ALICE, &json!({"v":2,"op":"return","tx":"t-ret-prep"}));
    assert_eq!(ret["status"], "returned");
    assert_eq!(ret["state"], "discarded");
    let replay = dispatch(c, ALICE, &json!({"v":2,"op":"return","tx":"t-ret-prep"}));
    assert_eq!(replay["status"], "returned");
    // Outcome polling must distinguish this tombstone from Discard: only
    // `returned` re-issues in the browser (A26/A27).
    let queried = dispatch(c, ALICE, &json!({"v":2,"op":"query","tx":"t-ret-prep"}));
    assert_eq!(queried["status"], "returned");
    let commit = dispatch(
        c,
        ALICE,
        &json!({"v":2,"op":"commit","tx":"t-ret-prep","confirm":{"browser_cancelled":true}}),
    );
    assert_eq!(commit["status"], "conflict");

    dispatch(c, ALICE, &offer("t-ret-done", 4));
    dispatch(
        c,
        ALICE,
        &json!({"v":2,"op":"release","tx":"t-ret-done","browser_cancelled":true}),
    );
    dispatch(
        c,
        ALICE,
        &json!({"v":2,"op":"commit","tx":"t-ret-done","confirm":{"browser_cancelled":true}}),
    );
    let ret = dispatch(c, ALICE, &json!({"v":2,"op":"return","tx":"t-ret-done"}));
    assert_eq!(ret["status"], "conflict");
    assert_eq!(r.engine.adds(), 1);
    let unknown = dispatch(c, ALICE, &json!({"v":2,"op":"return","tx":"t-none"}));
    assert_eq!(unknown["status"], "not-found");
}

/// A caller that is not paired/allowed gets a conflict from every v2 op
/// and creates nothing.
#[test]
fn v2_unapproved_caller_rejected() {
    let r = rig();
    let c = &r.coordinator;
    let reply = dispatch(c, "chrome:stranger", &offer("t-x", 1));
    assert_eq!(reply["status"], "conflict");
    assert!(c.live_offer("chrome:stranger", "t-x").is_none());
    let reply = dispatch(
        c,
        "chrome:stranger",
        &json!({"v":2,"op":"release","tx":"t-x","browser_cancelled":true}),
    );
    assert_eq!(reply["status"], "conflict");
}

/// The extension's list of a page's links: kept for the GUI, never a task.
#[test]
fn v2_links_wait_for_the_gui() {
    let r = rig();
    let c = &r.coordinator;
    let send = |caller: &str, links: serde_json::Value| {
        dispatch(c, caller, &json!({"v":2,"op":"links","id":7,"links":links}))
    };
    let ok = send(
        ALICE,
        json!([{"url":"https://a.test/1.zip","referrer":"https://a.test/"}, {"url":"http://b.test/2.zip"}]),
    );
    assert_eq!(
        (&ok["status"], &ok["count"], &ok["id"]),
        (&json!("ok"), &json!(2), &json!(7))
    );
    let kept = c.take_page_links();
    assert_eq!(kept[0].referrer.as_deref(), Some("https://a.test/"));
    assert_eq!(kept[1].url, "http://b.test/2.zip");
    assert!(c.take_page_links().is_empty());

    let many = vec![json!({"url":"https://a.test/"}); 1001];
    for bad in [
        json!([]),
        json!(null),
        json!(many),
        json!([{"url":"file:///C:/x"}]),
        json!([{"url":"https://a.test/\nhttps://b.test/"}]),
        json!([{"url":"https://a.test/","referrer":"about:blank"}]),
    ] {
        assert_eq!(send(ALICE, bad)["status"], "conflict");
    }
    assert_eq!(
        send("chromium:stranger", json!([{"url":"https://a.test/"}]))["status"],
        "conflict"
    );
    assert!(c.take_page_links().is_empty());
}
