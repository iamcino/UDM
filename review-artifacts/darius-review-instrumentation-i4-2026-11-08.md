# Darius Independent QA Review: Instrumentation Slice I4 (`f4cce77`)

**Date**: 2026-11-08  
**Reviewer**: Darius (Windows Native QA & Review Gate — The Final Gatekeeper)  
**Authority**: Accepted instrumentation design (`review-artifacts/viktor-instrumentation-design-2026-11-08.md`), Section 9 (Slice I4); relayed by Garen.  
**Target Under Review**: Branch `viktor/instrumentation-i4`, claim `11bb283`, finding commit `f4cce77` (`docs(engine): stop I4 where H1/H2 pool events are not observable`), base `main` `6d69ca1`.  
**Files Changed (Diff `6d69ca1..f4cce77`)**:
- `Cargo.lock` (+7 lines)
- `PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md` (+1 line)
- `crates/core/Cargo.toml` (+10 lines)
- `crates/core/tests/common/dev_tls.rs` (+37 lines)
- `crates/core/tests/h12_pool_observability.rs` (+850 lines)
- `dev-log.md` (+3 lines)
- `note_for_agents.md` (+18 lines)
- `review-artifacts/viktor-instrumentation-i4-finding-2026-11-08.md` (+115 lines)  
Total: 8 files changed, 1041 insertions(+), 0 deletions(-).  
**Environment**: Native Windows 11 Pro (`x86_64-pc-windows-msvc`, `rustc 1.99.1`, MSVC toolchain, Win32 API, NTFS).  
**Overall Verdict**: **ALL PASS (6/6 Gates PASS; 0 Findings)**.

---

## 1. Executive Summary & Gate Scorecard

Darius has conducted a comprehensive, independent native Windows QA review of Viktor's instrumentation slice I4 on branch `viktor/instrumentation-i4` (claim commit `11bb283`, finding commit `f4cce77`, base `main` `6d69ca1`).

Slice I4 evaluates whether the pinned HTTP/1.1 and HTTP/2 client stack (`reqwest 0.13.5`, `hyper-util 0.1.21`, `hyper 1.12.0`, `h2 0.4.20`, `hyper-rustls 0.27.10`) can observe the four load-bearing connection events defined in the accepted design:
1. **Checkout**: when an idle or newly dialed connection is handed to a request.
2. **Negotiated version on a pool entry**: fixing the version to the transport lifetime of that entry.
3. **Return to idle**: when all requests on that connection have completed processing.
4. **Close**: when an idle or active connection drops, times out, or disconnects.

Viktor's finding verdict is **NO on all four events for both HTTP/1.1 and HTTP/2**. Following Section 9 of the accepted design, slice I4 stops immediately:
- **Zero production source changes** are made.
- `NetStack::engine_connections` continues to pass `ProtocolGauge::Unknown` for H1 and H2.
- The engine snapshot remains strictly `Unavailable`.
- No replacement pool is introduced, no second single-flight is constructed, no connection cap is added, no denominator is rendered, and no GUI changes are made. Slice I5 does not open.

All six review gates PASS on native Windows. The declared deviation (adding exact `=version` dev-dependencies to `crates/core/Cargo.toml` to name the pinned crates in the test spike) is ruled **ACCEPTABLE** with full technical justification.

### Gate Scorecard

