# Darius Independent QA Review: Instrumentation Slice I2 (`a7b1a3a`)

**Date**: 2026-11-08  
**Reviewer**: Darius (Windows Native QA & Review Gate — The Final Gatekeeper)  
**Authority**: Cino's accepted instrumentation design (`0b7fd74`), Section 4 and Section 9, relayed by Garen.  
**Target Under Review**: Branch `viktor/instrumentation-i2`, claim `4bbfee3`, implementation `a7b1a3a` (`feat(engine): single-flight HTTP/3 connects and record stable_id`), base `main` `a66c562`.  
**Files Changed (Diff against `a66c562`)**:
- `crates/core/src/net/gauge.rs` (+147 lines, new file)
- `crates/core/src/net/h3.rs` (+376 lines, -51 lines)
- `crates/core/src/net/mod.rs` (+2 lines)
- `crates/core/src/net/stack.rs` (+32 lines)
- `crates/core/tests/common/dev_tls.rs` (+207 lines, -2 lines)
- `crates/core/tests/h3_instrumentation.rs` (+294 lines, new file)
- `dev-log.md` (+3 lines)
- `note_for_agents.md` (+24 lines)  
Total: 8 files changed, 1085 insertions(+), 53 deletions(-).  
**Environment**: Native Windows 11 Pro (`x86_64-pc-windows-msvc`, `rustc 1.99.1`, MSVC toolchain, Win32 API, NTFS).  
**Overall Verdict**: **ALL PASS (6/6 Gates PASS; Zero FAIL, Zero Open Findings)**.

---

## 1. Executive Summary & Verdict

Darius has conducted a comprehensive, independent Windows native QA review of Viktor's instrumentation slice I2 on branch `viktor/instrumentation-i2` (claim commit `4bbfee3`, implementation commit `a7b1a3a`, base `main` `a66c562`).

Slice I2 implements the production-side HTTP/3 single-flight connection logic, `stable_id` insertion tracking, and internal connection gauge infrastructure mandated by Section 4 and Section 9 of the accepted instrumentation design (`0b7fd74`). It ensures that concurrent misses to the same origin share a single in-flight QUIC handshake, that only successfully pooled connections record an ID, and that lock contention never produces fabricated zero samples. The engine snapshot total remains strictly `Unavailable` until H1 and H2 instrumentation lands in future slices.

All 6 review gates have been evaluated on native Windows with 100% pass rates:
1. **Gate A (Scope & Isolation)**: Diff touches strictly the 8 authorized files. Zero GUI files were touched, zero H1/H2 counting was introduced, and zero connection caps or denominators exist anywhere in the code.
2. **Gate B (Single-Flight Correctness)**: Re-execution of the `h3_instrumentation` suite on native Windows verified that parallel misses open exactly 1 QUIC connection on the server, eight concurrent streams share one recorded `stable_id`, and racing duplicate handshakes are immediately closed with reason `b"duplicate"` without insertion.
3. **Gate C (Failure Hygiene)**: Verified by test evidence that failed handshakes leave no recorded ID and produce `ProtocolGauge::Known { pooled: 0, connecting: 0 }`. Verified by rigorous code inspection of `LeadGuard::drop`, `fail_flight`, and `close_all` that cancellation and mid-handshake shutdown leave no lingering flights or stale IDs.
4. **Gate D (Gauge Honesty & Engine Snapshot)**: While the pool lock is held, `connection_gauge()` and `recorded_stable_ids()` return `Unknown`, never a false zero. `NetStack::engine_connections()` returns `EngineConnections::Unavailable` (`active()` and `protocols()` are `None`), and zero code paths sum H3 with other protocols.
5. **Gate E (Production Trust Unchanged)**: `HarnessCa` appears nowhere under `crates/core/src`. `H3Pool::new` strictly installs `tls::tuned_client_config()`. `NetStack` never calls `with_client_config`. Fresh release builds of `udm.exe` and `udm-cli.exe` were verified to contain zero test harness strings or rcgen artifacts.
6. **Gate F (Suite Health)**: Both `cargo test -p udm-core --locked --offline` (138 passed, 1 ignored) and `cargo test --workspace --locked --offline` (140 passed, 1 ignored) are fully green on native Windows, matching reported counts.

