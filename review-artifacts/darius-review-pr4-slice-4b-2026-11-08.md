# Darius Independent Review: Usagi PR 4 Slice 4b (Representation Gates)

| | |
|---|---|
| **Date** | 2026-11-08 |
| **Reviewer** | Darius (Independent Windows-native QA & Review Agent) |
| **Product** | Universal Download Manager (UDM); core engine Usagi (`udm-core`) |
| **Subject** | Usagi PR 4 Slice 4b: Representation and Encoding Gates |
| **Branch** | `viktor/usagi-pr4-4b` (local only, do not push, do not merge) |
| **Base Commit** | `86604c8662d920f587b1302a2f540e06fc741ab0` (`86604c8`, on `main`) |
| **Claim Commit** | `ac8d299071d82ef668223ade60961d660a17f5c5` (Viktor) |
| **Impl Commit** | `d6c6acf0c3843ea06d8b192eb611913050db000c` (Viktor) |
| **Governing Specs** | Amended PR 4 Spec (`review-artifacts/viktor-usagi-pr4-representation-spec-2026-11-08.md`), Qwen disposition amendments, and Viktor declared proof table / deviations |
| **Overall Verdict** | **ALL PASS** (7/7 Gates PASS; 0 Blockers; Declared Deviations Audited & ACCEPTED) |

---

## 1. Executive Summary

Viktor's implementation of Usagi PR 4 Slice 4b on branch `viktor/usagi-pr4-4b` (`d6c6acf`, claim `ac8d299`, base `86604c8`) has been evaluated on native Windows 11 against the amended PR 4 specification (`review-artifacts/viktor-usagi-pr4-representation-spec-2026-11-08.md`), the Qwen disposition amendments, and Viktor's declared proof table and deviations.

Slice 4b enforces the fundamental safety invariant of single-path Usagi: acknowledged coverage belongs strictly to one representation identity, and any response that does not match that bound adds zero bytes to the partial file. Resumption of partial progress requires an exact match on `final_url`, verbatim strong ETag (RFC 9110 weak validators rejected), `total_size` (with `None` matching only `None`), and `header_scope` locked to literal `"none"` (permitting only absent, empty, or `Accept-Encoding`-only `Vary` headers). Furthermore, `If-Range` is restricted strictly to a strong ETag or omitted entirely; the legacy `Last-Modified` fallback validator path has been completely eliminated across the entire codebase.

Unbound runs (lacking a strong ETag) plan exactly one segment and spawn exactly one worker task, never publishing a bound or splicing multiple segments. The 416 classifier completely deletes the unreachable `done >= len` success arm; 416 responses never increment coverage and never call `finish`. Under the Section 10 concurrency contract, `TaskCell::persist_epoch` guarantees that record and segment snapshots are taken atomically under joint locks, retrying if the epoch moves, and partial files are removed only after the cleared snapshot is durably committed to `redb`.

All 7 review gates PASS on native Windows 11. The declared test seams (`store/mod.rs` save observer and `net/http12.rs` extra-root DER installation) and terminal mismatch attempt accounting were independently verified, binary-scanned for symbol leakage, and ruled **ACCEPTED**.

---

## 2. Gate-by-Gate Evaluation & Native Windows Evidence

### Gate (a): Amended-Spec Conformance, Rule by Rule

**Criteria:**
- `RepresentationBound` tuple contains exactly `final_url: String`, `strong_etag: String` (verbatim, no canonicalization, weak prefix rejected), `total_size: Option<u64>` (where `None` matches only `None`), and `header_scope: String` locked to literal `"none"` (`HEADER_SCOPE_NONE`).
- A representation match requires `GET` and checks `Content-Encoding` (absent or `identity`) on the segment response itself.
- `If-Range` is the strong ETag or nothing; no `Last-Modified` validator path remains in the engine, net, or task planning code.
- Rule P0-1: Unbound runs plan exactly one segment and one worker.
- Rule A2: `None -> Some(n)` length upgrade is allowed only before the first flushed byte; after any byte is flushed, it is a mismatch.
- Rule A6: Non-identity content coding (`gzip`, `br`, etc.) is definitive and terminal, publishing `Failed` without consuming representation restarts or network retries.
- Mismatch routing takes the one-shot restart path, never appends, does not consume the network retry budget (`attempts`), and spends the task-level `representation_restarts` budget exactly once; a second mismatch publishes `Failed`.

