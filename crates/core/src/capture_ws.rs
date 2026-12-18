//! Loopback WebSocket endpoint for browser capture (0.7.0, design D1).
//!
//! The second transport next to the named pipe. It frames and
//! authenticates; every request then goes to the single parser,
//! [`crate::integration_wire::dispatch`] (D3), so the pipe and this
//! endpoint answer the same bytes for the same request (A12).
//!
//! Boundaries (D8):
//!
//! * bound on `127.0.0.1` only, with `SO_EXCLUSIVEADDRUSE` on Windows so
//!   no other process can share the port (A7);
//! * `GET /capture` with `Sec-WebSocket-Protocol: udm.capture.v2` only;
//!   anything else - another path, a plain HTTP request, `OPTIONS` - is
//!   `404` and closed, and no `Access-Control-*` header is ever sent (A6);
//! * `Host` must be `127.0.0.1:<port>` or `localhost:<port>` (DNS
//!   rebinding, A5);
//! * `Origin` must be a registered extension origin; web origins and a
//!   missing Origin are `403` before the upgrade, no frame is read (A3);
//! * the first frame must be `{"v":2,"op":"pair","token":T,"caller":C}`
//!   within 2 s, `T` the per-start WS token (constant-time compare) and
//!   `C` the caller that owns the Origin; otherwise close `4401` (A4);
//! * text frames only, 1 MiB per message, 8 connections per caller,
//!   50 offers per second per connection, a ping after 20 s idle.
//!
//! The RFC 6455 subset is implemented here (server side, text frames,
//! continuation reassembly, ping/pong/close) on the already-linked
//! `sha1`, instead of adding a WebSocket crate: the surface is small and
//! the build stays `--locked` without a new dependency edge.
//!
//! Unsafe code: only the Windows exclusive-bind helper, which needs
//! `setsockopt(SO_EXCLUSIVEADDRUSE)` before `bind` (std has no API for
//! it). The raw socket is wrapped in `std::net::TcpListener` at once.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use sha1::{Digest, Sha1};

use crate::integration::{Coordinator, IntegrationStatus};
use crate::integration_pipe::{secret_eq, MAX_FRAME_BYTES};
use crate::integration_wire::{dispatch, render_reply};

/// The required and echoed sub-protocol.
pub const SUBPROTOCOL: &str = "udm.capture.v2";
/// The only upgrade path.
pub const PATH: &str = "/capture";
/// Default port. PROVISIONAL: owner question Q5 (RESEARCH U4.4) is still
/// open; this is UDM's own choice, not any other product's, and is
/// configurable. Fallbacks are the next [`FALLBACK_PORTS`] ports.
pub const DEFAULT_PORT: u16 = 39713;
/// How many ports after the default are tried when it is busy (A8).
pub const FALLBACK_PORTS: u16 = 4;
/// Close code for a failed `pair` (A4).
pub const CLOSE_UNAUTHORIZED: u16 = 4401;
const PAIR_TIMEOUT: Duration = Duration::from_secs(2);
const IDLE_PING: Duration = Duration::from_secs(20);
const EVENT_POLL: Duration = Duration::from_millis(200);
const EVENT_WATCH_CAP: usize = 256;
const MAX_HANDSHAKE_BYTES: usize = 8 * 1024;
const MAX_CONNECTIONS_PER_CALLER: usize = 8;
const MAX_OFFERS_PER_SECOND: u32 = 50;
const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

/// The browser origin an extension caller connects from. Chromium origins
/// derive from the caller's extension id; Gecko origins are per-profile
/// UUIDs, learned from the extension's `hello` over native messaging.
pub fn chromium_origin(caller: &str) -> Option<String> {
    // Registration writes the family token (`chromium:`); `chrome:` is
    // the pre-family caller form still accepted by the coordinator.
    let id = caller
        .strip_prefix("chromium:")
        .or_else(|| caller.strip_prefix("chrome:"))?;
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    Some(format!("chrome-extension://{id}"))
}

/// Normalise an Origin header value: no trailing slash, lower-case scheme.
fn norm_origin(origin: &str) -> String {
    origin.trim().trim_end_matches('/').to_string()
}

