//! HTTP/3 (QUIC) client built on [`quinn`] + [`h3`].
//!
//! One [`quinn::Endpoint`] is shared by the whole process; connections are
//! pooled per origin and multiplexed (that is the point of QUIC), so eight
//! segments of one download cost a single handshake.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use bytes::{Buf, Bytes};
use http::header::{
    HeaderMap, HeaderName, HeaderValue, ACCEPT, ACCEPT_ENCODING, IF_RANGE, RANGE, USER_AGENT,
};
use http::StatusCode;
use tokio::sync::Mutex as AsyncMutex;

use crate::error::{Error, Result};
use crate::net::stack::RequestSpec;
use crate::net::tls;
use crate::net::ACCEPT_ENCODING_IDENTITY;

type H3Sender = h3::client::SendRequest<h3_quinn::OpenStreams, Bytes>;
type H3Stream = h3::client::RequestStream<h3_quinn::BidiStream<Bytes>, Bytes>;

/// A pooled HTTP/3 connection to one origin.
#[derive(Clone)]
struct Conn {
    sender: H3Sender,
    quinn: quinn::Connection,
}

/// Connection pool + QUIC endpoint.
pub struct H3Pool {
    endpoint: quinn::Endpoint,
    conns: Arc<AsyncMutex<HashMap<String, Conn>>>,
    /// Guards `Endpoint::connect` + the HTTP/3 handshake.
    connect_timeout: Duration,
    /// Guards a single `send_request`/`recv_response` round trip.
    request_timeout: Duration,
    user_agent: String,
}

impl std::fmt::Debug for H3Pool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("H3Pool")
            .field("endpoint", &self.endpoint.local_addr().ok())
            .field("connect_timeout", &self.connect_timeout)
            .finish()
    }
}

impl H3Pool {
    /// Create the QUIC endpoint (binds an ephemeral UDP port; needs no
    /// privileges and opens no listening TCP port).
    pub fn new(connect_timeout: Duration, user_agent: &str) -> Result<Self> {
        tls::install_default_provider();
        let bind: SocketAddr = "0.0.0.0:0"
            .parse()
            .map_err(|e| Error::Http3(format!("cannot parse bind address: {e}")))?;
        let mut endpoint = quinn::Endpoint::client(bind)
            .map_err(|e| Error::Http3(format!("cannot create QUIC endpoint: {e}")))?;
        // Without a default client config `Endpoint::connect` always fails.
        endpoint.set_default_client_config(tls::tuned_client_config()?);
        Ok(H3Pool {
            endpoint,
            conns: Arc::new(AsyncMutex::new(HashMap::new())),
            connect_timeout,
            request_timeout: connect_timeout.max(Duration::from_secs(10)),
            user_agent: user_agent.to_string(),
        })
    }

    /// Number of live pooled connections (non-blocking).
    pub fn pooled_connections(&self) -> usize {
        match self.conns.try_lock() {
            Ok(conns) => conns
                .values()
                .filter(|c| c.quinn.close_reason().is_none())
                .count(),
            Err(_) => 0,
        }
    }

