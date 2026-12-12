//! A12 (pipe half): the same malformed and v2 frames sent over the real
//! named pipe produce reply bytes identical to the single in-process
//! `integration_wire::dispatch`. The WebSocket half joins this case when
//! `capture_ws` lands (I4). Windows only; one test per binary because the
//! pipe name is per user.
#![cfg(windows)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use usagi::error::Result;
use usagi::integration::{
    Coordinator, CoordinatorConfig, EnginePort, IntegrationClock, IntegrationIntent, MemoryStore,
    UserDecision,
};
use usagi::integration_pipe::{pipe_name, serve, PipeClient};
use usagi::integration_wire::dispatch;

const ALICE: &str = "chrome:alice-ext";
const SECRET: &str = "a12-pairing-secret";

fn unique_test_pipe_name() -> String {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    format!(
        r"\\.\pipe\udm.integration.test.{}.{}",
        std::process::id(),
        unique
    )
}

struct NoEngine;
impl EnginePort for NoEngine {
    fn add_integration_task(
        &self,
        _: &IntegrationIntent,
        _: &str,
        _: Option<&UserDecision>,
    ) -> Result<u64> {
        Ok(1)
    }
    fn find_integration_task(&self, _: &str) -> Result<Option<u64>> {
        Ok(None)
    }
}

struct FixedClock;
impl IntegrationClock for FixedClock {
    fn now_ms(&self) -> i64 {
        1_700_000_000_000
    }
}

fn coordinator() -> Arc<Coordinator> {
    Arc::new(
        Coordinator::open(
            Box::new(MemoryStore::new()),
            Arc::new(NoEngine),
            Arc::new(FixedClock),
            CoordinatorConfig {
                lease: Duration::from_secs(60),
                allowed_callers: vec![ALICE.to_string()],
                require_decision: false,
            },
        )
        .unwrap(),
    )
}

#[test]
fn a12_pipe_and_dispatch_reply_identically() {
    let served = coordinator();
    let reference = coordinator();
    let stop = Arc::new(AtomicBool::new(false));
    let name = unique_test_pipe_name();
    assert_ne!(name, pipe_name().unwrap());
    {
        let stop = stop.clone();
        let served = served.clone();
        let server_name = name.clone();
        std::thread::spawn(move || serve(stop, served, SECRET.to_string(), server_name));
    }
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    let mut client = loop {
        match PipeClient::connect(&name) {
            Ok(c) => break c,
            Err(e) => {
                assert!(
                    std::time::Instant::now() < deadline,
                    "pipe never appeared: {e}"
                );
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    };
    assert!(client.pair(SECRET, ALICE).unwrap());
    let frames: Vec<Value> = vec![
        json!({}),
        json!({"op": "offer"}),
        json!({"v": "2", "op": "hello"}),
        json!({"v": 7, "op": "offer", "tx": "t"}),
        json!({"v": 2, "op": "offer", "id": 1, "tx": "t", "request": {"url": 5}}),
        json!({"v": 2, "op": "offer", "id": "one", "tx": "t"}),
        json!({"v": 2, "op": "warp", "id": 3}),
        json!({"v": 1, "op": "prepare", "tx": "t", "intent": {"url": 1}}),
        json!({"v": 2, "op": "hello", "id": 4}),
        json!({"v": 2, "op": "offer", "id": 5, "tx": "t-ok",
               "request": {"url": "https://h.example/a.zip", "method": "GET"}, "extra": [1]}),
        json!({"v": 2, "op": "release", "id": 6, "tx": "t-ok", "browser_cancelled": true}),
    ];
    for frame in &frames {
        let over_pipe = client.request(frame).unwrap();
        let in_process = dispatch(&reference, ALICE, frame);
        assert_eq!(
            serde_json::to_vec(&over_pipe).unwrap(),
            serde_json::to_vec(&in_process).unwrap(),
            "frame {frame}"
        );
    }
    stop.store(true, Ordering::Relaxed);
    // Wake the accept loop so it observes `stop`.
    let _ = PipeClient::connect(&name);
}
