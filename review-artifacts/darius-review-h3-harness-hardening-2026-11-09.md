# Independent QA Review: H3 Harness Hardening (garen/h3-harness-hardening)

**Reviewer:** Darius, UDM Independent QA  
**Date:** 2026-11-09  
**Branch Under Review:** `garen/h3-harness-hardening`  
**Ready Head SHA:** `d1c5d93`  
**Base SHA:** `8553b90` (canonical `main` post-release sync)  
**Worktree Location:** `C:\projects\UDM-h3review`  
**Governing Package Record:** `review-artifacts/garen-h3-harness-hardening-2026-11-09.md`  

---

## 1. Executive Summary & Verdict

Independent Windows native QA review of Garen's test-only harness hardening package on branch `garen/h3-harness-hardening` (claim `c719ed0`, implementation `1665dde`, ready head `d1c5d93`, base `8553b90`).

### Context & Defect Under Test
During test execution under system load on 2026-11-09, the `h3_instrumentation` suite (12 tests exercising the dev H3/TLS harness from I1–I3) flaked four times across three distinct working trees (including pristine canonical `main`):
- `"timed out waiting for flush held after network EOF"`
- `"timed out waiting for request is on the network"`
- `"timed out waiting for eight held streams"`

Root cause analysis confirmed this was test-harness sensitivity under thread and CPU contention rather than an engine regression. The suite ran all 12 tests concurrently in a single process, contending for cores and CPU cycles. Individual condition polls had tight ceilings (4–20 s), `expect_known` tolerated only ~200 ms for the gauge to transition away from `Unknown`, and `wait_for_count` had a ~500 ms ceiling. Under parallel workspace test execution, rendezvous conditions that normally arrive in ~0.1–0.2 s timed out before the OS scheduled the worker threads.

### The Fix
1. **Rendezvous Budget:** Standardised on a `RENDEZVOUS` ceiling of 30 seconds for all condition and operation waits whose success paths return immediately upon condition satisfaction (`wait_until` polls, raw probe QUIC/H3 handshakes, GOAWAY surfacing polls, `accepted_response`, `fetch`, and GOAWAY request timeouts). `expect_known` and `wait_for_count` now poll up to the rendezvous budget while preserving immediate return once satisfied.
2. **Serialised Execution:** Added a process-wide `SERIAL` mutex taken via `let _serial = serial();` as the first statement of all 12 tests, eliminating intra-process cross-test core contention and isolating the process-wide panic hook in the abort/drop test.

### Review Verdict
All 5 gates evaluated: **5 PASS, 0 FAIL, 0 NOT RUN**.  
Branch `garen/h3-harness-hardening` at ready head `d1c5d93` is verified and cleared for owner merge decision. Per product conventions and reviewer mandate, no merge is performed.

---

## 2. Gate-by-Gate Verification & Evidence

### Gate (a): Scope & Diff Audit — PASS
**Requirement:** The diff from `8553b90` to `d1c5d93` touches only the one test file plus `dev-log.md`, `note_for_agents.md`, the cleanup manifest (`PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md`), and the new artifact; no production code anywhere.

**Verification & Evidence:**
- `git diff --stat 8553b90..d1c5d93` in `C:\projects\UDM-h3review`:
  ```text
  PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md               |   1 +
  crates/core/tests/h3_instrumentation.rs            | 241 +++++++++++----------
  dev-log.md                                         |   4 +
  note_for_agents.md                                 |   4 +
  review-artifacts/garen-h3-harness-hardening-2026-11-09.md |  72 ++++++
  5 files changed, 205 insertions(+), 117 deletions(-)
  ```
- File list check (`git diff --name-only 8553b90..d1c5d93`): strictly 5 files.
- Production code check: No files under `crates/core/src/`, `crates/gui/`, `crates/cli/`, or any packaging/tools were modified.
- **Verdict: PASS.**

---

### Gate (b): No Weakened Assertion — PASS
**Requirement:**
1. The cancel promptness pair (4 s wait, 2 s elapsed assert against 5 s stall timeout) in `cancel_drops_in_use_without_waiting_out_stall_timeout` is byte-identical to base.
2. The `harness_pool` connect-timeout values (5 s and 2 s) are byte-identical to base.
3. Fixture server lifetimes (listen/serve deadlines and read timeouts) are byte-identical to base.
4. Every changed timeout is a condition or operation wait whose success path returns when its condition holds.
5. Exactly 12 tests remain; none removed, ignored, or renamed.