    /// Send a request, following nothing (redirects are handled by the caller
    /// so it can decide to fall back to HTTP/2 for a different origin).
    pub async fn request(&self, spec: &RequestSpec) -> Result<H3Response> {
        let url = url::Url::parse(&spec.url)?;
        if url.scheme() != "https" {
            return Err(Error::UnsupportedScheme(format!(
                "{} (HTTP/3 requires TLS)",
                url.scheme()
            )));
        }
        let host = url
            .host_str()
            .ok_or_else(|| Error::InvalidUrl("URL has no host".into()))?
            .to_string();
        if host.parse::<std::net::IpAddr>().is_ok() {
            return Err(Error::Http3(format!(
                "HTTP/3 needs a DNS name for SNI, got the IP literal `{host}`"
            )));
        }
        let port = url.port_or_known_default().unwrap_or(443);

        let conn = self.connection(&host, port).await?;
        let mut sender = conn.sender.clone();

        let request = build_request(spec, &self.user_agent)?;
        let mut stream = tokio::time::timeout(
            self.request_timeout,
            sender.send_request(request),
        )
        .await
        .map_err(|_| Error::Timeout {
            secs: self.request_timeout.as_secs(),
        })?
        .map_err(|e| Error::Http3(format!("cannot open HTTP/3 stream: {e}")))?;

        // No request body for GET/HEAD.
        stream
            .finish()
            .await
            .map_err(|e| Error::Http3(format!("cannot finish HTTP/3 stream: {e}")))?;

        let response = tokio::time::timeout(self.request_timeout, stream.recv_response())
            .await
            .map_err(|_| Error::Timeout {
                secs: self.request_timeout.as_secs(),
            })?
            .map_err(|e| Error::Http3(format!("no HTTP/3 response: {e}")))?;

        // The connection is only healthy if the driver is still running.
        if let Some(reason) = conn.quinn.close_reason() {
            self.conns.lock().await.remove(&origin_key(&host, port));
            return Err(Error::Http3(format!("QUIC connection closed: {reason}")));
        }

        Ok(H3Response {
            status: response.status(),
            headers: response.headers().clone(),
            stream,
        })
    }

    /// Reuse a pooled connection or establish a new one.
    async fn connection(&self, host: &str, port: u16) -> Result<Conn> {
        let key = origin_key(host, port);

        // Fast path: healthy pooled connection.
        {
            let conns = self.conns.lock().await;
            if let Some(conn) = conns.get(&key) {
                if conn.quinn.close_reason().is_none() {
                    return Ok(conn.clone());
                }
            }
        }

        // Connect outside the lock so parallel segments do not serialise.
        let conn = self.connect(host, port).await?;
        let mut conns = self.conns.lock().await;
        conns.retain(|_, c| c.quinn.close_reason().is_none());
        if let Some(existing) = conns.get(&key) {
            return Ok(existing.clone());
        }
        conns.insert(key, conn.clone());
        Ok(conn)
    }

    async fn connect(&self, host: &str, port: u16) -> Result<Conn> {
        let addrs = resolve(host, port).await?;
        let mut last_err = Error::Http3(format!("no address found for {host}:{port}"));
        for addr in addrs {
            match self.connect_to(addr, host).await {
                Ok(conn) => {
                    tracing::debug!(host, %addr, "HTTP/3 connection established");
                    return Ok(conn);
                }
                Err(e) => {
                    tracing::debug!(host, %addr, "QUIC connect failed: {e}");
                    last_err = e;
                }
            }
        }
        Err(last_err)
    }

    async fn connect_to(&self, addr: SocketAddr, host: &str) -> Result<Conn> {
        let quinn = tokio::time::timeout(self.connect_timeout, async {
            let connecting = self.endpoint.connect(addr, host).map_err(Error::from)?;
            connecting.await.map_err(Error::from)
        })
        .await
        .map_err(|_| Error::Timeout {
            secs: self.connect_timeout.as_secs(),
        })??;
        let (driver, sender) = tokio::time::timeout(
            self.connect_timeout,
            h3::client::new(h3_quinn::Connection::new(quinn.clone())),
        )
        .await
        .map_err(|_| Error::Timeout {
            secs: self.connect_timeout.as_secs(),
        })?
        .map_err(|e| Error::Http3(format!("HTTP/3 handshake failed: {e}")))?;

        // Drive the connection until it closes. Dropping every `SendRequest`
        // clone closes it cleanly with H3_NO_ERROR.
        let host_owned = host.to_string();
        tokio::spawn(async move {
            let mut driver = driver;
            let err = std::future::poll_fn(|cx| driver.poll_close(cx)).await;
            if !err.is_h3_no_error() {
                tracing::debug!(host = %host_owned, "HTTP/3 connection ended: {err:?}");
            }
        });

        Ok(Conn { sender, quinn })
    }

