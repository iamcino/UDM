//! The transport façade: one API for "probe this URL" and "open this byte
//! range", with HTTP/3 attempted first when we know (or are told) that the
//! origin supports it, and automatic fallback to HTTP/2 or HTTP/1.1.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use futures_util::stream::BoxStream;
use futures_util::StreamExt;
use http::header::{HeaderMap, HeaderName, LOCATION};
use http::Method;
use parking_lot::RwLock;
use tokio::sync::watch;
use url::Url;

use crate::config::{Settings, TransportPref};
use crate::error::{Error, Result};
use crate::net::altsvc::{origin_key, AltSvcEntry, AltSvcStore};
use crate::net::gauge::{EngineConnections, ProtocolGauge};
use crate::net::h3::{H3Pool, H3Response};
use crate::net::http12::{Family, Http12Client};
use crate::net::{self};
use crate::store::records::TransportKind;
use crate::util;
use hyper_util::client::proxy::matcher::Matcher;

/// The subset of [`Settings`] the transports care about.
#[derive(Clone, Debug)]
pub struct NetSettings {
    pub user_agent: String,
    pub connect_timeout: Duration,
    pub stall_timeout: Duration,
    pub max_redirects: u32,
    /// Requests go through a proxy: the system's or UDM's own.
    pub use_system_proxy: bool,
    /// UDM's own proxy. It replaces the system's.
    pub own_proxy: Option<ProxyRoute>,
    /// Logins the person set for a site.
    pub logins: std::sync::Arc<crate::sites::Logins>,
    pub http3_enabled: bool,
    pub learn_alt_svc: bool,
    pub alt_svc_max_age: Duration,
    /// Dual-path transfers use the QUIC pool as their IPv4 path.
    pub h3_ipv4_only: bool,
    pub default_pref: TransportPref,
}

impl NetSettings {
    pub fn from_settings(s: &Settings) -> Self {
        NetSettings {
            user_agent: s.user_agent.clone(),
            connect_timeout: Duration::from_secs(s.connect_timeout_secs),
            stall_timeout: Duration::from_secs(s.stall_timeout_secs),
            max_redirects: s.max_redirects,
            use_system_proxy: s.use_system_proxy || s.own_proxy.on,
            own_proxy: s
                .own_proxy
                .on
                .then(|| ProxyRoute::from_settings(&s.own_proxy)),
            logins: std::sync::Arc::new(crate::sites::Logins::from_rules(&s.site_rules)),
            http3_enabled: s.http3_enabled,
            learn_alt_svc: s.learn_alt_svc,
            alt_svc_max_age: Duration::from_secs(s.alt_svc_max_age_secs),
            h3_ipv4_only: s.dual_stack_paths,
            default_pref: s.transport_pref,
        }
    }
}

/// UDM's own proxy with its login unsealed. Never logged.
#[derive(Clone)]
pub struct ProxyRoute {
    address: String,
    login: Option<crate::sites::Login>,
}

/// Addresses that never go through UDM's own proxy: this computer and the
/// local network, where a NAS lives.
const LOCAL: &str = "localhost,.local,127.0.0.0/8,::1,10.0.0.0/8,172.16.0.0/12,192.168.0.0/16,\
                     169.254.0.0/16,fc00::/7,fe80::/10";

impl std::fmt::Debug for ProxyRoute {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProxyRoute")
            .field("address", &self.address)
            .field("login", &self.login.is_some())
            .finish()
    }
}

impl ProxyRoute {
    fn from_settings(own: &crate::sites::OwnProxy) -> Self {
        let password = crate::request_context::unseal_text(&own.password_sealed);
        ProxyRoute {
            address: own.address.clone(),
            login: (!own.user.is_empty()).then(|| crate::sites::Login {
                user: own.user.clone(),
                password: password.unwrap_or_default(),
            }),
        }
    }

    /// The proxy for the HTTP/1.1 and HTTP/2 client.
    pub(crate) fn client_proxy(&self) -> Result<reqwest::Proxy> {
        let bad = || Error::Other("the proxy address in Settings is not valid".into());
        // SOCKS: let the proxy look names up too, so they do not leak to the
        // local DNS server.
        let address =
            crate::sites::parse_proxy(&self.address)?.replacen("socks5://", "socks5h://", 1);
        let mut url = Url::parse(&address).map_err(|_| bad())?;
        if let Some(login) = &self.login {
            url.set_username(&login.user).map_err(|_| bad())?;
            url.set_password(Some(&login.password)).map_err(|_| bad())?;
        }
        Ok(reqwest::Proxy::all(url)
            .map_err(|_| bad())?
            .no_proxy(reqwest::NoProxy::from_string(LOCAL)))
    }

    /// Which addresses go through it, for the HTTP/3 decision.
    fn matcher(&self) -> Matcher {
        Matcher::builder().all("http://own.proxy").no(LOCAL).build()
    }
}

fn proxy_matcher(settings: &NetSettings) -> Option<Matcher> {
    match &settings.own_proxy {
        Some(own) => Some(own.matcher()),
        None => settings.use_system_proxy.then(Matcher::from_system),
    }
}

/// One HTTP request description (used for both transports).
#[derive(Clone, Debug)]
pub struct RequestSpec {
    /// Frozen family route. IPv6 dispatch always precedes H3 selection.
    pub family_route: Option<FamilyRoute>,
    pub url: String,
    pub method: Method,
    /// `(start, end_inclusive)`; `None` end means "to the end of the file".
    pub range: Option<(u64, Option<u64>)>,
    /// `If-Range` validator so a changed file cannot silently corrupt a resume.
    pub if_range: Option<String>,
    pub extra_headers: Vec<(String, String)>,
    /// Request body (captured POST replay). `None` for GET/HEAD.
    pub body: Option<std::sync::Arc<Vec<u8>>>,
    /// Per-request `User-Agent` (captured browser UA) overriding the
    /// settings value for this request only.
    pub user_agent_override: Option<String>,
}

impl RequestSpec {
    pub fn get(url: &str) -> Self {
        RequestSpec {
            family_route: None,
            url: url.to_string(),
            method: Method::GET,
            range: None,
            if_range: None,
            extra_headers: Vec::new(),
            body: None,
            user_agent_override: None,
        }
    }

    /// POST with a captured replay body. The body must already have
    /// passed the capture cap/single-shot rules (`capture` module);
    /// this builder only carries it to the transport.
    pub fn post(url: &str, body: Vec<u8>, content_type: Option<String>) -> Self {
        let mut spec = RequestSpec {
            method: Method::POST,
            body: Some(std::sync::Arc::new(body)),
            ..RequestSpec::get(url)
        };
        if let Some(ct) = content_type {
            spec.extra_headers.push(("content-type".to_string(), ct));
        }
        spec
    }

    pub fn head(url: &str) -> Self {
        RequestSpec {
            method: Method::HEAD,
            ..RequestSpec::get(url)
        }
    }

    pub fn with_range(mut self, start: u64, end: Option<u64>) -> Self {
        self.range = Some((start, end));
        self
    }

    pub fn with_if_range(mut self, validator: Option<String>) -> Self {
        self.if_range = validator;
        self
    }

    /// A POST with this body (A21). The caller owns the single-request,
    /// no-retry rule; the stack only sends it.
    pub fn post_with_body(mut self, body: Vec<u8>) -> Self {
        self.method = Method::POST;
        self.body = Some(std::sync::Arc::new(body));
        self
    }

    pub fn with_header(mut self, name: &str, value: &str) -> Self {
        self.extra_headers
            .push((name.to_string(), value.to_string()));
        self
    }

    pub(crate) fn with_family_route(mut self, route: Option<FamilyRoute>) -> Self {
        self.family_route = route;
        self
    }
}

