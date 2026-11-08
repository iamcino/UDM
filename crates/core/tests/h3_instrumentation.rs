//! I2: one HTTP/3 handshake per origin, `stable_id` at insert, H3 gauge only.
//!
//! The QUIC certificate comes from the I1 `HarnessCa`. Production builders
//! still trust the operating-system roots and nothing else.

#[path = "common/mod.rs"]
mod common;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use udm_core::net::h3::{H3Pool, H3StableIds};
use udm_core::net::{EngineConnections, ProtocolGauge, RequestSpec};

use common::dev_tls::{HarnessCa, HARNESS_MARKER};

#[tokio::test]
async fn parallel_misses_open_one_quic_connection() -> Result<(), String> {
    let ca = HarnessCa::generate()?;
    let server = ca.spawn_h3().await?;
    let pool = harness_pool(&ca, Duration::from_secs(5))?;
    let url = origin_url(server.addr);
    let ids = join_fetches(&pool, &url, 2).await?;

    if server.accepted() != 1 {
        return Err(format!(
            "server accepted {} QUIC connections, want 1",
            server.accepted()
        ));
    }
    if server.requests() != 2 {
        return Err(format!("server saw {} requests, want 2", server.requests()));
    }
    if ids[0] != ids[1] {
        return Err(format!("parallel misses recorded two ids: {ids:?}"));
    }
    expect_ids(&pool, &[ids[0]])?;
    expect_membership(&pool, 1, 0)?;
    expect_engine_total_unavailable(&pool)?;
    server.shutdown().await;
    Ok(())
}

#[tokio::test]
async fn eight_streams_share_one_stable_id() -> Result<(), String> {
    let ca = HarnessCa::generate()?;
    let server = ca.spawn_h3().await?;
    let pool = harness_pool(&ca, Duration::from_secs(5))?;
    let url = origin_url(server.addr);
    let ids = join_fetches(&pool, &url, 8).await?;
    let id = ids[0];
    if ids.iter().any(|other| *other != id) {
        return Err(format!("eight streams did not share one id: {ids:?}"));
    }
    if server.accepted() != 1 {
        return Err(format!(
            "server accepted {} QUIC connections for eight streams, want 1",
            server.accepted()
        ));
    }
    if server.requests() != 8 {
        return Err(format!("server saw {} requests, want 8", server.requests()));
    }
    expect_ids(&pool, &[id])?;
    expect_membership(&pool, 1, 0)?;
    server.shutdown().await;
    Ok(())
}

#[tokio::test]
async fn failed_handshake_records_no_stable_id() -> Result<(), String> {
    let trusted = HarnessCa::generate()?;
    let presented = HarnessCa::generate()?;
    let server = presented.spawn_h3().await?;
    let pool = harness_pool(&trusted, Duration::from_secs(2))?;
    let url = origin_url(server.addr);

    for attempt in 1..=2 {
        match fetch(&pool, &url).await {
            Ok(id) => {
                return Err(format!(
                    "attempt {attempt} recorded stable_id {id} for a certificate this client does not trust"
                ));
            }
            Err(_) => {}
        }
        expect_ids(&pool, &[])?;
        expect_membership(&pool, 0, 0)?;
    }

    let failed = wait_for_count(|| server.failed_handshakes(), 2).await;
    if failed != 2 {
        return Err(format!(
            "server saw {failed} failed handshakes, want 2 (the single-flight slot must be clear for the second dial)"
        ));
    }
    if server.accepted() != 0 {
        return Err(format!(
            "server accepted {} connections after failed handshakes",
            server.accepted()
        ));
    }
    server.shutdown().await;
    Ok(())
}

#[test]
fn production_builders_still_do_not_name_the_harness_ca() -> Result<(), String> {
    let harness = read_rel("crates/core/tests/common/dev_tls.rs")?;
    if !harness.contains("struct HarnessCa") {
        return Err("the dev harness no longer defines HarnessCa".to_string());
    }
    for needle in ["accept_invalid_certs", "CertAddEncodedCertificateToStore"] {
        if harness.contains(needle) {
            return Err(format!("dev harness contains `{needle}`"));
        }
    }

    let h3 = read_rel("crates/core/src/net/h3.rs")?;
    if h3.contains("HarnessCa") {
        return Err("h3.rs names HarnessCa".to_string());
    }
    let new_body = function_body(
        &h3,
        "pub fn new(connect_timeout: Duration, user_agent: &str)",
    )?;
    if !new_body.contains("tuned_client_config") {
        return Err(
            "H3Pool::new no longer installs the operating-system client config".to_string(),
        );
    }
    let stack = read_rel("crates/core/src/net/stack.rs")?;
    if !stack.contains("H3Pool::new") {
        return Err("NetStack no longer builds the pool with H3Pool::new".to_string());
    }
    if stack.contains("with_client_config") {
        return Err("NetStack calls with_client_config".to_string());
    }
    assert_tree_has_no_harness_ca(&workspace_root().join("crates/core/src"))?;
    Ok(())
}

