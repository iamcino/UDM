# Darius QA Re-Check: Instrumentation Slice I3 Fixes (`b746b53`, `0aace40`)

**Date**: 2026-11-08  
**Reviewer**: Darius (Windows Native QA & Review Gate — The Final Gatekeeper)  
**Context**: Narrow verification of fixes for Darius findings I3-1 and I3-2 from the I3 review (`review-artifacts/darius-review-instrumentation-i3-2026-11-08.md`, verdict commit `ff71c51` on `main`). Cino held the I3 merge until both findings were remediated on the slice branch.  
**Target Under Review**: Branch `viktor/instrumentation-i3`, commits `b746b53` (I3-1 fix) and `0aace40` (I3-2 fix) on top of reviewed implementation `242adf8`. Base `main` `c5906c9`.  
**Scope Under Review**: `git diff 242adf8..0aace40` (+471, -5 across 4 authorized files).  
**Environment**: Native Windows 11 Pro (`x86_64-pc-windows-msvc`, `rustc 1.99.1`, MSVC toolchain, Win32 API, NTFS).  
**Overall Verdict**: **ALL PASS (Gates a–e PASS; Findings I3-1 and I3-2 are CLOSED; Zero New Findings)**.  

---

## 1. Executive Summary & Gate Scorecard

Darius has executed a rigorous, independent Windows-native QA re-check of the two targeted remediations committed by Viktor on branch `viktor/instrumentation-i3` to address findings I3-1 and I3-2:
1. `b746b53`: `fix(engine): skip H3 STOP_SENDING while a body read is pending` (resolving I3-1).
2. `0aace40`: `fix(engine): match HTTP/3 request rejection by code` (resolving I3-2).

Both findings are completely and cleanly resolved. Zero regressions were introduced. The full test suite and all six original I3 behavioral proofs pass without error or stderr noise.

### Gate Scorecard

| Gate | Focus | Verification Requirements | Result | Key Evidence Summary |
|---|---|---|:---:|---|
| **(a)** | **I3-1 Closed** | Re-run regression test `abort_or_drop_during_pending_chunk_read_does_not_panic` and `cancel_drops_in_use_without_waiting_out_stall_timeout` with visible output; verify zero panic text; inspect mechanism (`stop_sending` skipped only while body read pending, in-use drop path unchanged, `H3_NO_ERROR` preserved where recv half is in slot); judge Viktor's `catch_unwind` claim. | **PASS** | Both tests pass with `--nocapture` with zero stderr/panic text. Stalling cancel drops in-use in 0.09s without panic. Mechanism verified: `stop_sending` gated by `!self.body_read_pending`. Viktor's claim is **UPHELD**: in Rust std, panic hooks fire *before* `catch_unwind` intercepts the unwind, so `catch_unwind` alone cannot silence panic logs/hooks. |
| **(b)** | **I3-2 Closed** | Re-run `pinned_h3_goaway_refusal_display_strings` and `goaway_drains_the_id_and_refuses_a_new_request`; verify `H3_REQUEST_REJECTED` compared by typed `h3::error::Code`; confirm remaining string matching is confined to `peer_refused_new_request` and executed only after typed check; assert pin test checks exact Display strings from pinned `h3 0.0.8`. | **PASS** | Both tests pass cleanly. `visible_request_rejected` matches `StreamError::RemoteTerminate` and `StreamError::StreamError` by typed `*code == Code::H3_REQUEST_REJECTED`. Remaining string matching is strictly confined to `peer_refused_new_request` lines 603–604 and runs only after typed check returns false. Pin test actively drives real `h3 0.0.8` streams, asserting exact Display strings. |
| **(c)** | **Scope** | `git diff 242adf8..0aace40` touches strictly `crates/core/src/net/h3.rs`, `crates/core/tests/h3_instrumentation.rs`, `dev-log.md`, `note_for_agents.md`. | **PASS** | `git diff --name-only 242adf8..0aace40` returns exactly the 4 authorized files (+471, -5). Zero GUI changes, no other crates modified. |
| **(d)** | **No Regression** | `cargo test -p udm-core --locked --offline` (146 passed, 1 ignored) and `cargo test --workspace --locked --offline` (148 passed, 1 ignored) both green; all six original I3 proofs still pass. | **PASS** | Core suite: 146 passed, 0 failed, 1 ignored (`campaign_actor`). Workspace suite: 148 passed, 0 failed, 1 ignored. All 6 original I3 proofs pass cleanly. |
| **(e)** | **Findings Disposition** | State explicitly disposition of I3-1 and I3-2; report any new findings. | **PASS** | **Finding I3-1 is CLOSED.**<br>**Finding I3-2 is CLOSED.**<br>**New Findings: NONE.** |