#[derive(Clone, Debug)]
pub struct FamilyRoute {
    pub family: Family,
    client: Http12Client,
    /// Frozen endpoint and pool for this task route; None freezes Http12.
    h3: Option<(Arc<H3Pool>, AltSvcEntry)>,
}

#[derive(Clone, Debug)]
pub(crate) struct FamilyPaths(pub [FamilyRoute; 2]);

/// What a probe learned about a URL.
#[derive(Clone, Debug)]
pub struct ProbeInfo {
    /// The URL we were asked about.
    pub url: String,
    /// Where it ended up after redirects.
    pub final_url: String,
    pub status: u16,
    pub size: Option<u64>,
    pub accept_ranges: bool,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub filename_hint: Option<String>,
    pub content_type: Option<String>,
    pub transport: TransportKind,
    /// `Alt-Svc: h3` seen on this response (already stored by [`NetStack`]).
    pub learned_alt_svc: Option<AltSvcEntry>,
    pub headers: HeaderMap,
}

impl ProbeInfo {
    pub fn headers_vec(&self) -> Vec<(String, String)> {
        net::headers_to_vec(&self.headers)
    }

    /// How many segments a fresh plan would open for this probe.
    ///
    /// A strong ETag is not required. Ranges, a known total, identity
    /// coding and a vary list that is empty or only `Accept-Encoding`
    /// are. `requested` is the task's `segments_planned` (settings on
    /// the first run, 1 after a Content-Range total mismatch replan).
    /// The result is the planner's decision, not "up to N".
    pub fn planned_segment_count(&self, requested: u32, min_segment_bytes: u64) -> u32 {
        let Some(total) = self.size.filter(|total| *total > 0) else {
            return 1;
        };
        if !self.accept_ranges {
            return 1;
        }
        if !crate::net::content_coding_is_identity(
            crate::net::content_encoding(&self.headers).as_deref(),
        ) {
            return 1;
        }
        if !crate::net::vary_allows_none_scope(crate::net::vary(&self.headers).as_deref()) {
            return 1;
        }
        crate::util::plan_segments(total, requested.max(1), min_segment_bytes)
            .len()
            .max(1) as u32
    }

    /// Strong ETag for `If-Range`, or nothing.
    ///
    /// A weak tag is not a validator this engine will send. `Last-Modified`
    /// is not either: the field stays on the probe as a hint and is never
    /// copied into this return value.
    pub fn validator(&self) -> Option<String> {
        self.etag
            .as_deref()
            .and_then(net::strong_etag)
            .map(str::to_string)
    }

    pub(crate) fn from_headers(
        headers: &HeaderMap,
        status: u16,
        url: &str,
        final_url: String,
        transport: TransportKind,
    ) -> ProbeInfo {
        let mut size = net::content_length(headers);
        let mut accept_ranges = net::accepts_ranges(headers);
        if status == 206 {
            accept_ranges = true;
            if let Some((_, _, total)) = net::content_range(headers) {
                if total.is_some() {
                    size = total;
                }
            }
        }
        ProbeInfo {
            url: url.to_string(),
            final_url,
            status,
            size,
            accept_ranges,
            etag: net::etag(headers),
            last_modified: net::last_modified(headers),
            filename_hint: net::filename_hint(headers),
            content_type: net::content_type(headers),
            transport,
            learned_alt_svc: None,
            headers: headers.clone(),
        }
    }
}

/// Response body reader for either transport.
pub enum Body {
    /// No body (HEAD, or a status we do not want to read).
    Empty,
    H12(BoxStream<'static, std::result::Result<Bytes, reqwest::Error>>),
    H3(H3Response),
}

impl Body {
    /// Next chunk, `None` at end of body.
    pub async fn chunk(&mut self) -> Result<Option<Bytes>> {
        match self {
            Body::Empty => Ok(None),
            Body::H12(stream) => match stream.next().await {
                Some(Ok(bytes)) => Ok(Some(bytes)),
                Some(Err(e)) => Err(Error::from(e)),
                None => Ok(None),
            },
            Body::H3(response) => response.chunk().await,
        }
    }

    /// Abandon the transfer (frees the connection for reuse where possible).
    pub fn abort(&mut self) {
        self.end_network();
    }

    /// Drop the response body. This is the network terminal for the connection
    /// use-axis: HTTP/3 in-use ends here, before any local tail flush the
    /// caller still has to do. `ActiveRequest` is a different lifetime.
    pub fn end_network(&mut self) {
        match std::mem::replace(self, Body::Empty) {
            Body::Empty => {}
            Body::H12(_) => {
                // Dropping the stream cancels the hyper body.
            }
            Body::H3(mut response) => response.abort(),
        }
    }

    pub fn is_empty(&self) -> bool {
        matches!(self, Body::Empty)
    }
}

impl std::fmt::Debug for Body {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Body::Empty => write!(f, "Body::Empty"),
            Body::H12(_) => write!(f, "Body::H12(..)"),
            Body::H3(response) => write!(f, "Body::H3({response:?})"),
        }
    }
}

/// A successfully issued request (any status; check [`Opened::is_success`]).
#[derive(Debug)]
pub struct Opened {
    /// Peer of this response; observation only, never a family pin.
    pub remote_addr: Option<std::net::SocketAddr>,
    pub status: u16,
    pub headers: HeaderMap,
    pub transport: TransportKind,
    pub final_url: String,
    pub body: Body,
    /// True only for H1/H2 responses whose reqwest client still has its
    /// wall-clock read guard. A budget activated on such a response must
    /// reopen it before waiting for credit; H3 and unguarded H1/H2 are false.
    pub(crate) h12_read_timeout: bool,
}

impl Opened {
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// `206 Partial Content`.
    pub fn is_partial(&self) -> bool {
        self.status == 206
    }

    /// `416 Range Not Satisfiable`. This is not proof the local file is complete.
    pub fn is_range_not_satisfiable(&self) -> bool {
        self.status == 416
    }

    pub fn content_range(&self) -> Option<(u64, u64, Option<u64>)> {
        net::content_range(&self.headers)
    }

    pub fn content_length(&self) -> Option<u64> {
        net::content_length(&self.headers)
    }

    pub fn header(&self, name: &HeaderName) -> Option<String> {
        net::header_str(&self.headers, name)
    }
}

/// How long an HTTP/3 request may go without response headers before the
/// request moves to TCP. The pool's own timeouts add up to a minute, which
/// the user sees as a download stuck at 0%.
const H3_HEADER_WAIT: Duration = Duration::from_secs(3);
/// How long an origin whose HTTP/3 went silent stays on TCP.
const H3_PAUSE: Duration = Duration::from_secs(600);

struct Inner {
    h2_experiment: RwLock<Option<FamilyPaths>>,
    h2_experiment_task: Arc<tokio::sync::Mutex<()>>,
    http: RwLock<Http12Client>,
    http_no_read_timeout: RwLock<Http12Client>,
    test_roots: RwLock<Vec<Vec<u8>>>,
    h3: RwLock<Option<Arc<H3Pool>>>,
    alt_svc: Arc<dyn AltSvcStore>,
    settings: RwLock<NetSettings>,
    /// Armed only by tests. `None` means the tail flush is not held.
    tail_flush: RwLock<Option<Arc<TailFlushGate>>>,
    /// Recent successful (2xx) probes by (url, requested pref), for the
    /// handoff request-economy reuse (rate-limit package unit 2). Only
    /// `probe_cached` reads it; `probe` itself always goes to the wire.
    probe_cache: RwLock<
        std::collections::HashMap<
            (String, TransportPref, Option<String>),
            (ProbeInfo, std::time::Instant),
        >,
    >,
    /// Per-host rate-limit cooldowns (rate-limit package unit 3): when a
    /// host answers 429, the engine records the instant the computed
    /// retry delay ends; tasks targeting the same host wait the
    /// cooldown out instead of issuing requests into the limit. Keyed
    /// by (scheme, host, port). In-memory only, per stack instance.
    host_cooldowns: RwLock<std::collections::HashMap<(String, String, u16), std::time::Instant>>,
    /// Origins whose HTTP/3 went silent, and when to try it again. Apart
    /// from the Alt-Svc failure count, which any answered request resets:
    /// a path can answer HEAD and still lose the download. In-memory only.
    h3_paused: RwLock<std::collections::HashMap<String, std::time::Instant>>,
    /// The system proxy, read when the HTTP/1.1-2 clients are built so both
    /// agree. `None` when the user turned the system proxy off.
    system_proxy: RwLock<Option<Arc<Matcher>>>,
}

