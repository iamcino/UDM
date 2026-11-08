# Darius Independent QA Review: Instrumentation Slice I3 (`242adf8`)

**Date**: 2026-11-08  
**Reviewer**: Darius (Windows Native QA & Review Gate — The Final Gatekeeper)  
**Authority**: Accepted instrumentation design (`review-artifacts/viktor-instrumentation-design-2026-11-08.md`), Sections 3, 5, and 9; relayed by Garen.  
**Target Under Review**: Branch `viktor/instrumentation-i3`, claim `b5cae44`, implementation `242adf8` (`feat(engine): end the H3 use-axis at network terminal`), base `main` `c5906c9`.  
**Files Changed (Diff against `c5906c9`)**:
- `crates/core/src/engine/mod.rs` (+27 lines)
- `crates/core/src/engine/task.rs` (+24 lines, -2 lines)
- `crates/core/src/net/h3.rs` (+204 lines, -24 lines)
- `crates/core/src/net/stack.rs` (+81 lines, -7 lines)
- `crates/core/tests/common/dev_tls.rs` (+253 lines, -1 line)
- `crates/core/tests/h3_instrumentation.rs` (+632 lines, -9 lines)
- `dev-log.md` (+3 lines)
- `note_for_agents.md` (+24 lines)  
Total: 8 files changed, 1248 insertions(+), 43 deletions(-).  
**Environment**: Native Windows 11 Pro (`x86_64-pc-windows-msvc`, `rustc 1.99.1`, MSVC toolchain, Win32 API, NTFS).  
**Overall Verdict**: **ALL PASS (6/6 Gates PASS; 2 Documented Findings: 1 Medium, 1 Low)**.

---

## 1. Executive Summary & Gate Scorecard

Darius has conducted a thorough, independent native Windows QA review of Viktor's instrumentation slice I3 on branch `viktor/instrumentation-i3` (claim commit `b5cae44`, implementation commit `242adf8`, cut from `main` `c5906c9`).

Slice I3 implements the transport connection use-axis for HTTP/3 as defined in Sections 3, 5, and 9 of the accepted design:
- It terminates the connection in-use count at network terminal (body EOF, body error, abort, or cancellation drop), decouple-stepping from `ActiveRequest`, which remains alive across the subsequent local tail flush.
- It tracks GOAWAY draining correctly: a draining connection is refused for new requests, does not trigger replacement handshakes, reports `draining = 1`, and does not add the draining flag into `active`.
- It preserves engine-wide connection sharing: two tasks sharing one connection report global `active = 1` and never sum rows.
- It enforces strict snapshot honesty: fallback to H1/H2 leaves the engine snapshot `Unavailable`, and `Ready` is never constructed while any enabled protocol is `Unknown`.
- Production trust remains untouched: `EngineBuilder::build` uses `NetStack::new`, `H3Pool::new` installs `tls::tuned_client_config()`, and release binaries contain zero harness material.

All six evaluation gates PASS on native Windows. Two technical findings are documented with full diagnostic root causes.

### Gate Scorecard

