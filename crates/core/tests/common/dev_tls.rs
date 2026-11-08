//! In-memory rustls trust for dev tests.
//!
//! The CA is generated in this process and never written to disk or to the
//! operating-system trust store. Production builders keep using
//! `tls::native_roots`. A feature flag on those builders would still be a
//! production branch, so this type lives only in the test binary.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use rcgen::{
    BasicConstraints, CertificateParams, DistinguishedName, DnType, ExtendedKeyUsagePurpose, IsCa,
    KeyPair, KeyUsagePurpose, SanType,
};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName};
use rustls::{ClientConfig, RootCertStore, ServerConfig};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::{TlsAcceptor, TlsConnector};

/// Body the loopback server returns after a successful handshake.
pub const HARNESS_MARKER: &str = "udm-harness-ok";

/// A CA and a loopback server certificate that exist only in this process.
pub struct HarnessCa {
    ca_cert: CertificateDer<'static>,
    server_cert: CertificateDer<'static>,
    server_key_pkcs8: Vec<u8>,
}

impl std::fmt::Debug for HarnessCa {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HarnessCa")
            .field("ca_der_len", &self.ca_cert.as_ref().len())
            .field("server_der_len", &self.server_cert.as_ref().len())
            .finish_non_exhaustive()
    }
}

impl HarnessCa {
    /// Generate a new CA and a certificate for `127.0.0.1`.
    pub fn generate() -> Result<Self, String> {
        // The same process-wide `ring` provider the engine installs. The
        // harness config below carries its own provider either way.
        install_provider();

        let ca_key = KeyPair::generate().map_err(|e| format!("CA key: {e}"))?;
        let mut ca_params =
            CertificateParams::new(Vec::<String>::new()).map_err(|e| format!("CA params: {e}"))?;
        ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        ca_params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
        let mut ca_name = DistinguishedName::new();
        ca_name.push(DnType::CommonName, "UDM dev harness CA");
        ca_params.distinguished_name = ca_name;
        let ca_cert = ca_params
            .self_signed(&ca_key)
            .map_err(|e| format!("CA certificate: {e}"))?;

        let server_key = KeyPair::generate().map_err(|e| format!("server key: {e}"))?;
        let mut server_params = CertificateParams::new(Vec::<String>::new())
            .map_err(|e| format!("server params: {e}"))?;
        // An IP connection is checked against an iPAddress SAN. A DNS name of
        // "127.0.0.1" would not satisfy that check.
        server_params.subject_alt_names = vec![SanType::IpAddress(IpAddr::V4(Ipv4Addr::LOCALHOST))];
        server_params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        server_params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
        let mut server_name = DistinguishedName::new();
        server_name.push(DnType::CommonName, "127.0.0.1");
        server_params.distinguished_name = server_name;
        let server_cert = server_params
            .signed_by(&server_key, &ca_cert, &ca_key)
            .map_err(|e| format!("server certificate: {e}"))?;

        Ok(HarnessCa {
            ca_cert: ca_cert.der().clone(),
            server_cert: server_cert.der().clone(),
            server_key_pkcs8: server_key.serialize_der(),
        })
    }

    /// Client config that trusts this CA and nothing else.
    pub fn client_config(&self) -> Result<Arc<ClientConfig>, String> {
        let mut roots = RootCertStore::empty();
        roots
            .add(self.ca_cert.clone())
            .map_err(|e| format!("trust anchor: {e}"))?;
        let mut config =
            ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
                .with_safe_default_protocol_versions()
                .map_err(|e| format!("client protocol versions: {e}"))?
                .with_root_certificates(roots)
                .with_no_client_auth();
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        Ok(Arc::new(config))
    }