/// Holds the segment tail flush after the response body has been dropped.
///
/// The connection use-axis has already ended. `ActiveRequest` stays until the
/// flush is released. Production leaves this unset, so the wait does not run.
#[derive(Debug)]
pub struct TailFlushGate {
    entered: AtomicBool,
    release: watch::Sender<bool>,
    wait: watch::Receiver<bool>,
}

impl TailFlushGate {
    fn new() -> Arc<Self> {
        let (release, wait) = watch::channel(false);
        Arc::new(Self {
            entered: AtomicBool::new(false),
            release,
            wait,
        })
    }

    /// `true` once a worker has dropped the body and is waiting to flush.
    pub fn entered(&self) -> bool {
        self.entered.load(Ordering::SeqCst)
    }

    /// Let the waiting worker flush.
    pub fn release(&self) {
        let _ = self.release.send(true);
    }

    pub(crate) async fn wait_for_release(&self) {
        self.entered.store(true, Ordering::SeqCst);
        let mut wait = self.wait.clone();
        while !*wait.borrow() {
            if wait.changed().await.is_err() {
                return;
            }
        }
    }
}

/// Owns the two transports and the HTTP/3 knowledge base.
pub struct NetStack {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for NetStack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NetStack")
            .field("http3", &self.inner.h3.read().is_some())
            .finish()
    }
}

impl Clone for NetStack {
    fn clone(&self) -> Self {
        NetStack {
            inner: self.inner.clone(),
        }
    }
}

fn referer_header(headers: &[(String, String)]) -> Option<String> {
    headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("referer"))
        .map(|(_, value)| value.clone())
}

fn spec_with_headers(mut spec: RequestSpec, headers: &[(String, String)]) -> RequestSpec {
    for (name, value) in headers {
        spec = spec.with_header(name, value);
    }
    spec
}

impl NetStack {
    pub fn new(settings: &Settings, alt_svc: Arc<dyn AltSvcStore>) -> Result<Self> {
        let net_settings = NetSettings::from_settings(settings);
        let http = Http12Client::new(&net_settings)?;
        let http_no_read_timeout = Http12Client::new_no_read_timeout(&net_settings)?;
        let h3 = if net_settings.http3_enabled {
            match H3Pool::new(net_settings.connect_timeout, &net_settings.user_agent) {
                Ok(pool) => {
                    pool.set_ipv4_only(net_settings.h3_ipv4_only);
                    Some(Arc::new(pool))
                }
                Err(e) => {
                    tracing::warn!("HTTP/3 disabled for this session: {e}");
                    None
                }
            }
        } else {
            None
        };
        let system_proxy = proxy_matcher(&net_settings).map(Arc::new);
        Ok(NetStack {
            inner: Arc::new(Inner {
                h2_experiment: RwLock::new(None),
                h2_experiment_task: Arc::new(tokio::sync::Mutex::new(())),
                http: RwLock::new(http),
                http_no_read_timeout: RwLock::new(http_no_read_timeout),
                test_roots: RwLock::new(Vec::new()),
                h3: RwLock::new(h3),
                alt_svc,
                settings: RwLock::new(net_settings),
                tail_flush: RwLock::new(None),
                probe_cache: RwLock::new(std::collections::HashMap::new()),
                host_cooldowns: RwLock::new(std::collections::HashMap::new()),
                h3_paused: RwLock::new(std::collections::HashMap::new()),
                system_proxy: RwLock::new(system_proxy),
            }),
        })
    }

    pub fn settings(&self) -> NetSettings {
        self.inner.settings.read().clone()
    }

    pub fn alt_svc_store(&self) -> Arc<dyn AltSvcStore> {
        self.inner.alt_svc.clone()
    }

    /// Is the QUIC stack usable in this process?
    pub fn http3_available(&self) -> bool {
        self.inner.h3.read().is_some()
    }

    /// Replace the HTTP/3 pool.
    ///
    /// [`NetStack::new`] still builds its pool with [`H3Pool::new`] (the
    /// operating-system trust store). A dev test installs a pool it already
    /// built. This function does not know that pool's trust anchors.
    pub fn install_h3_pool(&self, pool: Arc<H3Pool>) {
        pool.set_ipv4_only(self.inner.settings.read().h3_ipv4_only);
        *self.inner.h3.write() = Some(pool);
    }

    /// Trust one extra DER root on the HTTP/1.1 and HTTP/2 client.
    ///
    /// The operating-system roots stay. Production never calls this, and it
    /// does not install that root into the QUIC pool. A test that needs
    /// HTTP/3 trust still uses [`Self::install_h3_pool`].
    #[doc(hidden)]
    pub fn install_test_root_der(&self, der: &[u8]) -> Result<()> {
        let settings = self.settings();
        self.inner
            .http
            .write()
            .install_extra_root_der(&settings, der)?;
        self.inner
            .http_no_read_timeout
            .write()
            .install_extra_root_der(&settings, der)?;
        *self.inner.test_roots.write() = vec![der.to_vec()];
        Ok(())
    }

    pub(crate) fn family_paths(
        &self,
        url: &str,
        pref: TransportPref,
        budgeted: bool,
    ) -> Result<FamilyPaths> {
        let parsed = validate(url)?;
        let h3 = self
            .h3_target(&parsed, self.effective_pref(pref))
            .and_then(|entry| self.inner.h3.read().clone().map(|pool| (pool, entry)));
        let settings = self.settings();
        let proxy_guard = self.inner.system_proxy.read().clone();
        let roots = self.inner.test_roots.read();
        let roots: Vec<_> = roots.iter().map(Vec::as_slice).collect();
        // Two builds, hence two connectors and pools. Clones below retain only
        // their own family's configuration throughout this task attempt.
        Ok(FamilyPaths([
            FamilyRoute {
                family: Family::V4,
                h3,
                client: if budgeted {
                    Http12Client::family_no_read_timeout(&settings, &roots, Family::V4, proxy_guard.clone())?
                } else {
                    Http12Client::family(&settings, &roots, Family::V4, proxy_guard.clone())?
                },
            },
            FamilyRoute {
                family: Family::V6,
                h3: None,
                client: if budgeted {
                    Http12Client::family_no_read_timeout(&settings, &roots, Family::V6, proxy_guard.clone())?
                } else {
                    Http12Client::family(&settings, &roots, Family::V6, proxy_guard)?
                },
            },
        ]))
    }

    /// Explicit S3 local-proof adapter, never enabled by settings or application
    /// code. Use an isolated engine with H3 and proxy disabled. The experiment
    /// keeps ONE family path and permits two requests, one per independent pool.
    /// This is neither a production multi-session policy nor a socket census.
    #[doc(hidden)]
    pub fn install_h2_experiment(&self, family: Family) -> Result<()> {
        let settings = self.settings();
        if settings.use_system_proxy || settings.http3_enabled {
            return Err(Error::Unsupported(
                "H2 experiment requires direct Http12-only engine".into(),
            ));
        }
        let mut experiment = self.inner.h2_experiment.write();
        if experiment.is_some() {
            return Err(Error::Unsupported(
                "H2 experiment family is immutable".into(),
            ));
        }
        *experiment = Some(self.build_h2_experiment_paths(family, false)?);
        Ok(())
    }