fn harness_pool(ca: &HarnessCa, timeout: Duration) -> Result<Arc<H3Pool>, String> {
    let config = ca.quic_client_config()?;
    H3Pool::with_client_config(timeout, "udm-i2", config)
        .map(|pool| Arc::new(pool))
        .map_err(|e| format!("pool: {e}"))
}

fn origin_url(addr: std::net::SocketAddr) -> String {
    format!("https://localhost:{}/file", addr.port())
}

async fn join_fetches(pool: &Arc<H3Pool>, url: &str, n: usize) -> Result<Vec<usize>, String> {
    let barrier = Arc::new(tokio::sync::Barrier::new(n));
    let mut joins = Vec::with_capacity(n);
    for _ in 0..n {
        let pool = Arc::clone(pool);
        let barrier = Arc::clone(&barrier);
        let url = url.to_string();
        joins.push(tokio::spawn(async move {
            barrier.wait().await;
            fetch(&pool, &url).await
        }));
    }
    let mut ids = Vec::with_capacity(n);
    for join in joins {
        ids.push(join.await.map_err(|e| format!("task: {e}"))??);
    }
    Ok(ids)
}

async fn fetch(pool: &H3Pool, url: &str) -> Result<usize, String> {
    let mut response = tokio::time::timeout(
        Duration::from_secs(12),
        pool.request(&RequestSpec::get(url)),
    )
    .await
    .map_err(|_| "request timed out".to_string())?
    .map_err(|e| format!("request failed: {e}"))?;
    if response.status.as_u16() != 200 {
        return Err(format!("status {}", response.status));
    }
    let mut body = Vec::new();
    loop {
        match response.chunk().await.map_err(|e| format!("body: {e}"))? {
            Some(chunk) => body.extend_from_slice(&chunk),
            None => break,
        }
    }
    let text = String::from_utf8(body).map_err(|e| format!("body is not utf-8: {e}"))?;
    if text != HARNESS_MARKER {
        return Err(format!("body was {text:?}"));
    }
    Ok(response.connection_id)
}

fn expect_ids(pool: &H3Pool, want: &[usize]) -> Result<(), String> {
    match pool.recorded_stable_ids() {
        H3StableIds::Known(ids) if ids == want => Ok(()),
        other => Err(format!("recorded ids {other:?}, want {want:?}")),
    }
}

fn expect_membership(pool: &H3Pool, pooled: u64, connecting: u64) -> Result<(), String> {
    match pool.connection_gauge() {
        ProtocolGauge::Known {
            pooled: got_pooled,
            connecting: got_connecting,
            ..
        } if got_pooled == pooled && got_connecting == connecting => Ok(()),
        other => Err(format!(
            "gauge {other:?}, want pooled {pooled} connecting {connecting}"
        )),
    }
}

fn expect_engine_total_unavailable(pool: &H3Pool) -> Result<(), String> {
    let snapshot = EngineConnections::from_protocols(
        ProtocolGauge::Unknown,
        ProtocolGauge::Unknown,
        pool.connection_gauge(),
    );
    if snapshot.active().is_some() || snapshot.protocols().is_some() {
        return Err("engine snapshot published a number from the H3 gauge alone".to_string());
    }
    Ok(())
}

async fn wait_for_count(mut read: impl FnMut() -> usize, want: usize) -> usize {
    let mut seen = read();
    for _ in 0..50 {
        if seen >= want {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
        seen = read();
    }
    seen
}

fn workspace_root() -> std::path::PathBuf {
    let mut path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    path.pop();
    path.pop();
    path
}

fn read_rel(rel: &str) -> Result<String, String> {
    let path = workspace_root().join(rel);
    std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))
}

fn function_body<'a>(text: &'a str, signature: &str) -> Result<&'a str, String> {
    let start = text
        .find(signature)
        .ok_or_else(|| format!("missing `{signature}`"))?;
    let rest = &text[start..];
    let after_line = rest.find('\n').unwrap_or(rest.len());
    let tail = &rest[after_line..];
    let end = [
        "\n    pub fn ",
        "\n    pub async fn ",
        "\npub fn ",
        "\nimpl ",
    ]
    .iter()
    .filter_map(|marker| tail.find(marker))
    .min()
    .unwrap_or(tail.len());
    Ok(&rest[..after_line + end])
}

fn assert_tree_has_no_harness_ca(dir: &Path) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("read {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("read {}: {e}", dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            assert_tree_has_no_harness_ca(&path)?;
            continue;
        }
        if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
            continue;
        }
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        if text.contains("HarnessCa") {
            return Err(format!("{} names HarnessCa", path.display()));
        }
    }
    Ok(())
}