### Gate Scorecard

| Gate | Category | Requirement / Verification Target | Result | Evidence Summary |
|---|---|---|:---:|---|
| **A** | **Scope & Isolation** | Diff against `a66c562` touches strictly `crates/core/src/net/h3.rs`, `crates/core/src/net/gauge.rs`, `crates/core/src/net/mod.rs`, `crates/core/src/net/stack.rs`, `crates/core/tests/common/dev_tls.rs`, `crates/core/tests/h3_instrumentation.rs`, `dev-log.md`, `note_for_agents.md`. No GUI files, no H1/H2 counting, no connection cap or denominator anywhere. | **PASS** | `git diff --name-only a66c562..a7b1a3a` lists exactly the 8 files (+1085, -53). Zero GUI changes; H1/H2 are strictly `ProtocolGauge::Unknown`; zero denominator fields in `ProtocolGauge` / `ReadyConnections`; no connection caps. |
| **B** | **Single-Flight Correctness** | Parallel misses open exactly ONE accepted QUIC connection; eight concurrent streams share one recorded `stable_id`; duplicate racing handshake is closed and never inserted. | **PASS** | `cargo test --test h3_instrumentation` PASS (4/4 in 0.04s). `parallel_misses_open_one_quic_connection`: 1 QUIC conn, 2 reqs, identical ID. `eight_streams_share_one_stable_id`: 1 QUIC conn, 8 reqs, 1 shared ID. `H3Pool::finish_flight` detects existing key and executes `hs.quinn.close(0, b"duplicate")`. |
| **C** | **Failure Hygiene** | After failed handshake, pool records no ID and gauge reads `Known { pooled: 0, connecting: 0 }`; cancellation or `close_all` mid-handshake leaves no flight and no ID (test evidence or code inspection). | **PASS** | **Test evidence**: `failed_handshake_records_no_stable_id` ran 2 sequential untrusted handshakes; both recorded 0 IDs, gauge read `Known { pooled: 0, connecting: 0 }`, and server counted 2 failed handshakes. **Code inspection**: `LeadGuard::drop` triggers `fail_flight` on cancellation, notifying waiters with Err and clearing flight; `close_all` drains flights and forces in-flight winners to close with `b"closed"` instead of inserting. |
| **D** | **Gauge Honesty & Engine Snapshot** | While pool lock is held, `connection_gauge()` returns `Unknown`, never a fabricated number. Engine snapshot total stays `Unavailable`. No code path sums H3 with anything. | **PASS** | Unit test `net::h3::tests::gauge_is_unknown_while_the_pool_lock_is_held` verifies `Unknown` under lock. `NetStack::engine_connections()` passes `Unknown` for H1/H2, ensuring `EngineConnections::from_protocols` returns `Unavailable` (`active()` is `None`). Global audit confirmed zero code paths sum H3 with any other protocol. |
| **E** | **Production Trust Unchanged** | `HarnessCa` appears nowhere under `crates/core/src`; `H3Pool::new` installs `tls::tuned_client_config`; `NetStack` never calls `H3Pool::with_client_config`. Release binaries contain zero harness traces. | **PASS** | `git grep -i "HarnessCa" crates/` returned 0 matches in `crates/*/src`. `H3Pool::new` calls `tls::tuned_client_config()`. `NetStack::build_h3` calls `H3Pool::new`. Binary scan of fresh release `udm.exe` (23,993,856 B) and `udm-cli.exe` (9,278,464 B) confirmed zero test CA, rcgen, or harness strings. |
| **F** | **Suite Health** | `cargo test -p udm-core` and `cargo test --workspace`, both `--locked --offline`, must be green (reported 138+1 and 140+1). | **PASS** | `cargo test -p udm-core --locked --offline`: 138 passed, 0 failed, 1 ignored (`campaign_actor`), exit 0. `cargo test --workspace --locked --offline`: 140 passed, 0 failed, 1 ignored (`campaign_actor`), exit 0. |

---

## 2. In-Depth Gate Verification & Evidence

### 2.1. Gate A: Scope and Non-Invention Audit (PASS)