**Verification & Evidence:**
- **Cancel Promptness Pair:** In `cancel_drops_in_use_without_waiting_out_stall_timeout`, verified lines:
  ```rust
  wait_until(
      "in-use dropped after cancel",
      Duration::from_secs(4),
      || pool.in_use_requests() == Some(0),
  )?;
  let elapsed = started.elapsed();
  if elapsed >= Duration::from_secs(2) {
      return Err(format!(
          "cancel took {elapsed:?} to drop in-use; stall_timeout is 5s and this must not wait it out"
      ));
  }
  ```
  Both `Duration::from_secs(4)` and `elapsed >= Duration::from_secs(2)` are byte-identical between `8553b90` and `d1c5d93`.
- **Harness Pool Connect Timeouts:** `harness_pool(&ca, Duration::from_secs(5))` and `Duration::from_secs(2)` sites show zero diff against base.
- **Fixture Server Lifetimes:** No changes to fixture server lifetimes or helper files.
- **Condition & Operation Waits:**
  - `wait_until` polls return immediately upon predicate evaluation returning `true`.
  - `tokio::time::timeout(RENDEZVOUS, ...)` yields immediately when inner future resolves.
  - `expect_known` polls `while matches!(last, ProtocolGauge::Unknown) && Instant::now() < deadline` and judges the concrete gauge immediately upon transition.
  - `wait_for_count` polls `while seen < want && Instant::now() < deadline` and breaks immediately when `seen >= want`.
- **Test Invariance Audit:**
  Exactly 12 tests present in both base `8553b90` and candidate head `d1c5d93`:
  1. `parallel_misses_open_one_quic_connection`
  2. `eight_streams_share_one_stable_id`
  3. `failed_handshake_records_no_stable_id`
  4. `production_builders_still_do_not_name_the_harness_ca`
  5. `held_body_eight_streams_are_one_active_connection`
  6. `network_eof_ends_in_use_while_the_flush_is_held`
  7. `cancel_drops_in_use_without_waiting_out_stall_timeout`
  8. `abort_or_drop_during_pending_chunk_read_does_not_panic`
  9. `goaway_drains_the_id_and_refuses_a_new_request`
  10. `pinned_h3_goaway_refusal_display_strings`
  11. `two_tasks_on_one_connection_report_global_active_one`
  12. `h3_failure_then_h1_leaves_the_engine_snapshot_unavailable`
  None removed, none renamed, none annotated with `#[ignore]`.
- **Verdict: PASS.**

---

### Gate (c): Serial Guard & Poison Tolerance — PASS
**Requirement:** The serial guard is the first statement of all 12 tests, and the lock is poison-tolerant.

**Verification & Evidence:**
- Mutex & Guard implementation in `crates/core/tests/h3_instrumentation.rs` (lines 38–46):
  ```rust
  static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

  fn serial() -> std::sync::MutexGuard<'static, ()> {
      SERIAL
          .lock()
          .unwrap_or_else(|poisoned| poisoned.into_inner())
  }
  ```
  The lock handles poisoning via `.unwrap_or_else(|poisoned| poisoned.into_inner())`, ensuring a test panic will not cascade poisoning into subsequent tests.
- Statement ordering inspection across all 12 test functions:
  - Line 50 (`parallel_misses_open_one_quic_connection`): `let _serial = serial();`
  - Line 78 (`eight_streams_share_one_stable_id`): `let _serial = serial();`
  - Line 105 (`failed_handshake_records_no_stable_id`): `let _serial = serial();`
  - Line 143 (`production_builders_still_do_not_name_the_harness_ca`): `let _serial = serial();`
  - Line 189 (`held_body_eight_streams_are_one_active_connection`): `let _serial = serial();`
  - Line 248 (`network_eof_ends_in_use_while_the_flush_is_held`): `let _serial = serial();`
  - Line 317 (`cancel_drops_in_use_without_waiting_out_stall_timeout`): `let _serial = serial();`
  - Line 380 (`abort_or_drop_during_pending_chunk_read_does_not_panic`): `let _serial = serial();`
  - Line 442 (`goaway_drains_the_id_and_refuses_a_new_request`): `let _serial = serial();`
  - Line 566 (`pinned_h3_goaway_refusal_display_strings`): `let _serial = serial();`
  - Line 601 (`two_tasks_on_one_connection_report_global_active_one`): `let _serial = serial();`
  - Line 660 (`h3_failure_then_h1_leaves_the_engine_snapshot_unavailable`): `let _serial = serial();`
