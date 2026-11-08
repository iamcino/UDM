# Independent QA Review: Garen G5 Slice 1 (Handoff Coordinator Core)

**Reviewer:** Darius, UDM Independent QA  
**Date:** 2026-11-09  
**Branch Under Review:** `garen/g5-handoff-core` (head `feda5af`, base canonical `main` `25f0d6f`, claim `92fa763`)  
**Governing Documents:**
- Freeze: `review-artifacts/zed-ipc-handoff-freeze-2026-11-08.md` (Zed; accepted 2026-11-08)
- Design handoff: `review-artifacts/garen-g5-design-handoff-2026-11-09.md` (Garen)

---

## 1. Executive Summary & Verdict

Independent QA review of Garen's G5 slice 1 (browser-handoff coordinator core library and engine marker hook) on local branch `garen/g5-handoff-core` against base canonical `main` `25f0d6f`.

All 7 review gates were evaluated directly against the accepted freeze contract and the code under test on Windows 11. All tests were executed in an isolated workspace checkout (`--locked --offline`).

**Overall Verdict: ALL PASS (7/7 gates PASS; 0 blocking defects).**  
The branch is verified, sound, and cleared for merge under Cino's standing order.

---

## 2. Gate Verification & Evidence

### Gate (a): Frozen Invariants — PASS
**Criteria:** `SCHEMA_VERSION` is still 2; transaction IDs are opaque strings end to end (never parsed as numbers); engine task IDs stay `u64` and cross the wire boundary only as a decimal-string `task_ref`; no new redb table; no engine `TaskState` variant added.

**Evidence:**
- `crates/core/src/store/mod.rs` is untouched by the branch diff. `SCHEMA_VERSION` remains `2` (`pub const SCHEMA_VERSION: u32 = 2;` at line 38). No new redb table definitions exist in `store/mod.rs` or anywhere in the tree.
- Transaction IDs are represented as `String` end-to-end (`pub tx: String` in `HandoffRecord`, `HandoffReply`). `check_tx` verifies only that `tx` is non-empty, length $\le 128$, and free of control characters; it is never parsed as integer or numeric.
- Engine task IDs remain `u64` throughout (`TaskRecord.id`, `Engine::task_by_handoff -> Option<u64>`, `EnginePort::add_handoff_task -> Result<u64>`).
- On the wire / reply boundary, the associated engine task ID is serialized strictly as decimal-string `task_ref: Option<String>` (`rec.engine_task_id.map(|id| id.to_string())` in `crates/core/src/handoff.rs:221`).
- `crates/core/src/store/records.rs` diff adds only `pub handoff_tx: Option<String>`. The `TaskState` enum is untouched; no `HandoffPending` or new state variant was added.

**Result: PASS**

---

### Gate (b): Engine Hook Audit — PASS
**Criteria:** `TaskRecord.handoff_tx` is an additive `#[serde(default)]` field; `Engine::add` writes the marker inside the same store write that creates the task; legacy record JSON without the field deserializes with marker absent; `Engine::task_by_handoff` reads durable store, not a cache.

**Evidence:**
- In `crates/core/src/store/records.rs:355`:
  ```rust
  #[serde(default)]
  pub handoff_tx: Option<String>,
  ```
  Field is additive and defaults to `None`.
- In `crates/core/src/engine/mod.rs:1372-1380` (`Engine::add`):
  ```rust
  record.handoff_tx = request.handoff_tx.clone();
  ...
  self.store.put_task(&record)?;
  ```
  The marker is populated into `TaskRecord` prior to calling `self.store.put_task(&record)`. It is written atomically in the single durable store transaction that creates the task.
- Legacy JSON compatibility: unit test `legacy_task_record_json_has_no_marker` in `crates/core/tests/handoff_gates.rs:442` strips `"handoff_tx"` from serialized JSON and verifies that deserialization yields `back.handoff_tx == None`.
- `Engine::task_by_handoff` in `crates/core/src/engine/mod.rs:1319-1325`:
  ```rust
  pub fn task_by_handoff(&self, tx: &str) -> Option<u64> {
      let tasks = self.store.list_tasks().ok()?;
      tasks.iter().find(|t| t.record.handoff_tx.as_deref() == Some(tx)).map(|t| t.record.id)
  }
  ```
  It queries `self.store.list_tasks()`, which reads the durable redb database on disk, not the in-memory cell cache `self.state.cells`.

**Result: PASS**

---

### Gate (c): Commit Protocol & Crash-Gap Proof — PASS
**Criteria:** In `Coordinator::commit`, the commitment record is persisted before any engine call; materialization checks the marker before Adding; run `cargo test -p udm-core --locked --offline --test handoff_gates` and confirm crash-gap tests genuinely prove marker present $\Rightarrow$ 0 additional Adds, marker absent $\Rightarrow$ exactly 1 Add.

**Evidence:**
- In `crates/core/src/handoff.rs:654-665` (`Coordinator::commit`):
  ```rust
  rec.state = HandoffState::Committed;
  rec.disposition = BrowserDisposition::CancelledForHandoff;
  rec.association_pending = true;
  rec.transition_at_ms = now;
  rec.outcome = Some("commitment recorded".to_string());
  Self::persist(&mut inner)?;
  self.materialize(&mut inner, idx);
  ```
  `Self::persist(&mut inner)?` flushes and fsyncs the durable journal before `self.materialize` is invoked.