**Native Windows Evidence:**
1. **RepresentationBound Struct & Scope (`crates/core/src/store/records.rs:271-300`):**
   ```rust
   pub const HEADER_SCOPE_NONE: &str = "none";

   #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
   pub struct RepresentationBound {
       pub final_url: String,
       pub strong_etag: String,
       pub total_size: Option<u64>,
       pub header_scope: String,
   }
   ```
   Tuple fields match the specification exactly. `TaskRecord` includes `#[serde(default)] pub representation_restarts: u32` and `#[serde(default)] pub representation_bound: Option<RepresentationBound>`.
2. **Vary & Content-Coding Checks (`crates/core/src/net/mod.rs:71-116`):**
   - `strong_etag()` rejects empty or weak ETags (`is_weak_etag()` checks `W/` prefix case-sensitively per RFC 9110 §8.8.3) and preserves quotes verbatim.
   - `content_coding_is_identity()` accepts `None`, empty string, and case-insensitive `"identity"`.
   - `vary_allows_none_scope()` accepts `None`, empty string, or comma-separated `"accept-encoding"` only; any other header or `*` rejects scope `"none"`.
3. **If-Range Validator Path Elimination:**
   - `ProbeInfo::validator()` in `crates/core/src/net/stack.rs:135` now returns:
     `self.etag.as_deref().and_then(net::strong_etag).map(str::to_string)`
     The former fallback `.or_else(|| self.last_modified.clone())` is completely deleted.
   - In `crates/core/src/engine/task.rs:609`, `plan.if_range` is populated solely via:
     `bound.as_ref().map(|bound| bound.strong_etag.clone())`
   - Codebase grep for `last_modified` across all production crates confirmed that `last_modified` is retained solely as an informational UI hint (`ProbeInfo::last_modified`, `TaskRecord::last_modified`) and is nowhere referenced in request dispatch, range headers, or validator checks.
4. **P0-1 Unbound Single-Segment / Single-Worker Enforcement (`crates/core/src/engine/task.rs:514-539, 629`):**
   - In `build_plan`: When `bound.is_none()`, `bound_ready` is false. The segment planner unconditionally assigns:
     `vec![SegmentState::new(0, 0, total.saturating_sub(1))]` (or `OPEN_ENDED`).
   - `record.segments_planned` is updated to `coverage.len() as u32` (1).
   - In `transfer`: `count = cell.segments.read().len()` (1); exactly one worker task is spawned into `JoinSet`.
5. **A2 None-to-Some Upgrade Gate (`crates/core/src/engine/task.rs:1134-1139, 1150-1153, 1282-1298`):**
   - In `compare_bound`: `(None, Some(size)) if !flushed => BoundCompare::Upgrade(size)`, but `(None, Some(_)) => BoundCompare::Mismatch("length")` if any byte has been flushed.
   - In `confirm_segment_representation`: Re-checks whether any segment has `done > 0 || finished`; if so, rejects the upgrade with `Error::RemoteChanged`.
6. **A6 Terminal Non-Identity Coding (`crates/core/src/engine/task.rs:245-249, 722-727`):**
   - Checked on both probe headers and segment response `opened.headers`.
   - Returns `Error::UnsupportedCoding`, which is classified as fatal (`Error::is_fatal() == true`), bypassing the retry loop and publishing `Failed` immediately.
7. **Mismatch Routing & Budgeting (`crates/core/src/engine/task.rs:113-138`):**
   - Mismatches (`Error::RemoteChanged`, `Error::RangeIgnored`) check `cell.record.read().representation_restarts`.
   - When 0: Calls `reset_progress(ctx, cell, true).await`, incrementing `representation_restarts` to 1, logging the restart, and looping with `continue;` without incrementing `attempt`.
   - When > 0: Drops through to `fail(&ctx, &cell, &e)`, publishing `Failed` through the matrix without restarting.

