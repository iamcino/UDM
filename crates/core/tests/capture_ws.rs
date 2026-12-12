//! UDM 0.7.0 capture I4: the loopback WebSocket endpoint (D1, D2.3).
//! A3 (web origin refused before upgrade), A4 (wrong/missing token ->
//! 4401 within 2 s, coordinator untouched), A5 (Host rebinding refused),
//! A6 (404, never Access-Control-*), A7 (127.0.0.1 only, exclusive),
//! A8 (busy default port -> fallback, reported by endpoint.json and
//! hello), A12 (WS half: same reply bytes as the one dispatch), A32
//! (in-process latency proxy; the rig leg is separate).

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use usagi::capture_ws::{
    accept_key, base64, bind_exclusive, read_message, write_endpoint, Message, WsServer,
    CLOSE_UNAUTHORIZED, SUBPROTOCOL,
};
use usagi::error::Result;
use usagi::integration::{
    Coordinator, CoordinatorConfig, EnginePort, IntegrationClock, IntegrationIntent, MemoryStore,
    UserDecision,
};
use usagi::integration_wire::dispatch;

const CHROME: &str = "chrome:abcdefghijklmnopabcdefghijklmnop";
const ORIGIN: &str = "chrome-extension://abcdefghijklmnopabcdefghijklmnop";
const FIREFOX: &str = "firefox:udm-integration@cino.pw";
const TOKEN: &str = "ws-token-0123456789abcdef0123456789abcdef";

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
                allowed_callers: vec![CHROME.to_string(), FIREFOX.to_string()],
                require_decision: false,
            },
        )
        .unwrap(),
    )
}

/// Start a server on an ephemeral port; returns its port.
fn start(c: Arc<Coordinator>) -> u16 {
    let server = WsServer::bind(c.clone(), 0, TOKEN.to_string()).unwrap();
    let port = server.port();
    c.set_ws_bootstrap(port, TOKEN.to_string());
    std::thread::spawn(move || server.serve(Arc::new(AtomicBool::new(false))));
    port
}

fn raw(port: u16, request: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    s.write_all(request.as_bytes()).unwrap();
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    String::from_utf8_lossy(&out).to_string()
}

fn upgrade_request(port: u16, host: &str, origin: Option<&str>) -> String {
    let origin = origin
        .map(|o| format!("Origin: {o}\r\n"))
        .unwrap_or_default();
    let host = if host.is_empty() {
        format!("127.0.0.1:{port}")
    } else {
        host.to_string()
    };
    format!(
        "GET /capture HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\
         Sec-WebSocket-Protocol: {SUBPROTOCOL}\r\n{origin}\r\n"
    )
}

/// Minimal client: masked text frames.
struct Client {
    s: TcpStream,
}

impl Client {
    fn open(port: u16, origin: &str) -> Client {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        s.write_all(upgrade_request(port, "", Some(origin)).as_bytes())
            .unwrap();
        let mut head = Vec::new();
        let mut b = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            s.read_exact(&mut b).unwrap();
            head.push(b[0]);
        }
        let head = String::from_utf8(head).unwrap();
        assert!(head.starts_with("HTTP/1.1 101"), "{head}");
        assert!(head.contains(&format!("Sec-WebSocket-Protocol: {SUBPROTOCOL}")));
        assert!(head.contains(&accept_key("dGhlIHNhbXBsZSBub25jZQ==")));
        Client { s }
    }

    fn send(&mut self, v: &Value) {
        let payload = serde_json::to_vec(v).unwrap();
        let mask = [0x11u8, 0x22, 0x33, 0x44];
        let mut frame = vec![0x81u8];
        if payload.len() < 126 {
            frame.push(0x80 | payload.len() as u8);
        } else {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(payload.len() as u16).to_be_bytes());
        }
        frame.extend_from_slice(&mask);
        frame.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
        self.s.write_all(&frame).unwrap();
    }

    fn recv(&mut self) -> Message {
        read_message(&mut self.s, false).unwrap()
    }

    fn recv_json(&mut self) -> Value {
        match self.recv() {
            Message::Text(t) => serde_json::from_str(&t).unwrap(),
            other => panic!("expected text, got {other:?}"),
        }
    }

    fn close_code(&mut self) -> Option<u16> {
        let mut h = [0u8; 2];
        self.s.read_exact(&mut h).ok()?;
        if h[0] & 0x0f != 0x8 {
            return None;
        }
        let mut p = vec![0u8; (h[1] & 0x7f) as usize];
        self.s.read_exact(&mut p).ok()?;
        Some(u16::from_be_bytes([p[0], p[1]]))
    }

    fn paired(port: u16) -> Client {
        let mut c = Client::open(port, ORIGIN);
        c.send(&json!({"v": 2, "op": "pair", "token": TOKEN, "caller": CHROME}));
        assert_eq!(c.recv_json()["ok"], true);
        c
    }
}