- In `materialize` (`crates/core/src/handoff.rs:511-518`):
  ```rust
  let found = self.engine.find_handoff_task(&tx).unwrap_or(None);
  let id = match found {
      Some(id) => Some(id),
      None => match intent {
          Some(intent) => self.engine.add_handoff_task(&intent, &tx).ok(),
          None => None,
      },
  };
  ```
  The marker lookup `find_handoff_task` is executed before any call to `add_handoff_task`.
- Direct execution of gate suite:
  `cargo test -p udm-core --locked --offline --test handoff_gates`
  Result: **19 passed; 0 failed; 0 ignored** in 4.16s.
- Crash-gap test audit:
  - `crash_gap_with_marker_present_heals_without_second_add`: Prepares crash state where engine has task `4242` with marker `tx-8`, but coordinator journal has `association_pending = true`. On reopen and query, association resolves to `"4242"` with `engine.add_calls() == 0`.
  - `crash_gap_without_marker_adds_exactly_once`: Prepares crash state where coordinator committed `tx-9` but crash occurred before engine Add. On reopen, query invokes Add once (`engine.add_calls() == 1`), and subsequent duplicate commit returns the same `task_ref` with `engine.add_calls() == 1`.
  Both tests genuinely prove the crash-gap invariant.

**Result: PASS**

---

### Gate (d): Operation Semantics — PASS
**Criteria:** Verify against freeze §3: prepare replay returns original deadline and never renews; changed intent conflicts even after termination; caller isolation; commit without cancellation confirmation refused with 0 Adds; commit after expiry returns `recovery_required` with 0 Adds; abort of unknown key writes tombstone blocking delayed prepare; abort after commit returns committed state and leaves engine task untouched; duplicate commit after engine task removal returns recorded association and never recreates task; query never mutates.

**Evidence:**
- Prepare replay: `rec.expires_at_ms` is preserved; `expires_at_ms` is never recalculated on existing records (`crates/core/src/handoff.rs:577-580`). Verified by `prepare_persists_and_replay_returns_original_deadline`.
- Changed intent conflict: `rec.fingerprint.as_deref() != Some(fingerprint.as_str())` returns `HandoffStatus::Conflict` without mutating record, even for terminal records (`crates/core/src/handoff.rs:573-576`). Verified by `prepare_conflicts_on_changed_intent_even_after_termination`.
- Caller isolation: `check_caller` rejects unapproved callers with error (`crates/core/src/handoff.rs:453-461`). `find` scopes lookups to `r.caller == caller && r.tx == tx` (`crates/core/src/handoff.rs:471`), returning `NotFound` to any other caller. Verified by `caller_namespace_is_isolated`.
- Commit without `browser_cancelled`: Returns `HandoffStatus::Conflict` and executes 0 engine Adds (`crates/core/src/handoff.rs:647-653`). Verified by `commit_requires_the_cancellation_confirmation`.
- Expired commit: `reconcile_expiry` transitions record to `HandoffState::Expired` and commit returns `HandoffStatus::RecoveryRequired` with 0 engine Adds (`crates/core/src/handoff.rs:629-633`). Verified by `expired_commit_is_recovery_required_and_never_adds`.
- Abort of unknown key: Creates tombstone with `HandoffState::Aborted`, `intent: None`, `fingerprint: None` (`crates/core/src/handoff.rs:695-716`). Subsequent prepare checks `rec.intent.is_none()` and returns `HandoffStatus::Conflict` (`crates/core/src/handoff.rs:569-572`). Verified by `abort_tombstone_blocks_a_delayed_prepare`.
- Abort after commit: Returns `HandoffStatus::Committed` and leaves engine task untouched (`crates/core/src/handoff.rs:721-725`). Verified by `abort_after_commit_leaves_the_task_alone`.
- Duplicate commit after task removal: Once associated (`rec.association_pending == false`), duplicate commit returns recorded `task_ref` from journal without querying or recreating task (`crates/core/src/handoff.rs:634-644`). Verified by `duplicate_commit_after_task_removal_never_recreates` (`engine.add_calls() == 1`).
- Query purity: `query` reads authoritative state and performs no task creation or mutation (`crates/core/src/handoff.rs:759-775`). Expiry reconciliation is performed before read per freeze §3.

**Result: PASS**

---

### Gate (e): Journal Durability & Tombstone Retention — PASS
**Criteria:** `FileStore` persist path is write-temp, fsync, atomic rename; round-trip test reopens real journal file including intent-less tombstone; no tombstone garbage collection anywhere in the slice.

**Evidence:**
- In `FileStore::persist` (`crates/core/src/handoff.rs:326-335`):
  1. Creates temporary file `path.tmp`
  2. Writes serialized JSON payload
  3. Calls `f.sync_all()?` to flush to durable media
  4. Calls `std::fs::rename(&tmp, &self.path)?` for atomic replacement