---

## 2. In-Depth Gate Verification & Native Windows Evidence

### 2.1. Gate (a): Finding I3-1 Closed & Mechanism Analysis (PASS)

#### Test Execution Evidence
Ran both regression and cancel tests with `--nocapture` on native Windows:
1. `abort_or_drop_during_pending_chunk_read_does_not_panic`:
   ```text
   running 1 test
   test abort_or_drop_during_pending_chunk_read_does_not_panic ... ok
   test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 11 filtered out; finished in 0.02s
   ```
   **Output Analysis**: Zero panic text on stdout or stderr. No unwrap panic recorded. `PanicRecord` hook verified zero panic events captured during both `aborted.abort()` and `drop(dropped)`.
2. `cancel_drops_in_use_without_waiting_out_stall_timeout`:
   ```text
   running 1 test
   test cancel_drops_in_use_without_waiting_out_stall_timeout ... ok
   test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 11 filtered out; finished in 0.09s
   ```
   **Output Analysis**: Previously in slice review `242adf8`, this test logged:
   `thread 'udm-engine' panicked at ...\h3-quinn-0.0.10\src\lib.rs:394:14: called Option::unwrap() on a None value`.
   In this re-check run, the test executes completely silently in 0.09s with zero panic output on stderr.

#### Mechanism Audit
Inspected `crates/core/src/net/h3.rs`:
```rust
pub async fn chunk(&mut self) -> Result<Option<Bytes>> {
    self.body_read_pending = true;
    let read = self.stream.recv_data().await;
    self.body_read_pending = false;
    match read {
        Ok(Some(mut buf)) => { ... }
        Ok(None) => {
            self.finish_network(false);
            Ok(None)
        }
        Err(e) => {
            self.finish_network(true);
            Err(Error::Http3(format!("HTTP/3 body read failed: {e}")))
        }
    }
}

fn finish_network(&mut self, stop_sending: bool) {
    if !self.network_done {
        self.network_done = true;
        if stop_sending && !self.body_read_pending {
            self.stream.stop_sending(h3::error::Code::H3_NO_ERROR);
        }
    }
    self.use_guard.release();
}
```
- **Read Pending**: `self.body_read_pending` is set immediately before awaiting `recv_data()`. If the caller drops the future or task (e.g. on task cancellation, abort, or engine shutdown) while `recv_data()` is awaiting network I/O, `body_read_pending` remains `true`. In `finish_network`, `!self.body_read_pending` evaluates to `false`, skipping `self.stream.stop_sending(...)`.
- **Underlying QUIC Reset**: The Quinn `RecvStream` half remains inside `h3-quinn`. When `H3Response` drops, `H3Stream` drops, dropping the underlying `quinn::RecvStream`. Quinn's native `Drop` implementation automatically emits `STOP_SENDING(0)` at the QUIC transport layer cleanly without panicking.
- **Recv Half In Place**: When a read has not yet started (`body_read_pending == false`), or has completed with `Err(e)` (`body_read_pending` set to `false` on line 671), the receive half is restored to the slot in `h3-quinn`. Here, `stop_sending && !self.body_read_pending` evaluates to `true`, and `self.stream.stop_sending(Code::H3_NO_ERROR)` executes cleanly.
- **Clean EOF**: When `recv_data()` returns `Ok(None)`, `finish_network(false)` is invoked with `stop_sending = false`. No `stop_sending` frame is transmitted, preserving clean stream termination.
- **In-Use Release**: `self.use_guard.release()` is executed unconditionally in `finish_network`, ensuring that `in_use` count decrement remains completely intact.

#### Judgment of Viktor's Claim Regarding `catch_unwind`
Viktor noted in `note_for_agents.md` and commit `b746b53`:
> *"h3-quinn 0.0.10 unwraps the quinn recv half after poll_data moves it into the read. catch_unwind still runs the panic hook, so the explicit call is skipped only on that path."*