/// The `Sec-WebSocket-Accept` value for a client key (RFC 6455 §4.2.2).
pub fn accept_key(key: &str) -> String {
    let mut sha = Sha1::new();
    sha.update(key.trim().as_bytes());
    sha.update(WS_GUID.as_bytes());
    base64(&sha.finalize())
}

/// Standard base64 with padding (only the handshake needs it).
pub fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// A parsed upgrade request.
#[derive(Debug, Default, Clone)]
pub struct Handshake {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
}

impl Handshake {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    fn header_has_token(&self, name: &str, token: &str) -> bool {
        self.header(name)
            .map(|v| v.split(',').any(|t| t.trim().eq_ignore_ascii_case(token)))
            .unwrap_or(false)
    }
}

/// Read the HTTP request head (up to the blank line), capped.
fn read_head(stream: &mut TcpStream) -> io::Result<Handshake> {
    let mut buf = Vec::with_capacity(1024);
    let mut byte = [0u8; 1];
    while !buf.ends_with(b"\r\n\r\n") {
        if buf.len() >= MAX_HANDSHAKE_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "handshake too large",
            ));
        }
        let n = stream.read(&mut byte)?;
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "closed in handshake",
            ));
        }
        buf.push(byte[0]);
    }
    let text = String::from_utf8_lossy(&buf);
    let mut lines = text.split("\r\n");
    let request = lines.next().unwrap_or("");
    let mut parts = request.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("").to_string();
    let headers = lines
        .filter_map(|line| {
            let (k, v) = line.split_once(':')?;
            Some((k.trim().to_string(), v.trim().to_string()))
        })
        .collect();
    Ok(Handshake {
        method,
        path,
        headers,
    })
}

/// Pre-upgrade decision for one request head.
#[derive(Debug, PartialEq, Eq)]
pub enum Admission {
    /// Upgrade, for the origin given.
    Upgrade { origin: String, key: String },
    /// Plain HTTP refusal with this status line.
    Refuse(u16),
}

/// Decide the upgrade (pure; the unit and A3/A5/A6 tests drive it).
pub fn admit(head: &Handshake, port: u16, origin_known: &dyn Fn(&str) -> bool) -> Admission {
    let is_upgrade = head.header_has_token("Upgrade", "websocket")
        && head.header_has_token("Connection", "upgrade");
    if head.method != "GET" || head.path != PATH || !is_upgrade {
        return Admission::Refuse(404);
    }
    let host_ok = head
        .header("Host")
        .map(|h| {
            let h = h.trim().to_ascii_lowercase();
            h == format!("127.0.0.1:{port}") || h == format!("localhost:{port}")
        })
        .unwrap_or(false);
    if !host_ok {
        return Admission::Refuse(403);
    }
    let origin = match head.header("Origin") {
        Some(o) if !o.trim().is_empty() => norm_origin(o),
        _ => return Admission::Refuse(403),
    };
    if !origin_known(&origin) {
        return Admission::Refuse(403);
    }
    if !head.header_has_token("Sec-WebSocket-Protocol", SUBPROTOCOL) {
        return Admission::Refuse(400);
    }
    if head.header("Sec-WebSocket-Version").map(str::trim) != Some("13") {
        return Admission::Refuse(400);
    }
    match head.header("Sec-WebSocket-Key") {
        Some(key) if !key.trim().is_empty() => Admission::Upgrade {
            origin,
            key: key.trim().to_string(),
        },
        _ => Admission::Refuse(400),
    }
}