#[test]
fn handshake_helpers_match_rfc6455() {
    // RFC 6455 §1.3 worked example.
    assert_eq!(
        accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
        "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
    );
    assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    assert_eq!(base64(b"fo"), "Zm8=");
}

/// A3: an https:// page origin, and a missing Origin, are 403 before the
/// upgrade.
#[test]
fn a3_web_origin_refused_before_upgrade() {
    let port = start(coordinator());
    let r = raw(
        port,
        &upgrade_request(port, "", Some("https://evil.example")),
    );
    assert!(r.starts_with("HTTP/1.1 403"), "{r}");
    assert!(!r.contains("101"));
    let r = raw(port, &upgrade_request(port, "", None));
    assert!(r.starts_with("HTTP/1.1 403"), "{r}");
    // An unregistered extension is a stranger too.
    let r = raw(
        port,
        &upgrade_request(
            port,
            "",
            Some("chrome-extension://zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz"),
        ),
    );
    assert!(r.starts_with("HTTP/1.1 403"), "{r}");
}

/// A4: correct Origin, wrong token / missing pair frame -> close 4401
/// within 2 s; nothing reaches the coordinator.
#[test]
fn a4_wrong_or_missing_token_closes_4401() {
    let c = coordinator();
    let port = start(c.clone());
    let mut wrong = Client::open(port, ORIGIN);
    wrong.send(&json!({"v": 2, "op": "pair", "token": "nope", "caller": CHROME}));
    assert_eq!(wrong.close_code(), Some(CLOSE_UNAUTHORIZED));
    // A right token for a caller that does not own the Origin.
    let mut mismatched = Client::open(port, ORIGIN);
    mismatched.send(&json!({"v": 2, "op": "pair", "token": TOKEN, "caller": FIREFOX}));
    assert_eq!(mismatched.close_code(), Some(CLOSE_UNAUTHORIZED));
    // A request instead of pair is refused the same way, unexecuted.
    let mut skipper = Client::open(port, ORIGIN);
    skipper.send(&json!({"v": 2, "op": "offer", "tx": "t-a4",
                         "request": {"url": "https://x.example/a.zip", "method": "GET"}}));
    assert_eq!(skipper.close_code(), Some(CLOSE_UNAUTHORIZED));
    assert!(c.live_offer(CHROME, "t-a4").is_none());
    // Silence: closed within the 2 s pair window (allow scheduling slack).
    let started = Instant::now();
    let mut silent = Client::open(port, ORIGIN);
    assert_eq!(silent.close_code(), Some(CLOSE_UNAUTHORIZED));
    assert!(started.elapsed() < Duration::from_millis(3_000));
}

/// A5: a rebinding Host is refused.
#[test]
fn a5_rebinding_host_refused() {
    let port = start(coordinator());
    let r = raw(
        port,
        &upgrade_request(port, &format!("evil.test:{port}"), Some(ORIGIN)),
    );
    assert!(r.starts_with("HTTP/1.1 403"), "{r}");
    let r = raw(port, &upgrade_request(port, "127.0.0.1:1", Some(ORIGIN)));
    assert!(r.starts_with("HTTP/1.1 403"), "{r}");
    let r = raw(
        port,
        &upgrade_request(port, &format!("localhost:{port}"), Some(ORIGIN)),
    );
    assert!(r.starts_with("HTTP/1.1 101"), "{r}");
}

/// A6: non-WebSocket requests are 404 and no response carries
/// Access-Control-*.
#[test]
fn a6_plain_http_is_404_without_cors() {
    let port = start(coordinator());
    let cases = [
        format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: {ORIGIN}\r\n\r\n"),
        format!("OPTIONS /capture HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: https://evil.example\r\nAccess-Control-Request-Method: GET\r\n\r\n"),
        format!("GET /capture HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: {ORIGIN}\r\n\r\n"),
        format!("POST /capture HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: 0\r\n\r\n"),
    ];
    for req in &cases {
        let r = raw(port, req);
        assert!(r.starts_with("HTTP/1.1 404"), "{req} -> {r}");
        assert!(!r.to_ascii_lowercase().contains("access-control-"), "{r}");
    }
    for req in [
        upgrade_request(port, "", Some("https://evil.example")),
        upgrade_request(port, "evil.test:1", Some(ORIGIN)),
    ] {
        let r = raw(port, &req);
        assert!(!r.to_ascii_lowercase().contains("access-control-"), "{r}");
    }
}