| Gate | Category | Requirement / Verification Target | Result | Evidence Summary |
|---|---|---|:---:|---|
| **A** | **Scope & Stop Rule** | Diff touches strictly the finding doc, manifest, note, dev-log, `h12_pool_observability.rs`, `dev_tls.rs`, `crates/core/Cargo.toml` (dev-dependencies only), and `Cargo.lock` (edges only, no version moved). ZERO production source changes; `NetStack::engine_connections` passes `Unknown` for H1 and H2; no replacement pool, no estimate, no cap, no denominator, no GUI change. Evaluate declared deviation explicitly. | **PASS** | `git diff --name-only 6d69ca1..f4cce77` touches strictly 8 files (+1041, -0). `git diff 6d69ca1..f4cce77 -- crates/core/src crates/gui crates/cli` produces zero output. `crates/core/src/net/stack.rs` maintains `from_protocols(ProtocolGauge::Unknown, ProtocolGauge::Unknown, h3)`. Declared deviation is ruled **ACCEPTABLE**. |
| **B** | **Measurement Reproduction** | Run spike suite `crates/core/tests/h12_pool_observability.rs` on native Windows and confirm the 4 load-bearing measurements: (1) connector layer runs once across reuse (checkouts invisible); (2) 8 H2 streams ride 1 TLS session with layer at 1; (3) `capture_connection` value goes stale after idle-timeout close (no close event); (4) 8 parallel first H2 requests complete 8 TLS handshakes with 7 discarded (no single-flight for Auto client). | **PASS** | Native execution of `h12_pool_observability.rs` passes all 6 tests in 0.28s. All 4 load-bearing measurements verified: H1 reuse dial count = 1 while accepted = 1; H2 8 streams dial count = 1 while accepted TLS = 1; H1 idle timeout closes socket on server while capture remains stale with no client event; H2 burst executes 8 TCP connects + 8 TLS handshakes before ALPN lock settles on 1 H2 session. |
| **C** | **Source Claims Spot-Check** | Spot-check finding API claims against pinned sources in local cargo registry: (1) `connector_layer` wraps only dial and must return reqwest private `Conn`; (2) `hyper-util` legacy `Client` pool field is private; (3) `reqwest::Request::extensions_mut` is `pub(crate)`; (4) `Pool::connecting` dedupes only for `Ver::Http2`. | **PASS** | Inspected `C:\Users\Garen\.cargo\registry\src\index.crates.io-1949cf8c6b5b557f`: (1) `reqwest-0.13.5/src/async_impl/client.rs:2452-2486` and `src/connect.rs:1346-1353` confirm `Conn` has private fields; (2) `hyper-util-0.1.21/src/client/legacy/client.rs:37-45` confirms `pool` field is private; (3) `reqwest-0.13.5/src/async_impl/request.rs:114` confirms `extensions_mut` is `pub(crate)`; (4) `hyper-util-0.1.21/src/client/legacy/pool.rs:174-197` confirms dedupe only runs for `Ver::Http2`. |
| **D** | **Dependency Hygiene** | Added dev-dependencies must not reach production: `hyper-rustls` has `default-features = false` keeping `aws-lc-rs` out; `Cargo.lock` moved no pinned version; release binaries carry no new material (fresh release build + byte-scan). | **PASS** | `Cargo.lock` diff shows edges only for `udm-core`. `cargo tree -i aws-lc-rs` confirms `aws-lc-rs` is completely absent from the graph. Fresh release build (`cargo build --release --locked --offline`) completed cleanly in 2m 31s; byte-scan of `udm.exe` (24,006,144 B) and `udm-cli.exe` (9,293,312 B) confirms zero occurrences of `udm-harness-ok` or `HarnessCa`. |
| **E** | **Suite Health** | `cargo test -p udm-core --locked --offline` and `cargo test --workspace --locked --offline` green on native Windows (core: 152 passed + 1 ignored; workspace: 154 passed + 1 ignored). | **PASS** | Native Windows test run on `viktor/instrumentation-i4`: `cargo test -p udm-core --locked --offline` passed (152 passed, 0 failed, 1 ignored); `cargo test --workspace --locked --offline` passed (154 passed, 0 failed, 1 ignored). Clean exit 0 across all crates. |
| **F** | **Consequence Check** | Finding conclusion for I5 and status bar: H1/H2 are neither `Known` nor `Disabled`, so process total cannot become `Ready` and interim `req` label stays. Verify this is the correct reading of accepted design and reopening condition is stated accurately. | **PASS** | Confirmed against accepted design Sections 5, 6, and 9: `Ready` is refused when any enabled protocol is `Unknown`. H1/H2 have no disable toggle. Status bar displays no connection line; task row retains `{n} req`. Slice I5 stays closed. Reopening condition accurately requires checkout, stable entry ID with negotiated version, idle return, and close. |

---

## 2. In-Depth Gate Verification & Native Windows Evidence

### 2.1. Gate A: Scope and Stop Rule Audit (PASS)

Inspection of git diff `6d69ca1..f4cce77`:
```powershell
git diff --name-status 6d69ca1..f4cce77
```
Output:
```text
M	Cargo.lock
M	PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md
M	crates/core/Cargo.toml
M	crates/core/tests/common/dev_tls.rs
A	crates/core/tests/h12_pool_observability.rs
M	dev-log.md
M	note_for_agents.md
A	review-artifacts/viktor-instrumentation-i4-finding-2026-11-08.md
```

Verification of production sources:
```powershell
git diff 6d69ca1..f4cce77 -- crates/core/src crates/gui crates/cli
```
Output: `(zero output, exit code 0)`.

