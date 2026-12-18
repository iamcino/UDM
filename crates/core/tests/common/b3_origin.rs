//! Additive large-payload origins for the GA5 measurement battery.
//!
//! The shared transport fixture serves a fixed 262281-byte body, so at the
//! 64 KiB `min_segment_bytes` floor it can never produce the 8 segments the
//! battery needs. These origins serve an arbitrary deterministic payload with
//! generic single-range support over plain HTTP/1.1 and TLS ALPN "h2". HTTP/3
//! reuses `HarnessCa::spawn_h3_file`, which already accepts a payload. The
//! shared fixture and its existing tests are not modified.

#![allow(dead_code)]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use crate::common::dev_tls::HarnessCa;

/// Same generator as the disabled-path proof, so hashes are comparable at
/// equal sizes.
pub fn payload(size: usize) -> Vec<u8> {
    (0..size).map(|i| ((i * 31 + 17) % 251) as u8).collect()
}

pub fn sha(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(data))
}

/// Inclusive single byte range, or `None` for a whole-body request.
fn range(header: Option<&str>, len: usize) -> Option<(usize, usize)> {
    let spec = header?.trim().strip_prefix("bytes=")?;
    let (start, end) = spec.split_once('-')?;
    let start: usize = start.trim().parse().ok()?;
    let end = if end.trim().is_empty() {
        len.checked_sub(1)?
    } else {
        end.trim().parse().ok()?
    };
    if start > end || end >= len {
        return None;
    }
    Some((start, end))
}

/// A region that holds its body past the client's stall timeout. Only the
/// first `limit` intersecting requests stall, so a retry can succeed.
#[derive(Clone, Copy)]
pub struct Stall {
    pub lo: u64,
    pub hi: u64,
    pub hold: Duration,
    pub limit: usize,
}

/// A test-controlled hold on the first full-body response: the origin
/// streams `prefix` bytes, then blocks until the test releases the gate
/// (or the origin stops). It exists so a characterization leg can arm
/// its observation before the transfer is able to complete - the
/// transfer cannot finish early, at any machine load.
#[derive(Clone)]
pub struct Gate {
    pub prefix: usize,
    released: Arc<AtomicBool>,
}

