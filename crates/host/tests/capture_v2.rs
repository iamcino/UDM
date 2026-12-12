//! UDM 0.7.0 capture I5: the native-messaging host as v2 relay and app
//! starter, at process level (the real `UDM-host` binary, real pipe).
//! A9 (WebSocket unavailable: the full v2 offer flow runs over native
//! messaging), A10 (app not running: the host starts it `--minimized`,
//! the verdict arrives; only one start per 30 s), A11 (start switched
//! off: `unavailable`, nothing started).
//!
//! Windows only, one test: the pipe name is per user, so the cases run
//! in sequence inside one test.
#![cfg(windows)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use usagi::error::Result;
use usagi::integration::{
    Coordinator, CoordinatorConfig, EnginePort, IntegrationClock, IntegrationIntent, MemoryStore,
    SystemClock, UserDecision,
};
use usagi::integration_pipe::{pipe_name, read_frame, serve, write_frame, PipeClient};

const BIN: &str = env!("CARGO_BIN_EXE_UDM-host");
const EXT_ID: &str = "abcdefghijklmnopabcdefghijklmnop";
const SECRET: &str = "i5-pairing-secret";

struct NoEngine;
impl EnginePort for NoEngine {
    fn add_integration_task(
        &self,
        _: &IntegrationIntent,
        _: &str,
        _: Option<&UserDecision>,
    ) -> Result<u64> {
        Ok(7)
    }
    fn find_integration_task(&self, _: &str) -> Result<Option<u64>> {
        Ok(None)
    }
}