Production census in `crates/core/src/net/stack.rs`:
```rust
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
```
Both HTTP/1.1 and HTTP/2 continue to pass `ProtocolGauge::Unknown`. No connection cap, no denominator, no replacement pool, and no GUI modifications exist.

#### Ruling on Declared Deviation
Viktor declared a file list deviation in `note_for_agents.md`: `crates/core/Cargo.toml` dev-dependencies and `Cargo.lock` edges were added beyond the initial claim scope to allow `crates/core/tests/h12_pool_observability.rs` to name the pinned crates directly.

**Darius Ruling: ACCEPTABLE**.
**Reasons**:
1. All additions are placed strictly under `[dev-dependencies]` in `crates/core/Cargo.toml`.
2. Every added dependency uses an exact `=version` pin matching the transitively locked versions already brought in by `reqwest 0.13.5`:
   - `h2 = "=0.4.20"`
   - `http-body-util = "=0.1.5"`
   - `hyper = { version = "=1.12.0", default-features = false, features = ["http1", "http2", "client"] }`
   - `hyper-rustls = { version = "=0.27.10", default-features = false, features = ["http1", "http2", "tls12"] }`
   - `hyper-util = { version = "=0.1.21", default-features = false, features = ["http1", "http2", "client", "client-legacy", "tokio"] }`
   - `tower-layer = "=0.3.3"`
   - `tower-service = "=0.3.3"`
3. In `Cargo.lock`, zero resolved package versions moved. Only direct dependency edges from `udm-core` were recorded.
4. `hyper-rustls` explicitly disables default features, preventing `aws-lc-rs` or `webpki-roots` from being pulled in.
5. `dev_tls.rs` helper methods (`ca_der`, `client_config_alpn`, `server_config_alpn`) were anticipated in the original claim ("`crates/core/tests/common/dev_tls.rs` is in scope only if the spike needs an H2 listener the harness does not already have").
6. No production dependencies or binaries are altered.

---

### 2.2. Gate B: Measurement Reproduction (PASS)

The test spike `crates/core/tests/h12_pool_observability.rs` was executed directly on native Windows:
```powershell
cargo test -p udm-core --test h12_pool_observability --locked --offline -- --nocapture
```
Output:
```text
running 6 tests
test h1_second_request_reuses_without_a_second_dial ... ok
test h1_parallel_first_requests_are_not_single_flight ... ok
test h2_eight_streams_share_one_tls_session_and_report_version_on_the_response ... ok
test h2_parallel_first_dials_are_not_collapsed_before_connect ... ok
test h1_idle_timeout_closes_on_the_server_without_a_client_event ... ok
test hyper_util_capture_is_a_snapshot_without_checkout_or_close ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.28s
```

All four load-bearing measurements were independently confirmed:
1. **Connector layer runs once across reuse (later checkouts invisible)**:
   In `h1_second_request_reuses_without_a_second_dial`: two sequential requests against cleartext H1 server. Server accepted **1** TCP connection; both responses shared identical local socket address; connector layer `dials` count remained **1**. The second request was checked out from the pool without invoking the connector layer.
2. **8 HTTP/2 streams ride 1 TLS session with layer still at 1**:
   In `h2_eight_streams_share_one_tls_session_and_report_version_on_the_response`: 1 warm-up request + 8 concurrent requests. Server recorded **1** TLS handshake and **1** HTTP/2 preface (`h2_ok == 1`). All 8 responses reported `HTTP_2` and matched local socket. Connector layer dials count remained **1**. Checkouts of streams 2–8 were invisible.
3. **Capture connection value goes stale after idle-timeout close (no close event)**:
   In `hyper_util_capture_is_a_snapshot_without_checkout_or_close`: after an idle timeout (200ms) triggered server-side TCP close (`server.closed() >= 1`), the previously captured `Connected` instance continued to answer `is_negotiated_h2 == false` and `is_proxied == false`. The subsequent request initiated a new dial (`server.accepted() == 2`) with a distinct local port. The client discovers connection closure only lazily upon next request attempt; no close event is dispatched to the capture or caller.
4. **8 parallel first HTTP/2 requests complete 8 TLS handshakes with 7 discarded (no single-flight for Auto client)**:
   In `h2_parallel_first_dials_are_not_collapsed_before_connect`: 8 parallel requests launched against ALPN H2 server with TLS held until 8 TCP connects arrive. Result: `tcp_accepts == 8`, `tls_ok == 8`, `dials == 8`. ALPN H2 connecting lock runs after TLS, discarding 7 connections before `h2_builder.handshake`, leaving `h2_ok == 1` and `h2_live == 1`. Subsequent follow-up request reused the kept connection without dialing (`dials == 8`). Concurrent first connects are not single-flighted prior to TLS handshake.