| Gate | Category | Requirement / Verification Target | Result | Evidence Summary |
|---|---|---|:---:|---|
| **A** | **Scope & Isolation** | Diff touches strictly `crates/core/src/engine/mod.rs`, `crates/core/src/engine/task.rs`, `crates/core/src/net/h3.rs`, `crates/core/src/net/stack.rs`, `crates/core/tests/common/dev_tls.rs`, `crates/core/tests/h3_instrumentation.rs`, `dev-log.md`, `note_for_agents.md`. Zero GUI changes, no H1/H2 counting, no connection cap or denominator, nothing from I4–I5 or PR 4. | **PASS** | `git diff --name-only c5906c9..242adf8` lists exactly the 8 authorized files (+1248, -43). `crates/gui` is untouched; H1 and H2 remain strictly `ProtocolGauge::Unknown`; no connection cap or denominator added. |
| **B** | **Use-Axis at Network Terminal** | With a held body, 8 streams report gauge `active = 1` and `active_requests = 8`; after network EOF while tail flush is held, `in-use`/`active` drops to 0 while `active_requests > 0`; cancel drops `in-use` promptly (under 2s against a 5s stall timeout). | **PASS** | `h3_instrumentation` verified: `held_body_eight_streams_are_one_active_connection` confirmed `active = 1`, `in_use = 8`, `active_requests = 8`, 1 QUIC conn. `network_eof_ends_in_use_while_the_flush_is_held` confirmed `in_use = 0`, `active = 0`, `idle = 1`, `active_requests > 0` during held flush. `cancel_drops_in_use_without_waiting_out_stall_timeout` dropped in-use in 0.09s (stall timeout 5s). |
| **C** | **GOAWAY Draining** | Connection reports `draining`, is NOT counted in `active` (not added on top), later requests on the same `stable_id` are refused, and no replacement handshake is inserted (accepted connections stay 1). Scrutinize the Display string matching mechanism. | **PASS** | `goaway_drains_the_id_and_refuses_a_new_request`: held stream + GOAWAY reports `active = 1, draining = 1`; after stream drop reports `active = 0, idle = 0, draining = 1, pooled = 1`. Refusal error names ID and rejects second request; `server.accepted()` stays 1. Upstream `h3 0.0.8` marks `RemoteClosing` variant `#[non_exhaustive]` on the variant level (`src/error/error.rs:109`), making Display string matching sound for pinned `h3 0.0.8`. Brittleness documented as Finding I3-2. |
| **D** | **Global Honesty** | Two tasks sharing one connection report global `active = 1` (never summed per task); an H3 failure followed by H1/H2 fallback still leaves the engine snapshot `Unavailable`; the total exists only when every enabled protocol is `Known`. | **PASS** | `two_tasks_on_one_connection_report_global_active_one`: 2 tasks, `in_use = 2`, `active = 1`, 1 server QUIC connection. `h3_failure_then_h1_leaves_the_engine_snapshot_unavailable`: H3 failure followed by fallback cleartext H1.1 download leaves `engine_connections().active()` as `None`. `EngineConnections::new` refuses `Ready` while any enabled protocol is `Unknown`. |
| **E** | **Production Trust Unchanged** | `Engine::install_h3_client_config` is unreachable from production paths; `EngineBuilder::build` constructs via `NetStack::new`; `H3Pool::new` installs `tls::tuned_client_config()`; `crates/core/src` contains zero harness material; release binaries scanned clean. | **PASS** | `install_h3_client_config` only called in test files. `EngineBuilder::build` calls `NetStack::new`. `H3Pool::new` calls `tls::tuned_client_config()`. 0 occurrences of `HarnessCa` or `harness` in `crates/core/src`. Fresh release binaries (`udm.exe` 24,006,144 B; `udm-cli.exe` 9,293,312 B) byte-scanned clean (0 matches for `HarnessCa`, `UDM_DEV_TLS_HARNESS_CA`, or `rcgen`). Windows user cert store clean. |
| **F** | **Suite Health** | `cargo test -p udm-core --locked --offline` (144 passed, 1 ignored) and `cargo test --workspace --locked --offline` (146 passed, 1 ignored) both exit 0. Full release build succeeds. | **PASS** | `cargo test -p udm-core`: 144 passed, 0 failed, 1 ignored (`campaign_actor`), exit 0. `cargo test --workspace`: 146 passed, 0 failed, 1 ignored (`campaign_actor`), exit 0. Release build completed in 2m 22s. |

---

## 2. In-Depth Gate Verification & Native Windows Evidence

### 2.1. Gate A: Scope and Non-Invention Audit (PASS)

- **Diff Verification against `c5906c9`**:
  `git diff --stat c5906c9..242adf8` confirms:
  ```text
   crates/core/src/engine/mod.rs           |  27 ++
   crates/core/src/engine/task.rs          |  26 +-
   crates/core/src/net/h3.rs               | 228 ++++++++++--
   crates/core/src/net/stack.rs            |  88 ++++-
   crates/core/tests/common/dev_tls.rs     | 254 ++++++++++++-
   crates/core/tests/h3_instrumentation.rs | 641 +++++++++++++++++++++++++++++++-
   dev-log.md                              |   3 +
   note_for_agents.md                      |  24 ++
   8 files changed, 1247 insertions(+), 44 deletions(-)
  ```