**Darius Verdict**: **AGREED (Claim Upheld with Technical Evidence)**.
- In the Rust runtime (`std::panicking`), the global panic hook (either the default hook or one registered via `std::panic::set_hook`) is invoked immediately when a panic occurs, *prior* to unwinding the stack.
- `std::panic::catch_unwind` catches the panic *after* the hook has already executed. Wrapping `stop_sending` in `catch_unwind` would prevent thread termination (which Tokio was already doing), but would NOT suppress the panic hook or stderr print (`called Option::unwrap() on a None value`).
- Skipping `stop_sending` specifically when `body_read_pending == true` prevents the unwrap from executing in the first place, completely eliminating the panic condition while Quinn's RAII drop handles the QUIC stream reset.

---

### 2.2. Gate (b): Finding I3-2 Closed & Typed Refusal Verification (PASS)

#### Test Execution Evidence
Ran `pinned_h3_goaway_refusal_display_strings` and `goaway_drains_the_id_and_refuses_a_new_request` with `--nocapture`:
```text
running 1 test
test pinned_h3_goaway_refusal_display_strings ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 11 filtered out; finished in 0.14s

running 1 test
test goaway_drains_the_id_and_refuses_a_new_request ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.15s
```

#### Typed Code Comparison Audit
Inspected `crates/core/src/net/h3.rs`:
```rust
fn peer_refused_new_request(err: &h3::error::StreamError) -> bool {
    if visible_request_rejected(err) {
        return true;
    }
    let text = err.to_string();
    text.contains("Remote is closing the connection") || text.contains("H3_REQUEST_REJECTED")
}

fn visible_request_rejected(err: &h3::error::StreamError) -> bool {
    const REJECTED: h3::error::Code = h3::error::Code::H3_REQUEST_REJECTED;
    match err {
        h3::error::StreamError::RemoteTerminate { code, .. }
        | h3::error::StreamError::StreamError { code, .. } => *code == REJECTED,
        _ => false,
    }
}
```
- In upstream `h3 0.0.8`, `StreamError::RemoteTerminate { code }` and `StreamError::StreamError { code }` are non-exhaustive struct variants. Their `code` field is public and holds `h3::error::Code`.
- `visible_request_rejected` directly pattern-matches on these variants with wildcard `..` and performs a strongly-typed comparison `*code == h3::error::Code::H3_REQUEST_REJECTED`.
- The string inspection fallback in `peer_refused_new_request` is reached ONLY if `visible_request_rejected` returns `false`.
- A code search across `crates/core/src/net/h3.rs` confirms that string matching against `err.to_string()` occurs nowhere else.

#### Pinning Test Audit
`pinned_h3_goaway_refusal_display_strings` in `crates/core/tests/h3_instrumentation.rs`:
1. Directly initiates a live loopback H3 connection, sends a GOAWAY frame via `h3_conn.shutdown(0)`, issues a subsequent request, and captures the exact Display string of the resulting `StreamError::RemoteClosing`. Asserts `closing == "Remote is closing the connection"`.
2. Initiates a QUIC connection, closes it with application error code `Code::H3_REQUEST_REJECTED.value()`, and reads the resulting `StreamError::ConnectionError` Display string. Asserts `rejected == "Connection error: Remote error: ApplicationClose: H3_REQUEST_REJECTED"`.
3. Reads `crates/core/src/net/h3.rs` and asserts that `peer_refused_new_request` source code explicitly contains `"Remote is closing the connection"` and `"H3_REQUEST_REJECTED"`.
4. Any future update to `h3` that rewords either sentence will fail this test loudly during compilation/testing, preventing silent regression of GOAWAY draining.

---

### 2.3. Gate (c): Scope Verification (PASS)

- Executed `git diff 242adf8..0aace40 --name-only`:
  ```text
  crates/core/src/net/h3.rs
  crates/core/tests/h3_instrumentation.rs
  dev-log.md
  note_for_agents.md
  ```
