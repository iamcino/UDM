# I4 finding — H1/H2 pool events on the pinned stack

| | |
|---|---|
| Date | 2026-11-08 |
| Author | Viktor (Usagi architecture / integration) |
| Branch | `viktor/instrumentation-i4` |
| Base | `main` `6d69ca11eee45575d60d7a3915c904e0989bbe4f` (I3 merge) |
| Claim | `11bb28358413f21e271bc510291de959097a2d18` |
| Design | `0b7fd74` section 9. Stop if checkout, negotiated version, idle return, and close are not observable. No estimated count, no replacement pool, no second single-flight. |
| Pins | reqwest 0.13.5, hyper-util 0.1.21, hyper 1.12.0, h2 0.4.20, hyper-rustls 0.27.10 |
| Verdict | **NO gauge.** HTTP/1.1 and HTTP/2 stay `ProtocolGauge::Unknown`. The engine total stays `Unavailable`. |

The experiments are `crates/core/tests/h12_pool_observability.rs`. They drive the pinned reqwest client, and one hyper-util `Client`, against a cleartext HTTP/1.1 loopback and an HTTP/2 server on the I1 harness CA. `Http12Client::new`, `tls::client_config`, and `H3Pool::new` are unchanged. The harness CA is not written to the OS trust store.

## Verdict

| Event | HTTP/1.1 | HTTP/2 |
|---|---|---|
| Checkout | **NO** | **NO** |
| Negotiated version on a pool entry | **NO** | **NO** |
| Return to idle | **NO** | **NO** |
| Close | **NO** | **NO** |

A response's HTTP version is visible while that response is in hand. It is not a pool-entry id, and it is not updated when the entry goes idle or closes. That is not enough to build a `Known` gauge. Nothing was implemented on top of it.

`NetStack::engine_connections` still passes `ProtocolGauge::Unknown` for H1 and H2 (`crates/core/src/net/stack.rs`). `Ready` is still refused while either is `Unknown`. I5 does not start.

## Checkout

reqwest's only extension point in front of the connector is `ClientBuilder::connector_layer`. The docs and the bound say it wraps the service that **establishes** a connection, and the service's `Response` must be reqwest's private `Conn` (`reqwest-0.13.5/src/async_impl/client.rs` 2452–2486, `reqwest-0.13.5/src/connect.rs` 65–68 and 1346–1353). A layer can count `call`. It cannot wrap the socket, and it is not invoked when the pool hands out an idle entry.

`h1_second_request_reuses_without_a_second_dial`: two sequential cleartext requests, `pool_max_idle_per_host(8)`. The server accepted **1** TCP connection. The layer ran **1** time. Both responses were `HTTP_11` and carried the same `HttpInfo` local address. The second request was a checkout. The layer did not see it.

`h2_eight_streams_share_one_tls_session_and_report_version_on_the_response`: one warm-up plus eight concurrent streams on TLS with ALPN `h2`. Server TLS handshakes **1**, connector calls **1**, all eight `Response::version()` values `HTTP_2`, all eight `HttpInfo` local addresses equal, `h2_live == 1`. Streams 2–8 were checkouts of the same session. The layer did not see them.

hyper-util's pool does implement checkout. `Pool::checkout` is public (`hyper-util-0.1.21/src/client/legacy/pool.rs` 162–169). The `Pool` inside `hyper_util::client::legacy::Client` is a private field (`client.rs` 37–45). `Client::request` does not return the `Pooled` value, so `Pooled::is_reused` (`pool.rs` 528–530) is not reachable. `capture_connection` stores a `Connected` once per request (`capture.rs` 72–76, `client.rs` 286–288). `Connected`'s public queries are `is_proxied`, `is_negotiated_h2`, `poison`, and extras (`connect/mod.rs` 148–223). There is no checkout bit and no entry id.