---

### 2.3. Gate C: Source Claims Spot-Check (PASS)

The four API claims in Viktor's finding were spot-checked against the local Cargo registry (`C:\Users\Garen\.cargo\registry\src\index.crates.io-1949cf8c6b5b557f`):

1. **`connector_layer` wraps only dial and must return reqwest private `Conn`**:
   - Location: `reqwest-0.13.5\src\async_impl\client.rs` lines 2470–2486:
     ```rust
     pub fn connector_layer<L>(mut self, layer: L) -> ClientBuilder
     where
         L: Layer<BoxedConnectorService> + Clone + Send + Sync + 'static,
         L::Service:
             Service<Unnameable, Response = Conn, Error = BoxError> + Clone + Send + Sync + 'static,
         <L::Service as Service<Unnameable>>::Future: Send + 'static,
     ```
   - Location: `reqwest-0.13.5\src\connect.rs` lines 1346–1353:
     ```rust
     pub struct Conn {
         #[pin]
         pub(super) inner: BoxConn,
         pub(super) is_proxy: bool,
         pub(super) tls_info: bool,
     }
     ```
   - Conclusion: `Conn` has private fields and cannot be constructed outside `reqwest::connect`. A custom layer cannot replace `Response` with a wrapped socket, and is only invoked when dialing, not on checkout.
2. **`hyper-util` legacy `Client` pool field is private**:
   - Location: `hyper-util-0.1.21\src\client\legacy\client.rs` lines 37–45:
     ```rust
     pub struct Client<C, B> {
         config: Config,
         connector: C,
         exec: Exec,
         #[cfg(feature = "http1")]
         h1_builder: hyper::client::conn::http1::Builder,
         #[cfg(feature = "http2")]
         h2_builder: hyper::client::conn::http2::Builder<Exec>,
         pool: pool::Pool<PoolClient<B>, PoolKey>,
     }
     ```
   - Conclusion: `pool` has no `pub` qualifier. `Client::request` internally acquires pooled connections and drops the `Pooled` handle, preventing access to `Pooled::is_reused`.
3. **`reqwest::Request::extensions_mut` is `pub(crate)`**:
   - Location: `reqwest-0.13.5\src\async_impl\request.rs` line 114:
     ```rust
     pub(crate) fn extensions_mut(&mut self) -> &mut Extensions {
     ```
   - Conclusion: Only `Response::extensions_mut` is public (`src/async_impl/response.rs:129`). External callers cannot inject `hyper_util::client::legacy::connect::CaptureConnection` into a `reqwest::Request`.
