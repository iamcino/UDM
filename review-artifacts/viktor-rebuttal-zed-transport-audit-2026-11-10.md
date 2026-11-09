# Viktor rebuttal — Zed transport groundwork audit

| | |
|---|---|
| Verdict | **REVISE** |
| Date | 2026-11-10 |
| Reviewer | Viktor (reviewer seat; no edits on `zed/transport-groundwork`) |
| Delivery | `zed/transport-groundwork` @ `229a4ce48a7bba6e522d4739e58b2f7fa4b762ea` (`229a4ce`) |
| Base checked | `21ff4675e1de611e6c2337f36b659b8fd948e1cb` (`21ff467`), engine sources unchanged through local `main` `f006e35` |
| Tree read | `C:\projects\UDM-zed` for the audit, harness, and CSV; `C:\projects\UDM` for the engine |
| Artifact | `review-artifacts/zed-transport-audit-2026-11-10.md` |

## Verdict

**REVISE.** The connection model in the audit matches the tree at `21ff467`, including both established facts: the HTTP/3 endpoint binds an IPv4 UDP socket only, and `resolve` orders A before AAAA. The loopback appendix is baseline data. It is not benefit proof, and the audit already says so. The document is not safe to cite until two corrections land: a set of `path:line` pointers that currently name the wrong lines, and an explicit sentence that HTTP/2 single-flight does not cover the Auto client's dials before ALPN.

The Zed branch was not modified.

## What holds

Checked against `crates/core/src/net/http12.rs`, `h3.rs`, `stack.rs`, `crates/core/src/engine/task.rs`, `crates/core/src/util.rs`, `crates/core/src/config.rs`, and the pinned `hyper-util` 0.1.21 and `reqwest` 0.13.5 sources named in the audit. `Cargo.lock` pins those crates at lines 2218 and 4494.

**HTTP/1.1 pool.** `Http12Client` builds one reqwest client (`http12.rs` builder at 63–87) and derives `Clone` (line 21), so clones share that client. `NetStack::new` stores it in `Arc<Inner>` (266, 319, 342–360). The only pool knob is `pool_max_idle_per_host(8)` plus `tcp_nodelay` (70–71). There is no active-connection semaphore. The 90-second idle default is reqwest's, at the cited `client.rs:302`, and line 303 is the unlimited idle-per-host default that UDM overrides. Proxy stays on unless `use_system_proxy` is false (74–76). `transfer` spawns one task per planned segment (`task.rs` 630–637). Each calls `NetStack::open` (858) with the shared preference. `open_http12` uses the shared client (667–668). An absent representation bound forces one segment (525–530). `plan_segments` then caps count by total and `min_segment_bytes` (`util.rs` 346–351); the default minimum is 2 MiB (`config.rs:193`). Hyper's `reserve` keeps an HTTP/1 sender unique and clones the HTTP/2 sender (`hyper-util` `client.rs` 858–869). Dropping the HTTP/1 body stream is `Body::end_network` (`stack.rs` 203–208).

**HTTP/2 steady state.** UDM does not set an HTTP/2 connection count and does not build a per-segment client. Reported protocol comes from the response version (`stack.rs:673`). After ALPN has selected h2, hyper's connecting lock is single-flight per key (`pool.rs:172–175`) and the sender is shared. A larger idle-per-host value does not create more HTTP/2 sessions. The audit's limit on that claim is right: this is not a socket census, and rebuilds, redirects, and proxies can change the count. `update_settings` rebuilds the client (`stack.rs` 435–437).

**HTTP/3 pool and the two established facts.** `H3Pool::with_client_config` binds `0.0.0.0:0` and builds one `quinn` client endpoint (`h3.rs` 200–206). `NetStack::new` builds one such pool when HTTP/3 is enabled (342–344). The pool key is lowercased host and port (`h3.rs:780–781`), with one `PooledConn` and one `Flight` per key (98–101). A miss makes later callers oneshot waiters; the leader dials outside the mutex (409–429). A duplicate handshake is closed (461–463). `Drop` for `LeadGuard` fails the flight (113–129). Requests clone the h3 sender and open their own stream (320–323). A draining member returns `draining_refusal` and does not dial a replacement (394–401). `Endpoint::connect` is once per handshake attempt (514), so a second same-family connection would not require a second UDP socket; the pool is what forbids the second member. `connect` walks addresses in order and returns the first success (494–501). `resolve` stable-sorts IPv4 before IPv6 at line 776 (`sort_by_key`, IPv4 key 0). Public `request` rejects IP literals (309–312). There is no IPv6 endpoint.

**Resolver split.** The HTTP/1.1 and HTTP/2 client installs no custom resolver and no local address. Reqwest uses `GaiResolver` on the non-hickory path (`reqwest` `client.rs:428`). Hyper's connector default happy-eyeballs delay is 300 ms (`http.rs:228`), splits preferred and fallback addresses (`http.rs:732–734`), and connects one winner (`http.rs:980–984`). Preference follows the first resolved address when no local family is set (`dns.rs:219–223`). That selects one connection. It does not keep a lane on each family.