fn refuse(stream: &mut TcpStream, status: u16) {
    let reason = match status {
        403 => "Forbidden",
        404 => "Not Found",
        _ => "Bad Request",
    };
    // One buffer, one write; deliberately no Access-Control-* header (A6).
    let response = format!(
        "HTTP/1.1 {status} {reason}
Content-Length: 0
Connection: close

"
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
    graceful_close(stream);
}

/// Half-close and drain briefly, so closing with unread client bytes
/// does not reset the connection and discard the reply in flight.
fn graceful_close(stream: &mut TcpStream) {
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
    let mut sink = [0u8; 1024];
    let mut drained = 0usize;
    while drained < 64 * 1024 {
        match stream.read(&mut sink) {
            Ok(0) | Err(_) => break,
            Ok(n) => drained += n,
        }
    }
}

/// One received message.
#[derive(Debug, PartialEq, Eq)]
pub enum Message {
    Text(String),
    Binary,
    Ping(Vec<u8>),
    Pong,
    Close,
}

/// Write one server frame (unmasked, FIN).
pub fn write_frame<W: Write>(w: &mut W, opcode: u8, payload: &[u8]) -> io::Result<()> {
    let mut head = vec![0x80 | (opcode & 0x0f)];
    let len = payload.len();
    if len < 126 {
        head.push(len as u8);
    } else if len <= 0xffff {
        head.push(126);
        head.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        head.push(127);
        head.extend_from_slice(&(len as u64).to_be_bytes());
    }
    w.write_all(&head)?;
    w.write_all(payload)?;
    w.flush()
}

/// Send a text frame.
pub fn write_text<W: Write>(w: &mut W, value: &Value) -> io::Result<()> {
    let bytes =
        serde_json::to_vec(value).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    write_frame(w, 0x1, &bytes)
}

/// Send a close frame with a status code.
pub fn write_close<W: Write>(w: &mut W, code: u16) -> io::Result<()> {
    write_frame(w, 0x8, &code.to_be_bytes())
}

/// Read one message, reassembling continuation frames. Client frames
/// must be masked (RFC 6455 §5.1); the message is capped at 1 MiB.
pub fn read_message<R: Read>(r: &mut R, require_mask: bool) -> io::Result<Message> {
    let mut assembled: Vec<u8> = Vec::new();
    let mut first_opcode: Option<u8> = None;
    loop {
        let mut h = [0u8; 2];
        r.read_exact(&mut h)?;
        let fin = h[0] & 0x80 != 0;
        if h[0] & 0x70 != 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "reserved bits set",
            ));
        }
        let opcode = h[0] & 0x0f;
        let masked = h[1] & 0x80 != 0;
        if require_mask && !masked {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unmasked client frame",
            ));
        }
        let mut len = u64::from(h[1] & 0x7f);
        if len == 126 {
            let mut b = [0u8; 2];
            r.read_exact(&mut b)?;
            len = u64::from(u16::from_be_bytes(b));
        } else if len == 127 {
            let mut b = [0u8; 8];
            r.read_exact(&mut b)?;
            len = u64::from_be_bytes(b);
        }
        if len as usize > MAX_FRAME_BYTES || assembled.len() + len as usize > MAX_FRAME_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "message exceeds 1 MiB",
            ));
        }
        let mut mask = [0u8; 4];
        if masked {
            r.read_exact(&mut mask)?;
        }
        let mut payload = vec![0u8; len as usize];
        r.read_exact(&mut payload)?;
        if masked {
            for (i, b) in payload.iter_mut().enumerate() {
                *b ^= mask[i % 4];
            }
        }
        match opcode {
            0x8 => return Ok(Message::Close),
            0x9 => return Ok(Message::Ping(payload)),
            0xA => return Ok(Message::Pong),
            0x0 => {
                if first_opcode.is_none() {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "stray continuation",
                    ));
                }
                assembled.extend_from_slice(&payload);
            }
            0x1 | 0x2 => {
                if first_opcode.is_some() {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "interleaved message",
                    ));
                }
                first_opcode = Some(opcode);
                assembled.extend_from_slice(&payload);
            }
            _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "unknown opcode")),
        }
        if fin {
            return match first_opcode {
                Some(0x1) => String::from_utf8(assembled)
                    .map(Message::Text)
                    .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
                _ => Ok(Message::Binary),
            };
        }
    }
}

/// Where the endpoint is advertised (`<data>/integration/endpoint.json`,
/// D1). Holds the port only: the port is discovery, not a credential.
pub fn endpoint_path(integration_dir: &Path) -> PathBuf {
    integration_dir.join("endpoint.json")
}

/// Write `{"port":N,"rev":k}` atomically.
pub fn write_endpoint(integration_dir: &Path, port: u16, rev: u64) -> io::Result<()> {
    std::fs::create_dir_all(integration_dir)?;
    let path = endpoint_path(integration_dir);
    let tmp = path.with_extension("json.tmp");
    std::fs::write(
        &tmp,
        serde_json::to_vec(&json!({"port": port, "rev": rev}))?,
    )?;
    std::fs::rename(&tmp, &path)
}