    /// Close every pooled connection (used on shutdown).
    pub async fn close_all(&self, reason: &str) {
        let mut conns = self.conns.lock().await;
        for (_, conn) in conns.drain() {
            conn.quinn.close(
                quinn::VarInt::from_u32(0),
                reason.as_bytes().get(..32).unwrap_or(b"closing"),
            );
        }
    }
}

/// An HTTP/3 response: headers plus a stream you can pull body chunks from.
pub struct H3Response {
    pub status: StatusCode,
    pub headers: HeaderMap,
    stream: H3Stream,
}

impl std::fmt::Debug for H3Response {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("H3Response")
            .field("status", &self.status)
            .finish()
    }
}

impl H3Response {
    /// Next body chunk, or `None` at the end of the stream.
    pub async fn chunk(&mut self) -> Result<Option<Bytes>> {
        match self.stream.recv_data().await {
            Ok(Some(mut buf)) => {
                let len = buf.remaining();
                if len == 0 {
                    Ok(Some(Bytes::new()))
                } else {
                    Ok(Some(buf.copy_to_bytes(len)))
                }
            }
            Ok(None) => Ok(None),
            Err(e) => Err(Error::Http3(format!("HTTP/3 body read failed: {e}"))),
        }
    }

    /// Stop the transfer (used when we only wanted the headers, or on cancel).
    pub fn abort(&mut self) {
        self.stream.stop_sending(h3::error::Code::H3_NO_ERROR);
    }
}

/// Build the `http::Request` for a spec, including the headers every download
/// request needs.
pub(crate) fn build_request(spec: &RequestSpec, user_agent: &str) -> Result<http::Request<()>> {
    let mut builder = http::Request::builder()
        .method(spec.method.clone())
        .uri(spec.url.as_str())
        .header(USER_AGENT, header_value(user_agent)?)
        .header(ACCEPT, header_value("*/*")?)
        .header(ACCEPT_ENCODING, header_value(ACCEPT_ENCODING_IDENTITY)?);
    if let Some((start, end)) = spec.range {
        let value = match end {
            Some(end) => format!("bytes={start}-{end}"),
            None => format!("bytes={start}-"),
        };
        builder = builder.header(RANGE, header_value(&value)?);
    }
    if let Some(if_range) = &spec.if_range {
        builder = builder.header(IF_RANGE, header_value(if_range)?);
    }
    for (name, value) in &spec.extra_headers {
        let name = HeaderName::from_bytes(name.as_bytes())
            .map_err(|e| Error::Other(format!("bad header name `{name}`: {e}")))?;
        builder = builder.header(name, header_value(value)?);
    }
    builder
        .body(())
        .map_err(|e| Error::Other(format!("cannot build HTTP/3 request: {e}")))
}

fn header_value(value: &str) -> Result<HeaderValue> {
    HeaderValue::from_str(value).map_err(|e| Error::Other(format!("bad header value: {e}")))
}

/// Resolve `host:port`, preferring IPv4 (many home networks have broken IPv6
/// egress) but keeping IPv6 as a fallback.
async fn resolve(host: &str, port: u16) -> Result<Vec<SocketAddr>> {
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        return Ok(vec![SocketAddr::new(ip, port)]);
    }
    let mut addrs: Vec<SocketAddr> = tokio::net::lookup_host((host, port))
        .await
        .map_err(|e| Error::Dns(format!("{host}: {e}")))?
        .collect();
    if addrs.is_empty() {
        return Err(Error::Dns(host.to_string()));
    }
    addrs.sort_by_key(|a| if a.is_ipv4() { 0 } else { 1 });
    Ok(addrs)
}

fn origin_key(host: &str, port: u16) -> String {
    format!("{}:{port}", host.to_ascii_lowercase())
}

/// Shared, thread-safe handle to a pool (the engine keeps one).
pub type SharedH3Pool = Arc<H3Pool>;