- In every test, `let _serial = serial();` is the first executable statement.
- **Verdict: PASS.**

---

### Gate (d): Independent Test Run in Worktree — PASS
**Requirement:** `cargo test --workspace --locked --offline` must exit 0, then run the `h3_instrumentation` suite three more times; all runs green.

**Verification & Evidence:**
Run on Windows 11 host in `C:\projects\UDM-h3review`:

1. **Full Workspace Run (`cargo test --workspace --locked --offline`):**
   - Result: Exit code 0.
   - Core Unit Tests: 124 passed; 0 failed; 1 ignored (2.45 s).
   - Core Integration Tests:
     - `dev_tls_harness`: 2 passed; 0 failed (0.06 s)
     - `e2e_checksum`: 2 passed; 0 failed (0.12 s)
     - `end_to_end_scenarios`: 10 passed; 0 failed (0.66 s)
     - `engine_contract`: 4 passed; 0 failed (0.31 s)
     - `engine_lifecycle`: 6 passed; 0 failed (0.28 s)
     - `h3_instrumentation`: 12 passed; 0 failed (21.40 s)
     - `handoff_ipc`: 21 passed; 0 failed (4.15 s)
     - `handoff_pipe`: 1 passed; 0 failed (0.06 s)
     - `integrity_boundaries`: 9 passed; 0 failed (2.60 s)
     - `live_worker_chains`: 13 passed; 0 failed (0.37 s)
     - `no_telemetry`: 3 passed; 0 failed (0.13 s)
     - `regression_integrity`: 6 passed; 0 failed (4.26 s)
     - `representation_gates`: 18 passed; 0 failed (8.53 s)
     - `state_matrix`: 10 passed; 0 failed (2.29 s)
   - CLI / GUI tests: all passed cleanly.

2. **Standalone Run 1 (`cargo test -p usagi --test h3_instrumentation --locked --offline`):**
   - Result: `test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 21.48s`. Exit code 0.

3. **Standalone Run 2 (`cargo test -p usagi --test h3_instrumentation --locked --offline`):**
   - Result: `test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 21.26s`. Exit code 0.

4. **Standalone Run 3 (`cargo test -p usagi --test h3_instrumentation --locked --offline`):**
   - Result: `test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 21.46s`. Exit code 0.

Four consecutive runs of the `h3_instrumentation` suite executed without a single flake or error (48/48 individual test invocations passing).
- **Verdict: PASS.**

---

### Gate (e): Documentation & Cleanup Manifest — PASS
**Requirement:** The artifact is registered in `PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md` and the `dev-log.md` and `note_for_agents.md` entries describe the same change the diff shows.

**Verification & Evidence:**
- `PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md`: Verified inclusion of `- review-artifacts/garen-h3-harness-hardening-2026-11-09.md` in commit `d1c5d93`.
- `dev-log.md`: Contains the `2026-11-09 - H3 instrumentation harness hardening (garen/h3-harness-hardening)` entry noting the 30 s budget, test serialization, flake cause, and unchanged semantic deadlines.
- `note_for_agents.md`: Contains both Garen's claim entry (`c719ed0`) and ready-for-review entry (`d1c5d93`), accurately capturing the exact diff, verification results on Linux (tapir) and Windows, and trade-off analysis.
- **Verdict: PASS.**

---

## 3. Summary of Findings

| Gate | Description | Status | Evidence / Notes |
|:---|:---|:---|:---|
| **(a)** | Scope & Diff Audit | **PASS** | Diff confined to 1 test file + 4 doc/manifest files; zero production code |
| **(b)** | No Weakened Assertion | **PASS** | Cancel promptness (4s/2s), harness_pool (5s/2s), and server lifetimes intact; 12/12 tests |
| **(c)** | Serial Guard & Poison Tolerance | **PASS** | `let _serial = serial();` first in all 12 tests; poison-tolerant `unwrap_or_else` |
| **(d)** | Independent Worktree Test Run | **PASS** | Workspace test green (exit 0); 3x standalone h3_instrumentation runs all 12/12 green |
| **(e)** | Documentation & Manifest | **PASS** | Manifest registered; dev-log and note_for_agents fully consistent with git diff |

**Overall Verdict: ALL PASS (5/5 PASS, 0 FAIL, 0 NOT RUN)**

Branch `garen/h3-harness-hardening` at ready head `d1c5d93` is verified and approved. No branch merges performed by QA.