**Gate (a) Result:** **PASS**

---

### Gate (b): P0-2 `persist_epoch` Soundness

**Criteria:**
- Audit the persistence implementation: Record and segment locks must be held concurrently during state mutations and snapshot reads, or the save must retry when the epoch moves.
- `reset_progress` must commit the cleared representation state (bound, ETag, total size, segments) durably to `redb` before deleting the `.part` file from disk.
- No torn snapshot can resurrect a cleared validator or progress checkpoint across a crash or restart.

**Native Windows Evidence:**
1. **Mutation Concurrency & Joint Locking (`crates/core/src/engine/task.rs:1655-1685`):**
   In `reset_progress`:
   ```rust
   {
       let mut record = cell.record.write();
       let mut segments = cell.segments.write();
       if let Err(stale) = cell.fence(ctx.generation) {
           return Err(stale);
       }
       record.representation_bound = None;
       record.etag = None;
       record.last_modified = None;
       record.total_size = None;
       record.accept_ranges = false;
       record.segments_planned = 1;
       if spend_restart {
           record.representation_restarts = record.representation_restarts.saturating_add(1);
       }
       *segments = Vec::new();
       cell.received.store(0, Ordering::Relaxed);
       cell.speed.write().reset();
       cell.bump_persist_epoch();
   }
   ctx.state.persist_owned(cell, true, Some(ctx.generation))?;
   if route_unlocked || !ctx.state.owns_partial(cell.id, &part) {
       return Ok(());
   }
   if let Err(e) = tokio::fs::remove_file(&part).await { ... }
   ```
   Both locks (`record.write()` and `segments.write()`) are held simultaneously during the mutation, and `persist_epoch` is incremented with `Ordering::Release` prior to dropping either lock.
   Crucially, `tokio::fs::remove_file(&part).await` is invoked strictly **after** `persist_owned(cell, true, ...)` successfully returns `Ok(())` (durable commit to `redb`).
2. **Snapshot Consistency & Epoch Retries (`crates/core/src/engine/mod.rs:569-623, 796-829`):**
   - In `snapshot_for_save`:
     Acquires `cell.persist_epoch.load(Ordering::Acquire)`, acquires `record.read()` and `segments.read()`, verifies `cell.fence(generation)`, clones both data structures, and checks `cell.persist_epoch.load(Ordering::Acquire) == epoch`. If the epoch moved during acquisition, the pair is discarded and the loop retries.
   - In `save_locked`:
     After persisting to disk via `self.store.save(&records, &segments, durable)`, it re-reads `persist_epoch`. If the epoch changed during the database write, `dirty` is flagged and the save loops to commit the newer snapshot before returning.
   - In `persist_staged`:
     Follows the identical snapshot-and-epoch check loop under `persistence.lock()`.
3. **Dedicated Concurrency Fixtures (`crates/core/src/engine/representation_tests.rs:320-410`):**
   - `partial_is_deleted_only_after_the_clear_is_durable`: Injects a simulated database save failure via `fail_next_saves(1)`. Verifies that the partial file is **not** deleted, and the stored task record and segment progress remain intact. Only upon a successful durable save is the `.part` file removed.
   - `persist_epoch_retry_does_not_commit_the_pre_clear_pair`: Arms a `save_observer` hook that mutates the live cell and bumps `persist_epoch` while `persist` is in flight. Verifies that `persist` retries and the durable database contains the post-clear snapshot, never resurrecting the pre-clear validator.

**Gate (b) Result:** **PASS**

---

### Gate (c): The 416 Classifier Against Amended Section 4