- **Diff Verification against `a66c562`**:
  `git diff --stat a66c562..a7b1a3a` confirms:
  ```text
   crates/core/src/net/gauge.rs            | 147 +++++++++++++
   crates/core/src/net/h3.rs               | 376 +++++++++++++++++++++++++++-----
   crates/core/src/net/mod.rs              |   2 +
   crates/core/src/net/stack.rs            |  32 +++
   crates/core/tests/common/dev_tls.rs     | 207 +++++++++++++++++-
   crates/core/tests/h3_instrumentation.rs | 294 +++++++++++++++++++++++++
   dev-log.md                              |   3 +
   note_for_agents.md                      |  24 ++
   8 files changed, 1085 insertions(+), 53 deletions(-)
  ```
  - Exactly 8 authorized files were modified.
  - Zero files under `crates/gui/` were modified.
  - Zero files under `crates/cli/` were modified.

- **Absence of Connection Caps and Denominators**:
  - `crates/core/src/net/gauge.rs` defines:
    - `ProtocolGauge::Known { active, idle, connecting, draining, pooled }`
    - `ReadyConnections { active, h1, h2, h3 }`
    - `EngineConnections::Unavailable | EngineConnections::Ready(ReadyConnections)`
  - Neither enum nor struct contains any `max`, `total_capacity`, `denominator`, or slash representation.
  - In `crates/core/src/net/stack.rs`, `NetStack::engine_connections` passes:
    ```rust
    EngineConnections::from_protocols(ProtocolGauge::Unknown, ProtocolGauge::Unknown, h3)
    ```
    H1 and H2 are strictly uncounted (`Unknown`). No estimation, no socket polling, and no task row summing exists.

### 2.2. Gate B: Single-Flight Correctness (PASS)

- **Test Suite Execution**:
  Executed `cargo test --test h3_instrumentation -- --nocapture`:
  ```text
  running 4 tests
  test production_builders_still_do_not_name_the_harness_ca ... ok
  test parallel_misses_open_one_quic_connection ... ok
  test eight_streams_share_one_stable_id ... ok
  test failed_handshake_records_no_stable_id ... ok

  test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
  ```

- **Verification of Single-Flight Behavior**:
  - `parallel_misses_open_one_quic_connection`:
    - Two tasks synchronized via `tokio::sync::Barrier` concurrently request `https://localhost:<port>/file`.
    - Server accepts exactly 1 QUIC connection (`server.accepted() == 1`) and serves 2 HTTP/3 requests (`server.requests() == 2`).
    - Both response handles return identical connection IDs (`ids[0] == ids[1]`).
    - `pool.recorded_stable_ids()` contains strictly `[ids[0]]`.
    - Pool gauge verifies `pooled: 1, connecting: 0`.
  - `eight_streams_share_one_stable_id`:
    - Eight concurrent streams across a barrier execute against the loopback server.
    - Server accepts exactly 1 QUIC connection and serves 8 requests.
    - All eight responses return the exact same `stable_id`.
    - Pool records 1 ID; pool gauge indicates `pooled: 1, connecting: 0`.

- **Racing Duplicate Handshake Termination**:
  - In `crates/core/src/net/h3.rs` (`finish_flight`):
    ```rust
    let pooled = if let Some(existing) = state.conns.get(key).cloned() {
        hs.quinn.close(quinn::VarInt::from_u32(0), b"duplicate");
        existing
    } else {
        let stable_id = hs.quinn.stable_id();
        let pooled = PooledConn { sender: hs.sender, quinn: hs.quinn, stable_id };
        state.conns.insert(key.to_string(), pooled.clone());
        pooled
    };
    ```
  - If a connection for `key` was already populated in `conns`, the loser handshake is actively closed with reason `b"duplicate"`. Its `stable_id` is never queried or stored, and it is never inserted into the pool map.

### 2.3. Gate C: Failure Hygiene (PASS)

- **Failed Handshake (Test Evidence)**:
  - Verified by `failed_handshake_records_no_stable_id`:
    - Client configured with CA `trusted`; server spawned with CA `presented`.
    - Two sequential requests are attempted.
    - Both requests fail with certificate errors.
    - After each failure, `pool.recorded_stable_ids()` returns `H3StableIds::Known(vec![])`.
    - `pool.connection_gauge()` returns `ProtocolGauge::Known { active: 0, idle: 0, connecting: 0, draining: 0, pooled: 0 }`.
    - Server confirms `failed_handshakes() == 2` and `accepted() == 0`, demonstrating that failure immediately cleared the flight entry, permitting subsequent clean dial attempts.