    /// Server config presenting this process's loopback certificate.
    pub fn server_config(&self) -> Result<Arc<ServerConfig>, String> {
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(self.server_key_pkcs8.clone()));
        let mut config =
            ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
                .with_safe_default_protocol_versions()
                .map_err(|e| format!("server protocol versions: {e}"))?
                .with_no_client_auth()
                .with_single_cert(vec![self.server_cert.clone()], key)
                .map_err(|e| format!("server certificate: {e}"))?;
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        Ok(Arc::new(config))
    }

    /// Bind `127.0.0.1:0` and answer one HTTP/1.1 request per accepted handshake.
    pub async fn spawn_http(&self) -> Result<HarnessServer, String> {
        let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
            .await
            .map_err(|e| format!("bind: {e}"))?;
        let addr = listener
            .local_addr()
            .map_err(|e| format!("local address: {e}"))?;
        let acceptor = TlsAcceptor::from(self.server_config()?);
        let (shutdown, mut flag) = tokio::sync::watch::channel(false);
        let join = tokio::spawn(async move {
            loop {
                let accepted = tokio::select! {
                    biased;
                    changed = flag.changed() => {
                        if changed.is_err() || *flag.borrow() {
                            break;
                        }
                        continue;
                    }
                    accepted = listener.accept() => accepted,
                };
                let Ok((tcp, _)) = accepted else {
                    break;
                };
                let acceptor = acceptor.clone();
                tokio::spawn(async move {
                    // A client that rejects the certificate ends here. That is
                    // the production path, so it must not stop the listener.
                    if let Ok(mut tls) = acceptor.accept(tcp).await {
                        let _ = serve_one(&mut tls).await;
                    }
                });
            }
        });
        Ok(HarnessServer {
            addr,
            shutdown,
            join,
        })
    }

    /// Fetch `path` with a client that trusts only this CA.
    pub async fn get(&self, addr: SocketAddr, path: &str) -> Result<String, String> {
        let tcp = TcpStream::connect(addr)
            .await
            .map_err(|e| format!("connect {addr}: {e}"))?;
        let connector = TlsConnector::from(self.client_config()?);
        let name = ServerName::IpAddress(rustls::pki_types::IpAddr::from(addr.ip()));
        let mut tls = connector
            .connect(name, tcp)
            .await
            .map_err(|e| format!("harness handshake: {e}"))?;
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
            addr.ip()
        );
        tls.write_all(request.as_bytes())
            .await
            .map_err(|e| format!("request: {e}"))?;
        let mut buf = Vec::new();
        tokio::time::timeout(Duration::from_secs(5), tls.read_to_end(&mut buf))
            .await
            .map_err(|_| "harness read timed out".to_string())?
            .map_err(|e| format!("response: {e}"))?;
        String::from_utf8(buf).map_err(|e| format!("response is not utf-8: {e}"))
    }
}

/// Loopback listener. Dropping it does not uninstall any trust anchor.
pub struct HarnessServer {
    pub addr: SocketAddr,
    shutdown: tokio::sync::watch::Sender<bool>,
    join: tokio::task::JoinHandle<()>,
}

impl std::fmt::Debug for HarnessServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HarnessServer")
            .field("addr", &self.addr)
            .finish_non_exhaustive()
    }
}

impl HarnessServer {
    pub async fn shutdown(self) {
        let _ = self.shutdown.send(true);
        let _ = tokio::time::timeout(Duration::from_secs(2), self.join).await;
    }
}

fn install_provider() {
    // `tls::install_default_provider` is the engine's installer. Calling it
    // does not add this CA to any production config.
    let _ = udm_core::net::tls::install_default_provider();
}

async fn serve_one<IO>(tls: &mut tokio_rustls::server::TlsStream<IO>) -> Result<(), String>
where
    IO: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let mut buf = Vec::with_capacity(256);
    let mut byte = [0u8; 1];
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while !buf.ends_with(b"\r\n\r\n") {
        if tokio::time::Instant::now() >= deadline {
            return Err("request headers timed out".to_string());
        }
        let n = tokio::time::timeout(Duration::from_secs(5), tls.read(&mut byte))
            .await
            .map_err(|_| "request read timed out".to_string())?
            .map_err(|e| format!("read request: {e}"))?;
        if n == 0 {
            return Err("client closed before headers".to_string());
        }
        buf.push(byte[0]);
        if buf.len() > 8192 {
            return Err("request headers too large".to_string());
        }
    }
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{HARNESS_MARKER}",
        HARNESS_MARKER.len()
    );
    tls.write_all(response.as_bytes())
        .await
        .map_err(|e| format!("write response: {e}"))?;
    tls.shutdown()
        .await
        .map_err(|e| format!("close response: {e}"))?;
    Ok(())
}
