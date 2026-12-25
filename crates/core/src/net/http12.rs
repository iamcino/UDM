//! HTTP/1.1 + HTTP/2 transport (reqwest / hyper / rustls).
//!
//! This is the fallback path *and* the path that discovers HTTP/3: the
//! `Alt-Svc` header on these responses is what teaches the engine that an
//! origin can be reached over QUIC next time.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

/// Actual admitted peer family. A bind alone is never evidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    V4,
    V6,
}

impl Family {
    pub fn accepts(self, peer: Option<SocketAddr>) -> bool {
        match (self, peer.map(|p| p.ip())) {
            (Self::V4, Some(IpAddr::V4(_))) => true,
            (Self::V6, Some(IpAddr::V6(ip))) => ip.to_ipv4_mapped().is_none(),
            _ => false,
        }
    }
}

struct FamilyResolver(Family);
impl reqwest::dns::Resolve for FamilyResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().to_owned();
        let family = self.0;
        Box::pin(async move {
            let addresses: Vec<_> = tokio::net::lookup_host((host.as_str(), 0))
                .await?
                .filter(|peer| family.accepts(Some(*peer)))
                .collect();
            if addresses.is_empty() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "requested IP family unavailable",
                )
                .into());
            }
            Ok(Box::new(addresses.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

use http::header::{
    HeaderMap, HeaderName, HeaderValue, ACCEPT, ACCEPT_ENCODING, IF_RANGE, RANGE, USER_AGENT,
};
use http::Method;
use reqwest::redirect::Policy;
use reqwest::{Client, RequestBuilder, Response};

use hyper_util::client::proxy::matcher::Matcher;

use crate::error::{Error, Result};
use crate::net::stack::{NetSettings, RequestSpec};
use crate::net::ACCEPT_ENCODING_IDENTITY;

/// Thin wrapper around a configured [`reqwest::Client`].
#[derive(Clone, Debug)]
pub struct Http12Client {
    client: Client,
    family: Option<Family>,
    /// Family clients connect directly, so they must never follow a
    /// redirect to an address the proxy rules would intercept: that hop
    /// belongs to the ordinary proxied path, not to a family path.
    proxy_guard: Option<Arc<Matcher>>,
    h2_only: bool,
    read_timeout: bool,
    redirect_limit: u32,
    logins: Arc<crate::sites::Logins>,
    // Serial entry through headers also bounds cold pre-ALPN opens.
    // This is a request-entry bound, never a socket census.
    headers_gate: Arc<tokio::sync::Mutex<()>>,
}

impl Http12Client {
    pub fn new(settings: &NetSettings) -> Result<Self> {
        Self::build(settings, &[], None)
    }

    /// Budgeted payload reads wait for credit between network polls. Reqwest's
    /// wall-clock read timeout would count that deliberate wait as a stall, so
    /// this variant leaves the engine's per-chunk timeout as the only guard.
    pub(crate) fn new_no_read_timeout(settings: &NetSettings) -> Result<Self> {
        Self::build_protocol(settings, &[], None, None, false, false)
    }

    pub(crate) fn family(
        settings: &NetSettings,
        roots: &[&[u8]],
        family: Family,
        proxy_guard: Option<Arc<Matcher>>,
    ) -> Result<Self> {
        Self::family_impl(settings, roots, family, proxy_guard, true)
    }

    pub(crate) fn family_no_read_timeout(
        settings: &NetSettings,
        roots: &[&[u8]],
        family: Family,
        proxy_guard: Option<Arc<Matcher>>,
    ) -> Result<Self> {
        Self::family_impl(settings, roots, family, proxy_guard, false)
    }

    fn family_impl(
        settings: &NetSettings,
        roots: &[&[u8]],
        family: Family,
        proxy_guard: Option<Arc<Matcher>>,
        read_timeout: bool,
    ) -> Result<Self> {
        // Eligibility is per address, decided by the caller with the same
        // proxy rules the guard carries: an address no proxy intercepts
        // may use family paths even while proxy support is on, and the
        // guard stops a redirect from leaving that ground.
        Self::build_protocol(settings, roots, Some(family), proxy_guard, false, read_timeout)
    }

    /// S3 local experiment: each call builds an independent H2-only pool.
    /// Never reinterpret an H1 fallback as evidence of a second H2 session.
    pub(crate) fn h2_experiment(
        settings: &NetSettings,
        roots: &[&[u8]],
        family: Family,
    ) -> Result<Self> {
        Self::h2_experiment_impl(settings, roots, family, true)
    }

    pub(crate) fn h2_experiment_no_read_timeout(
        settings: &NetSettings,
        roots: &[&[u8]],
        family: Family,
    ) -> Result<Self> {
        Self::h2_experiment_impl(settings, roots, family, false)
    }

    fn h2_experiment_impl(
        settings: &NetSettings,
        roots: &[&[u8]],
        family: Family,
        read_timeout: bool,
    ) -> Result<Self> {
        if settings.use_system_proxy {
            return Err(Error::Unsupported(
                "H2 experiment ineligible with proxy".into(),
            ));
        }
        Self::build_protocol(settings, roots, Some(family), None, true, read_timeout)
    }

    /// Rebuild with new settings (called when the user edits them).
    ///
    /// A root installed by [`Self::install_extra_root_der`] is not kept.
    /// Settings changes go back to the operating-system trust store alone.
    pub fn rebuild(&mut self, settings: &NetSettings) -> Result<()> {
        *self = Self::build_protocol(settings, &[], None, None, self.h2_only, self.read_timeout)?;
        Ok(())
    }

    /// Trust one extra DER root in addition to the operating-system store.
    ///
    /// Production never calls this. It does not write the OS trust store.
    /// The QUIC pool is a separate client and is not changed here.
    pub fn install_extra_root_der(&mut self, settings: &NetSettings, der: &[u8]) -> Result<()> {
        *self = Self::build_protocol(settings, &[der], None, None, self.h2_only, self.read_timeout)?;
        Ok(())
    }

    fn build(
        settings: &NetSettings,
        extra_roots: &[&[u8]],
        family: Option<Family>,
    ) -> Result<Self> {
        Self::build_protocol(settings, extra_roots, family, None, false, true)
    }

    fn build_protocol(
        settings: &NetSettings,
        extra_roots: &[&[u8]],
        family: Option<Family>,
        proxy_guard: Option<Arc<Matcher>>,
        h2_only: bool,
        read_timeout: bool,
    ) -> Result<Self> {
        crate::net::tls::install_default_provider();

        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("*/*"));
        // Identity encoding is mandatory: `Range` + `Content-Length` must
        // describe the *same* bytes we write to disk.
        headers.insert(
            ACCEPT_ENCODING,
            HeaderValue::from_static(ACCEPT_ENCODING_IDENTITY),
        );
        headers.insert(
            USER_AGENT,
            HeaderValue::from_str(&settings.user_agent)
                .unwrap_or_else(|_| HeaderValue::from_static(crate::DEFAULT_USER_AGENT)),
        );

        let mut builder = Client::builder()
            .default_headers(headers)
            .connect_timeout(settings.connect_timeout)
            .redirect(Policy::none())
            .tcp_nodelay(true)
            .http2_adaptive_window(true)
            .pool_max_idle_per_host(8)
            .use_rustls_tls();

        if read_timeout {
            // Per-read stall guard; the engine additionally wraps every chunk
            // read in a timeout so HTTP/3 behaves identically. Budgeted payload
            // clients omit this guard because their credit wait is not silence.
            builder = builder.read_timeout(settings.stall_timeout);
        }
        if let Some(family) = family {
            builder = builder
                .dns_resolver(Arc::new(FamilyResolver(family)))
                .local_address(match family {
                    Family::V4 => IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED),
                    Family::V6 => IpAddr::V6(std::net::Ipv6Addr::UNSPECIFIED),
                })
                .redirect(Policy::none());
        }
        if family.is_some() {
            // A family client is direct by construction. The caller only
            // admits addresses no proxy intercepts, and the guard refuses
            // a redirect onto proxied ground, so no proxy is configured
            // here even while proxy support is on for ordinary requests.
            builder = builder.no_proxy();
        } else if let Some(own) = &settings.own_proxy {
            builder = builder.proxy(own.client_proxy()?);
        } else if !settings.use_system_proxy {
            builder = builder.no_proxy();
        }
        if h2_only {
            builder = builder.http2_prior_knowledge();
        }
        for der in extra_roots {
            let cert = reqwest::Certificate::from_der(der)
                .map_err(|e| Error::Tls(format!("cannot load the extra trust anchor ({e})")))?;
            builder = builder.add_root_certificate(cert);
        }

        let client = builder.build().map_err(|e| {
            Error::Tls(format!(
                "cannot initialise the HTTP client ({e}); check the OS trust store"
            ))
        })?;
        Ok(Http12Client {
            client,
            family,
            proxy_guard,
            h2_only,
            read_timeout,
            redirect_limit: settings.max_redirects,
            logins: settings.logins.clone(),
            headers_gate: Arc::new(tokio::sync::Mutex::new(())),
        })
    }

    pub(crate) fn has_read_timeout(&self) -> bool {
        self.read_timeout
    }

    /// Issue a request. Redirects are followed here rather than inside
    /// reqwest so caller-supplied headers can be dropped on an origin change.
    /// `Response::url()` gives the final URL.
    pub async fn send(&self, spec: &RequestSpec) -> Result<Response> {
        if self.family.is_some() {
            let _headers = self.headers_gate.lock().await;
            return self.send_redirecting(spec).await;
        }
        self.send_redirecting(spec).await
    }

    async fn send_redirecting(&self, spec: &RequestSpec) -> Result<Response> {
        let mut current = spec.clone();
        let mut may_log_in = true;
        for hop in 0..=self.redirect_limit {
            let response = self.send_once(&current, may_log_in).await?;
            if let Some(family) = self.family {
                if !family.accepts(response.remote_addr()) {
                    return Err(Error::InvalidResponse(
                        "missing or wrong actual peer family".into(),
                    ));
                }
            }
            if !matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
                return Ok(response);
            }
            let location = response
                .headers()
                .get(http::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| Error::InvalidResponse("invalid family redirect".into()))?;
            let next = response
                .url()
                .join(location)
                .map_err(|e| Error::InvalidUrl(e.to_string()))?;
            if !matches!(next.scheme(), "http" | "https") || hop == self.redirect_limit {
                return Err(Error::InvalidResponse(
                    "family redirect limit or scheme".into(),
                ));
            }
            if self.family.is_some()
                && self.proxy_guard.as_ref().is_some_and(|guard| {
                    next.as_str()
                        .parse::<http::Uri>()
                        .is_ok_and(|uri| guard.intercept(&uri).is_some())
                })
            {
                return Err(Error::Connect(
                    "redirect routed through a proxy; family paths ineligible".into(),
                ));
            }
            // A redirect from https to http must not draw the password out
            // in the clear.
            may_log_in &= response.url().scheme() != "https" || next.scheme() == "https";
            if next.origin() != response.url().origin() {
                current.extra_headers.clear();
            }
            // RFC 9110 15.4: 301/302/303 turn a POST into a body-less GET
            // (as reqwest's own policy does); 307/308 keep method and body.
            if current.method == Method::POST
                && matches!(response.status().as_u16(), 301 | 302 | 303)
            {
                current.method = Method::GET;
                current.body = None;
            }
            current.url = next.to_string();
        }
        Err(Error::InvalidResponse("family redirect limit".into()))
    }

    async fn send_once(&self, spec: &RequestSpec, may_log_in: bool) -> Result<Response> {
        let mut builder: RequestBuilder = match spec.method {
            Method::GET => self.client.get(&spec.url),
            Method::HEAD => self.client.head(&spec.url),
            ref other => self.client.request(other.clone(), &spec.url),
        };

        if let Some((start, end)) = spec.range {
            let value = match end {
                Some(end) => format!("bytes={start}-{end}"),
                None => format!("bytes={start}-"),
            };
            builder = builder.header(RANGE, value);
        }
        if let Some(if_range) = &spec.if_range {
            builder = builder.header(IF_RANGE, if_range.as_str());
        }
        for (name, value) in &spec.extra_headers {
            let name = HeaderName::from_bytes(name.as_bytes())
                .map_err(|e| Error::Other(format!("bad header name `{name}`: {e}")))?;
            builder = builder.header(name, value.as_str());
        }
        // What the browser sent with this download wins over the saved login.
        let has_auth = spec
            .extra_headers
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case("authorization"));
        if may_log_in && !has_auth && !self.logins.is_empty() {
            let login = url::Url::parse(&spec.url)
                .ok()
                .filter(|url| url.username().is_empty())
                .and_then(|url| self.logins.basic_for(&url));
            if let Some(login) = login {
                let mut value = HeaderValue::from_str(&login)
                    .map_err(|_| Error::Other("the login for this site is not valid".into()))?;
                value.set_sensitive(true);
                builder = builder.header(http::header::AUTHORIZATION, value);
            }
        }
        if let Some(ua) = &spec.user_agent_override {
            builder = builder.header(http::header::USER_AGENT, ua.as_str());
        }
        if let Some(body) = &spec.body {
            builder = builder.body(body.as_ref().clone());
        }

        let started = std::time::Instant::now();
        let response = builder.send().await.map_err(|e| {
            if e.is_timeout() {
                // The context-free From impl cannot know how long the
                // request actually ran and reports 0s (field case
                // 2026-11-16: "operation timed out after 0s" for ~40s
                // waits). Report the measured elapsed time instead.
                Error::Timeout {
                    secs: started.elapsed().as_secs(),
                }
            } else {
                Error::from(e)
            }
        })?;
        if self.h2_only && response.version() != http::Version::HTTP_2 {
            return Err(Error::InvalidResponse(
                "H2 experiment requires negotiated H2".into(),
            ));
        }
        Ok(response)
    }

    /// Same as [`Self::send`] but with a hard wall-clock cap (used for probes,
    /// never for body transfers).
    pub async fn send_capped(&self, spec: &RequestSpec, cap: Duration) -> Result<Response> {
        tokio::time::timeout(cap, self.send(spec))
            .await
            .map_err(|_| Error::Timeout {
                secs: cap.as_secs(),
            })?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> NetSettings {
        NetSettings::from_settings(&crate::config::Settings::default())
    }

    #[test]
    fn builds_a_client_with_the_os_trust_store() {
        let client = Http12Client::new(&settings()).expect("client should build");
        // Smoke test: the client object exists and can be cloned (pooled).
        let _clone = client.clone();
    }

    #[test]
    fn a11_peer_evidence_and_proxy_fail_closed() {
        let v4 = "127.0.0.1:80".parse().unwrap();
        let v6 = "[::1]:80".parse().unwrap();
        let mapped = "[::ffff:127.0.0.1]:80".parse().unwrap();
        for family in [Family::V4, Family::V6] {
            assert!(!family.accepts(None));
            assert!(!family.accepts(Some(mapped)));
        }
        assert!(Family::V4.accepts(Some(v4)));
        assert!(Family::V6.accepts(Some(v6)));
        assert!(!Family::V6.accepts(Some(v4)));
        assert!(!Family::V4.accepts(Some(v6)));
        // Proxy support being on no longer refuses a family client by
        // itself: eligibility is per address, and the guard carries the
        // proxy rules the caller admitted the address under.
        let mut settings = settings();
        settings.use_system_proxy = true;
        let guard = Arc::new(
            Matcher::builder()
                .all("http://proxy.invalid:3128")
                .no("localhost,127.0.0.1,::1")
                .build(),
        );
        assert!(Http12Client::family(&settings, &[], Family::V4, Some(guard.clone())).is_ok());
        assert!(Http12Client::family(&settings, &[], Family::V6, Some(guard)).is_ok());
    }

    #[tokio::test]
    async fn family_redirect_onto_proxied_ground_is_refused() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let job = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = vec![0; 4096];
            let _ = stream.read(&mut request).await.unwrap();
            let response = format!(
                "HTTP/1.1 302 Found\r\nLocation: http://example.com:{port}/final\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            stream.write_all(response.as_bytes()).await.unwrap();
        });
        let mut settings = settings();
        settings.use_system_proxy = true;
        // The first address is admitted (no proxy intercepts localhost),
        // the redirect target is intercepted, so the family path refuses
        // it instead of connecting directly around the proxy.
        let guard = Arc::new(
            Matcher::builder()
                .all("http://proxy.invalid:3128")
                .no("localhost,127.0.0.1,::1")
                .build(),
        );
        let client = Http12Client::family(&settings, &[], Family::V4, Some(guard)).unwrap();
        let err = client
            .send(&RequestSpec::get(&format!("http://127.0.0.1:{port}/redirect")))
            .await
            .unwrap_err();
        assert!(matches!(err, Error::Connect(_)), "{err:?}");
        job.await.unwrap();
    }

    #[tokio::test]
    async fn a11_redirect_hops_keep_the_family_pin() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        for family in [Family::V4, Family::V6] {
            let host = if family == Family::V4 {
                "127.0.0.1"
            } else {
                "::1"
            };
            let listener = tokio::net::TcpListener::bind((host, 0)).await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let job = tokio::spawn(async move {
                for hop in 0..2 {
                    let (mut stream, _) = listener.accept().await.unwrap();
                    let mut request = vec![0; 4096];
                    let _ = stream.read(&mut request).await.unwrap();
                    let response = if hop == 0 {
                        format!("HTTP/1.1 302 Found\r\nLocation: http://localhost:{port}/final\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    } else {
                        "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".into()
                    };
                    stream.write_all(response.as_bytes()).await.unwrap();
                }
            });
            let mut settings = settings();
            settings.use_system_proxy = false;
            let client = Http12Client::family(&settings, &[], family, None).unwrap();
            let response = client
                .send(&RequestSpec::get(&format!(
                    "http://localhost:{port}/redirect"
                )))
                .await
                .unwrap();
            assert!(family.accepts(response.remote_addr()));
            assert_eq!(response.url().path(), "/final");
            assert_eq!(response.text().await.unwrap(), "ok");
            job.await.unwrap();
        }
    }

    /// Answers one request per given response and hands back what it got.
    async fn serve(answers: Vec<String>) -> (u16, tokio::task::JoinHandle<Vec<String>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let job = tokio::spawn(async move {
            let mut seen = Vec::new();
            for answer in answers {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = vec![0; 4096];
                let n = stream.read(&mut request).await.unwrap();
                seen.push(String::from_utf8_lossy(&request[..n]).to_lowercase());
                stream.write_all(answer.as_bytes()).await.unwrap();
            }
            seen
        });
        (port, job)
    }

    fn ok() -> String {
        "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".into()
    }

    fn logins(site: &str) -> Arc<crate::sites::Logins> {
        Arc::new(crate::sites::Logins::new([(
            site.to_string(),
            crate::sites::Login {
                user: "me".into(),
                password: "pw".into(),
            },
        )]))
    }

    #[tokio::test]
    async fn a_site_login_stays_with_its_site() {
        let (other, other_job) = serve(vec![ok()]).await;
        let away = format!(
            "HTTP/1.1 302 Found\r\nLocation: http://localhost:{other}/f\r\n\
             Content-Length: 0\r\nConnection: close\r\n\r\n"
        );
        let (port, job) = serve(vec![away, ok()]).await;
        let mut settings = settings();
        settings.use_system_proxy = false;
        settings.logins = logins("127.0.0.1");
        let client = Http12Client::new(&settings).unwrap();
        let url = format!("http://127.0.0.1:{port}/f");
        client.send(&RequestSpec::get(&url)).await.unwrap();
        // A login the browser sent wins over the saved one.
        let own = RequestSpec::get(&url).with_header("Authorization", "Bearer x");
        client.send(&own).await.unwrap();

        let seen = job.await.unwrap();
        assert!(
            seen[0].contains("authorization: basic bwu6chc="),
            "{}",
            seen[0]
        );
        assert!(seen[1].contains("authorization: bearer x"), "{}", seen[1]);
        assert!(!seen[1].contains("basic"), "{}", seen[1]);
        let elsewhere = &other_job.await.unwrap()[0];
        assert!(!elsewhere.contains("authorization"), "{elsewhere}");
    }

    fn through(address: String) -> NetSettings {
        let mut own = crate::config::Settings::default();
        own.own_proxy.on = true;
        own.own_proxy.address = address;
        own.own_proxy.user = "me".into();
        NetSettings::from_settings(&own)
    }

    #[tokio::test]
    async fn requests_go_through_the_persons_http_proxy() {
        let (port, job) = serve(vec![ok()]).await;
        let client = Http12Client::new(&through(format!("http://127.0.0.1:{port}"))).unwrap();
        client
            .send(&RequestSpec::get("http://files.example/f"))
            .await
            .unwrap();
        let seen = &job.await.unwrap()[0];
        assert!(seen.starts_with("get http://files.example/f "), "{seen}");
        assert!(seen.contains("proxy-authorization: basic bwu6"), "{seen}");

        // The local network is reached directly: this proxy is gone.
        let (nas, nas_job) = serve(vec![ok()]).await;
        client
            .send(&RequestSpec::get(&format!("http://127.0.0.1:{nas}/f")))
            .await
            .unwrap();
        assert!(nas_job.await.unwrap()[0].starts_with("get /f "));
    }

    #[tokio::test]
    async fn a_socks_proxy_gets_the_name_and_the_login() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let job = tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut head = [0u8; 2];
            s.read_exact(&mut head).await.unwrap();
            let mut methods = vec![0; head[1] as usize];
            s.read_exact(&mut methods).await.unwrap();
            assert!(methods.contains(&2), "offers a login: {methods:?}");
            s.write_all(&[5, 2]).await.unwrap();
            // RFC 1929: version, user, password.
            s.read_exact(&mut head).await.unwrap();
            let mut user = vec![0; head[1] as usize];
            s.read_exact(&mut user).await.unwrap();
            let mut password = vec![0; s.read_u8().await.unwrap() as usize];
            s.read_exact(&mut password).await.unwrap();
            s.write_all(&[1, 0]).await.unwrap();
            let mut connect = [0u8; 5];
            s.read_exact(&mut connect).await.unwrap();
            assert_eq!(connect[3], 3, "asks by name, not by address");
            let mut name = vec![0; connect[4] as usize];
            s.read_exact(&mut name).await.unwrap();
            let port = s.read_u16().await.unwrap();
            s.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await.unwrap();
            let mut request = vec![0; 4096];
            let _ = s.read(&mut request).await.unwrap();
            s.write_all(ok().as_bytes()).await.unwrap();
            (user, String::from_utf8(name).unwrap(), port)
        });
        let client = Http12Client::new(&through(format!("socks5://127.0.0.1:{port}"))).unwrap();
        client
            .send(&RequestSpec::get("http://files.example/f"))
            .await
            .unwrap();
        let (user, name, port) = job.await.unwrap();
        assert_eq!(user, b"me");
        assert_eq!((name.as_str(), port), ("files.example", 80));
    }
}