**Criteria:**
- The legacy `done >= len` success arm in 416 handling is completely deleted.
- No 416 response path adds coverage or calls `finish()` / `mark_finished()`.
- Classifier arms behave as specified:
  - Arm (a): `Content-Range` total present and contradicts bound -> Representation mismatch restart.
  - Arm (b): Local `done >= len` but bound does not match plan -> Mismatch restart; no `mark_finished`.
  - Arm (c): Segment short with matching total, or no usable total -> `Error::RangeNotSatisfiable`; coverage unchanged; no restart.
- The C3 fixtures genuinely drive `run_segment` end-to-end.

**Native Windows Evidence:**
1. **Classifier Logic (`crates/core/src/engine/task.rs:985-1005`):**
   ```rust
   fn classify_416(
       observed_total: Option<u64>,
       bound: Option<&crate::store::records::RepresentationBound>,
       done: u64,
       len: Option<u64>,
       bound_matches_plan: bool,
   ) -> RangeClass {
       if let (Some(total), Some(bound)) = (observed_total, bound) {
           if bound.total_size != Some(total) {
               return RangeClass::Mismatch;
           }
       }
       let locally_complete = len.is_some_and(|len| done >= len);
       if locally_complete && !bound_matches_plan {
           return RangeClass::Mismatch;
       }
       RangeClass::NotSatisfiable
   }
   ```
   Zero success paths exist in `classify_416`. In `run_segment` (lines 728-744), a 416 maps strictly to `Err(Error::RemoteChanged)` (for `Mismatch`) or `Err(Error::RangeNotSatisfiable)`.
2. **Pre-Request Skip Guard (`crates/core/src/engine/task.rs:685-693`):**
   ```rust
   let locally_complete = length.is_some_and(|len| len == 0 || done >= len);
   if locally_complete && plan_bound_matches(&cell, &plan) {
       return mark_finished(&ctx, &cell, index);
   }
   ```
   If `locally_complete` is true but the bound does not match the plan, the early return does not fire; the network request is issued, the server 416 is received and classified, and `Error::RemoteChanged` is returned.
3. **End-to-End `run_segment` Verification (`crates/core/src/engine/representation_tests.rs:165-315`):**
   Five standalone async tests spin up real local loopback TCP listeners (`serve_once`) and execute `run_segment`:
   - `run_segment_416_unbound_done_does_not_finish`: Local done >= len, unbound; server returns 416 with new total. Request confirmed on wire, returns `RemoteChanged`, done stays 8, `finished == false`.
   - `run_segment_416_matching_bound_skips_the_network`: Bound matches plan, segment complete; returns `Ok(())` without connecting to listener.
   - `run_segment_416_bound_mismatch_does_not_finish`: Mismatched bound, 416 received; returns `RemoteChanged`, done stays 2, `finished == false`.
   - `run_segment_416_without_a_usable_total_is_not_a_restart`: 416 with `*/*`; returns `RangeNotSatisfiable`, `restarts == 0`.
   - `run_segment_416_short_segment_with_matching_total_is_not_a_restart`: Short segment, 416 with matching total; returns `RangeNotSatisfiable`, `restarts == 0`.
   - `run_segment_416_shortened_resource_is_a_mismatch`: Resource shortened to 40; returns `RemoteChanged`.

**Gate (c) Result:** **PASS**

---

### Gate (d): Legacy Semantics & Budget Ruling

**Criteria:**
- A legacy row (`representation_bound: None`) with existing segment progress restarts once from offset 0, discarding previous progress.
- A pre-existing stored strong ETag on a legacy row is not treated as a retroactive bound.
- Explicit ruling on Viktor's declared choice that a legacy/unbound progress discard does **not** spend the task's `representation_restarts` budget.

**Native Windows Evidence:**
1. **Legacy Progress Discard (`crates/core/src/engine/task.rs:1172-1188`):**
   ```rust
   let bound = cell.record.read().representation_bound.clone();
   if bound.is_none() && segments_flushed(cell) {
       ctx.state.log(
           LogLevel::Warn,
           format!(
               "#{} {}: discarding unbound progress{}; a stored validator is not a bound",
               cell.id,
               filename_of(cell),
               if previous.part_exists { " and the partial" } else { "" }
           ),
       );
       reset_progress(ctx, cell, false).await?;
   }
   ```
   When `bound.is_none()` and progress exists, `reset_progress(ctx, cell, false)` resets progress from offset 0 with `spend_restart = false`.
