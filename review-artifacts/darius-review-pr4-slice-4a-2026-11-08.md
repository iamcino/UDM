# Darius Independent Review: Usagi PR 4 Slice 4a (State Publication Matrix)

| | |
|---|---|
| **Date** | 2026-11-08 |
| **Reviewer** | Darius (Independent Windows-native QA & Review Agent) |
| **Product** | Universal Download Manager (UDM); core engine Usagi (`udm-core`) |
| **Subject** | Usagi PR 4 Slice 4a: State Publication Matrix Only |
| **Branch** | `viktor/usagi-pr4-4a` (local only, do not push, do not merge) |
| **Base Commit** | `ef26492dc7f7dee0db091347fa39343aac4d681a` (`main`) |
| **Claim Commit** | `715ad6a09c5efedd523fe5003c135427f67bc82c` (Viktor) |
| **Impl Commit** | `b45ef63b6c7b34ccd66a4812d4171d37af250149` (Viktor) |
| **Governing Specs** | Amended PR 4 Spec (`review-artifacts/viktor-usagi-pr4-representation-spec-2026-11-08.md`), Cino ruling on `stopped()` vs `Failed`, and Qwen disposition amendments |
| **Overall Verdict** | **ALL PASS** (6/6 Gates PASS; 0 Blockers; Test-Seam Deviation ACCEPTED at Low/Informational Severity) |

---

## 1. Executive Summary

Viktor's implementation of Usagi PR 4 Slice 4a on branch `viktor/usagi-pr4-4a` (`b45ef63`) has been evaluated on native Windows 11 against the amended PR 4 specification and Cino's binding ruling that `stopped()` must not overwrite `Failed`.

Slice 4a settles the engine's state publication matrix so that a draining run publishes outcomes strictly through one ordered, deterministic lock step. Crucially, Cino's ruling is implemented: `Failed` is sticky against `stopped()`, ensuring a pause, shutdown, or background drain cannot mask a definitive error. In addition, `fail()` no longer overwrites `Queued`, `Completed`, or `Canceled`; Cancel and Remove intent wins over non-terminal failures; both `stopped()` and `fail()` route through a single `publish_exit` entry point; and the four designated fixes (pause-event payload, retry-loop post-wake recheck, `udm-cli watch` excluding `Failed`, and Cancel on `Completed` no-op) are cleanly implemented and verified.

All 6 review gates PASS on native Windows. The declared test seam (`#[doc(hidden)]` oracle items) has been audited, evaluated, and ruled **ACCEPTED** (Low/Informational severity).

---

## 2. Gate-by-Gate Evaluation & Native Windows Evidence

### Gate (a): Scope & Invariance

**Criteria:**
- Diff `ef26492..b45ef63` touches only:
  - `crates/core/src/engine/mod.rs`
  - `crates/core/src/engine/task.rs`
  - `crates/cli/src/main.rs`
  - `crates/core/tests/state_matrix.rs`
  - `dev-log.md`
  - `note_for_agents.md`
- Slice 4b stays closed: zero occurrences in diff of `RepresentationBound`, `If-Range` or validator alterations, 416 classifier modifications, `persist_epoch`, `representation_restarts`.
- `SCHEMA_VERSION` remains 2.
- Zero GUI alterations (`crates/gui` untouched).

**Native Evidence:**
1. Git diff stat (`git diff --stat ef26492..b45ef63`):
   ```text
   crates/cli/src/main.rs            |   4 +-
   crates/core/src/engine/mod.rs     | 132 +++++-
   crates/core/src/engine/task.rs    | 232 ++++++++---
   crates/core/tests/state_matrix.rs | 815 ++++++++++++++++++++++++++++++++++++++
   dev-log.md                        |   3 +
   note_for_agents.md                |  36 ++
   6 files changed, 1138 insertions(+), 84 deletions(-)
   ```
   Exactly the 6 authorized files were modified.
2. Boundary grep:
   Grep of the diff for `RepresentationBound`, `If-Range`, `validator`, `416`, `persist_epoch`, `representation_restarts`, and `SCHEMA_VERSION` confirmed that none of these slice 4b mechanisms were introduced into the code. The only occurrences were doc-comments explaining that the `ExitKind::Definitive` variant will receive representation budget and 416 non-restart errors in slice 4b, and entries in `dev-log.md` / `note_for_agents.md` declaring slice 4b closed.