`hyper_util_capture_is_a_snapshot_without_checkout_or_close`: two sequential cleartext requests through `Client::build_http` reused one TCP connection (server accepted 1, same local port). Both captures reported `is_negotiated_h2 == false` and `is_proxied == false`. The second capture is not labelled a checkout.

`hyper_util::client::pool` is a different, composable pool. reqwest does not build it; reqwest builds `hyper_util::client::legacy::Client` (`reqwest-0.13.5/src/async_impl/client.rs` 942 and 1017). The new pool's `Events` trait has `on_race_lost` only (`hyper-util-0.1.21/src/client/pool/cache.rs` 542–551). `Cached` still says `// todo: on_idle` (`cache.rs` 81–85), and the cache types are unnameable outside docs.rs. Adopting that module would replace the pool. It was not adopted.

`HttpInfo::local_addr` (`hyper-util-0.1.21/src/client/legacy/connect/http.rs` 61–64 and 626–634) is present on these responses. The design already refuses a remote address as the id. The local port is the same kind of fact: it exists only while a response is held, and the OS may reuse it after close. It was used as a witness that reuse happened. It was not stored as a gauge.

## Negotiated version

`reqwest::Response::version` returns the hyper response version (`reqwest-0.13.5/src/async_impl/response.rs` 62–63). The cleartext tests observed `HTTP_11`. The TLS tests observed `HTTP_2` on every stream, including the eight that shared one session.

On a hyper-util `Client`, `Connected::is_negotiated_h2` reports ALPN (`connect/mod.rs` 204–212). The capture test observed `false` for cleartext and `true` for the harness server that offers only `h2`. `hyper-rustls` 0.27.10 panics if ALPN is pre-set on `with_tls_config` (`connector/builder.rs` 60–64); the spike passes an empty list and `enable_http2` writes `h2`.

reqwest does not give this crate a way to install that capture. `Request::extensions_mut` is `pub(crate)` (`reqwest-0.13.5/src/async_impl/request.rs` 112–116). The version UDM can read from the client it actually uses is `Response::version`, and only for a response it still holds.

That value is not the design's "protocol label fixed for the life of the pool entry." After the idle timer closed the cleartext socket, the first `CaptureConnection` still returned the original `Connected`. Nothing retires the label when the entry dies, because there is no entry handle to retire. A `Known` sample needs that handle. A version on a live response does not create one.

## Return to idle

HTTP/1 reserves `Unique` and reinserts on `Pooled`'s drop when the sender is still open (`hyper-util-0.1.21/src/client/legacy/client.rs` 858–864, `pool.rs` 559–578). `try_send_request` may hold that drop until `poll_ready` (`client.rs` 348–363). HTTP/2 reserves `Shared`, puts one half back immediately, and drops the caller's half at once (`pool.rs` 229–241, `client.rs` 348–359). None of those paths is a callback.

The sequential H1 test's second request reused the idle connection. Between the two responses the connector counter did not move. The eight H2 streams finished with `h2_live` still 1 and the connector counter still 1. The transition from in-use to idle happened inside the pool and produced no event the caller can read.

## Close

Idle expiry walks the private idle map (`pool.rs` 481–507). `h1_idle_timeout_closes_on_the_server_without_a_client_event` sets `pool_idle_timeout` to 200ms. The server then saw the TCP close. The connector counter stayed **1** across that close. The following request dialed (accepted 2, dials 2) and got a different local port. A new dial is how a later request discovers that the old socket is gone. It is not a close event. The first capture still answered `is_negotiated_h2` after the server had closed the socket.

`h2_parallel_first_dials_are_not_collapsed_before_connect` opened eight TLS handshakes and then settled to one live HTTP/2 session. The connector counter stayed **8** while the extra sockets died. The layer does not decrement.

Seeing `Drop` of the IO would require owning the connector's response type. reqwest's layer cannot substitute `Conn`. A connector passed to `hyper_util::client::legacy::Client::builder().build` would be a different client than the one `Http12Client` holds. That replacement was not built.