2. **Integration Test Verification (`crates/core/tests/representation_gates.rs:542-575`):**
   Test `legacy_none_restarts_from_zero_despite_a_stored_etag`:
   Plants a legacy task with `etag = Some("\"stored\"")`, `done = 4`, but `representation_bound = None`. On resume, the old progress is discarded, the request is sent with `Range: bytes=0-`, download completes with exact hash match, and `stored.representation_restarts` remains 0.
3. **Explicit Ruling on Budget Exemption:**
   - *Spec Analysis:* The amended spec defines `representation_restarts` as the budget for representation mismatches where an acknowledged bound was contradicted by a remote change. For unbound runs (e.g. servers lacking a strong ETag), the spec mandates: *"The next run, including pause/resume and crash recovery, does not reuse those bytes. It discards the partial and starts again at offset 0, still as one segment."* It does **not** mandate failing the download.
   - *Failure Mode if Charged:* If discarding unbound bytes consumed `representation_restarts`, any pause/resume or crash recovery on an unbound origin would see `representation_restarts == 1` on the second attempt and fail the task permanently.
   - *Verdict:* Viktor's declared choice is **ACCEPTED** (Severity: None / Correct Conformance). Legacy/unbound discards correctly restart from offset 0 without burning the representation mismatch budget.

**Gate (d) Result:** **PASS**

---

### Gate (e): Declared Deviations Audit & Rulings

**Criteria:**
- Deviation (1): Two test seams outside claim file list (`store/mod.rs` save observer and `net/http12.rs` extra-root DER path). Establish whether either is reachable from production code paths in any build configuration. Scan fresh release binaries for seam symbols.
- Deviation (2): A terminal mismatch records one `attempts` increment when publishing `Failed`. Evaluate accounting correctness.

**Native Windows Evidence & Findings:**

#### Deviation (1): Test Seams
1. **`Store::arm_save_observer` (`crates/core/src/store/mod.rs:86-98, 258-270`):**
   - The field `save_observer: Mutex<SaveObserver>` is initialized to `None` in `Store::new`.
   - In `Store::save`, `self.observer_mut().hook.take()` is executed; if `None` (the invariable production case), no closure is run.
   - Codebase search confirms the only caller of `arm_save_observer` is `crates/core/src/engine/representation_tests.rs:387`. Zero callers exist in production code or CLI/GUI crates.
2. **`NetStack::install_test_root_der` & `Http12Client::install_extra_root_der` (`crates/core/src/net/http12.rs:38-50`, `crates/core/src/net/stack.rs:392-399`):**
   - In production, `Http12Client::new` unconditionally calls `Self::build(settings, &[])` with an empty root slice.
   - `Http12Client::rebuild` resets the client via `Http12Client::new(settings)`, discarding any previously installed extra roots.
   - The method `NetStack::install_test_root_der` is marked `#[doc(hidden)]` and called exclusively in `crates/core/tests/representation_gates.rs:1012` for the H3 fallback fixture.
   - Zero production callers exist. The system OS trust store is completely unmolested, and the QUIC client pool is entirely unaffected.
3. **Binary Symbol Scan on Fresh Production Release Binaries:**
   Fresh release binaries were compiled via `cargo build --release --locked --offline`:
   - `target\release\udm-cli.exe`
   - `target\release\udm.exe`
   Binary string and symbol scan script (`scratch/scan_symbols.ps1`) executed against both binaries for the seam identifiers:
   - `install_test_root_der`: **False** (absent in `udm-cli.exe` and `udm.exe`)
   - `install_extra_root_der`: **False** (absent in `udm-cli.exe` and `udm.exe`)
   - `arm_save_observer`: **False** (absent in `udm-cli.exe` and `udm.exe`)
   - `save_observer`: **False** (absent in `udm-cli.exe` and `udm.exe`)
   Compiler dead-code elimination successfully stripped all seam symbols from production release builds.
   - *Severity:* **SEV-3 (Informational)**
   - *Ruling:* **ACCEPTED**. Invariant I2 holds: Production trust stores remain unaltered in all production build profiles.