- Executed `git diff 242adf8..0aace40 --stat`:
  ```text
   crates/core/src/net/h3.rs               |  37 +++++-
   crates/core/tests/h3_instrumentation.rs | 204 ++++++++++++++++++++++++++++++++
   dev-log.md                              |   3 +
   note_for_agents.md                      |  21 ++++
   4 files changed, 263 insertions(+), 2 deletions(-) [0aace40]
   +
   crates/core/src/net/h3.rs               |  31 +++++-
   crates/core/tests/h3_instrumentation.rs | 163 ++++++++++++++++++++++++++++++++
   dev-log.md                              |   3 +
   note_for_agents.md                      |  14 +++
   4 files changed, 208 insertions(+), 3 deletions(-) [b746b53]
   Total diff 242adf8..0aace40: 4 files changed, 471 insertions(+), 5 deletions(-)
  ```
- No files outside these 4 were touched. Zero GUI changes. Zero CLI changes. Slices I4–I5 remain unopened.

---

### 2.4. Gate (d): Suite Health & Regression Audit (PASS)

- **`cargo test -p udm-core --locked --offline`**:
  - Unit tests (`src/lib.rs`): **98 passed, 0 failed, 1 ignored** (`campaign_actor`)
  - Integration tests:
    - `dev_tls_harness`: 2 passed
    - `e2e_checksum`: 2 passed
    - `g2_category_routing`: 10 passed
    - `generation_fencing`: 4 passed
    - `h3_instrumentation`: 12 passed (all 6 original I3 proofs + 2 new regression/pin tests)
    - `integrity_boundaries`: 9 passed
    - `no_telemetry`: 3 passed
    - `regression_integrity`: 6 passed
  - Total: **146 passed, 0 failed, 1 ignored**. Exit code: 0. Matches Viktor reported count.
- **`cargo test --workspace --locked --offline`**:
  - `udm-cli`: 0 tests
  - `udm-core`: 146 passed, 1 ignored
  - `udm-gui`: 2 passed (`i18n`)
  - Total: **148 passed, 0 failed, 1 ignored**. Exit code: 0. Matches Viktor reported count.
- **Six Original I3 Behavioral Proofs**:
  1. `held_body_eight_streams_are_one_active_connection` — PASS
  2. `network_eof_ends_in_use_while_the_flush_is_held` — PASS
  3. `cancel_drops_in_use_without_waiting_out_stall_timeout` — PASS
  4. `goaway_drains_the_id_and_refuses_a_new_request` — PASS
  5. `two_tasks_on_one_connection_report_global_active_one` — PASS
  6. `h3_failure_then_h1_leaves_the_engine_snapshot_unavailable` — PASS

---

### 2.5. Gate (e): Findings Disposition (PASS)

1. **Finding I3-1 (Upstream `h3-quinn 0.0.10` Panic on Drop During Pending Read)**:
   - **Status**: **CLOSED**.
   - **Remediation**: Verified in `crates/core/src/net/h3.rs` lines 669–715 and regression test `abort_or_drop_during_pending_chunk_read_does_not_panic`. Explicit `stop_sending` is skipped while a chunk read is pending, avoiding the upstream `None` unwrap entirely. Quinn's `RecvStream` `Drop` sends `STOP_SENDING(0)` at transport level cleanly.
2. **Finding I3-2 (Brittleness of `peer_refused_new_request` Error Display Matching)**:
   - **Status**: **CLOSED**.
   - **Remediation**: Verified in `crates/core/src/net/h3.rs` lines 599–618 and pin test `pinned_h3_goaway_refusal_display_strings`. Stream reset rejection is verified typed via `Code::H3_REQUEST_REJECTED`. Unmatchable non-exhaustive variants (`RemoteClosing` and connection-level close) are matched by Display strings strictly pinned and asserted against `h3 0.0.8`.
3. **New Findings**:
   - **Status**: **NONE**. No regressions, panic paths, or boundary violations discovered.

---

## 3. Verdict & Recommendation

- **Overall Re-Check Verdict**: **ALL PASS**.
- **Findings Disposition**: Both I3-1 and I3-2 are **CLOSED**.
- **Merge Recommendation to Cino**: Branch `viktor/instrumentation-i3` (at commit `0aace40`) has satisfied all review criteria and is fully cleared for merge into `main`.
- **Working Tree State**: Review conducted on branch `viktor/instrumentation-i3`; repository returned to clean `main`; no push executed; review artifact committed on `main`.

— Darius, The Final Gatekeeper