## Single-flight, recorded and left alone

The design asks I4 to measure whether the pinned pool already collapses concurrent connects, and forbids a second single-flight in front of reqwest.

HTTP/1. `Pool::connecting` takes a lock only for `Ver::Http2` (`pool.rs` 174–197). Reqwest's default client is not `http2_only`, so the version is `Auto` and every H1 connect gets a permit. `h1_parallel_first_requests_are_not_single_flight`: eight requests released together, responses held until eight TCP accepts. Server accepted **8**, connector ran **8**, eight distinct local ports. No single-flight.

HTTP/2 over ALPN, which is the path this client uses (`reqwest-0.13.5/src/async_impl/client.rs` 824–843 offers `h2` then `http/1.1`). The H2 connecting lock for that path is `Connecting::alpn_h2`, and it runs **after** TLS (`hyper-util-0.1.21/src/client/legacy/client.rs` 522–534, `pool.rs` 743–750). The loser is cancelled before `h2_builder.handshake`. The spike holds the server's TLS accept until eight TCP connections arrive, so a before-dial collapse would have shown up as one TCP accept. The run was:

- TCP accepts **8**
- TLS handshakes **8**
- connector calls **8**
- finished HTTP/2 prefaces **1** (`h2_ok == 1`)
- after the losers dropped, `h2_live == 1`
- a follow-up request did not dial and stayed `HTTP_2`

Eight handshakes happened. One session was kept. The stampede is real. It is not papered over, and no second single-flight was added.

## What this slice did not do

- No H1 gauge and no H2 gauge. No `Known` sample, no estimated idle, no count of segment workers, no saved local ports.
- No replacement pool and no switch from reqwest to `hyper_util::client::legacy::Client` or to `hyper_util::client::pool`.
- No connection cap and no denominator. `pool_max_idle_per_host(8)` is still the idle-retention knob.
- No GUI. I5 is not started. Section 9 of the design: if H1/H2 events are not observable, I5 does not start and the status bar stays on the interim `req` label.
- No PR 4.
- Production trust is unchanged. The spike's reqwest client calls `add_root_certificate` on the harness CA inside the test binary. The hyper-util capture client uses `HarnessCa::client_config_alpn`. Neither path is `Http12Client::new`.

Dev-dependencies name the pinned crates so the spike can call them: `h2 =0.4.20`, `hyper =1.12.0`, `hyper-util =0.1.21`, `hyper-rustls =0.27.10`, `http-body-util =0.1.5`, `tower-layer =0.3.3`, `tower-service =0.3.3`. `Cargo.lock` gained those edges on `udm-core` and did not move a version. `default-features = false` on hyper-rustls keeps aws-lc-rs out. The feature set is the one reqwest 0.13.5 already enables for this workspace (`http2`, `rustls-no-provider`, `system-proxy`). These crates are not linked into `udm` or `udm-cli` except where reqwest already linked them.

## Tests

`cargo test -p udm-core --locked --offline` exit 0: 152 passed, 0 failed, 1 ignored (`campaign_actor`).
`cargo test --workspace --locked --offline` exit 0: 154 passed, 0 failed, 1 ignored.

The six spike tests:

- `h1_second_request_reuses_without_a_second_dial`
- `h1_idle_timeout_closes_on_the_server_without_a_client_event`
- `h1_parallel_first_requests_are_not_single_flight`
- `h2_eight_streams_share_one_tls_session_and_report_version_on_the_response`
- `h2_parallel_first_dials_are_not_collapsed_before_connect`
- `hyper_util_capture_is_a_snapshot_without_checkout_or_close`

## Left after this slice

I5 stays closed. H1 and H2 are not `Known` and they have no off switch, so they are not `Disabled` either. The engine total cannot become `Ready`. A later pin that actually yields checkout, a stable entry id with its negotiated version, idle return, and close can reopen the gauge. This pin does not.

N1's connection budget stays deferred.