    pub(crate) async fn h2_experiment_lease(
        &self,
    ) -> Option<(FamilyPaths, tokio::sync::OwnedMutexGuard<()>)> {
        let paths = self.inner.h2_experiment.read().clone()?;
        // One experimental transfer per engine. The existing queue/per-origin
        // task limits still apply on top; no cross-task dial policy is invented.
        let lease = self.inner.h2_experiment_task.clone().lock_owned().await;
        Some((paths, lease))
    }

    pub(crate) fn build_h2_experiment_paths(
        &self,
        family: Family,
        budgeted: bool,
    ) -> Result<FamilyPaths> {
        let settings = self.settings();
        if settings.use_system_proxy || settings.http3_enabled {
            return Err(Error::Unsupported("H2 experiment settings changed".into()));
        }
        let roots = self.inner.test_roots.read();
        let roots: Vec<_> = roots.iter().map(Vec::as_slice).collect();
        let build = || -> Result<FamilyRoute> {
            Ok(FamilyRoute {
                family,
                h3: None,
                client: if budgeted {
                    Http12Client::h2_experiment_no_read_timeout(&settings, &roots, family)?
                } else {
                    Http12Client::h2_experiment(&settings, &roots, family)?
                },
            })
        };
        // Two BUILDS. Cloning here would silently collapse to one session.
        Ok(FamilyPaths([build()?, build()?]))
    }

    /// Hold the next tail flush until [`TailFlushGate::release`].
    ///
    /// The worker drops the response body before it waits, so a test can
    /// observe in-use `0` while `active_requests` is still positive.
    /// Production does not call this.
    pub fn arm_tail_flush_gate(&self) -> Arc<TailFlushGate> {
        let gate = TailFlushGate::new();
        *self.inner.tail_flush.write() = Some(Arc::clone(&gate));
        gate
    }

    pub(crate) fn tail_flush_gate(&self) -> Option<Arc<TailFlushGate>> {
        self.inner.tail_flush.read().clone()
    }

    /// Process-wide connection census.
    ///
    /// H1 and H2 have no pool events yet, so they are `Unknown`. The total
    /// therefore stays `Unavailable` whether or not the H3 gauge was read.
    /// `Unavailable` is not zero: [`EngineConnections::active`] is `None`.
    pub fn engine_connections(&self) -> EngineConnections {
        let http3_enabled = self.inner.settings.read().http3_enabled;
        let h3 = if !http3_enabled {
            ProtocolGauge::Disabled
        } else {
            let pool = self.inner.h3.read().clone();
            match pool {
                Some(pool) => pool.connection_gauge(),
                None => ProtocolGauge::Unknown,
            }
        };
        EngineConnections::from_protocols(ProtocolGauge::Unknown, ProtocolGauge::Unknown, h3)
    }

    /// Apply new settings, rebuilding the clients.
    pub fn update_settings(&self, settings: &Settings) -> Result<()> {
        let next = NetSettings::from_settings(settings);
        self.inner.http.write().rebuild(&next)?;
        self.inner.http_no_read_timeout.write().rebuild(&next)?;
        self.inner.test_roots.write().clear();
        *self.inner.system_proxy.write() = proxy_matcher(&next).map(Arc::new);
        {
            let mut slot = self.inner.h3.write();
            if next.http3_enabled && slot.is_none() {
                *slot = H3Pool::new(next.connect_timeout, &next.user_agent)
                    .map(Arc::new)
                    .ok();
            } else if !next.http3_enabled {
                *slot = None;
            }
            if let Some(pool) = slot.as_ref() {
                pool.set_ipv4_only(next.h3_ipv4_only);
            }
        }
        *self.inner.settings.write() = next;
        Ok(())
    }

    /// Close pooled QUIC connections.
    pub async fn shutdown(&self) {
        let pool = self.inner.h3.read().clone();
        if let Some(pool) = pool {
            pool.close_all("udm shutting down").await;
        }
    }

    // ---------------------------------------------------------------- probe

    /// Ask the server about size / range support without downloading.
    /// Probe a URL on the wire and, on a 2xx result, remember it for
    /// [`NetStack::probe_cached`]. Every call issues its requests; the
    /// cache never shortens a `probe` call itself.
    pub async fn probe(&self, url: &str, pref: TransportPref) -> Result<ProbeInfo> {
        self.probe_with_headers(url, pref, &[]).await
    }

    /// Probe with additional request headers. Successful results are cached
    /// under the Referer they carried so refererless and referer-carrying
    /// probes can never reuse each other.
    pub async fn probe_with_headers(
        &self,
        url: &str,
        pref: TransportPref,
        headers: &[(String, String)],
    ) -> Result<ProbeInfo> {
        let info = self.probe_uncached(url, pref, headers).await?;
        if (200..300).contains(&info.status) {
            self.cache_probe(url, pref, referer_header(headers), &info);
        }
        Ok(info)
    }

    /// The most recent 2xx probe of exactly this (url, pref), if it is
    /// younger than `max_age`. Never issues a request. The handoff path
    /// uses it so the engine admission can reuse the probe the handoff
    /// dialog just ran on this same stack instead of probing again
    /// (rate-limit package unit 2: one probe per handoff).
    pub fn probe_cached(
        &self,
        url: &str,
        pref: TransportPref,
        max_age: Duration,
    ) -> Option<ProbeInfo> {
        self.probe_cached_with_referer(url, pref, max_age, None)
    }

    /// Referer-aware form of [`NetStack::probe_cached`].
    pub fn probe_cached_with_referer(
        &self,
        url: &str,
        pref: TransportPref,
        max_age: Duration,
        referer: Option<&str>,
    ) -> Option<ProbeInfo> {
        let key = (url.to_string(), pref, referer.map(str::to_string));
        let mut cache = self.inner.probe_cache.write();
        let (info, at) = cache.get(&key)?;
        if at.elapsed() <= max_age {
            Some(info.clone())
        } else {
            cache.remove(&key);
            None
        }
    }

    fn cache_probe(
        &self,
        url: &str,
        pref: TransportPref,
        referer: Option<String>,
        info: &ProbeInfo,
    ) {
        const PROBE_CACHE_CAP: usize = 64;
        let mut cache = self.inner.probe_cache.write();
        if cache.len() >= PROBE_CACHE_CAP {
            cache.retain(|_, (_, at)| at.elapsed() <= Duration::from_secs(600));
            while cache.len() >= PROBE_CACHE_CAP {
                let oldest = cache
                    .iter()
                    .min_by_key(|(_, (_, at))| *at)
                    .map(|(k, _)| k.clone());
                match oldest {
                    Some(k) => {
                        cache.remove(&k);
                    }
                    None => break,
                }
            }
        }
        cache.insert(
            (url.to_string(), pref, referer),
            (info.clone(), std::time::Instant::now()),
        );
    }

    // ------------------------------------------------------- host cooldown

    /// The (scheme, host, port) key a URL's cooldown is recorded under.
    /// `None` for a URL that does not parse or has no host: such a URL
    /// never carries a cooldown and is never blocked by one.
    fn host_key(url: &str) -> Option<(String, String, u16)> {
        let parsed = validate(url).ok()?;
        let host = parsed.host_str()?.to_ascii_lowercase();
        let port = parsed.port_or_known_default()?;
        Some((parsed.scheme().to_string(), host, port))
    }