- **Cancellation Mid-Handshake (Code Inspection Evidence)**:
  - In `crates/core/src/net/h3.rs`:
    - When a caller initiates a dial, `LeadGuard` is constructed with `armed: true`.
    - If the caller drops the connection future before `finish_flight` executes, `LeadGuard::drop` is invoked.
    - `LeadGuard::drop` attempts `state.try_lock()` synchronously, falling back to a spawned task on `tokio::runtime::Handle::try_current()` if contended, and invokes `fail_flight(&mut guard, &key)`.
    - `fail_flight` removes `key` from `state.flights` and broadcasts `Err("HTTP/3 connect ended before the handshake finished")` to all waiting channels in `flight.waiters`.
    - Result: No ID is queried, no insertion occurs, and the gauge correctly reports `connecting: 0` and `pooled: 0`.

- **Mid-Handshake `close_all` (Code Inspection Evidence)**:
  - In `H3Pool::close_all`:
    - `state.conns` is drained and closed.
    - `std::mem::take(&mut state.flights)` takes and empties all flights, broadcasting `Err("HTTP/3 pool closed during connect")` to all waiters.
  - When the in-flight dial completes and enters `finish_flight`:
    ```rust
    let Some(flight) = state.flights.remove(key) else {
        drop(state);
        lead.disarm();
        return match connected {
            Ok(hs) => {
                hs.quinn.close(quinn::VarInt::from_u32(0), b"closed");
                Err(Error::Http3("HTTP/3 connect ended before the handshake finished".into()))
            }
            Err(err) => Err(err),
        };
    };
    ```
  - Because `state.flights` was drained by `close_all`, `state.flights.remove(key)` returns `None`. The finished handshake is immediately closed with reason `b"closed"` and discarded without insertion or ID recording.

### 2.4. Gate D: Gauge Honesty & Engine Snapshot Honesty (PASS)

- **Lock Contention Honesty**:
  - `H3Pool::connection_gauge()` performs `self.state.try_lock()`. If contended, it returns `ProtocolGauge::Unknown`. It never fabricates a `0` count.
  - `H3Pool::recorded_stable_ids()` similarly returns `H3StableIds::Unknown` under contention.
  - Unit test `net::h3::tests::gauge_is_unknown_while_the_pool_lock_is_held` explicitly holds `pool.state.lock().await` and validates:
    - `pool.connection_gauge() == ProtocolGauge::Unknown`
    - `pool.recorded_stable_ids() == H3StableIds::Unknown`
    - (Legacy `pool.pooled_connections() == 0`, proving the new gauge eliminates this false zero).
    - Upon releasing the lock, the empty pool reads `ProtocolGauge::Known { active: 0, idle: 0, connecting: 0, draining: 0, pooled: 0 }`.

- **Engine Snapshot Remains `Unavailable`**:
  - `NetStack::engine_connections()` defines:
    ```rust
    EngineConnections::from_protocols(ProtocolGauge::Unknown, ProtocolGauge::Unknown, h3)
    ```
  - `EngineConnections::from_protocols` returns `EngineConnections::Unavailable` whenever any protocol is `ProtocolGauge::Unknown`.
  - In `crates/core/src/net/gauge.rs`:
    - `snapshot.active()` returns `None`.
    - `snapshot.protocols()` returns `None`.
  - Verified by unit tests:
    - `net::gauge::tests::h3_alone_cannot_build_the_engine_total`
    - `net::gauge::tests::one_unknown_protocol_refuses_ready`
    - `net::stack::tests::engine_connection_snapshot_stays_unavailable`
  - Global source scan confirms zero instances where an H3 gauge is added to any other counter or published as a total.

### 2.5. Gate E: Production Trust Invariant & Binary Audit (PASS)