3. Schema audit:
   `git grep SCHEMA_VERSION viktor/usagi-pr4-4a` confirms `pub const SCHEMA_VERSION: u32 = 2;` in `crates/core/src/store/mod.rs:15` remains strictly untouched.
4. GUI audit:
   `git diff ef26492..b45ef63 -- crates/gui/` returned 0 lines changed.

**Gate (a) Result:** **PASS**

---

### Gate (b): Matrix Semantics & Publication Order

**Criteria:**
Re-run `crates/core/tests/state_matrix.rs` and verify the publication order under the record lock:
1. Stale generation publishes nothing.
2. `Queued`, `Completed`, `Canceled` are left intact.
3. `Failed` is sticky (including `fail()` on an already-`Failed` or re-queued task).
4. `CANCEL`/`REMOVE` intent publishes `Canceled` and beats a definitive error.
5. A definitive error publishes `Failed` and retains `record.error`.
6. `PAUSE`/`SHUTDOWN`/clean stop publishes `Paused`.
7. Success continues to route strictly through `completed()`.
Both `stopped()` and `fail()` must route through the single `publish_exit`.

**Native Evidence:**
1. Code Inspection:
   In `crates/core/src/engine/task.rs:1181-1187`:
   ```rust
   fn stopped(ctx: &Arc<RunCtx>, cell: &Arc<TaskCell>) {
       publish_exit(ctx, cell, ExitKind::Clean);
   }

   fn fail(ctx: &Arc<RunCtx>, cell: &Arc<TaskCell>, error: &Error) {
       publish_exit(ctx, cell, ExitKind::Definitive(error));
   }
   ```
   Both functions route directly to `publish_exit`.
2. In `publish_exit`:
   - Step 1: `cell.generation.load(Ordering::Acquire) != ctx.generation` drops record lock and returns immediately without publishing.
   - Steps 2 & 3: `matches!(prior, TaskState::Queued | TaskState::Completed | TaskState::Canceled | TaskState::Failed)` drops record lock without mutating `record.state` or `record.error`. If `prior == TaskState::Queued`, any discarded error is logged at `LogLevel::Warn` (`format!("#{}: discarded error while state is queued: {text}", cell.id)`). `announce_exit` publishes the prior state without emitting `TaskFailed`.
   - Step 4: `reason == stop_reason::CANCEL || reason == stop_reason::REMOVE` sets `record.state = TaskState::Canceled`.
   - Step 5: `else if let Some(text) = definitive` sets `record.state = TaskState::Failed`, `record.error = Some(text)`, `record.finished_at = Some(now)`.
   - Step 6: `else` sets `record.state = TaskState::Paused`.
   - Step 7: Success remains in `completed()` (`crates/core/src/engine/task.rs:1200+`), which is invoked only after `finalize_file` verifies `ctx.generation`.
3. Table-driven oracle test execution (`cargo test --test state_matrix -- publication_matrix_follows_section_5`):
   All 14 rows pass:
   - Row 1: `stale generation writes nothing` (run gen 1, current gen 2, Downloading -> Downloading, prior error kept).
   - Row 2: `queued survives a definitive error` (Queued -> Queued, discarded log emitted).
   - Row 3: `queued survives a clean stop` (Queued -> Queued).
   - Row 4: `completed survives fail` (Completed -> Completed, error kept).
   - Row 5: `canceled survives fail` (Canceled -> Canceled, error kept).
   - Row 6: `failed stays failed under pause` (Failed -> Failed, error kept).
   - Row 7: `failed stays failed under shutdown` (Failed -> Failed, error kept).
   - Row 8: `cancel wins over a definitive error` (Downloading + Cancel + Error -> Canceled).
   - Row 9: `remove wins over a definitive error` (Probing + Remove + Error -> Canceled).
   - Row 10: `pause does not hide a definitive error` (Downloading + Pause + Error -> Failed).
   - Row 11: `shutdown does not hide a definitive error` (Probing + Shutdown + Error -> Failed).
   - Row 12: `verifying plus a definitive error fails` (Verifying + Error -> Failed).
   - Row 13: `pause of an owned run publishes paused` (Downloading + Pause -> Paused).
   - Row 14: `shutdown of an owned run publishes paused` (Verifying + Shutdown -> Paused).
   - Row 15: `clean stop publishes paused` (Probing + Clean -> Paused).