    /// Record that `url`'s host answered 429 and stays off-limits until
    /// `until` (the engine passes the end of the retry delay it computed
    /// for the 429). A later 429 extends the cooldown; an earlier
    /// instant never shortens it (rate-limit package unit 3).
    pub fn note_rate_limited(&self, url: &str, until: std::time::Instant) {
        const COOLDOWN_CAP: usize = 256;
        let Some(key) = Self::host_key(url) else {
            return;
        };
        let mut map = self.inner.host_cooldowns.write();
        if let Some(existing) = map.get_mut(&key) {
            if until > *existing {
                *existing = until;
            }
            return;
        }
        if map.len() >= COOLDOWN_CAP {
            let now = std::time::Instant::now();
            map.retain(|_, deadline| *deadline > now);
            while map.len() >= COOLDOWN_CAP {
                let soonest = map
                    .iter()
                    .min_by_key(|(_, deadline)| *deadline)
                    .map(|(k, _)| k.clone());
                match soonest {
                    Some(k) => {
                        map.remove(&k);
                    }
                    None => break,
                }
            }
        }
        map.insert(key, until);
    }

    /// The instant `url`'s host cooldown ends, if one is still running.
    /// An expired entry is evicted and reports as no cooldown.
    pub fn cooldown_until(&self, url: &str) -> Option<std::time::Instant> {
        let key = Self::host_key(url)?;
        let mut map = self.inner.host_cooldowns.write();
        let until = *map.get(&key)?;
        if until > std::time::Instant::now() {
            Some(until)
        } else {
            map.remove(&key);
            None
        }
    }

    /// Clear `url`'s host cooldown: the host answered successfully, so
    /// the limit window is over (rate-limit package unit 3).
    pub fn clear_cooldown(&self, url: &str) {
        let Some(key) = Self::host_key(url) else {
            return;
        };
        self.inner.host_cooldowns.write().remove(&key);
    }

    async fn probe_uncached(
        &self,
        url: &str,
        pref: TransportPref,
        headers: &[(String, String)],
    ) -> Result<ProbeInfo> {
        let parsed = validate(url)?;
        let effective = self.effective_pref(pref);

        let experiment = self.inner.h2_experiment.read().clone();
        if let Some(paths) = experiment {
            let settings = self.settings();
            if settings.use_system_proxy
                || settings.http3_enabled
                || effective == TransportPref::Http3Only
            {
                return Err(Error::Unsupported(
                    "H2 experiment settings/policy ineligible".into(),
                ));
            }
            // Metadata uses the first of the SAME two pools: no third client,
            // Happy Eyeballs family change or H1 observation inside the proof.
            return self
                .probe_http12_client(&parsed, paths.0[0].client.clone(), headers)
                .await;
        }

        if let Some(entry) = self.h3_target(&parsed, effective) {
            let probe = self.probe_h3(&parsed, &entry, headers);
            let only_h3 = effective == TransportPref::Http3Only;
            match self.h3_or_give_up(url, only_h3, probe).await {
                Ok(info) => {
                    self.record_h3_success(&entry.origin);
                    return Ok(info);
                }
                Err(e) => {
                    self.record_h3_failure(&entry.origin);
                    if effective == TransportPref::Http3Only
                        || matches!(e, Error::Tls(_) | Error::RemoteChanged)
                    {
                        return Err(e);
                    }
                    tracing::info!(
                        origin = %entry.origin,
                        "HTTP/3 probe failed ({e}); falling back to HTTP/2 or HTTP/1.1"
                    );
                }
            }
        }

        if effective == TransportPref::Http3Only {
            return Err(Error::Unsupported(
                "HTTP/3-only task has no eligible QUIC endpoint".into(),
            ));
        }
        self.probe_http12(&parsed, headers).await
    }

    async fn probe_http12(&self, url: &Url, headers: &[(String, String)]) -> Result<ProbeInfo> {
        let client = self.inner.http.read().clone();
        self.probe_http12_client(url, client, headers).await
    }

    async fn probe_http12_client(
        &self,
        url: &Url,
        client: Http12Client,
        headers: &[(String, String)],
    ) -> Result<ProbeInfo> {
        let settings = self.settings();
        let cap = settings
            .connect_timeout
            .saturating_add(settings.stall_timeout);

        let mut info: Option<ProbeInfo> = None;

        // 1) HEAD is cheapest.
        match client
            .send_capped(
                &spec_with_headers(RequestSpec::head(url.as_str()), headers),
                cap,
            )
            .await
        {
            Ok(response) => {
                let status = response.status().as_u16();
                let headers = response.headers().clone();
                let final_url = response.url().to_string();
                let transport = net::transport_from_version(response.version());
                drop(response);
                if (200..300).contains(&status) {
                    let mut probe = ProbeInfo::from_headers(
                        &headers,
                        status,
                        url.as_str(),
                        final_url.clone(),
                        transport,
                    );
                    self.learn_alt_svc(&mut probe, &final_url);
                    info = Some(probe);
                } else {
                    tracing::debug!("HEAD {url} -> HTTP {status}");
                }
            }
            Err(e) => tracing::debug!("HEAD {url} failed: {e}"),
        }

        // 2) If HEAD was refused or uninformative, ask for one byte. This is
        //    also the only reliable way to learn whether Range works.
        let needs_range_probe = match &info {
            None => true,
            Some(i) => i.size.is_none() || !i.accept_ranges,
        };
        if needs_range_probe {
            let spec =
                spec_with_headers(RequestSpec::get(url.as_str()), headers).with_range(0, Some(0));
            let response = client.send_capped(&spec, cap).await?;
            let status = response.status().as_u16();
            let headers = response.headers().clone();
            let final_url = response.url().to_string();
            let transport = net::transport_from_version(response.version());
            drop(response);

            if !(200..300).contains(&status) {
                return Err(Error::HttpStatus {
                    status,
                    url: final_url,
                    retry_after: crate::util::retry_after_for(status, &headers),
                });
            }
            let mut probe = ProbeInfo::from_headers(
                &headers,
                status,
                url.as_str(),
                final_url.clone(),
                transport,
            );
            self.learn_alt_svc(&mut probe, &final_url);
            info = Some(probe);
        }

        info.ok_or_else(|| Error::Connect(format!("no usable response from {url}")))
    }

    async fn probe_h3(
        &self,
        url: &Url,
        entry: &AltSvcEntry,
        request_headers: &[(String, String)],
    ) -> Result<ProbeInfo> {
        let pool = self.h3_pool()?;

        // HEAD first, then a one-byte GET when HEAD is uninformative.
        let (response, final_url) = self
            .h3_exchange(
                &pool,
                spec_with_headers(RequestSpec::head(url.as_str()), request_headers),
                entry,
            )
            .await?;
        let status = response.status.as_u16();
        let headers = response.headers.clone();
        let mut response = response;
        response.abort();

        if !(200..300).contains(&status) {
            // Servers are allowed to refuse HEAD; try a one-byte GET.
            if !matches!(status, 405 | 501 | 403 | 400) {
                return Err(Error::HttpStatus {
                    status,
                    url: final_url,
                    retry_after: crate::util::retry_after_for(status, &headers),
                });
            }
            let (response, final_url) = self
                .h3_exchange(
                    &pool,
                    spec_with_headers(RequestSpec::get(url.as_str()), request_headers)
                        .with_range(0, Some(0)),
                    entry,
                )
                .await?;
            let status = response.status.as_u16();
            let headers = response.headers.clone();
            let mut response = response;
            response.abort();
            if !(200..300).contains(&status) {
                return Err(Error::HttpStatus {
                    status,
                    url: final_url,
                    retry_after: crate::util::retry_after_for(status, &headers),
                });
            }
            let mut probe = ProbeInfo::from_headers(
                &headers,
                status,
                url.as_str(),
                final_url.clone(),
                TransportKind::Http3,
            );
            self.learn_alt_svc(&mut probe, &final_url);
            return Ok(probe);
        }

        let size = net::content_length(&headers);
        let accept_ranges = net::accepts_ranges(&headers);
        if size.is_none() || !accept_ranges {
            let (response, final_url) = self
                .h3_exchange(
                    &pool,
                    spec_with_headers(RequestSpec::get(url.as_str()), request_headers)
                        .with_range(0, Some(0)),
                    entry,
                )
                .await?;
            let status = response.status.as_u16();
            let headers = response.headers.clone();
            let mut response = response;
            response.abort();
            if !(200..300).contains(&status) {
                return Err(Error::HttpStatus {
                    status,
                    url: final_url,
                    retry_after: crate::util::retry_after_for(status, &headers),
                });
            }
            let mut probe = ProbeInfo::from_headers(
                &headers,
                status,
                url.as_str(),
                final_url.clone(),
                TransportKind::Http3,
            );
            self.learn_alt_svc(&mut probe, &final_url);
            return Ok(probe);
        }

        let mut probe = ProbeInfo::from_headers(
            &headers,
            status,
            url.as_str(),
            final_url.clone(),
            TransportKind::Http3,
        );
        self.learn_alt_svc(&mut probe, &final_url);
        Ok(probe)
    }