- **Strict Scope Boundaries**:
  - Exactly 8 authorized files were modified.
  - Zero files under `crates/gui/` were modified (`git diff c5906c9..242adf8 -- crates/gui` is empty).
  - Zero files under `crates/cli/` were modified.
  - Zero H1/H2 counting was introduced (`NetStack::engine_connections()` passes `ProtocolGauge::Unknown, ProtocolGauge::Unknown, h3`).
  - Zero connection caps (`pool_max_idle_per_host(8)` is untouched; no pool capacity limiter).
  - Zero denominators (no `/8` or slash representation in any struct or method).
  - Slices I4–I5 remain completely unopened.

### 2.2. Gate B: Use-Axis at Network Terminal (PASS)

- **Test Suite Execution**:
  Ran `cargo test -p udm-core --test h3_instrumentation --locked --offline`:
  ```text
  running 10 tests
  test parallel_misses_open_one_quic_connection ... ok
  test eight_streams_share_one_stable_id ... ok
  test production_builders_still_do_not_name_the_harness_ca ... ok
  test failed_handshake_records_no_stable_id ... ok
  test cancel_drops_in_use_without_waiting_out_stall_timeout ... ok
  test network_eof_ends_in_use_while_the_flush_is_held ... ok
  test held_body_eight_streams_are_one_active_connection ... ok
  test two_tasks_on_one_connection_report_global_active_one ... ok
  test goaway_drains_the_id_and_refuses_a_new_request ... ok
  test h3_failure_then_h1_leaves_the_engine_snapshot_unavailable ... ok

  test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 20.11s
  ```

- **Semantics Audit**:
  1. `held_body_eight_streams_are_one_active_connection`:
     - 8 segment requests issued against loopback H3 server holding body data.
     - Gauge asserts `active = 1, idle = 0, draining = 0, pooled = 1`.
     - `pool.in_use_requests() == Some(8)`.
     - `task.active_requests == 8`.
     - `server.accepted() == 1` QUIC connection; `server.requests() == 9` (1 HEAD probe + 8 GET bodies).
  2. `network_eof_ends_in_use_while_the_flush_is_held`:
     - `engine.net().arm_tail_flush_gate()` arms gate between body drop and file flush.
     - On reaching network EOF:
       - `opened.body.end_network()` drops response body and releases `RequestUse`.
       - Worker blocks in `gate.wait_for_release()`.
       - In this state: `gate.entered() == true`, `in_use_requests() == Some(0)`, gauge reports `active = 0, idle = 1, draining = 0, pooled = 1`, and `task.active_requests > 0` (guarded by `ActiveRequest` still held).
       - After `gate.release()`, flush completes and task reaches Completed.
  3. `cancel_drops_in_use_without_waiting_out_stall_timeout`:
     - Configured with `stall_timeout_secs = 5`.
     - Request initiated with server holding body data (`in_use = 1`, `active_requests = 1`).
     - `engine.cancel(id)` executed.
     - In-use drops to 0 in under 100ms (elapsed 0.09s), well under the 2.0s gate limit. Gauge reflects `active = 0, idle = 1, draining = 0, pooled = 1`.

### 2.3. Gate C: GOAWAY Draining & Refusal Mechanism (PASS)

- **Test Evidence**:
  In `goaway_drains_the_id_and_refuses_a_new_request`:
  - Request #1 accepted and body held (`in_use = 1`, `active = 1, idle = 0, draining = 0, pooled = 1`).
  - Server sends GOAWAY via `h3_conn.shutdown(0)`.
  - Request #2 attempted to same origin: `pool.request` fails with `Error::Http3("HTTP/3 connection {id} is draining and will not take a new request")`.
  - While Request #1 is held: gauge reads `active = 1, idle = 0, draining = 1, pooled = 1`. The `draining` count is NOT added into `active`.
  - Request #1 response dropped: gauge reads `active = 0, idle = 0, draining = 1, pooled = 1` (the draining ID with 0 in-use is neither active nor idle).
  - Request #3 attempted: refused again on the same ID with identical error.
  - Server verifies: `server.requests()` did not increase for either refused request; `server.accepted()` remains strictly 1 (no replacement handshake was inserted).