impl Gate {
    pub fn new(prefix: usize) -> Self {
        Self {
            prefix,
            released: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn release(&self) {
        self.released.store(true, Ordering::SeqCst);
    }
}

pub struct PlainOrigin {
    pub url: String,
    pub requests: Arc<AtomicUsize>,
    pub stall_hits: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl PlainOrigin {
    pub fn start(size: usize) -> Self {
        Self::spawn(size, None, None)
    }

    pub fn start_stalled(size: usize, stall: Stall) -> Self {
        Self::spawn(size, Some(stall), None)
    }

    pub fn start_gated(size: usize, gate: Gate) -> Self {
        Self::spawn(size, None, Some(gate))
    }

    fn spawn(size: usize, stall: Option<Stall>, gate: Option<Gate>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/battery.bin", listener.local_addr().unwrap());
        let requests = Arc::new(AtomicUsize::new(0));
        let stall_hits = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (rq, hits, st) = (requests.clone(), stall_hits.clone(), stop.clone());
        let gate_hits = Arc::new(AtomicUsize::new(0));
        let gate = gate.map(Arc::new);
        let thread = thread::spawn(move || {
            let body = Arc::new(payload(size));
            let mut workers = Vec::new();
            while !st.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let (body, rq, hits) = (body.clone(), rq.clone(), hits.clone());
                        let (gate, gh, st2) = (gate.clone(), gate_hits.clone(), st.clone());
                        let gate = gate.as_deref().cloned();
                        workers.push(thread::spawn(move || {
                            let _ = serve_plain(stream, &body, &rq, &hits, stall, gate, &gh, &st2);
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
            requests,
            stall_hits,
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for PlainOrigin {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn serve_plain(
    mut stream: std::net::TcpStream,
    body: &[u8],
    requests: &AtomicUsize,
    stall_hits: &AtomicUsize,
    stall: Option<Stall>,
    gate: Option<Gate>,
    gate_hits: &AtomicUsize,
    stop: &AtomicBool,
) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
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
    let header = text.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.trim()
            .eq_ignore_ascii_case("range")
            .then(|| value.trim().to_string())
    });
    requests.fetch_add(1, Ordering::SeqCst);
    let part = range(header.as_deref(), body.len());
    let (status, slice, content_range) = match part {
        Some((a, b)) => (
            "206 Partial Content",
            &body[a..=b],
            Some(format!("bytes {a}-{b}/{}", body.len())),
        ),
        None => ("200 OK", body, None),
    };
    let mut response = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nETag: \"battery\"\r\nConnection: close\r\n",
        slice.len()
    );
    if let Some(content_range) = content_range {
        response.push_str(&format!("Content-Range: {content_range}\r\n"));
    }
    response.push_str("\r\n");
    stream.write_all(response.as_bytes())?;
    if head {
        return stream.flush();
    }
    if let Some(stall) = stall {
        let (a, b) = part.unwrap_or((0, body.len() - 1));
        let intersects = (a as u64) <= stall.hi && (b as u64) >= stall.lo;
        if intersects && stall_hits.fetch_add(1, Ordering::SeqCst) < stall.limit {
            thread::sleep(stall.hold);
        }
    }
    // The gate holds only the first response that starts at byte 0
    // with a body longer than the prefix - probes and range resumes
    // never qualify.
    let gated = match &gate {
        Some(g) => {
            let (a, _) = part.unwrap_or((0, body.len() - 1));
            a == 0 && slice.len() > g.prefix && gate_hits.fetch_add(1, Ordering::SeqCst) == 0
        }
        None => false,
    };
    let mut offset = 0;
    while offset < slice.len() {
        let end = (offset + 16 * 1024).min(slice.len());
        if stream.write_all(&slice[offset..end]).is_err() {
            return Ok(());
        }
        offset = end;
        if gated && offset >= gate.as_ref().unwrap().prefix {
            let gate = gate.as_ref().unwrap();
            let _ = stream.flush();
            let mut waited = Duration::ZERO;
            while !gate.released.load(Ordering::SeqCst)
                && !stop.load(Ordering::Relaxed)
                && waited < Duration::from_secs(120)
            {
                thread::sleep(Duration::from_millis(5));
                waited += Duration::from_millis(5);
            }
        }
    }
    stream.flush()
}

/// TLS origin negotiating ALPN "h2" only, so a negotiated session cannot be
/// mistaken for HTTP/1.1.
pub struct TlsH2Origin {
    pub url: String,
    /// TCP authority port, the alt-svc origin key an H3 leg must map from.
    pub port: u16,
    pub requests: Arc<AtomicUsize>,
    shutdown: tokio::sync::watch::Sender<bool>,
    join: tokio::task::JoinHandle<()>,
}

impl TlsH2Origin {
    pub async fn start(ca: &HarnessCa, size: usize) -> Result<Self, String> {
        let acceptor = tokio_rustls::TlsAcceptor::from(ca.server_config_alpn(&[b"h2"])?);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| format!("bind: {e}"))?;
        let addr = listener.local_addr().map_err(|e| format!("addr: {e}"))?;
        let url = format!("https://localhost:{}/battery.bin", addr.port());
        let requests = Arc::new(AtomicUsize::new(0));
        let (shutdown, mut shutdown_rx) = tokio::sync::watch::channel(false);
        let rq = requests.clone();
        let join = tokio::spawn(async move {
            let body = Arc::new(payload(size));
            loop {
                let accepted = tokio::select! {
                    biased;
                    changed = shutdown_rx.changed() => {
                        if changed.is_err() || *shutdown_rx.borrow() { break; }
                        continue;
                    }
                    accepted = listener.accept() => accepted,
                };
                let Ok((stream, _)) = accepted else { break };
                let (acceptor, body, rq) = (acceptor.clone(), body.clone(), rq.clone());
                tokio::spawn(async move {
                    let Ok(tls) = acceptor.accept(stream).await else {
                        return;
                    };
                    if tls.get_ref().1.alpn_protocol() != Some(b"h2".as_slice()) {
                        return;
                    }
                    let Ok(mut conn) = h2::server::handshake(tls).await else {
                        return;
                    };
                    while let Some(Ok((request, respond))) = conn.accept().await {
                        rq.fetch_add(1, Ordering::SeqCst);
                        let body = body.clone();
                        tokio::spawn(async move {
                            let _ = serve_h2(request, respond, &body).await;
                        });
                    }
                });
            }
        });
        Ok(Self {
            url,
            port: addr.port(),
            requests,
            shutdown,
            join,
        })
    }

    pub async fn shutdown(self) {
        let _ = self.shutdown.send(true);
        let _ = tokio::time::timeout(Duration::from_secs(2), self.join).await;
    }
}

async fn serve_h2(
    request: http::Request<h2::RecvStream>,
    mut respond: h2::server::SendResponse<bytes::Bytes>,
    body: &[u8],
) -> Result<(), String> {
    let head = request.method() == http::Method::HEAD;
    let header = request
        .headers()
        .get(http::header::RANGE)
        .and_then(|v| v.to_str().ok());
    let part = range(header, body.len());
    let (status, slice, content_range) = match part {
        Some((a, b)) => (
            http::StatusCode::PARTIAL_CONTENT,
            &body[a..=b],
            Some(format!("bytes {a}-{b}/{}", body.len())),
        ),
        None => (http::StatusCode::OK, body, None),
    };
    let mut builder = http::Response::builder()
        .status(status)
        .header(http::header::CONTENT_LENGTH, slice.len())
        .header(http::header::ACCEPT_RANGES, "bytes")
        .header(http::header::ETAG, "\"battery\"");
    if let Some(content_range) = content_range {
        builder = builder.header(http::header::CONTENT_RANGE, content_range);
    }
    let response = builder.body(()).map_err(|e| format!("response: {e}"))?;
    let mut send = respond
        .send_response(response, head)
        .map_err(|e| format!("send response: {e}"))?;
    if head {
        return Ok(());
    }
    let mut offset = 0;
    while offset < slice.len() {
        let end = (offset + 16 * 1024).min(slice.len());
        send.reserve_capacity(end - offset);
        let capacity = match futures_util::future::poll_fn(|cx| send.poll_capacity(cx)).await {
            Some(Ok(n)) if n > 0 => n,
            Some(Ok(_)) => {
                tokio::task::yield_now().await;
                continue;
            }
            _ => return Ok(()),
        };
        let end = end.min(offset + capacity);
        if send
            .send_data(bytes::Bytes::copy_from_slice(&slice[offset..end]), false)
            .is_err()
        {
            return Ok(());
        }
        offset = end;
    }
    let _ = send.send_data(bytes::Bytes::new(), true);
    Ok(())
}