    // ---------------------------------------------------------------- open

    /// Observe a segment open without changing transport selection or I5.
    pub(crate) async fn open_observed(
        &self,
        spec: &RequestSpec,
        pref: TransportPref,
        table: &Arc<crate::net::lane::LaneTable>,
        task: u64,
        generation: u64,
        segment: usize,
        budgeted: bool,
    ) -> Result<Opened> {
        use crate::net::lane::{OpenObservation, OpenOutcome};
        let mut attempt = table.begin(OpenObservation {
            task,
            generation,
            segment,
            range: spec.range,
            preference: pref,
            requested_family: spec.family_route.as_ref().map(|r| r.family),
            outcome: OpenOutcome::Pending,
            failure: None,
            open_to_headers: None,
            observed_family: None,
            protocol: None,
        });
        let result = self.open(spec, pref, budgeted).await;
        match &result {
            Ok(opened) => attempt.headers(opened.transport, opened.remote_addr),
            Err(error) => attempt.failed(error),
        }
        result
    }
    /// Open a byte range for transfer.
    pub async fn open(
        &self,
        spec: &RequestSpec,
        pref: TransportPref,
        budgeted: bool,
    ) -> Result<Opened> {
        let parsed = validate(&spec.url)?;
        if let Some(route) = &spec.family_route {
            // IPv6 dispatch never enters H3. IPv4 uses only the endpoint frozen
            // before admission, even if a later response advertises another port.
            let h3 = route.h3.as_ref().filter(|_| !self.h3_is_paused(&parsed));
            if let Some((pool, entry)) = h3 {
                let exchange = self.h3_exchange(pool, spec.clone(), entry);
                // A captured POST must not be sent twice just for being slow.
                let patient = spec.body.is_some();
                match self.h3_or_give_up(&spec.url, patient, exchange).await {
                    Ok((response, final_url)) => {
                        self.record_h3_success(&entry.origin);
                        self.learn_alt_svc_headers(&response.headers, &final_url);
                        return Ok(opened_from_h3(response, final_url));
                    }
                    Err(e) => {
                        self.record_h3_failure(&entry.origin);
                        if matches!(e, Error::Tls(_) | Error::RemoteChanged) {
                            return Err(e);
                        }
                    }
                }
            }
            let read_timeout = route.client.has_read_timeout();
            let response = route.client.send(spec).await?;
            self.learn_alt_svc_headers(response.headers(), response.url().as_str());
            return Ok(opened_from_http12(response, read_timeout));
        }
        let effective = self.effective_pref(pref);

        if let Some(entry) = self.h3_target(&parsed, effective) {
            let exchange = async {
                let pool = self.h3_pool()?;
                self.h3_exchange(&pool, spec.clone(), &entry).await
            };
            // A captured POST must not be sent twice just for being slow.
            let patient = effective == TransportPref::Http3Only || spec.body.is_some();
            match self.h3_or_give_up(&spec.url, patient, exchange).await {
                Ok((response, final_url)) => {
                    self.record_h3_success(&entry.origin);
                    self.learn_alt_svc_headers(&response.headers, &final_url);
                    return Ok(opened_from_h3(response, final_url));
                }
                Err(e) => {
                    self.record_h3_failure(&entry.origin);
                    if effective == TransportPref::Http3Only
                        || matches!(e, Error::Tls(_) | Error::RemoteChanged)
                    {
                        return Err(e);
                    }
                    tracing::info!(
                        origin = %entry.origin,
                        "HTTP/3 request failed ({e}); retrying over HTTP/2 or HTTP/1.1"
                    );
                }
            }
        }

        if effective == TransportPref::Http3Only {
            return Err(Error::Unsupported(
                "HTTP/3-only task has no eligible QUIC endpoint".into(),
            ));
        }
        self.open_http12(spec, budgeted).await
    }

    async fn open_http12(&self, spec: &RequestSpec, budgeted: bool) -> Result<Opened> {
        let client = if budgeted {
            self.inner.http_no_read_timeout.read().clone()
        } else {
            self.inner.http.read().clone()
        };
        let read_timeout = client.has_read_timeout();
        let response = client.send(spec).await?;
        self.learn_alt_svc_headers(response.headers(), response.url().as_str());
        Ok(opened_from_http12(response, read_timeout))
    }

    // ---------------------------------------------------------------- h3 plumbing

    fn h3_pool(&self) -> Result<Arc<H3Pool>> {
        self.inner
            .h3
            .read()
            .clone()
            .ok_or_else(|| Error::Http3("the QUIC stack is disabled in settings".to_string()))
    }
    pub(crate) fn effective_pref(&self, pref: TransportPref) -> TransportPref {
        let settings = self.inner.settings.read();
        let resolved = if pref == TransportPref::Auto {
            settings.default_pref
        } else {
            pref
        };
        if !settings.http3_enabled && resolved != TransportPref::Http3Only {
            TransportPref::NoHttp3
        } else {
            resolved
        }
    }

    /// True when the proxy rules route this address through a proxy: the
    /// person's own proxy for everything but the local network, or a
    /// system proxy that intercepts this address. Family paths connect
    /// directly, so they are admitted only where this is false, even
    /// while proxy support is on for ordinary requests.
    pub(crate) fn is_proxied(&self, url: &str) -> bool {
        Url::parse(url).is_ok_and(|url| self.is_system_proxied(&url))
    }

    fn is_system_proxied(&self, url: &Url) -> bool {
        let Ok(uri) = url.as_str().parse::<http::Uri>() else {
            return false;
        };
        self.inner
            .system_proxy
            .read()
            .as_ref()
            .is_some_and(|proxy| proxy.intercept(&uri).is_some())
    }

    /// Should this request go out over QUIC, and to which port?
    fn h3_target(&self, url: &Url, pref: TransportPref) -> Option<AltSvcEntry> {
        if !pref.http3_allowed() {
            return None;
        }
        if url.scheme() != "https" {
            return None;
        }
        let host = url.host_str()?.to_ascii_lowercase();
        if host.parse::<std::net::IpAddr>().is_ok() {
            return None;
        }
        let settings = self.inner.settings.read();
        if !settings.http3_enabled {
            return None;
        }
        let https_port = url.port_or_known_default().unwrap_or(443);
        let key = origin_key(&host, https_port);
        // A login is only added to HTTP/1.1 and HTTP/2 requests. The person's
        // own proxy is never gone around, not even for "HTTP/3 only".
        if settings.logins.basic_for(url).is_some()
            || (settings.own_proxy.is_some() && self.is_system_proxied(url))
        {
            return None;
        }
        // QUIC cannot go through an HTTP proxy. Where the system routes this
        // address through one, going around it would leak or simply fail.
        if pref != TransportPref::Http3Only
            && (self.h3_is_paused(url) || self.is_system_proxied(url))
        {
            return None;
        }

        if let Some(entry) = self.inner.alt_svc.get(&key) {
            if entry.host.eq_ignore_ascii_case(&host)
                && entry.is_valid(util::now_millis(), settings.alt_svc_max_age.as_secs())
            {
                return Some(entry);
            }
        }
        if pref.http3_eager() {
            // Speculative: assume QUIC on the same port. Failures are counted,
            // so we stop trying quickly when the origin has no QUIC listener.
            return Some(AltSvcEntry::new(&host, https_port, 0));
        }
        None
    }

