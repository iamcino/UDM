# DRAFT — Real-connection instrumentation for H1/H2/H3

**Status: DRAFT FOR DARIUS REVIEW.** Not accepted. Not a source claim.

| | |
|---|---|
| Date | 2026-11-08 |
| Author | Viktor (Usagi architecture / integration) |
| Product | Universal Download Manager (UDM); core engine Usagi (`udm-core`) |
| Authority | Zed's counter-contract disposition (`review-artifacts/zed-transport-counters-disposition-2026-11-07.md`). Those three decisions are closed. This note specifies the design inside them. |
| Tree | Written against `main`. No engine, GUI, or harness source is changed by this file. |
| Runtime | NOT RUN. Nothing here is a PASS. |

Darius reviews this draft before anyone opens an instrumentation source claim. Cino accepts or amends it before that claim. Qwen's revised counter contract is background; where it shows `Connections: 3/8`, the disposition wins and this design does not display a denominator.

---

## 1. Settled constraints

These are requirements, copied so a review can check the design against them.

1. The connection headline has no invented denominator. No `/8`, and no cap derived from `segments_per_task` or from `pool_max_idle_per_host(8)`.
2. A connection is a shared engine resource. The gauge lives once, on the process `NetStack`. Task rows are never summed to produce it.
3. An H3-only figure is never presented as the engine total. A missing protocol is unavailable, which is a different value from zero.
4. `active_requests` measures segment-response processing lifetimes. It is not a connection count, and this design does not move its boundaries.
5. Test TLS trust exists only inside a dev harness. Production client builders and the Windows trust store stay as they are.

---

## 2. What object is a connection

A connection is one pooled transport session that can carry one or more HTTP exchanges. Streams, segment workers, and `active_requests` are other objects.

The gauge is owned by `NetStack`. `TaskCell` does not grow a connection counter.

| Protocol | Object that counts as one | Layer | Identity for this process |
|---|---|---|---|
| HTTP/1.1 | One established TCP connection (TLS session when the URL is `https`) held by the HTTP/1–2 pool | `NetStack` → `Http12Client` (reqwest 0.13.5 over the hyper-util 0.1.21 pool). Not the segment worker. Not an OS socket census. | The pool's own connection entry, from insert until the pool drops it. Remote address is a diagnostic. It is not the id. |
| HTTP/2 | One established TCP connection (TLS session) whose negotiated protocol is `h2`, held by that same pool | Same `Http12Client` pool. One client serves H1 and H2. An HTTP/2 stream is not a connection. | Same pool-entry id. The protocol label is the version negotiated for that entry, fixed for its life. Eight streams on it are one connection. |
| HTTP/3 | One `quinn::Connection` stored as `H3Pool`'s pooled `Conn` | `NetStack` → `H3Pool` (`crates/core/src/net/h3.rs`). An HTTP/3 request stream is not a connection. A QUIC path change is not a new connection. | `quinn::Connection::stable_id()` (quinn 0.11.12) for the life of that connection object. It is not a remote address, and it is not durable across process restart. |

`H3Pool::pooled_connections()` is not this gauge. It counts healthy map entries and returns 0 when `try_lock` fails. That 0 is not evidence of an empty pool. The new gauge must not copy that behaviour.

Today the H1/H2 pool is inside reqwest. Zed's source check showed `connector_layer` exists and that hyper-util's pool module is public, and also that neither fact yields checkout, reuse, idle, and close accounting. Section 9 slice I4 either observes those events at the pinned versions or publishes unavailable. It does not estimate a count from segment workers.

---

## 3. Four axes, counted separately

Each connection id carries four independent facts. They overlap. Adding them is not a population.

| Axis | Meaning | Starts | Stops |
|---|---|---|---|
| Connecting | One single-flight handshake for a pool key. Not yet a connection. | The pool miss begins `connect` | Handshake succeeds and the id is inserted, or the handshake fails and the slot is cleared |
| Pooled | The id is a member of the pool | Insert into `H3Pool`'s map, or the hyper pool's insert | The pool removes it: close, idle expiry, error, `close_all`, or HTTP/3 disabled in settings |
| In use | How many requests that id has accepted and not yet finished | The request is accepted on that id (H3: `send_request` returned a stream; H1/H2: the pool bound the request to that entry) | That request reaches a **network** terminal: body EOF, abort, error, or cancel that drops the response body |
| Draining | The id will take no new request (GOAWAY or equivalent) and may still be finishing accepted ones | The close signal is observed | The id leaves the pool |

Derived facts, and the only ones a later UI may name:

- **Active** = pooled ids whose in-use count is greater than zero. A draining id with accepted requests still in flight is active.
- **Idle** = pooled, in-use count zero, and not draining.
- **Connecting** = the handshake slots. They are outside the pool.
- **Draining** = the flag count. It overlaps active. It is not added to active, idle, or connecting.

Invariants the tests lock:

- `active + idle` is at most `pooled`.
- `draining` is reported beside those numbers and is not part of the sum.
- A sample that cannot be read is **unavailable**. It is never stored as zero. This includes a lock miss. The H3 gauge awaits the pool lock or returns unavailable. It does not use `try_lock` → 0.

### Where the use-axis ends

`active_requests` starts later and ends later than the use-axis.

Current worker (`crates/core/src/engine/task.rs`): `ActiveRequest` increments only after `NetStack::open` returns, so connect and header wait are outside it. It decrements when the guard drops, which is after response validation, the body loop, and the tail flush. Invalid-response handling, a stalled local write, and the flush after network EOF all sit inside it. Probes never touch it.

The connection use-axis ends at network terminal, before that tail flush. The slice that wires this drops the response body (the pool's request-terminal signal) before the flush, and leaves `ActiveRequest` alive across the flush. A test holds the flush and expects in-use `0` while `active_requests > 0`. Reusing `ActiveRequest` as the connection guard would measure the wrong lifetime.

Probes do take a connection. They move the use-axis for the probe exchange and then release it. They still do not change `active_requests`. An idle pooled connection left behind by a probe is real, and it is not part of the active headline.

Cancel or drop of one response does not by itself close a shared connection or mark it idle. The id becomes idle only when its in-use count reaches zero and it remains pooled.

---

## 4. Single-flight and the pool metrics (N1)

N1 in the dispatch is baseline H3/pool metrics, single-flight and lifetime, and a bounded resource policy. This design takes the first two. The budget half is deferred in section 10. No slice here adds a connection cap.

### H3 single-flight

`H3Pool::connection` takes the fast path under the map lock, then on a miss connects **outside** the lock and inserts only if the key is still empty. Two misses therefore run two QUIC handshakes. The loser is dropped after the winner inserts. That is a wasted handshake, not single-flight, and it must not be instrumented as "the" connection count.

Slice I2 replaces it:

- One in-flight connect per origin key (`host` + port, the key the pool already uses).
- Waiters share that one handshake. The handshake itself is not held across the pool lock, so other origins are not serialised behind it.
- Success inserts the `Conn` if the key is still empty. `stable_id` is recorded at insert.
- Failure clears the single-flight slot. A later request may start a new one.
- A duplicate `Conn`, if a settings rebuild ever creates one, is closed and is not inserted. The server-accepted count in the test is 1.

Until that single-flight lands, H3 numbers stay off the engine total. Publishing the racy map would report a handshake the pool does not keep.

### H1/H2 single-flight

Whether the pinned hyper-util pool already collapses concurrent connects for one key is a fact I4 measures. This design does not add a second single-flight in front of reqwest, and it does not assert that hyper already does it. The I4 fixture opens many first requests together and compares the server's accepted handshakes with the client gauge.

### Lifetime

For each id the gauges retain, for tests and not for the status bar: connect start, handshake done, `stable_id` or pool-entry id, first accepted request, last network terminal, pool removal. H3 uses `stable_id` for that whole membership. The id is retired when the pool removes the entry. It is not reused for a later handshake.

### What "active connections" means in the snapshot

The headline number is the count of distinct ids that are active, across H1, H2, and H3, each id once. Two tasks sharing one HTTP/2 or HTTP/3 connection contribute 1. Eight HTTP/3 streams on one `quinn::Connection` contribute 1. Eight concurrent non-pipelined HTTP/1.1 responses occupy one connection each only when the pool and the server both say so. The test records the server's accepted count. The design does not assume "8 segments = 8 connections", and it does not assume reuse either.

Fallback (H3 attempt, then `open_http12`) retires the H3 use and may open a different H1 or H2 id. Both are real. The task's `record.transport` is the transport that delivered bytes. It is not the connection census.

---

## 5. Snapshot completeness

```text
ProtocolGauge = Disabled            // setting off; the contribution is a true zero
              | Unknown             // not instrumented, or this sample could not be read
              | Known { active, idle, connecting, draining, pooled }

EngineConnections = Unavailable
                  | Ready { active, h1, h2, h3 }   // each of h1,h2,h3 is Disabled or Known
```

`Ready` is constructed in one place. That function refuses to build it while any enabled protocol is `Unknown`. HTTP/3 turned off in settings is `Disabled`, and its contribution to `active` is 0. H1/H2 have no off switch in this client, so they are `Known` only after I4 has real events. An H3 `Known` gauge beside an H2 `Unknown` is `Unavailable` for the engine. Tests may read the H3 gauge directly. The GUI total field has no constructor that accepts an H3 subset.

`active` inside `Ready` equals the sum of the three protocols' active counts. The breakdown is shown only together with that headline, so a partial line cannot be mistaken for the total.

---

## 6. What the GUI is allowed to show

### Until the snapshot is `Ready` (this includes today, and any build where I4 stopped at "not observable")

| Surface | Allowed | Forbidden |
|---|---|---|
| Status bar | No connection line at all | `0`, `—`, `0/8`, an H3 map size, `pooled_connections()` |
| Task row | Existing `{n} req` / `{n} yêu cầu` (`state.rs` row text). That `n` is `active_requests` | Any connection count. The word `conn` / `kết nối` on that number |
| Task detail | Existing `{done}/{total} done · {n} req`. The fraction is `segments_done` / `segments_total` | Reading that fraction as a connection cap |
| Settings and Add | Unchanged until slice I5 | Displaying `pool_max_idle_per_host(8)` or the segment spinner as a connection budget |

`active_requests` keeps the label `req` / `yêu cầu`. Renaming it to "receiving" or "đang nhận" without moving the boundary would describe the flush as network reception. This design leaves the label and the boundary.

### When the snapshot is `Ready` (slice I5, and not before)

| Surface | Allowed |
|---|---|
| Status bar | One line: `Connections: N` / `Kết nối: N`. `N` is `Ready.active`. No slash and no second number. |
| Status bar, second line | `H3 a · H2 b · H1 c` only when `a + b + c = N`, and only as that breakdown. A disabled protocol shows `0` inside this line because the total already includes it. |
| Task row | The same `{n} req` as today. No connection count, including no "this task has 1 connection". |
| Task detail | The same segment fraction and `{n} req`. No per-task connection ownership. Sharing is already expressed by the single status-bar number. |
| Settings and Add | The spinner that writes `segments_per_task` is relabelled in this slice. English source becomes `Segments per task`. The Add section title becomes the existing source string `Segments` (Vietnamese `Phân đoạn` is already in `i18n.rs`). The old pairs `Connections per task` / `Kết nối mỗi lượt tải` and `CONNECTIONS` / `KẾT NỐI` must not stay attached to that spinner. The stored setting is still the segment count. |

Idle, connecting, and draining stay off the GUI in I5. A later diagnostic surface may name them, each with its own word, and still must not add them together and must not put a denominator on them. That surface is not part of this claim.

There is no task-to-connection ownership view. If a future build records which ids a task has used, that record is for tests. The GUI sentence, if any, is that connections are engine-wide. The number remains the status-bar `N`.

---

## 7. Test TLS trust

H3 loopback needs TLS. The harness that provides it is test-only.

- The harness builds its own rustls client and server configs from a CA generated in the test process.
- Production trust stays on `tls::native_roots` (`rustls-native-certs`), `Http12Client::new` → `.use_rustls_tls()`, and `H3Pool::new` → `tuned_client_config()`. Those functions do not grow a branch that trusts the harness CA.
- The harness type is not `pub use`d from the library surface that `udm` and `udm-cli` link. A feature flag around a production builder is not separation; I1 includes a test that a production `Http12Client` rejects the harness server, and that the harness client accepts it.
- The harness does not write the Windows certificate store, does not call `update_settings` to inject trust, and does not set `accept_invalid_certs`. There is no such setting, and this work does not add one.
- Darius's Windows check, when the slices exist: the user trust store is unchanged after the harness, and `udm.exe` does not contain the harness CA.

Cleartext HTTP loopback remains available for H1 fixtures that do not need TLS. It is not evidence for H2 or H3.

---

## 8. Current anchors (so the review can re-read them)

| Fact | Where |
|---|---|
| `active_requests` guard | `ActiveRequest` in `crates/core/src/engine/task.rs`, constructed after `net.open` returns |
| Detail and row copy | `crates/gui/src/state.rs`, `segments_text` |
| One reqwest client, idle knob 8 | `Http12Client::new`, `pool_max_idle_per_host(8)` |
| H3 map, connect-outside-lock, `pooled_connections` | `H3Pool` in `crates/core/src/net/h3.rs` |
| H3 then HTTP/1–2 fallback | `NetStack::open` |
| OS trust store only | `crates/core/src/net/tls.rs` |
| Segment spinner labelled as connections | `settings.slint` "Connections per task"; `add.slint` "CONNECTIONS" |

---

## 9. Implementation slices

Small, ordered, each its own PR after this draft is accepted. No slice is opened by this document. A slice that cannot see a real event stops and leaves the engine snapshot `Unavailable`. That outcome satisfies the constraints.

| Slice | Ships | Does not ship | Tests |
|---|---|---|---|
| **I0** | This draft | Source | Darius review of the draft |
| **I1** | Dev-only rustls harness | Gauges, GUI, any edit to `tls::client_config`, `Http12Client::new`, `H3Pool::new` | Production client rejects the harness certificate. Harness client accepts it. `rg` shows the CA type absent from those three production builders |
| **I2** | H3 single-flight, `stable_id` at insert, internal H3 gauge (`Known` or `Unknown`). Engine snapshot stays `Unavailable` | GUI, H1/H2 numbers, any denominator | Two parallel misses: server accepted QUIC connections = 1, map holds one id. Eight streams, one `stable_id`. Failed handshake leaves no id. Lock contention returns `Unknown`, never 0. Uses the I1 harness |
| **I3** | H3 use-axis tied to network terminal, not to `ActiveRequest` | A `Ready` engine total. Fallback must not publish H3 as the total | Held body: 8 streams, `active = 1`, `active_requests = 8`. After network EOF, stall the flush: in-use `0`, `active_requests > 0`. Cancel drops in-use without waiting out `stall_timeout`; the id may remain idle. GOAWAY: `draining` set, accepted streams may finish, a new request does not reuse that id, and `draining` is not added into `active`. Two tasks, one connection: global `active = 1`. H3 failure then H1/H2: engine snapshot still `Unavailable` |
| **I4** | A written finding against reqwest 0.13.5 and hyper-util 0.1.21: can the client observe checkout, negotiated version, idle return, and close? If yes, H1 and H2 gauges. If no, the finding and `Unknown` | An estimated count. A replacement pool. A second single-flight layer | Only when the finding is yes. Sequential H1 keep-alive: server connections and client `active` agree (reuse is allowed). Concurrent H1: agreement with the server log, no expected constant of 8. Eight H2 streams: `active = 1`, in-use 8. Two tasks share one id. Cancel and error return the id to idle or remove it, with no leaked in-use. Body dropped before tail flush, same divergence test as I3. Parallel first connects: record whether the pool single-flights; do not paper over a stampede. Server logs are the ground truth. An H1 fixture is not H2 evidence |
| **I5** | `EngineConnections::Ready` / `Unavailable`. Status-bar line from section 6. Segment-spinner relabel. Headless screenshot of both snapshot states | Per-task connection counts. Idle/connecting/draining on screen. Any `/max` | Model test: `Unavailable` renders no number; `Ready` renders `N` with no slash; the breakdown sums to `N`; no code path sums per-task maps. Constructing `Ready` from H3 alone fails. Screenshot of both states, looked at. Windows: trust store unchanged; harness CA absent from `udm.exe` |

I5 waits until I2, I3, and I4 have all produced `Known` or `Disabled` for every protocol. If I4's finding is that H1/H2 events are not observable, I5 is not started, and the GUI stays on the interim `req` label. That is a completed design outcome, to be reported back, not filled in with `pooled_connections()` or with segment counts.

Suggested later slice, outside this claim: a diagnostic line for idle, connecting, and draining, still without a denominator and still without adding the four axes. It needs its own acceptance.

---

## 10. Out of scope

- N2/N3 dual-stack selection and multi-path range assignment.
- An enforced connection budget. `pool_max_idle_per_host(8)` stays the reqwest idle-retention knob. It is not `max_connections`. The H3 map is not given a cap here. A budget, if Cino wants one later, is a new claim, and only then may a denominator exist, equal to that enforced budget.
- Per-task connection ownership.
- Changing `active_requests` or its copy.
- Production TLS changes, Windows trust-store writes, `accept_invalid_certs`.
- Schema, generation fencing, representation gates (those are the separate PR 4 spec).

---

## 11. Review asks

**Darius**, on this draft, before any source claim: confirm or reject the counted object per protocol, the use-axis ending at network terminal, the `Ready` constructor rule, the GUI table in section 6, and the I4 stop-if-unobservable rule. A PASS on this draft is a design PASS. It is not a runtime PASS.

**Cino**, at the morning review: accept or amend this draft before Viktor opens a source claim. Also confirm that N1's bounded-resource half stays deferred, so none of I1–I5 introduce a connection cap.

No instrumentation source claim is opened by filing this draft.

— Viktor