/// Bind `127.0.0.1:<port>` exclusively.
pub fn bind_exclusive(port: u16) -> io::Result<TcpListener> {
    #[cfg(windows)]
    {
        windows_impl::bind_exclusive(port)
    }
    #[cfg(not(windows))]
    {
        TcpListener::bind(std::net::SocketAddrV4::new(Ipv4Addr::LOCALHOST, port))
    }
}

/// Bind the default port, else up to [`FALLBACK_PORTS`] after it (A8).
pub fn bind_with_fallback(default_port: u16) -> io::Result<TcpListener> {
    let mut last = None;
    for offset in 0..=FALLBACK_PORTS {
        let Some(port) = default_port.checked_add(offset) else {
            break;
        };
        match bind_exclusive(port) {
            Ok(listener) => return Ok(listener),
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap_or_else(|| io::Error::new(io::ErrorKind::AddrInUse, "no port available")))
}

/// Shared state of a running endpoint.
#[derive(Debug)]
pub struct WsServer {
    listener: TcpListener,
    port: u16,
    token: String,
    coordinator: Arc<Coordinator>,
    per_caller: Arc<Mutex<HashMap<String, usize>>>,
}

fn terminal_event(status: IntegrationStatus) -> bool {
    matches!(
        status,
        IntegrationStatus::Committed
            | IntegrationStatus::Discarded
            | IntegrationStatus::Returned
            | IntegrationStatus::Expired
            | IntegrationStatus::RecoveryRequired
    )
}

/// Remember a transaction whose outcome this connection should hear. Offers
/// that the rules immediately leave are never tracked; already-terminal
/// replies are tracked too so the terminal event is still emitted once.
fn watch_event_tx(
    req: &Value,
    reply: &Value,
    watched: &mut std::collections::HashSet<String>,
) {
    let Some(tx) = req.get("tx").and_then(Value::as_str) else {
        return;
    };
    if tx.is_empty() || watched.len() >= EVENT_WATCH_CAP {
        return;
    }
    let op = req.get("op").and_then(Value::as_str).unwrap_or("");
    let status = reply.get("status").and_then(Value::as_str).unwrap_or("");
    let track = match op {
        "offer" => status == "verdict" && reply.get("verdict").and_then(Value::as_str) == Some("take"),
        "release" | "query" | "return" | "show" => matches!(
            status,
            "prepared" | "committed" | "recovery-required" | "returned" | "discarded" | "expired"
        ),
        _ => false,
    };
    if track {
        watched.insert(tx.to_string());
    }
}

/// Emit each watched transaction's first terminal state. Events are emitted
/// only for transactions this WebSocket session saw; a transaction offered
/// over native messaging keeps the client-side NM polling path (D4.3/A9).
fn drain_events(
    stream: &mut TcpStream,
    coordinator: &Coordinator,
    caller: &str,
    watched: &mut std::collections::HashSet<String>,
) -> io::Result<()> {
    let txs: Vec<String> = watched.iter().cloned().collect();
    for tx in txs {
        let Ok(reply) = coordinator.query(caller, &tx) else {
            continue;
        };
        if !terminal_event(reply.status) {
            continue;
        }
        let event = render_reply(crate::integration_wire::WIRE_V2, "event", &reply);
        write_text(stream, &event)?;
        watched.remove(&tx);
    }
    Ok(())
}

impl WsServer {
    /// Bind with fallback and prepare to serve. `token` is the per-start
    /// WS token (distinct from the pipe pairing secret).
    pub fn bind(
        coordinator: Arc<Coordinator>,
        default_port: u16,
        token: String,
    ) -> io::Result<WsServer> {
        let listener = bind_with_fallback(default_port)?;
        let port = listener.local_addr()?.port();
        Ok(WsServer {
            listener,
            port,
            token,
            coordinator,
            per_caller: Arc::default(),
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// Accept loop: one thread per connection. Returns when `stop` is set
    /// and one more connection arrives (process lifetime in the GUI).
    pub fn serve(self, stop: Arc<AtomicBool>) -> io::Result<()> {
        let shared = Arc::new(self);
        for conn in shared.listener.incoming() {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            let Ok(stream) = conn else { continue };
            let server = shared.clone();
            std::thread::spawn(move || server.handle(stream));
        }
        Ok(())
    }

    fn handle(&self, mut stream: TcpStream) {
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(PAIR_TIMEOUT));
        let head = match read_head(&mut stream) {
            Ok(head) => head,
            Err(_) => return,
        };
        let coordinator = &self.coordinator;
        let admission = admit(&head, self.port, &|origin| {
            coordinator.caller_for_origin(origin).is_some()
        });
        let (origin, key) = match admission {
            Admission::Upgrade { origin, key } => (origin, key),
            Admission::Refuse(status) => return refuse(&mut stream, status),
        };
        let response = format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Accept: {}\r\nSec-WebSocket-Protocol: {SUBPROTOCOL}\r\n\r\n",
            accept_key(&key)
        );
        if stream.write_all(response.as_bytes()).is_err() {
            return;
        }
        // First frame: pair, within the 2 s read timeout set above.
        let caller = match read_message(&mut stream, true) {
            Ok(Message::Text(text)) => self.check_pair(&text, &origin),
            _ => None,
        };
        let Some(caller) = caller else {
            let _ = write_close(&mut stream, CLOSE_UNAUTHORIZED);
            graceful_close(&mut stream);
            return;
        };
        if !self.enter(&caller) {
            let _ = write_close(&mut stream, 1013);
            return;
        }
        if write_text(&mut stream, &json!({"v": 2, "op": "pair", "ok": true})).is_ok() {
            self.session(&mut stream, &caller);
        }
        self.leave(&caller);
    }

    fn check_pair(&self, text: &str, origin: &str) -> Option<String> {
        let frame: Value = serde_json::from_str(text).ok()?;
        if frame.get("v").and_then(Value::as_u64) != Some(2)
            || frame.get("op").and_then(Value::as_str) != Some("pair")
        {
            return None;
        }
        let token = frame.get("token").and_then(Value::as_str)?;
        let caller = frame.get("caller").and_then(Value::as_str)?;
        if !secret_eq(token, &self.token) {
            return None;
        }
        // The caller must own the Origin it connected from.
        if self.coordinator.caller_for_origin(origin).as_deref() != Some(caller) {
            return None;
        }
        self.coordinator
            .caller_allowed(caller)
            .then(|| caller.to_string())
    }

    fn enter(&self, caller: &str) -> bool {
        let mut map = self.per_caller.lock().expect("ws lock poisoned");
        let n = map.entry(caller.to_string()).or_insert(0);
        if *n >= MAX_CONNECTIONS_PER_CALLER {
            return false;
        }
        *n += 1;
        true
    }

    fn leave(&self, caller: &str) {
        let mut map = self.per_caller.lock().expect("ws lock poisoned");
        if let Some(n) = map.get_mut(caller) {
            *n = n.saturating_sub(1);
        }
    }

    fn session(&self, stream: &mut TcpStream, caller: &str) {
        // The read timeout is also the event-pump tick. Keeping event writes
        // on this same thread means a pushed event can never interleave with
        // a reply frame on the socket (RFC 6455 has no frame interleaving).
        let _ = stream.set_read_timeout(Some(EVENT_POLL));
        let mut window = Instant::now();
        let mut offers_in_window = 0u32;
        let mut pinged = false;
        let mut last_activity = Instant::now();
        let mut watched = std::collections::HashSet::<String>::new();
        let mut last_appearance = self.coordinator.appearance();
        loop {
            match read_message(stream, true) {
                Ok(Message::Text(text)) => {
                    pinged = false;
                    last_activity = Instant::now();
                    let req: Value = match serde_json::from_str(&text) {
                        Ok(v) => v,
                        Err(_) => json!({}),
                    };
                    if req.get("op").and_then(Value::as_str) == Some("offer") {
                        if window.elapsed() >= Duration::from_secs(1) {
                            window = Instant::now();
                            offers_in_window = 0;
                        }
                        offers_in_window += 1;
                        if offers_in_window > MAX_OFFERS_PER_SECOND {
                            let mut reply = json!({"v": 2, "op": "offer",
                                "tx": req.get("tx").cloned().unwrap_or(json!("")),
                                "status": "conflict", "detail": "rate limited"});
                            if let Some(id) = req.get("id").and_then(Value::as_u64) {
                                reply["id"] = json!(id);
                            }
                            if write_text(stream, &reply).is_err() {
                                return;
                            }
                            continue;
                        }
                    }
                    let reply = dispatch(&self.coordinator, caller, &req);
                    if write_text(stream, &reply).is_err() {
                        return;
                    }
                    watch_event_tx(&req, &reply, &mut watched);
                }
                Ok(Message::Ping(payload)) => {
                    if write_frame(stream, 0xA, &payload).is_err() {
                        return;
                    }
                }
                Ok(Message::Pong) => {
                    pinged = false;
                    last_activity = Instant::now();
                }
                Ok(Message::Binary) => {
                    // Text frames only.
                    let _ = write_close(stream, 1003);
                    return;
                }
                Ok(Message::Close) => {
                    let _ = write_close(stream, 1000);
                    return;
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    if drain_events(stream, &self.coordinator, caller, &mut watched).is_err() {
                        return;
                    }
                    let current_appearance = self.coordinator.appearance();
                    if current_appearance != last_appearance {
                        if let Some(ref appearance) = current_appearance {
                            let frame = json!({
                                "v": 2,
                                "op": "event",
                                "kind": "appearance",
                                "appearance": appearance,
                            });
                            if write_text(stream, &frame).is_err() {
                                return;
                            }
                        }
                        last_appearance = current_appearance;
                    }
                    if last_activity.elapsed() < IDLE_PING {
                        continue;
                    }
                    if pinged {
                        return;
                    }
                    pinged = true;
                    if write_frame(stream, 0x9, b"udm").is_err() {
                        return;
                    }
                }
                Err(_) => return,
            }
        }
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows_impl {
    use super::*;
    use std::os::windows::io::FromRawSocket;
    use windows_sys::Win32::Networking::WinSock::{
        bind, closesocket, listen, setsockopt, socket, WSAGetLastError, WSAStartup, AF_INET,
        INVALID_SOCKET, IN_ADDR, IN_ADDR_0, IPPROTO_TCP, SOCKADDR, SOCKADDR_IN, SOCKET_ERROR,
        SOCK_STREAM, SOL_SOCKET, WSADATA,
    };

    /// `SO_EXCLUSIVEADDRUSE` is `~SO_REUSEADDR` (winsock2.h); windows-sys
    /// 0.52 does not export it.
    const SO_EXCLUSIVEADDRUSE: i32 = !4;

    pub fn bind_exclusive(port: u16) -> io::Result<TcpListener> {
        unsafe {
            // Reference-counted; std's own sockets do the same.
            let mut data: WSADATA = std::mem::zeroed();
            let _ = WSAStartup(0x0202, &mut data);
            let s = socket(AF_INET as i32, SOCK_STREAM, IPPROTO_TCP);
            if s == INVALID_SOCKET {
                return Err(io::Error::from_raw_os_error(WSAGetLastError()));
            }
            let one: i32 = 1;
            if setsockopt(
                s,
                SOL_SOCKET,
                SO_EXCLUSIVEADDRUSE,
                &one as *const i32 as *const u8,
                std::mem::size_of::<i32>() as i32,
            ) == SOCKET_ERROR
            {
                let e = WSAGetLastError();
                closesocket(s);
                return Err(io::Error::from_raw_os_error(e));
            }
            let addr = SOCKADDR_IN {
                sin_family: AF_INET,
                sin_port: port.to_be(),
                sin_addr: IN_ADDR {
                    S_un: IN_ADDR_0 {
                        S_addr: u32::from(Ipv4Addr::LOCALHOST).to_be(),
                    },
                },
                sin_zero: [0; 8],
            };
            if bind(
                s,
                &addr as *const SOCKADDR_IN as *const SOCKADDR,
                std::mem::size_of::<SOCKADDR_IN>() as i32,
            ) == SOCKET_ERROR
                || listen(s, 64) == SOCKET_ERROR
            {
                let e = WSAGetLastError();
                closesocket(s);
                return Err(io::Error::from_raw_os_error(e));
            }
            Ok(TcpListener::from_raw_socket(s as _))
        }
    }
}