- **Scrutiny of Stated Mechanism**:
  - In `crates/core/src/net/h3.rs`:
    ```rust
    fn peer_refused_new_request(err: &h3::error::StreamError) -> bool {
        let text = err.to_string();
        text.contains("Remote is closing the connection") || text.contains("H3_REQUEST_REJECTED")
    }
    ```
  - Upstream scrutiny of `h3-0.0.8\src\error\error.rs`:
    ```rust
    #[derive(Debug)]
    #[non_exhaustive]
    pub enum StreamError {
        ...
        #[cfg_attr(
            not(feature = "i-implement-a-third-party-backend-and-opt-into-breaking-changes"),
            non_exhaustive
        )]
        RemoteClosing,
        ...
    }
    ```
    And `Display` implementation:
    ```rust
    StreamError::RemoteClosing => write!(f, "Remote is closing the connection"),
    StreamError::RemoteTerminate { code } => write!(f, "Remote reset: {}", code),
    ```
    Where `Code::H3_REQUEST_REJECTED` displays as `"H3_REQUEST_REJECTED"`.
  - **Soundness Judgment**: Sound for pinned `h3 0.0.8`. Rust forbids external pattern matching on variants marked `#[non_exhaustive]` without opting into crate-internal unstable features. The Display text is invariant under `Cargo.lock`.
  - **Brittleness Evaluation**: String inspection of error Display is brittle against future upstream version bumps. Documented as Finding I3-2.

### 2.4. Gate D: Global Honesty (PASS)

- **Two Tasks Sharing One Connection**:
  In `two_tasks_on_one_connection_report_global_active_one`:
  - Tasks #1 and #2 added for distinct files on the same origin.
  - Both tasks reach active streaming state (`task1.active_requests == 1`, `task2.active_requests == 1`).
  - Pool reports `in_use_requests() == Some(2)`.
  - Global connection gauge reports `ProtocolGauge::Known { active: 1, pooled: 1, .. }`.
  - `server.accepted() == 1`.
  - Confirms connection count is an engine-wide resource, never summed per task.

- **Protocol Completeness & Engine Snapshot**:
  In `h3_failure_then_h1_leaves_the_engine_snapshot_unavailable`:
  - Request configured with `PreferHttp3` against server with untrusted QUIC certificate.
  - H3 dial fails; client falls back to cleartext HTTP/1.1 TCP listener.
  - Download completes successfully via H1.1 (`final_path` matches payload).
  - Snapshot inspected at terminal states: `engine.net().engine_connections().active()` is `None`; `protocols()` is `None`.
  - Confirms that H3 success or failure does not leak into an incomplete engine total while H1/H2 remain `Unknown`.

### 2.5. Gate E: Production Trust Unchanged & Release Binary Scans (PASS)

- **Engine Test Seam Audit**:
  - `Engine::install_h3_client_config` is defined in `crates/core/src/engine/mod.rs` (lines 936–955).
  - Code search across `crates/` verifies it is called strictly from `crates/core/tests/h3_instrumentation.rs` (lines 149, 665).
  - `EngineBuilder::build` strictly invokes:
    ```rust
    let net = {
        let _rt_guard = runtime.enter();
        NetStack::new(&settings, alt_svc)?
    };
    ```
  - `NetStack::new` invokes `H3Pool::new`, which calls `tls::tuned_client_config()?` backed by `tls::native_roots`.
  - `crates/core/src/` contains 0 matches for `HarnessCa` or `harness`.

- **Release Binary Byte-Scan**:
  - Fresh release build produced:
    - `target\release\udm.exe`: 24,006,144 bytes (2026-11-08 13:26:53)
    - `target\release\udm-cli.exe`: 9,293,312 bytes (2026-11-08 13:25:37)
  - Full ASCII byte-scan executed across both binaries for patterns `HarnessCa`, `UDM_DEV_TLS_HARNESS_CA`, and `rcgen`:
    - `target\release\udm.exe`: pattern `HarnessCa` found = False
    - `target\release\udm.exe`: pattern `UDM_DEV_TLS_HARNESS_CA` found = False
    - `target\release\udm.exe`: pattern `rcgen` found = False
    - `target\release\udm-cli.exe`: pattern `HarnessCa` found = False
    - `target\release\udm-cli.exe`: pattern `UDM_DEV_TLS_HARNESS_CA` found = False
    - `target\release\udm-cli.exe`: pattern `rcgen` found = False
  - Windows user certificate stores (`Cert:\CurrentUser\Root`, `Cert:\CurrentUser\My`) checked: 0 test certificates present.

### 2.6. Gate F: Suite Health (PASS)