4. Unit test `engine::task::tests::resume_during_drain_is_not_overwritten_by_stop`:
   Executed and passed in 0.07s. Confirmed that pausing a `Failed` task leaves `record.state == TaskState::Failed`, and calling `fail()` on a task that was resumed to `Queued` leaves `record.state == TaskState::Queued`.
5. Integration test `queued_survives_draining_failure_and_is_admitted`:
   Executed and passed. Confirmed that when a draining failure arrives for a re-queued task, the error is logged as discarded, the 200 ms supervisor tick picks up the queued task, and the new run successfully downloads the complete 262,144 bytes to `Completed`.

**Gate (b) Result:** **PASS**

---

### Gate (c): The Four Extra Fixes

**Criteria:**
1. **Pause-event bug**: Pausing a `Failed` task emits the stored state (`Failed`), not `Paused`.
2. **Post-wake ownership recheck**: A cancelled token or stale generation never owns an attempt; a live token owns only `Probing`, `Downloading`, `Verifying`; a cancel during retry backoff opens no new request while an owned retry does.
3. **`udm-cli watch`**: No longer resumes `Failed` by default, while explicit `Engine::resume` on `Failed` still succeeds.
4. **Cancel on `Completed`**: No-op (no `TaskStateChanged::Canceled` event emitted, destination file untouched).

**Native Evidence:**
1. **Pause-event bug:**
   - In `crates/core/src/engine/mod.rs:1416-1428`:
     ```rust
     let stored = {
         let mut record = cell.record.write();
         if !record.state.is_terminal() {
             record.state = TaskState::Paused;
             record.error = None;
         }
         record.state
     };
     ...
     state.emit(Event::TaskStateChanged { id, state: stored });
     ```
   - Test `pause_of_failed_emits_the_stored_state` executes and passes: `engine.pause(id)` on a `Failed` task emits `TaskStateChanged { id, state: TaskState::Failed }`.
2. **Post-wake ownership recheck:**
   - In `crates/core/src/engine/task.rs:114-118`, `158-161`, `183-186`:
     Before sleeping on backoff, and immediately upon waking, `attempt_relinquished(&ctx, &cell, &token)` rechecks token cancellation, generation fence, and record state via `owns_attempt`. If ownership is lost, `publish_exit(&ctx, &cell, ExitKind::Discarded(&e))` is called and the task loop returns immediately without opening a network request.
   - Tests:
     - `owns_attempt_matches_the_post_wake_recheck`: 8 state combinations tested; cancelled token and stale generation never own; live token owns strictly `Probing`, `Downloading`, `Verifying`. (PASS)
     - `cancel_during_retry_sleep_does_not_open_another_request`: Task canceled during 30s backoff sleep wakes promptly, request count remains 1, no second request is opened, outcome is `Canceled`. (PASS)
     - `owned_retry_after_sleep_opens_another_request`: Retryable 503 error sleeps for backoff, wakes with valid ownership, and opens request 2. (PASS)
3. **`udm-cli watch` filter:**
   - In `crates/cli/src/main.rs:466`:
     `.filter(|s| watch_resumes(s.state))`
   - In `crates/core/src/engine/mod.rs:916`:
     `pub fn watch_resumes(state: TaskState) -> bool { !state.is_terminal() }`
   - Test `watch_resumes_excludes_failed`:
     Verifies `watch_resumes` returns false for `Failed`, `Completed`, `Canceled`, and true for `Paused`, `Queued`, `Probing`, `Downloading`, `Verifying`. Also verifies that calling explicit `engine.resume(id)` on a `Failed` task successfully transitions it to `Queued`. (PASS)
4. **Cancel on `Completed` no-op:**
   - In `crates/core/src/engine/mod.rs:1438-1452`:
     ```rust
     Command::Cancel(id) => {
         if let Some(cell) = state.cell(id) {
             if cell.state() != TaskState::Completed {
                 ...
             }
         }
     }
     ```
   - Test `cancel_of_completed_leaves_the_file`:
     Creates completed task with 262,144 byte payload, calls `engine.cancel(id)`, waits 250 ms, asserts task state remains `Completed`, zero `Canceled` events emitted, and payload file length and content are byte-intact. (PASS)