    /// Run an HTTP/3 exchange, but unless `patient` stop waiting for its
    /// headers after [`H3_HEADER_WAIT`] and keep the origin off HTTP/3.
    async fn h3_or_give_up<T>(
        &self,
        url: &str,
        patient: bool,
        exchange: impl std::future::Future<Output = Result<T>>,
    ) -> Result<T> {
        if patient {
            return exchange.await;
        }
        match tokio::time::timeout(H3_HEADER_WAIT, exchange).await {
            Ok(result) => result,
            Err(_) => {
                self.pause_h3(url);
                Err(Error::Timeout {
                    secs: H3_HEADER_WAIT.as_secs(),
                })
            }
        }
    }

    /// Keep `url`'s origin on HTTP/2 and HTTP/1.1 for [`H3_PAUSE`]. Tasks set
    /// to HTTP/3 only ignore this.
    pub(crate) fn pause_h3(&self, url: &str) {
        let Some(origin) = Url::parse(url).ok().as_ref().and_then(origin_of) else {
            return;
        };
        let now = std::time::Instant::now();
        let mut paused = self.inner.h3_paused.write();
        paused.retain(|_, until| *until > now);
        paused.insert(origin, now + H3_PAUSE);
    }

    fn h3_is_paused(&self, url: &Url) -> bool {
        let Some(origin) = origin_of(url) else {
            return false;
        };
        self.inner
            .h3_paused
            .read()
            .get(&origin)
            .is_some_and(|until| *until > std::time::Instant::now())
    }

    fn record_h3_failure(&self, origin: &str) {
        if self.inner.settings.read().learn_alt_svc {
            self.inner.alt_svc.record_failure(origin);
        }
    }

    fn record_h3_success(&self, origin: &str) {
        if self.inner.settings.read().learn_alt_svc {
            self.inner.alt_svc.record_success(origin);
        }
    }

    /// Send a request over HTTP/3, following redirects as long as they stay on
    /// origins that also speak HTTP/3.
    async fn h3_exchange(
        &self,
        pool: &H3Pool,
        spec: RequestSpec,
        entry: &AltSvcEntry,
    ) -> Result<(H3Response, String)> {
        let max_redirects = self.inner.settings.read().max_redirects;
        let mut spec = spec;
        let mut current = spec.url.clone();

        // Deterministic freeze: a live pooled connection for this host
        // is the frozen endpoint. A later Alt-Svc advertisement that
        // repoints the origin (the store may already name another port)
        // does not move exchanges while that connection lives; it takes
        // effect on the next cold open, once the pool is empty for the
        // host. Without this, whether an open lands on the frozen
        // endpoint or the newly advertised one is a race between header
        // processing and the open - the T2/T3 load flake.
        let dial_port = match pool.live_endpoint(&entry.host).await {
            Some(addr) => addr.port(),
            None => entry.port,
        };
        for _ in 0..=max_redirects {
            let mut response = pool.request_at(&spec, &entry.host, dial_port).await?;
            if !response.status.is_redirection() {
                return Ok((response, current));
            }
            let location = match net::header_str(&response.headers, &LOCATION) {
                Some(l) => l,
                None => return Ok((response, current)),
            };
            response.abort();
            let next = Url::parse(&current)?.join(&location)?;
            let next = validate(next.as_str())?;

            // An endpoint is authenticated for this logical host only. An
            // actual origin redirect is identity change, never an Alt-Svc hop.
            let original = Url::parse(&spec.url)?;
            if next.origin() != original.origin() {
                return Err(Error::RemoteChanged);
            }
            spec.url = next.to_string();
            current = next.to_string();
        }
        Err(Error::Other(format!(
            "more than {max_redirects} redirects over HTTP/3"
        )))
    }

    // ---------------------------------------------------------------- alt-svc

    fn learn_alt_svc(&self, probe: &mut ProbeInfo, final_url: &str) {
        if let Some(entry) = self.learn_alt_svc_headers(&probe.headers, final_url) {
            probe.learned_alt_svc = Some(entry);
        }
    }

    /// Store an `Alt-Svc: h3` advertisement, if the settings allow it.
    fn learn_alt_svc_headers(&self, headers: &HeaderMap, final_url: &str) -> Option<AltSvcEntry> {
        if !self.inner.settings.read().learn_alt_svc {
            return None;
        }
        let url = Url::parse(final_url).ok()?;
        let host = url.host_str()?.to_ascii_lowercase();
        let port = url.port_or_known_default().unwrap_or(443);
        let entry = net::alt_svc_from(headers, &host, port)?;
        tracing::debug!(origin = %entry.origin, h3_port = entry.port, "learned HTTP/3 endpoint");
        self.inner.alt_svc.put(entry.clone());
        Some(entry)
    }
}

fn origin_of(url: &Url) -> Option<String> {
    Some(origin_key(url.host_str()?, url.port_or_known_default()?))
}

fn opened_from_http12(response: reqwest::Response, read_timeout: bool) -> Opened {
    let remote_addr = response.remote_addr();
    let status = response.status().as_u16();
    let headers = response.headers().clone();
    let final_url = response.url().to_string();
    let transport = net::transport_from_version(response.version());
    let body = if (200..300).contains(&status) {
        Body::H12(Box::pin(response.bytes_stream()))
    } else {
        Body::Empty
    };
    Opened {
        remote_addr,
        status,
        headers,
        transport,
        final_url,
        body,
        h12_read_timeout: read_timeout,
    }
}

fn opened_from_h3(mut response: H3Response, final_url: String) -> Opened {
    let remote_addr = Some(response.remote_addr);
    let status = response.status.as_u16();
    let headers = response.headers.clone();
    let body = if (200..300).contains(&status) {
        Body::H3(response)
    } else {
        response.abort();
        Body::Empty
    };
    Opened {
        remote_addr,
        status,
        headers,
        transport: TransportKind::Http3,
        final_url,
        body,
        h12_read_timeout: false,
    }
}