/// A7: the listener is on 127.0.0.1 only and the port cannot be shared
/// (the `netstat -ano` leg is the rig's).
#[test]
fn a7_loopback_only_and_exclusive() {
    let listener = bind_exclusive(0).unwrap();
    let addr = listener.local_addr().unwrap();
    assert_eq!(addr.ip().to_string(), "127.0.0.1");
    let port = addr.port();
    assert!(
        bind_exclusive(port).is_err(),
        "second exclusive bind must fail"
    );
    assert!(
        std::net::TcpListener::bind(("127.0.0.1", port)).is_err(),
        "a plain bind on the same address must fail"
    );
    // Not reachable on another interface address: nothing listens on
    // 0.0.0.0, so a wildcard view of the port is not ours.
    let wildcard: SocketAddr = format!("0.0.0.0:{port}").parse().unwrap();
    assert_ne!(addr, wildcard);
}

/// A8: with the default port busy, the next port is bound; endpoint.json
/// and the NM `hello` report the bound port and the extension connects.
#[test]
fn a8_busy_default_port_falls_back() {
    // A block of five free ports outside the ephemeral range, so other
    // tests' client sockets cannot occupy the fallback ports.
    let mut busy = None;
    let mut default_port = 0;
    for base in (40_100u16..41_000).step_by(7) {
        let free = (0..5).all(|i| bind_exclusive(base + i).is_ok());
        if free {
            if let Ok(listener) = bind_exclusive(base) {
                busy = Some(listener);
                default_port = base;
                break;
            }
        }
    }
    let busy = busy.expect("no free 5-port block in 40100..41000");
    let c = coordinator();
    let server = WsServer::bind(c.clone(), default_port, TOKEN.to_string()).unwrap();
    let port = server.port();
    assert_ne!(port, default_port);
    assert!(port > default_port && port <= default_port + 4);
    let dir = tempfile::tempdir().unwrap();
    write_endpoint(dir.path(), port, 1).unwrap();
    let endpoint: Value =
        serde_json::from_slice(&std::fs::read(dir.path().join("endpoint.json")).unwrap()).unwrap();
    assert_eq!(endpoint, json!({"port": port, "rev": 1}));
    assert!(
        endpoint.get("token").is_none(),
        "no secret in endpoint.json"
    );
    c.set_ws_bootstrap(port, TOKEN.to_string());
    std::thread::spawn(move || server.serve(Arc::new(AtomicBool::new(false))));
    let hello = dispatch(&c, CHROME, &json!({"v": 2, "op": "hello", "id": 1}));
    assert_eq!(hello["ws"]["port"], port);
    assert_eq!(hello["ws"]["subprotocol"], SUBPROTOCOL);
    assert_eq!(hello["ws"]["token"], TOKEN);
    assert_eq!(
        hello["ws"]["caller"], CHROME,
        "pair needs the registered caller"
    );
    let mut client = Client::paired(port);
    client.send(&json!({"v": 2, "op": "hello", "id": 2}));
    assert_eq!(client.recv_json()["status"], "ok");
    drop(busy);
}

/// Gecko: the per-profile origin learned from a v2 hello is admitted.
#[test]
fn gecko_origin_learned_from_hello() {
    let c = coordinator();
    let port = start(c.clone());
    let moz = "moz-extension://0b9f1c2e-1111-4222-8333-944455556666";
    let r = raw(port, &upgrade_request(port, "", Some(moz)));
    assert!(r.starts_with("HTTP/1.1 403"), "{r}");
    dispatch(
        &c,
        FIREFOX,
        &json!({"v": 2, "op": "hello", "ext_origin": moz}),
    );
    assert_eq!(c.caller_for_origin(moz).as_deref(), Some(FIREFOX));
    let mut client = Client::open(port, moz);
    client.send(&json!({"v": 2, "op": "pair", "token": TOKEN, "caller": FIREFOX}));
    assert_eq!(client.recv_json()["ok"], true);
    // A chrome caller cannot claim a moz origin.
    dispatch(
        &c,
        CHROME,
        &json!({"v": 2, "op": "hello", "ext_origin": "moz-extension://x"}),
    );
    assert_eq!(c.caller_for_origin("moz-extension://x"), None);
}

/// A12 (WS half): the frames the pipe test sends give byte-identical
/// replies over the WebSocket and from the in-process dispatch.
#[test]
fn a12_ws_and_dispatch_reply_identically() {
    let served = coordinator();
    let reference = coordinator();
    let port = start(served);
    let mut client = Client::paired(port);
    let frames: Vec<Value> = vec![
        json!({}),
        json!({"op": "offer"}),
        json!({"v": "2", "op": "hello"}),
        json!({"v": 7, "op": "offer", "tx": "t"}),
        json!({"v": 2, "op": "offer", "id": 1, "tx": "t", "request": {"url": 5}}),
        json!({"v": 2, "op": "offer", "id": "one", "tx": "t"}),
        json!({"v": 2, "op": "warp", "id": 3}),
        json!({"v": 1, "op": "prepare", "tx": "t", "intent": {"url": 1}}),
        json!({"v": 2, "op": "offer", "id": 5, "tx": "t-ok",
               "request": {"url": "https://h.example/a.zip", "method": "GET"}, "extra": [1]}),
        json!({"v": 2, "op": "release", "id": 6, "tx": "t-ok", "browser_cancelled": true}),
    ];
    for frame in &frames {
        client.send(frame);
        let over_ws = client.recv_json();
        let in_process = dispatch(&reference, CHROME, frame);
        assert_eq!(
            serde_json::to_vec(&over_ws).unwrap(),
            serde_json::to_vec(&in_process).unwrap(),
            "frame {frame}"
        );
    }
}