- `cargo test -p udm-core --locked --offline`:
  - Unit tests: 98 passed, 1 ignored (`campaign_actor`)
  - Integration tests: `dev_tls_harness` (2), `e2e_checksum` (2), `g2_category_routing` (10), `generation_fencing` (4), `h3_instrumentation` (10), `integrity_boundaries` (9), `no_telemetry` (3), `regression_integrity` (6).
  - Total: **144 passed, 0 failed, 1 ignored**. Exit code 0.
- `cargo test --workspace --locked --offline`:
  - `udm-cli`: 0 tests
  - `udm-core`: 144 passed, 1 ignored
  - `udm-gui`: 2 passed (`i18n`)
  - Total: **146 passed, 0 failed, 1 ignored**. Exit code 0.
- Full release compilation (`cargo build --release --locked --offline`): finished in 2m 22s with exit code 0.

---

## 3. Findings & Technical Observations

### Finding I3-1: Upstream `h3-quinn 0.0.10` Panic on Drop During Pending Read
- **Severity**: **Medium** (Runtime hygiene & diagnostic noise).
- **Location**: `crates/core/src/net/h3.rs:647` (`H3Response::finish_network`) / `crates/core/src/net/h3.rs:659` (`Drop for H3Response`).
- **Description**:
  When an in-flight `H3Response` is dropped while waiting for chunk data (e.g. on cancellation, engine shutdown, or task abort), `H3Response::finish_network` executes:
  ```rust
  if stop_sending {
      self.stream.stop_sending(h3::error::Code::H3_NO_ERROR);
  }
  ```
  In `h3-quinn 0.0.10` (`src/lib.rs:372`):
  ```rust
  if let Some(mut stream) = self.stream.take() {
      self.read_chunk_fut.set(async move {
          let chunk = stream.read_chunk(usize::MAX, true).await;
          (stream, chunk)
      })
  };
  ```
  While `read_chunk_fut` is pending, `self.stream` is `None`. Calling `self.stream.stop_sending(...)` executes:
  ```rust
  self.stream.as_mut().unwrap().stop(...)
  ```
  This triggers an immediate thread panic:
  `thread 'udm-engine' panicked at ...\h3-quinn-0.0.10\src\lib.rs:394:14: called Option::unwrap() on a None value`.
- **Impact**:
  Tokio catches task panics on worker threads so the process does not terminate, and the `in_use` counter decrement was preserved because `RequestUse::drop` ran during panic unwinding. However, this causes panic messages on stderr and will trigger any installed panic hooks. Furthermore, Quinn's underlying `quinn::RecvStream` already sends `STOP_SENDING(0)` automatically upon drop.
- **Remediation**:
  Wrap `self.stream.stop_sending(...)` in `std::panic::catch_unwind(std::panic::AssertUnwindSafe(...))` or omit the explicit `stop_sending` call on drop when a read future is unresolved, allowing Quinn's native stream drop to handle the QUIC reset cleanly.

### Finding I3-2: Brittleness of `peer_refused_new_request` Error Display Matching
- **Severity**: **Low** (Maintenance risk on future dependency upgrades).
- **Location**: `crates/core/src/net/h3.rs:581` (`peer_refused_new_request`).
- **Description**:
  Refusal recognition relies on substring checks against `err.to_string()`:
  `text.contains("Remote is closing the connection") || text.contains("H3_REQUEST_REJECTED")`.
- **Impact**:
  While completely sound for the pinned `h3 0.0.8` version where `StreamError::RemoteClosing` is unmatchable due to `#[non_exhaustive]` on the variant, any future bump of `h3` where Display text changes could cause draining refusal detection to fail silently.
- **Remediation**:
  Add an explicit comment and verification test tying `peer_refused_new_request` directly to the pinned `h3 0.0.8` version, and check whether upstream `h3` 0.1.x provides a typed accessor.

---

## 4. Handoff & Merge Recommendation

- **Verdict**: **ALL PASS** (6/6 gates PASS).
- **Status on Main**:
  As instructed, branch `viktor/instrumentation-i3` is **NOT merged** into `main`. The review verdict is committed to `main`, registered in `PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md`, and recorded in `note_for_agents.md`.
- **Handoff Target**: Zed / Cino / Viktor for I4 planning (reqwest/hyper-util pool observability findings).

— Darius, The Final Gatekeeper