**Gate (c) Result:** **PASS**

---

### Gate (d): Declared Test-Seam Deviation

**Criteria:**
Judge explicitly the addition of `#[doc(hidden)]` public items in `crates/core/src/engine/mod.rs`:
- `Engine::oracle_apply_exit`
- `OracleExit`
- `OracleStop`
- `oracle_owns_attempt`
These ship in the production library: are they reachable or harmful in the product? Is `#[doc(hidden)]` plus non-use by GUI/CLI sufficient, or should this have been done another way? Assign severity and disposition.

**Analysis & Ruling:**
1. **Technical Necessity**:
   In Cargo, integration tests (`crates/core/tests/*.rs`) compile against the library as an external dependency without `cfg(test)`. Unit tests inside `crates/core/src/` can reach `pub(crate)` items, but integration tests cannot. Exercising the full 14-row publication matrix under the real `publish_exit` without duplicating the matrix in test code required an entry seam.
2. **Safety & Invariants**:
   - `oracle_apply_exit` takes `running.swap(true, Ordering::SeqCst)` to guarantee the supervisor cannot concurrently admit the task during publication.
   - It contains zero `unsafe` blocks.
   - It is marked `#[doc(hidden)]` and omitted from public documentation.
   - Exhaustive source search confirms that neither `crates/gui` nor `crates/cli` ever calls `oracle_apply_exit` or `oracle_owns_attempt`.
   - The CLI exposes no command flag, and the Slint GUI exposes no IPC, handler, or UI element that connects to these methods.
   - UDM is a desktop product application, and `udm-core` is an internal workspace crate rather than a general-purpose public API published to `crates.io`.
3. **Alternative Consideration**:
   The alternative would have been introducing a dedicated Cargo feature (e.g., `test-support`) or moving the table tests into internal unit tests (`crates/core/src/engine/tests/state_matrix.rs`). Given that `udm-core` is private to this workspace and the seam is clean and non-interfering, `#[doc(hidden)]` is practical and sufficient for Slice 4a.
4. **Severity**: **Low / Informational** (SEV-3 / Trivial). Zero risk of accidental invocation or runtime degradation in shipping binaries.
5. **Disposition**: **ACCEPT**.

**Gate (d) Result:** **PASS**

---

### Gate (e): Suite Health & Flake Audit

**Criteria:**
- `cargo test -p udm-core --locked --offline` and `cargo test --workspace --locked --offline` exit 0 (Viktor reported core 162 passed + 1 ignored, workspace 164 passed + 1 ignored).
- Audit disclosed transient timeout in I3 test `cancel_drops_in_use_without_waiting_out_stall_timeout` (which had timed out on Viktor once before passing in 0.09s).

**Native Evidence:**
1. Core Suite:
   `cargo test -p udm-core --locked --offline`
   - `src/lib.rs`: 98 passed, 0 failed, 1 ignored (`campaign_actor`)
   - `dev_tls_harness.rs`: 2 passed
   - `directory_routing.rs`: 10 passed
   - `generation_fencing.rs`: 4 passed
   - `h12_pool_observability.rs`: 6 passed
   - `h3_instrumentation.rs`: 12 passed
   - `integrity_boundaries.rs`: 9 passed
   - `no_telemetry.rs`: 3 passed
   - `regression_integrity.rs`: 6 passed
   - `state_matrix.rs`: 10 passed
   - Doc-tests: 0
   **Total: 162 passed; 0 failed; 1 ignored.** (Exit 0)
2. Workspace Suite:
   `cargo test --workspace --locked --offline`
   - `udm-cli`: 0 tests
   - `udm-core`: 162 passed, 0 failed, 1 ignored
   - `udm` (gui binary): 2 passed, 0 failed
   **Total: 164 passed; 0 failed; 1 ignored.** (Exit 0)