/// D4.3: once a transaction offered on this WebSocket reaches a terminal
/// coordinator state, the server pushes the wire event on that same socket.
#[test]
fn terminal_outcome_is_pushed_as_event() {
    let c = coordinator();
    let port = start(c.clone());
    let mut client = Client::paired(port);
    client.send(
        &json!({"v": 2, "op": "offer", "id": 1, "tx": "ev-1",
                "source": {"trigger": "download"},
                "request": {"url": "https://x.example/a.zip", "method": "GET"}}),
    );
    assert_eq!(client.recv_json()["verdict"], "take");
    client.send(&json!({"v": 2, "op": "release", "id": 2, "tx": "ev-1", "browser_cancelled": true}));
    assert_eq!(client.recv_json()["status"], "prepared");

    c.commit(CHROME, "ev-1", true, None).unwrap();
    let event = client.recv_json();
    assert_eq!(event["v"], 2);
    assert_eq!(event["op"], "event");
    assert_eq!(event["tx"], "ev-1");
    assert_eq!(event["status"], "committed");
    assert_eq!(event["task_ref"], "1");
}

/// A32 (in-process proxy): 100 warm offer->verdict round trips over the
/// WebSocket, p95 <= 150 ms. The rig leg (real browser) is separate.
#[test]
fn a32_offer_verdict_latency_p95() {
    let port = start(coordinator());
    let mut client = Client::paired(port);
    let mut samples = Vec::with_capacity(100);
    for i in 0..110u64 {
        let started = Instant::now();
        client.send(
            &json!({"v": 2, "op": "offer", "id": i, "tx": format!("lat-{i}"),
                            "source": {"trigger": "download"},
                            "request": {"url": "https://x.example/a.zip", "method": "GET"}}),
        );
        let reply = client.recv_json();
        assert_eq!(reply["id"], i);
        if i >= 10 {
            samples.push(started.elapsed());
        }
        // Stay under the 50 offers/s per-connection limit.
        std::thread::sleep(Duration::from_millis(21));
    }
    samples.sort();
    let p95 = samples[94];
    println!("A32 in-process p95 = {p95:?}");
    assert!(p95 <= Duration::from_millis(150), "p95 {p95:?}");
}

/// The per-connection offer rate limit answers `conflict/rate limited`.
#[test]
fn offer_rate_limit() {
    let port = start(coordinator());
    let mut client = Client::paired(port);
    let mut limited = 0;
    for i in 0..60u64 {
        client.send(
            &json!({"v": 2, "op": "offer", "id": i, "tx": format!("rl-{i}"),
                            "request": {"url": "https://x.example/a.zip", "method": "GET"}}),
        );
        if client.recv_json()["detail"] == "rate limited" {
            limited += 1;
        }
    }
    assert!(limited >= 1, "expected the limiter to engage");
}

/// Registration writes family tokens (`chromium:`, `gecko:`); both they
/// and the legacy brand tokens map to their origins.
#[test]
fn family_caller_tokens_map_to_origins() {
    let c = Arc::new(
        Coordinator::open(
            Box::new(MemoryStore::new()),
            Arc::new(NoEngine),
            Arc::new(FixedClock),
            CoordinatorConfig {
                lease: Duration::from_secs(60),
                allowed_callers: vec![
                    "chromium:qrstuvwxyzabcdefqrstuvwxyzabcdef".to_string(),
                    "gecko:udm-integration@cino.pw".to_string(),
                ],
                require_decision: false,
            },
        )
        .unwrap(),
    );
    assert_eq!(
        c.caller_for_origin("chrome-extension://qrstuvwxyzabcdefqrstuvwxyzabcdef/")
            .as_deref(),
        Some("chromium:qrstuvwxyzabcdefqrstuvwxyzabcdef")
    );
    let moz = "moz-extension://5a5a5a5a-1111-4222-8333-944455556666";
    dispatch(
        &c,
        "gecko:udm-integration@cino.pw",
        &json!({"v": 2, "op": "hello", "ext_origin": moz}),
    );
    assert_eq!(
        c.caller_for_origin(moz).as_deref(),
        Some("gecko:udm-integration@cino.pw")
    );
}