4. **`Pool::connecting` dedupes only for `Ver::Http2`**:
   - Location: `hyper-util-0.1.21\src\client\legacy\pool.rs` lines 174–197:
     ```rust
     pub fn connecting(&self, key: &K, ver: Ver) -> Option<Connecting<T, K>> {
         if ver == Ver::Http2 {
             if let Some(ref enabled) = self.inner {
                 let mut inner = enabled.lock().unwrap();
                 return if inner.connecting.insert(key.clone()) { ... } else { None };
             }
         }
         // else
         Some(Connecting {
             key: key.clone(),
             pool: WeakOpt::none(),
         })
     }
     ```
   - Conclusion: In `Auto` (used by reqwest's default client) or `Http1`, `connecting` returns immediately with `pool: WeakOpt::none()` without taking any connecting lock.

---

### 2.4. Gate D: Dependency Hygiene (PASS)

1. **Feature flags and `aws-lc-rs` exclusion**:
   `crates/core/Cargo.toml` configures `hyper-rustls`:
   ```toml
   hyper-rustls = { version = "=0.27.10", default-features = false, features = ["http1", "http2", "tls12"] }
   ```
   Querying the dependency tree confirms `aws-lc-rs` is completely absent:
   ```powershell
   cargo tree -i aws-lc-rs
   ```
   Output: `error: package ID specification aws-lc-rs did not match any packages`.
2. **`Cargo.lock` stability**:
   Diff check confirms zero packages changed version numbers; only direct dependency edges from `udm-core` were inserted.
3. **Release build & binary cleanliness**:
   A full optimized release build was executed:
   ```powershell
   cargo build --release --locked --offline
   ```
   Completed successfully in 2m 31s (`udm.exe` 24,006,144 bytes; `udm-cli.exe` 9,293,312 bytes).
   Byte-scan verification on Windows:
   - Search for `udm-harness-ok`: 0 occurrences in `udm.exe`, 0 in `udm-cli.exe`.
   - Search for `HarnessCa`: 0 occurrences in `udm.exe`, 0 in `udm-cli.exe`.
   - String `aws_lc` check: The substring `rustls::crypto::aws_lc_rs::default_provider().install_default()` appears in static error messages within `rustls`, but no `aws-lc-rs` crate or native C library code is linked.

---

### 2.5. Gate E: Suite Health (PASS)

Execution of core and workspace test suites on `viktor/instrumentation-i4`:

1. Core test suite:
   ```powershell
   cargo test -p udm-core --locked --offline
   ```
   Output summary:
   - Unit tests (`src/lib.rs`): 98 passed, 0 failed, 1 ignored (`campaign_actor`)
   - `dev_tls_harness.rs`: 2 passed
   - `e2e_checksum.rs`: 2 passed
   - `g2_category_routing.rs`: 10 passed
   - `generation_fencing.rs`: 4 passed
   - `h12_pool_observability.rs`: 6 passed
   - `h3_instrumentation.rs`: 12 passed
   - `integrity_boundaries.rs`: 9 passed
   - `no_telemetry.rs`: 3 passed
   - `regression_integrity.rs`: 6 passed
   - Doc tests: 0 passed
   **Total core**: 152 passed, 0 failed, 1 ignored. Exit 0.

2. Workspace test suite:
   ```powershell
   cargo test --workspace --locked --offline
   ```
   Output summary:
   - `udm-cli`: 0 tests
   - `udm-core`: 152 passed, 1 ignored
   - `udm-gui`: 2 passed (i18n tests)
   **Total workspace**: 154 passed, 0 failed, 1 ignored. Exit 0.

Baseline core suite on `main` (`6d69ca1`): 146 passed, 0 failed, 1 ignored.

---

### 2.6. Gate F: Consequence Check (PASS)

1. **Reading of Accepted Design**:
   - In Section 5 of `review-artifacts/viktor-instrumentation-design-2026-11-08.md`, `Ready` is constructed strictly via `EngineConnections::from_protocols(h1, h2, h3)`. If any enabled protocol is `Unknown`, `EngineConnections::Unavailable` is returned.
   - HTTP/1.1 and HTTP/2 have no configuration disable switch; thus they cannot become `ProtocolGauge::Disabled`.
   - Because I4 stopped at "not observable", H1 and H2 remain `ProtocolGauge::Unknown`.
   - Consequently, `EngineConnections` remains `Unavailable`.
   - In Section 6: until the snapshot is `Ready`, the status bar must show no connection line (forbidden: `0`, `—`, `0/8`, map size, `pooled_connections()`), and the task row retains `{n} req`.
   - In Section 9: "If I4's finding is that H1/H2 events are not observable, I5 is not started, and the GUI stays on the interim `req` label. That is a completed design outcome, to be reported back, not filled in with `pooled_connections()` or with segment counts."
   - Viktor's conclusion matches the accepted design precisely.

2. **Reopening Condition Accuracy**:
   - Stated reopening condition: a future crate version or stack upgrade that genuinely exposes:
     1. Connection checkout
     2. Stable pool-entry ID with negotiated protocol version
     3. Return to idle
     4. Connection closure / eviction
   - Stated accurately. Without these four observable events, any attempted gauge would be synthetic speculation.

---

## 3. Findings & Observations

- **Findings**: **NONE (0 findings)**.
- **Observations**:
  - The stop rule was strictly obeyed. No artificial workarounds, no second-guessing the transport stack, and no mock gauges were introduced.
  - The test spike provides a solid, reproducible regression and verification harness for evaluating future versions of `reqwest` and `hyper-util`.

---

## 4. Final Disposition & Handoff

1. **Overall Verdict**: **ALL PASS (6/6 Gates PASS)**.
2. **Ruling on Deviation**: **ACCEPTABLE**.
3. **Branch Disposition**: Local branch `viktor/instrumentation-i4` is NOT merged into `main`. The branch remains local. No push.
4. **Deliverable Status**: The written finding `review-artifacts/viktor-instrumentation-i4-finding-2026-11-08.md` is accepted as the final deliverable for slice I4.
5. **Next Steps**:
   - Slice I5 does NOT start.
   - The status bar connection gauge remains absent.
   - The task row retains the existing `{n} req` / `{n} yêu cầu` label.
   - Connection budget (N1) remains deferred.
   - Cino and team are notified that instrumentation stops cleanly at slice I4 per the accepted design.