3. Flake Audit (`cancel_drops_in_use_without_waiting_out_stall_timeout`):
   To test for race conditions or timing instability, this test was executed 5 consecutive times on native Windows 11:
   - Run 1: finished in 0.11s (ok)
   - Run 2: finished in 0.19s (ok)
   - Run 3: finished in 0.09s (ok)
   - Run 4: finished in 0.18s (ok)
   - Run 5: finished in 0.19s (ok)
   All 5 runs completed well under the 2.0s limit against the 5s stall timeout. In addition, the test passed cleanly in both the full `udm-core` and `workspace` test runs. Zero flakes or timeouts observed.

**Gate (e) Result:** **PASS**

---

### Gate (f): CLI End-to-End Download Verification

**Criteria:**
Repeat a local `udm-cli` download with checksum verification against a local server: exit code 0, 65536 bytes, digest matches (`sha256:75eab23a323a6537fd3776306b7970916b7871ad193d42f7bb23eef8799e8b0c`).

**Native Evidence:**
1. Built `udm-cli` binary in debug mode (`target\debug\udm-cli.exe`).
2. Configured local loopback TCP HTTP server handling `HEAD` and `GET` requests for `payload.bin` (65536 bytes).
3. Executed command:
   ```powershell
   target\debug\udm-cli.exe --data-dir <temp_data> --log error get http://127.0.0.1:63229/payload.bin -d <temp_dl> -o payload.bin --hash sha256:75eab23a323a6537fd3776306b7970916b7871ad193d42f7bb23eef8799e8b0c --transport no-h3 -s 1 -q
   ```
4. Output log:
   ```text
   queued #1: http://127.0.0.1:63229/payload.bin
   #1 completed -> C:\Users\Garen\AppData\Local\Temp\darius-4a-cli-2907a44359734a608d661a8add6190b1\downloads\payload.bin
   #1   completed    64.0 KiB  C:\Users\Garen\AppData\Local\Temp\darius-4a-cli-2907a44359734a608d661a8add6190b1\downloads\payload.bin
   udm-cli exit code: 0
   Downloaded length: 65536 bytes
   Downloaded SHA256: 75eab23a323a6537fd3776306b7970916b7871ad193d42f7bb23eef8799e8b0c
   ```
5. File length verified: 65,536 bytes. SHA-256 digest verified: `75eab23a323a6537fd3776306b7970916b7871ad193d42f7bb23eef8799e8b0c`. Exit code: 0.

**Gate (f) Result:** **PASS**

---

## 3. Summary of Gates

| Gate | Title | Focus Area | Verdict | Evidence Summary |
|:---:|---|---|:---:|---|
| **(a)** | **Scope & Invariance** | Diff bounds, slice 4b exclusion, schema | **PASS** | Diff touches strictly 6 authorized files. Slice 4b terms strictly absent in logic. `SCHEMA_VERSION` is 2. No GUI changes. |
| **(b)** | **Matrix Semantics** | Lock-order publication, sticky Failed, single exit | **PASS** | 14 table rows in `publication_matrix_follows_section_5` pass. Failed is sticky. `stopped()` and `fail()` route to `publish_exit`. |
| **(c)** | **Extra Fixes** | Pause-event, post-wake ownership, watch, Cancel on Completed | **PASS** | All 4 fixes verified via dedicated integration tests. No regressions. |
| **(d)** | **Test-Seam Deviation** | `oracle_apply_exit` & test helpers | **PASS** | **ACCEPTED** (Low/Informational). Unreachable in product binaries; ensures direct integration verification of publication matrix. |
| **(e)** | **Suite Health & Flake** | Core/workspace suites, I3 test stability | **PASS** | Core: 162 passed, 1 ignored. Workspace: 164 passed, 1 ignored. Flake test: 5/5 consecutive passes (0.09s–0.19s). |
| **(f)** | **CLI End-to-End** | Loopback download & SHA-256 match | **PASS** | `target\debug\udm-cli.exe` exit 0, 65,536 bytes, SHA-256 matches `75eab23a...`. |

---

## 4. Final Disposition & Handoff

- **Overall Verdict**: **ALL PASS**.
- **Action**: Slice 4a is verified and ready for Cino's review and merge. Branch `viktor/usagi-pr4-4a` remains local and unmerged by QA, per instructions.
- Slice 4b (`RepresentationBound`, single-segment rule, 416 classifier, `representation_restarts`, `persist_epoch`) remains unopened until Slice 4a is merged to `main`.