/// Parse and validate a user-supplied URL.
pub fn validate(url: &str) -> Result<Url> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err(Error::InvalidUrl("URL is empty".into()));
    }
    let parsed = Url::parse(trimmed)?;
    match parsed.scheme() {
        "http" | "https" => Ok(parsed),
        other => Err(Error::UnsupportedScheme(other.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::MemAltSvc;

    fn stack() -> NetStack {
        let settings = Settings {
            // The machine running the tests may sit behind a proxy.
            use_system_proxy: false,
            ..Settings::default()
        };
        NetStack::new(&settings, Arc::new(MemAltSvc::new())).unwrap()
    }

    #[test]
    fn if_range_validator_is_a_strong_etag_or_nothing() {
        let mut headers = HeaderMap::new();
        headers.insert(http::header::ETAG, "W/\"abc\"".parse().unwrap());
        headers.insert(
            http::header::LAST_MODIFIED,
            "Wed, 21 Oct 2015 07:28:00 GMT".parse().unwrap(),
        );
        let weak = ProbeInfo::from_headers(
            &headers,
            200,
            "http://h/a",
            "http://h/a".into(),
            TransportKind::Http11,
        );
        assert!(weak.validator().is_none());
        assert!(weak.last_modified.is_some());

        let mut headers = HeaderMap::new();
        headers.insert(http::header::ETAG, "\"abc\"".parse().unwrap());
        headers.insert(
            http::header::LAST_MODIFIED,
            "Wed, 21 Oct 2015 07:28:00 GMT".parse().unwrap(),
        );
        let strong = ProbeInfo::from_headers(
            &headers,
            200,
            "http://h/a",
            "http://h/a".into(),
            TransportKind::Http11,
        );
        assert_eq!(strong.validator().as_deref(), Some("\"abc\""));
    }

    #[test]
    fn validates_urls() {
        assert!(validate("https://example.com/x").is_ok());
        assert!(validate("http://example.com/x").is_ok());
        assert!(matches!(
            validate("ftp://example.com/x"),
            Err(Error::UnsupportedScheme(_))
        ));
        assert!(validate("   ").is_err());
        assert!(validate("not a url").is_err());
    }

    #[test]
    fn h3_target_respects_preferences() {
        let stack = stack();
        let url = Url::parse("https://cdn.example/file.bin").unwrap();
        // No cached Alt-Svc and Auto -> no speculative QUIC.
        assert!(stack.h3_target(&url, TransportPref::Auto).is_none());
        // Eager preferences dial QUIC anyway.
        let eager = stack.h3_target(&url, TransportPref::PreferHttp3).unwrap();
        assert_eq!(eager.port, 443);
        // Disabled outright.
        assert!(stack.h3_target(&url, TransportPref::NoHttp3).is_none());
        // Plain http:// never uses QUIC.
        let plain = Url::parse("http://cdn.example/file.bin").unwrap();
        assert!(stack.h3_target(&plain, TransportPref::Http3Only).is_none());
    }

    #[test]
    fn cached_alt_svc_enables_auto_mode() {
        let stack = stack();
        stack
            .alt_svc_store()
            .put(AltSvcEntry::new("cdn.example", 443, 3600));
        let url = Url::parse("https://cdn.example/file.bin").unwrap();
        assert!(stack.h3_target(&url, TransportPref::Auto).is_some());
    }

    #[test]
    fn the_persons_own_proxy_and_logins_never_go_over_quic() {
        let stack = stack();
        let target = |url: &str| {
            stack
                .h3_target(&Url::parse(url).unwrap(), TransportPref::Http3Only)
                .is_some()
        };
        assert!(target("https://files.example/f"));
        let mut settings = Settings::default();
        settings.own_proxy.on = true;
        settings.own_proxy.address = "socks5://p.example:1080".into();
        stack.update_settings(&settings).unwrap();
        assert!(!target("https://files.example/f"));
        assert!(stack.settings().use_system_proxy, "counts as proxied");

        stack.update_settings(&Settings::default()).unwrap();
        assert!(target("https://files.example/f"));
        stack.inner.settings.write().logins = Arc::new(crate::sites::Logins::new([(
            "files.example".to_string(),
            crate::sites::Login {
                user: "me".into(),
                password: "pw".into(),
            },
        )]));
        assert!(!target("https://files.example/f"));
        assert!(target("https://other.example/f"));
    }

    #[test]
    fn a_system_proxy_keeps_quic_off_except_when_forced() {
        let stack = stack();
        *stack.inner.system_proxy.write() = Some(Arc::new(
            Matcher::builder()
                .all("http://proxy.example:3128")
                .no("direct.example")
                .build(),
        ));
        let target = |url: &str, pref| stack.h3_target(&Url::parse(url).unwrap(), pref).is_some();
        let proxied = "https://cdn.example/file.bin";
        assert!(!target(proxied, TransportPref::PreferHttp3));
        assert!(target(proxied, TransportPref::Http3Only));
        // An address the system sends out directly still gets QUIC.
        assert!(target(
            "https://direct.example/f",
            TransportPref::PreferHttp3
        ));

        let settings = Settings {
            use_system_proxy: false,
            ..Settings::default()
        };
        stack.update_settings(&settings).unwrap();
        assert!(target(proxied, TransportPref::PreferHttp3));
    }

    #[test]
    fn engine_connection_snapshot_stays_unavailable() {
        let stack = stack();
        assert!(stack.engine_connections().active().is_none());
        let settings = Settings {
            http3_enabled: false,
            ..Settings::default()
        };
        stack.update_settings(&settings).unwrap();
        assert!(stack.engine_connections().active().is_none());
    }

    #[test]
    fn unavailable_h3_pool_keeps_both_http12_family_routes() {
        let stack = NetStack::new(
            &Settings {
                use_system_proxy: false,
                ..Settings::default()
            },
            Arc::new(MemAltSvc::new()),
        )
        .unwrap();
        stack
            .alt_svc_store()
            .put(AltSvcEntry::new("cdn.example", 443, 3600));
        *stack.inner.h3.write() = None;
        let paths = stack
            .family_paths("https://cdn.example/f", TransportPref::Auto, false)
            .unwrap();
        assert!(paths.0.iter().all(|route| route.h3.is_none()));
        assert_eq!(paths.0[0].family, Family::V4);
        assert_eq!(paths.0[1].family, Family::V6);
    }

    #[test]
    fn request_spec_builders() {
        let spec = RequestSpec::get("https://x.example/f")
            .with_range(10, Some(20))
            .with_if_range(Some("\"etag\"".into()))
            .with_header("X-Test", "1");
        assert_eq!(spec.range, Some((10, Some(20))));
        assert_eq!(spec.if_range.as_deref(), Some("\"etag\""));
        assert_eq!(spec.extra_headers.len(), 1);
        assert_eq!(RequestSpec::head("u").method, Method::HEAD);
    }

    fn pixeldrain_probe() -> ProbeInfo {
        ProbeInfo {
            url: "https://pixeldrain.com/api/file/gDHSHcqJ?download".into(),
            final_url: "https://pixeldrain.com/api/file/gDHSHcqJ?download".into(),
            status: 200,
            size: Some(1_685_352_960),
            accept_ranges: true,
            etag: None,
            last_modified: Some("Wed, 03 Jun 2026 13:08:47 GMT".into()),
            filename_hint: Some("Don't.Click.2012.x265.1080p.NF.WEB-DL-Dramaday.me.mkv".into()),
            content_type: Some("video/x-matroska".into()),
            transport: TransportKind::Http11,
            learned_alt_svc: None,
            headers: HeaderMap::new(),
        }
    }

    #[test]
    fn pixeldrain_shape_plans_eight_without_an_etag_and_one_after_replan() {
        let probe = pixeldrain_probe();
        let min = 2 * 1024 * 1024;
        assert_eq!(probe.planned_segment_count(8, min), 8);
        // A Content-Range total mismatch spends the representation restart
        // and stores segments_planned = 1. The next plan is one stream.
        assert_eq!(probe.planned_segment_count(1, min), 1);
        assert_eq!(
            crate::util::guard_content_range_total(1_685_352_960, 99),
            crate::util::RangeTotalGuard::ReplanSingle
        );
    }

    #[test]
    fn coded_or_vary_dirtied_probe_stays_one_segment() {
        let mut probe = pixeldrain_probe();
        probe.headers.insert(
            http::header::CONTENT_ENCODING,
            http::HeaderValue::from_static("gzip"),
        );
        assert_eq!(probe.planned_segment_count(8, 2 * 1024 * 1024), 1);
        probe.headers.remove(http::header::CONTENT_ENCODING);
        probe
            .headers
            .insert(http::header::VARY, http::HeaderValue::from_static("Cookie"));
        assert_eq!(probe.planned_segment_count(8, 2 * 1024 * 1024), 1);
    }
}