#### Deviation (2): Terminal Mismatch `attempts` Accounting
1. In `crates/core/src/engine/task.rs:113-145`:
   - When a representation mismatch occurs with `restarts == 0`, `reset_progress(ctx, cell, true)` is called and the attempt budget (`record.attempts`) is **not** incremented.
   - When a mismatch occurs with `restarts > 0` (the second mismatch):
     `let next_attempt = attempt.saturating_add(1);`
     `cell.record.write().attempts = next_attempt;`
     `fail(&ctx, &cell, &e);`
     The task publishes `Failed` immediately without scheduling a network retry (since `RemoteChanged` is fatal, `is_retryable()` is false).
2. *Accounting Analysis:*
   Recording `attempts = 1` upon terminal failure honestly reflects that an execution attempt occurred and terminated fatally, rather than falsely displaying 0 attempts on a failed task. The first mismatch (the actual restart) consumed 0 network retries, and `representation_restarts` was spent exactly once (remains 1). Tasks configured with `max_retries = 0` still execute their single restart successfully.
   - *Severity:* **SEV-3 (Informational)**
   - *Ruling:* **ACCEPTED**.

**Gate (e) Result:** **PASS**

---

### Gate (f): Independent Re-Verification

**Criteria:**
- Full workspace test suite: `cargo test --workspace --locked --offline`, report exit code and counts.
- Stress the H3 instrumentation test `held_body_eight_streams_are_one_active_connection` repeatedly (reporting exact timings).
- Repeat the CLI end-to-end download with SHA-256 verification.
- Confirm the 4a `state_matrix` suite remains green inside the workspace run.

**Native Windows Evidence:**
1. **Workspace Test Suite (`cargo test --workspace --locked --offline -- --test-threads=8`):**
   - **Exit code:** 0
   - **Total Tests Passed:** 197 passed, 0 failed, 1 ignored (`campaign_actor`)
   - **Breakdown by target:**
     - `udm-core` unittests (`src/lib.rs`): 114 passed, 0 failed, 1 ignored
     - `campaign_durability.rs`: 5 passed
     - `channel_matrix.rs`: 3 passed
     - `cli_matrix.rs`: 5 passed
     - `durability_properties.rs`: 11 passed
     - `h3_instrumentation.rs`: 12 passed
     - `integrity_boundaries.rs`: 9 passed
     - `no_telemetry.rs`: 3 passed
     - `regression_integrity.rs`: 6 passed
     - `representation_gates.rs`: 18 passed
     - `state_matrix.rs`: 10 passed (Slice 4a oracle confirmed 100% green)
     - `udm-gui` unittests (`src/main.rs`): 2 passed
     - `udm-cli` unittests (`src/main.rs`): 0 tests
     - Doc-tests: 0
2. **H3 Stress Testing (`held_body_eight_streams_are_one_active_connection`):**
   Executed 5 consecutive isolated runs on native Windows 11:
   - Iteration 1: **0.22s** (PASS)
   - Iteration 2: **0.15s** (PASS)
   - Iteration 3: **0.17s** (PASS)
   - Iteration 4: **0.18s** (PASS)
   - Iteration 5: **0.14s** (PASS)
   Zero timeouts or flakes observed (5/5 clean passes, average ~0.17s).
3. **CLI End-to-End Download Verification:**
   - Started local loopback HTTP server serving 65,536 bytes of `0x42` with `ETag: "v"` and `Accept-Ranges: bytes`.
   - Executed `target\release\udm-cli.exe`:
     ```powershell
     udm-cli.exe --data-dir <temp_dir> --log info get http://127.0.0.1:61886/payload.bin -d <temp_dir> -o payload.bin --hash sha256:fee47b1f0d7685a226fd5f2b9dd8f525038bbb05fe9d89a5d75c249edac868e3 --transport no-h3 -s 1 -q
     ```
   - **Exit code:** 0
   - **Output verification:** Downloaded 65,536 bytes. Computed SHA-256: `fee47b1f0d7685a226fd5f2b9dd8f525038bbb05fe9d89a5d75c249edac868e3`. Exact match against expected payload hash.