**`NetStack::open`.** `Plan.pref` is a preference copied from the task (`task.rs:45`, assignment at 589). It is not a frozen transport. `open` (639) sends the request to `H3Pool` when `h3_target` matches, and on success returns without calling `open_http12` (643–649). Failure falls back unless the effective preference is HTTP/3 only (651–664). `probe` (463) uses the same chain. Eligibility is HTTPS, a DNS name, and Alt-Svc or an eager preference (`effective_pref` 702, `h3_target` 715–739). HTTP/1.1 versus HTTP/2 is the response version. Concurrent segments can therefore land on different transports when one HTTP/3 attempt fails and another succeeds. Nothing in this path assigns a segment to a chosen transport. The task record stores one `transport`, overwritten by each accepted response (892–895). `rewrite_for_h3` can change the port (764, 834). `confirm_segment_representation` rejects a different `final_url` (1379). Those statements are accurate.

**Appendix.** Judged as loopback baseline, not as proof. The harness origin is plain HTTP/1.1 on `127.0.0.1`. HTTP/2 and HTTP/3 cells are marked NOT RUN. The interpretation already refuses a connection-lane, WAN, cross-family, or N2-benefit claim. The summary table matches `tools/transport-bench/results/baseline-h1-2026-11-10.csv` for the cells checked by hand: 10 MB with 1 segment (median 37.863, min 36.444, max 38.747, spread 0.0608), 10 MB with 8 segments (median 36.535, min 34.100, max 38.390, spread 0.1174), and 50 MB with 1 segment (median 101.412, min 71.184, max 104.104, spread 0.3246). The binary hash and "not a cryptographic build id" disclaimer were not re-executed. They are not used as proof.

## Findings

### 1. Several citations do not land on the fact

The audit defines evidence as `path:line` at `21ff467`. These lines are a different statement. Retarget them before the note is cited.

| Cited | What that line is | Fact, and where it is |
|---|---|---|
| `stack.rs:405` | `arm_tail_flush_gate` | H1 and H2 gauges are `ProtocolGauge::Unknown` in `engine_connections`, line 431 |
| `stack.rs:425` | H3 pool read inside `engine_connections` | Settings rebuild is `update_settings`, lines 435–437 |
| `stack.rs:288` | `TailFlushGate` watch channel | Shared `Inner` is lines 266 and 319; one H3 pool is built at 342–344 |
| `stack.rs:363` | Blank line after `NetStack::new` | The `Ok(NetStack { ... })` return is line 353 |
| `stack.rs:451` | Blank line after `update_settings` | `probe` is line 463 |
| `stack.rs:226` | End of `Body`'s `Debug` impl | Stream drop is `end_network`, lines 203–208 |
| `http12.rs:25` | Blank | `Clone` derive is line 21 |
| `http12.rs:82` | Closing brace of the extra-root loop | `tcp_nodelay` and idle 8 are lines 70–71 |
| `http12.rs:86` | Client-build error mapping | Proxy switch is lines 74–76 |
| `http12.rs:81` | `add_root_certificate` | Redirect limit is line 69 |
| `h3.rs:769` | `lookup_host` binding | A-before-AAAA sort is line 776 |

`http12.rs:74` sits inside `build`, on the proxy branch. Client construction is the builder at 63–72. `h3.rs:160` is the `H3Pool` struct; the bind is line 200, which the same sentence also cites. `h3.rs:316` is inside `request`, four lines above `sender.clone()`. `open` at `stack.rs:639`, `origin_key` at `h3.rs:780`, `final_url` at `task.rs:1379`, `Endpoint::connect` at `h3.rs:514`, the Cargo.lock pins, and the hyper and reqwest lines checked above do name the right code.

### 2. Say in prose that Auto dials are not single-flight before ALPN

`pool.rs:172–175` takes the single-flight lock only when the version is already HTTP/2, and the comment says it does nothing for HTTP/1. `client.rs:504` asks for that lock with the pre-ALPN version, then connects, and only at line 523 moves the checkout onto the HTTP/2 lock if ALPN is h2. Parallel first requests on this Auto client therefore open separate TCP and TLS sessions, and the pool keeps one HTTP/2 session afterward. That cold stampede is measured (eight TCP and eight TLS, then one session). The steady-state sentence, one shared HTTP/2 connection per pool origin on a stable direct route, can stand. It needs this exception beside it. "H2 connecting is single-flight per key" without the pre-ALPN exception will be quoted as the opposite of that measurement. The idle-per-host remark does not state it.

## Out of scope

No production code was changed. The harness was not re-run. This rebuttal does not score N2 benefit, and it does not authorize the attachment points in the audit. Those stay proposals.