- Real-file round-trip: Verified by `journal_file_round_trips_records_and_tombstones` (`crates/core/tests/handoff_gates.rs:372-409`), which writes a prepared transaction and an unknown-key abort tombstone to disk, shuts down, and reloads via a fresh `Coordinator::open` against the real file, asserting that the tombstone blocks subsequent prepares.
- Code inspection across `crates/core/src/handoff.rs`: Zero removal, deletion, truncation, or GC routines exist. Records are appended or updated in place.

**Result: PASS**

---

### Gate (f): Owner Decisions NOT Taken — PASS
**Criteria:** Lease duration is an injected parameter (grep production code for any numeric default; fail if one exists); no `HandoffPending` engine state; no recovery UI; no pipe, host binary, registry, GUI or Slint code in this slice; design handoff records both open decisions as Cino decisions.

**Evidence:**
- Production lease parameter check:
  `CoordinatorConfig` (`crates/core/src/handoff.rs:407-413`):
  ```rust
  pub struct CoordinatorConfig {
      pub lease: Duration,
      pub allowed_callers: Vec<String>,
  }
  ```
  `CoordinatorConfig` has no `Default` implementation. Grep for numeric lease defaults (e.g. `60_000`, `30_000`, `DEFAULT_LEASE`) in `crates/core/src/` returned zero matches for handoff configuration.
- Grep for `HandoffPending` in production code returned 0 occurrences.
- Scope audit: Branch touches zero files under `crates/gui/`, `crates/cli/`, or native Windows registry/manifest code.
- Design handoff `review-artifacts/garen-g5-design-handoff-2026-11-09.md` §5 explicitly preserves both items as open decisions for Cino:
  - Lease duration (recommended 60s)
  - Lost-commit presentation (row vs dedicated recovery surface)

**Result: PASS**

---

### Gate (g): Suites and Scope Discipline — PASS
**Criteria:** `cargo test -p udm-core --locked --offline` and `cargo test --workspace --locked --offline` both exit 0; `no_telemetry` guard passes; commits in claimed order; diff against base touches only claimed files.

**Evidence:**
- `cargo test -p udm-core --locked --offline`: exit 0 (122 unit tests passed, 1 ignored; 19 handoff gate tests passed; all integration test suites passed).
- `cargo test --workspace --locked --offline`: exit 0 across all 3 workspace crates (`udm-core`, `udm-cli`, `udm-gui`), total 238 passed, 0 failed, 1 ignored.
- `no_telemetry` guard (`crates/core/tests/no_telemetry.rs`): 3/3 tests passed (`cargo_lock_contains_no_telemetry_crates`, `the_only_network_clients_are_the_download_stacks`, `first_party_sources_never_phone_home`).
- Commit order verification (`git log 25f0d6f..garen/g5-handoff-core --oneline`):
  1. `92fa763` note: Garen claims G5 slice 1 (handoff coordinator core)
  2. `e8a442c` docs(g5): design handoff - wire contract, pipe pairing, marker-based commit recovery
  3. `80bbcdd` feat(core): handoff_tx marker on TaskRecord/AddRequest + Engine::task_by_handoff
  4. `af322d8` feat(core): handoff coordinator - four frozen operations, durable journal, tombstones
  5. `2a0f906` test(core): handoff gates - idempotency, expiry, crash-gap recovery, caller isolation
  6. `feda5af` note: G5 slice 1 ready for Darius review
  Order strictly matches claim $\rightarrow$ design $\rightarrow$ engine hook $\rightarrow$ coordinator $\rightarrow$ tests $\rightarrow$ ready entry.
- File scope audit (`git diff --name-status 25f0d6f..garen/g5-handoff-core`):
  Touches exactly the 9 claimed files:
  - `PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md`
  - `crates/core/src/engine/mod.rs`
  - `crates/core/src/handoff.rs`
  - `crates/core/src/lib.rs`
  - `crates/core/src/store/records.rs`
  - `crates/core/tests/handoff_gates.rs`
  - `dev-log.md`
  - `note_for_agents.md`
  - `review-artifacts/garen-g5-design-handoff-2026-11-09.md`

**Result: PASS**

---

## 3. Findings & Severity

- **Finding F-01 (Low / Code Cleanliness):**  
  In `crates/core/src/handoff.rs`, types `MemoryStore`, `FileStore`, `SystemClock`, `EngineAdapter`, `CoordinatorConfig`, and `Coordinator` do not implement `Debug`. Compiling with `-W missing-debug-implementations` produces 6 compiler warnings.  
  *Impact:* Non-blocking for slice 1 core logic. Recommended action: Add `#[derive(Debug)]` or explicit `Debug` implementations during slice 2 or next hygiene pass.

---

## 4. Statement of Merge Readiness

Package G5 slice 1 on branch `garen/g5-handoff-core` (head `feda5af`, base canonical `main` `25f0d6f`) satisfies all frozen contract requirements, preserves schema and identifier invariants, demonstrates sound durable crash-gap recovery, and passes all workspace test suites cleanly on Windows 11.

**Verdict: ALL PASS.** Branch `garen/g5-handoff-core` is cleared for merge into `main` by Garen under Cino's standing order.