fn write_registration(data: &Path) {
    let dir = data.join("integration");
    std::fs::create_dir_all(&dir).unwrap();
    let manifest = json!({
        "name": "pw.cino.udm.integration.chromium",
        "description": "UDM browser integration host",
        "path": "udm-host",
        "type": "stdio",
        "allowed_origins": [format!("chrome-extension://{EXT_ID}/")],
    });
    std::fs::write(
        dir.join("host-manifest-chromium.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();
}

/// A fake `UDM.exe`: a script that appends its arguments to `marker`.
fn fake_app(dir: &Path, marker: &Path) -> PathBuf {
    let script = dir.join("fake-udm.cmd");
    std::fs::write(
        &script,
        format!("@echo off\r\necho %*>>\"{}\"\r\n", marker.display()),
    )
    .unwrap();
    script
}

fn unique_test_pipe_name() -> String {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    format!(
        r"\\.\pipe\udm.integration.host-test.{}.{}",
        std::process::id(),
        unique
    )
}

struct Host {
    child: Child,
    stdin: ChildStdin,
    stdout: ChildStdout,
}

impl Host {
    fn spawn(data: &Path, app: Option<&Path>, wait_ms: u64, pipe: &str) -> Host {
        let mut cmd = Command::new(BIN);
        cmd.args([
            format!("chrome-extension://{EXT_ID}/"),
            "--parent-window=0".into(),
        ])
        .env("UDM_DATA_DIR", data)
        .env("UDM_HOST_START_WAIT_MS", wait_ms.to_string())
        .env("UDM_HOST_PIPE_NAME", pipe)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
        match app {
            Some(app) => cmd.env("UDM_HOST_APP_EXE", app),
            // A path that does not exist: no app to start.
            None => cmd.env("UDM_HOST_APP_EXE", data.join("missing-udm.exe")),
        };
        let mut child = cmd.spawn().unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        Host {
            child,
            stdin,
            stdout,
        }
    }

    fn ask(&mut self, req: Value) -> Value {
        write_frame(&mut self.stdin, &req).unwrap();
        self.stdin.flush().unwrap();
        read_frame(&mut self.stdout).unwrap().unwrap()
    }

    fn finish(self) {
        drop(self.stdin);
        let mut child = self.child;
        let _ = child.wait();
    }
}

fn offer(tx: &str, id: u64) -> Value {
    // An offer is only decidable with the method the extension observed;
    // an absent method is `method-unknown` (b136848) and is left to the
    // browser. The rig's ordinary download is an observed GET.
    json!({"v": 2, "op": "offer", "id": id, "tx": tx,
           "source": {"engine": "chromium", "trigger": "download", "download_id": "9"},
           "request": {"url": "https://files.example.com/a.zip", "method": "GET"}})
}

fn marker_lines(marker: &Path) -> Vec<String> {
    std::fs::read_to_string(marker)
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

fn wait_for(cond: impl Fn() -> bool, limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    while Instant::now() < deadline {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    cond()
}

#[test]
fn a9_a10_a11_host_relay_and_autostart() {
    let name = unique_test_pipe_name();
    assert_ne!(name, pipe_name().unwrap());
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    write_registration(&data);
    let integration = data.join("integration");
    let caller = format!("chromium:{EXT_ID}");

    // A11: the switch is off -> unavailable at once, nothing started.
    std::fs::write(
        integration.join("capture-host.json"),
        br#"{"browser_may_start_udm":false}"#,
    )
    .unwrap();
    let marker_off = tmp.path().join("started-off.txt");
    let app_off = fake_app(tmp.path(), &marker_off);
    let mut host = Host::spawn(&data, Some(&app_off), 1_000, &name);
    let started = Instant::now();
    let reply = host.ask(offer("t-a11", 1));
    assert_eq!(reply["status"], "unavailable");
    assert_eq!(reply["v"], 2);
    assert_eq!(reply["id"], 1);
    assert!(reply.get("detail").is_none());
    assert!(
        started.elapsed() < Duration::from_millis(900),
        "no start wait"
    );
    host.finish();
    std::thread::sleep(Duration::from_millis(300));
    assert!(marker_lines(&marker_off).is_empty(), "A11: nothing started");

    // A10a: switch on (file removed = owner default), app starts but never
    // serves -> unavailable/integration-off; a second offer in the same
    // session within 30 s starts nothing; routine ops never start.
    std::fs::remove_file(integration.join("capture-host.json")).unwrap();
    let marker_once = tmp.path().join("started-once.txt");
    let app_once = fake_app(tmp.path(), &marker_once);
    let mut host = Host::spawn(&data, Some(&app_once), 800, &name);
    let hello = host.ask(json!({"v": 2, "op": "hello", "id": 1}));
    assert_eq!(hello["status"], "unavailable");
    assert!(
        marker_lines(&marker_once).is_empty(),
        "hello never starts the app"
    );
    let reply = host.ask(offer("t-a10a", 2));
    assert_eq!(reply["status"], "unavailable");
    assert_eq!(reply["detail"], "integration-off");
    let reply = host.ask(offer("t-a10b", 3));
    assert_eq!(reply["status"], "unavailable");
    host.finish();
    assert!(wait_for(
        || !marker_lines(&marker_once).is_empty(),
        Duration::from_secs(5)
    ));
    assert_eq!(
        marker_lines(&marker_once),
        vec!["--minimized".to_string()],
        "one start, minimized"
    );

    // A10b: the started "app" comes up (this test serves the pipe when the
    // fake app runs) -> the verdict arrives in the same request.
    let marker_up = tmp.path().join("started-up.txt");
    let app_up = fake_app(tmp.path(), &marker_up);
    let coordinator = Arc::new(
        Coordinator::open(
            Box::new(MemoryStore::new()),
            Arc::new(NoEngine),
            Arc::new(SystemClock),
            CoordinatorConfig {
                lease: Duration::from_secs(60),
                allowed_callers: vec![caller.clone()],
                require_decision: false,
            },
        )
        .unwrap(),
    );
    let stop = Arc::new(AtomicBool::new(false));
    {
        let marker = marker_up.clone();
        let key = integration.join("pairing.key");
        let stop = stop.clone();
        let coordinator = coordinator.clone();
        let server_name = name.clone();
        std::thread::spawn(move || {
            if wait_for(
                || !marker_lines(&marker).is_empty(),
                Duration::from_secs(10),
            ) {
                std::fs::write(key, format!("{SECRET}\n")).unwrap();
                let _ = serve(stop, coordinator, SECRET.to_string(), server_name);
            }
        });
    }
    let mut host = Host::spawn(&data, Some(&app_up), 10_000, &name);
    let verdict = host.ask(offer("t-a10", 4));
    assert_eq!(verdict["status"], "verdict", "{verdict}");
    assert_eq!(verdict["verdict"], "take");
    assert_eq!(verdict["id"], 4);
    assert_eq!(marker_lines(&marker_up), vec!["--minimized".to_string()]);

    // A9: no WebSocket (no bootstrap advertised) - the whole v2 flow runs
    // over native messaging on the same reused pipe session.
    let hello = host.ask(json!({"v": 2, "op": "hello", "id": 5}));
    assert_eq!(hello["status"], "ok");
    assert!(hello.get("ws").is_none());
    assert!(hello["caps"].as_array().unwrap().contains(&json!("offer")));
    let released = host.ask(json!({"v": 2, "op": "release", "id": 6, "tx": "t-a10",
                                     "browser_cancelled": true, "how": "download-erased"}));
    assert_eq!(released["status"], "prepared");
    let polled = host.ask(json!({"v": 2, "op": "query", "id": 7, "tx": "t-a10"}));
    assert_eq!(polled["status"], "prepared");
    assert_eq!(polled["id"], 7);
    host.finish();
    assert_eq!(marker_lines(&marker_up).len(), 1, "no further start");

    stop.store(true, Ordering::Relaxed);
    let _ = PipeClient::connect(&name);
    let _ = IntegrationClock::now_ms(&SystemClock);
}