- **Source Trust Isolation**:
  - Full recursive scan: `git grep -i "HarnessCa" crates/` produced zero matches in `crates/core/src/`, `crates/cli/src/`, or `crates/gui/src/`. Matches are strictly confined to test files:
    - `crates/core/tests/common/dev_tls.rs`
    - `crates/core/tests/dev_tls_harness.rs`
    - `crates/core/tests/h3_instrumentation.rs`
  - Zero prohibited APIs: No occurrences of `accept_invalid_certs`, `CertAddEncodedCertificateToStore`, or Win32 CryptoAPI functions.
  - `H3Pool::new` in `crates/core/src/net/h3.rs`:
    ```rust
    pub fn new(connect_timeout: Duration, user_agent: &str) -> Result<Self> {
        tls::install_default_provider();
        Self::with_client_config(connect_timeout, user_agent, tls::tuned_client_config()?)
    }
    ```
    Always installs the OS root store via `tls::tuned_client_config()`.
  - `NetStack` integration: `NetStack::build_h3` exclusively calls `H3Pool::new`. `NetStack` never invokes `H3Pool::with_client_config`.

- **Release Binaries String & Byte Scan**:
  - Release binaries were compiled on Windows (`cargo build --release --locked --offline`):
    - `target/release/udm.exe`: 23,993,856 bytes (SHA-256 `9AB4D00118121A72717AF909509CE4D152C0CF84D00B8C711293BE6984EF867D`)
    - `target/release/udm-cli.exe`: 9,278,464 bytes (SHA-256 `2D2D65445546DCF129FE7A36BD35D5D598472D2FBBAF0D436812FAA70796D0A5`)
  - Automated UTF-8 and UTF-16 byte scan executed across both binaries for patterns: `HarnessCa`, `UDM dev harness CA`, `udm-harness-ok`, `rcgen`, `dev_tls`, `yasna`, `deranged`.
  - Result: 100% clean. Zero test harness artifacts or dev dependencies present in production release binaries.

### 2.6. Gate F: Suite Health (PASS)

- **Core Test Suite**:
  `cargo test -p udm-core --locked --offline`:
  - `src/lib.rs` (unittests): 98 passed, 0 failed, 1 ignored (`campaign_actor`)
  - `tests/dev_tls_harness.rs`: 2 passed, 0 failed
  - `tests/e2e_checksum.rs`: 2 passed, 0 failed
  - `tests/g2_category_routing.rs`: 10 passed, 0 failed
  - `tests/generation_fencing.rs`: 4 passed, 0 failed
  - `tests/h3_instrumentation.rs`: 4 passed, 0 failed
  - `tests/integrity_boundaries.rs`: 9 passed, 0 failed
  - `tests/no_telemetry.rs`: 3 passed, 0 failed
  - `tests/regression_integrity.rs`: 6 passed, 0 failed
  - Doc-tests: 0
  - **Total**: 138 passed, 0 failed, 1 ignored. Exit code 0.

- **Workspace Test Suite**:
  `cargo test --workspace --locked --offline`:
  - `udm_cli`: 0 tests
  - `udm_core`: 138 passed, 0 failed, 1 ignored
  - `udm` (GUI unittests): 2 passed, 0 failed
  - Doc-tests: 0
  - **Total**: 140 passed, 0 failed, 1 ignored. Exit code 0.

---

## 3. Conclusion & Handoff

Instrumentation slice I2 (`a7b1a3a`) cleanly satisfies every architectural, functional, and security requirement outlined in Section 4 and Section 9 of the accepted instrumentation design (`0b7fd74`):

- Single-flight HTTP/3 connects collapse concurrent misses into a single QUIC handshake without serializing other origins across the pool lock.
- `quinn::Connection::stable_id` is recorded solely on pool insertion. Duplicate racing handshakes are actively closed with reason `b"duplicate"` and discarded.
- Failure, cancellation, and shutdown hygiene ensure no flights or stale IDs linger.
- Lock contention produces honest `Unknown` samples rather than fabricated zeros.
- The engine connection total strictly remains `Unavailable` (`active()` is `None`).
- Production trust is unaltered; dev CA materials are absent from `crates/core/src` and release binaries.
- All test suites pass `--locked --offline` on native Windows.

**Verdict**: **ALL PASS (6/6 Gates PASS; Zero FAIL, Zero Open Findings)**.  
Slice I2 is approved for merge into `main`. The team may proceed to Slice I3 (H3 use-axis tied to network terminal).