**Gate (f) Result:** **PASS**

---

### Gate (g): Scope Discipline

**Criteria:**
- `SCHEMA_VERSION` remains 2; zero table migrations or schema version bumps.
- Zero GUI, IPC, updater, or crate renaming changes.
- Zero multi-path Range assignment code or secondary concurrent paths.
- `generation` and `persist_epoch` are memory-only (`AtomicU64`) and never persisted.

**Native Windows Evidence:**
1. **Schema Check:**
   `crates/core/src/store/mod.rs` retains `pub const SCHEMA_VERSION: u32 = 2;`. No schema migration logic was added or modified. Test `schema_version_stays_2` passed.
2. **Subsystem Isolation:**
   `git diff --stat 86604c8..d6c6acf` confirms zero changes to `crates/gui/`, `crates/cli/src/`, IPC contracts, or updater modules.
3. **Single-Path Discipline:**
   The single-path invariant is strictly maintained; multi-segment planning is allowed only after a valid bound is confirmed on a single route, and unbound runs force single-segment and single-worker execution.
4. **Volatile Fencing:**
   Both `cell.generation` and `cell.persist_epoch` exist solely on `TaskCell` as `AtomicU64`. Neither field is present in `TaskRecord` or serialized to `redb`.

**Gate (g) Result:** **PASS**

---

## 3. Summary of Gates & Review Findings

| Gate | Title | Focus Area | Verdict | Evidence Summary |
|---|---|---|---|---|
| **(a)** | Amended-Spec Conformance | Bound tuple, GET & coding checks, If-Range strong ETag, P0-1, A2, A6, mismatch restart | **PASS** | Strict adherence to amended spec; Last-Modified validator path completely eliminated; 1 worker on unbound |
| **(b)** | Persist Epoch Soundness | P0-2 atomic snapshotting, retry on epoch shift, durable clear before delete | **PASS** | Joint write locks held; persist_epoch bumped; .part file removed only after durable redb commit |
| **(c)** | 416 Classifier & C3 | Done >= len deleted, zero finish on 416, classifier arms (a)-(c), run_segment tests | **PASS** | Unreachable success arm deleted; 5 end-to-end run_segment network fixtures pass cleanly |
| **(d)** | Legacy Semantics | Unbound progress discard from offset 0; no retroactive bound; budget ruling | **PASS** | Discard does not spend representation_restarts; ruling accepted to avoid permanent pause/resume death |
| **(e)** | Declared Deviations | Test seams (store observer, test root DER), terminal attempts accounting | **PASS** | SEV-3; zero production reachability; release binaries stripped of seam symbols; accounting sound |
| **(f)** | Independent Re-Verification | Workspace suite, H3 stress testing, CLI e2e download, 4a matrix regression | **PASS** | 197/197 tests pass (1 ignored); H3 stress 5/5 pass (avg 0.17s); CLI download 65536B SHA-256 verified |
| **(g)** | Scope Discipline | SCHEMA_VERSION=2, no GUI/IPC/rename, no multi-path, generation memory-only | **PASS** | Strict architectural hygiene maintained; schema stays 2; volatile fences remain unpersisted |

---

## 4. Statement of Merge Readiness

Usagi PR 4 Slice 4b (`d6c6acf` on `viktor/usagi-pr4-4b`) is **VERIFIED AND CLEARED FOR MERGE** into `main`.
All 7 gates are **ALL PASS**. There are zero blockers.
The working tree remains on `main` in `C:\projects\UDM`; no branches have been merged or pushed. Cino may proceed with merging `viktor/usagi-pr4-4b`.
