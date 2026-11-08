# Darius Independent Review: Usagi PR 5 Slice 5a (Fault-Injection Chains, Process-Kill Half)

| | |
|---|---|
| **Date** | 2026-11-08 |
| **Reviewer** | Darius (Independent Windows-native QA & Review Agent) |
| **Product** | Universal Download Manager (UDM); core engine Usagi (`udm-core`) |
| **Subject** | Usagi PR 5 Slice 5a: Cross-Component Fault Chains (Process-Kill Half) |
| **Branch** | `viktor/usagi-pr5-5a` (local only, do not push, do not merge) |
| **Base Commit** | `463a0b14499836d6c15db90554847df723dbc51a` (`463a0b1`, on `main`) |
| **Claim Commit** | `752ae320f1332737bc7c471e06decd140a8e6437` (Viktor) |
| **Impl Commit** | `38ae892c155d2b99547be4143959b8209484423e` (Viktor) |
| **Governing Texts** | Zed Engine Safety Implementation Spec (`review-artifacts/zed-engine-safety-implementation-spec-2026-11-07.md` §PR 5 and §Fault harness), PR 1-4 Specs as merged, Viktor claim and ready notes in `note_for_agents.md` |
| **Overall Verdict** | **ALL PASS** (6/6 Gates PASS; 0 Blockers; Explicit Rulings Recorded; Cleared for Merge) |

---

## 1. Executive Summary

Viktor's implementation of Usagi PR 5 Slice 5a on local branch `viktor/usagi-pr5-5a` (`38ae892`, claim `752ae32`, base `main` `463a0b1`) has been independently audited and re-verified on native Windows 11 against the governing specifications.

Slice 5a composes the safety mechanisms merged across Usagi PRs 1–4 (durable progress checkpoints from PR 1, idempotent finalize journaling and atomic namespace replacement from PR 2, generation fencing from PR 3, and representation bounds from PR 4) under simulated abrupt process death (`std::process::exit(86)`). The trial runner executes child processes that terminate immediately upon reaching designated cut points without calling destructors or background flushes. The parent process re-evaluates the resulting state via full `EngineBuilder::build()` startup—which executes finalize journal recovery, interrupted-to-paused transitions, and durability checkpoint validation in production sequence—and verifies all terminal invariants.

All six review gates **PASS** on native Windows 11:
1. **Chain Validity:** All 7 fault-injection chains genuinely compose the claimed mechanisms, simulate uncoordinated process termination via `process::exit(86)`, reopen via `EngineBuilder`, and assert end states matching the PR 1–4 invariants. The harness helper `reopen_twice` strictly enforces that a second cold engine open produces an identical state and serialized record/segment representation to the first.
2. **In-Place Identity Ruling:** Analysis of `crates/core/src/finalize.rs` confirms that target destination tracking under `ConflictPolicy::Overwrite` uses `FileIdentity` (volume serial number and file index). In-place truncation or byte modification that preserves the filesystem index does not alter `FileIdentity`; under `ConflictPolicy::Overwrite`, recovery overwrites this destination with the verified `.part` file rather than adopting foreign bytes. Adoption is not prevented by a content fingerprint of the pre-existing target, which is designed behavior and an acknowledged filesystem limitation (ruled **ACCEPTED**, SEV-3 Informational).
3. **Chain 4 Semantics:** When a representation mismatch (such as a modified strong ETag) is detected at crash recovery during `Phase::Prepared`, the task publishes `Failed` and retains both files without incrementing `representation_restarts` or re-initiating network transfer. This fail-rather-than-restart behavior conforms strictly to the amended PR 4 specification and Zed's safe finalize contract (ruled **ACCEPTED**, SEV-3 Informational).
4. **Purity of Package:** Zero production functions or types were changed. All changes in `crates/core/src/engine/mod.rs` reside strictly within `#[cfg(test)] mod tests`. `SCHEMA_VERSION` remains locked at 2. The campaign hash knob is honestly scoped to the pre-finalize actor filter.
5. **Independent Re-Verification:** The full workspace test suite passed with exit code 0 (205 passed, 0 failed, 1 ignored); the `udm-core` suite passed with exit code 0 (203 passed, 0 failed, 1 ignored). Five consecutive runs of the 7 chain tests demonstrated 100% determinism (5/5 clean passes, ~4.05s per run). An end-to-end download of 65,536 bytes with `udm-cli` over a loopback server was verified with exact SHA-256 match `fee47b1f0d7685a226fd5f2b9dd8f525038bbb05fe9d89a5d75c249edac868e3`.
6. **Slicing Judgment:** The division between slice 5a (process-kill composer over merged PR 1–4 mechanisms) and slice 5b (live-worker network/I/O faults) is sound. Viktor's assertion that outstanding-permit chains require an explicit permit registry—which PR 3 intentionally deferred and which must not be added in a verification-only package—is correct.

---

## 2. Gate-by-Gate Evaluation & Native Windows Evidence

### Gate (a): Chain Validity & Mechanism Composition

**Criteria:**
- Each of the 7 chains genuinely composes the mechanisms it claims: durable checkpoints (PR 1), finalize journal (PR 2), generation fence (PR 3), and representation bound (PR 4).
- The child process terminates via real process exit (`process::exit(86)`), bypassing user-space destructors and flush-on-drop handlers.
- The parent process opens the trial root through `EngineBuilder::build()`, executing the full startup pipeline (`recover_finalizations()`, `recover_interrupted()`, and `durability::recover()`).
- The asserted end states match the invariant promises of the PR 1–4 specs.
- A second engine open matching the first must be explicitly checked.

**Evaluation & Evidence:**
The 7 chains implemented in `crates/core/src/finalize_campaign_tests.rs` and `crates/core/src/engine/mod.rs` were audited line-by-line:

1. **`chain_verified_volatile_kill_does_not_resurrect`:**
   - *Mechanisms:* Volatile mutation vs durability (PR 1) and representation (PR 4).
   - *Execution:* Child task sets `computed_hash`, `etag`, and `representation_bound` in memory on `TaskRecord`, appends byte `0xAB` to the `.part` file without calling `prepare()` or syncing to `redb`, and terminates via `std::process::exit(86)`.
   - *Parent Reopen:* Parent discovers no checkpoint in `state.redb`. The task transitions to `Paused` with error `"interrupted by a previous session"`, coverage resets to 0, `computed_hash` and `representation_bound` remain `None`, and the pre-existing target file remains intact.
   - *Spec Compliance:* PR 1 requirement (uncommitted/unsynced progress is never resurrected) and PR 4 requirement (unpersisted bound is dropped) fully satisfied.

2. **`chain_checkpointed_unchecked_waits_for_the_hash_policy`:**
   - *Mechanisms:* Durable progress checkpoint (PR 1), representation bound (PR 4), finalize journal policy gate (PR 2).
   - *Execution:* Child installs a valid durable checkpoint (`finished = false`, coverage `m.bytes`, `strong_etag = "\"campaign-v1\""`), commits to `redb`, and exits 86.
   - *Parent Reopen:* Reopening discovers coverage preserved at `m.bytes`, state `Paused`, checkpoint intact, bound intact, and `computed_hash = None`.
   - *Policy Gating:* Subsequent execution with `UDM_CAMPAIGN_HASH=Wrong` computes digest, detects mismatch, emits `FinalizeRejected`, and returns without calling `complete()`. Reopen confirms state remains `Paused` and the destination file is untouched. Execution with `UDM_CAMPAIGN_HASH=Blake3` computes matching digest, calls `complete()`, and reopens to `Completed` with `pending_finalize = Some(false)`.
   - *Spec Compliance:* Checkpointed progress is durable; finalize policy gate prohibits premature adoption or rename without verification.

3. **`chain_prepare_crash_adopts_once_per_phase`:**
   - *Mechanisms:* Finalize transaction journaling across all 5 discrete execution phases: `Prepared`, `Renamed`, `MetadataSynced`, `BeforeCompletion`, `CompletionRecorded`.
   - *Execution:* For each cut in `CUTS`, child initiates `complete()`, intercepts the designated cut hook, and terminates with `exit(86)`.
   - *Parent Reopen:* At `Prepared`, recovery renames `.part` to destination and commits `Completed`. At `Renamed`, `MetadataSynced`, and `BeforeCompletion`, recovery verifies destination identity and adopts idempotently. At `CompletionRecorded` (the duplicate completion boundary), recovery observes `already_completed == true` and adopts without rewriting `redb`.
   - *Spec Compliance:* Matches PR 2 specification for idempotent completion across crash boundaries.

4. **`chain_representation_change_after_prepared_kill_keeps_both_files`:**
   - *Mechanisms:* Finalize context validation (PR 2) bound to representation context (PR 4).
   - *Execution:* Child crashes at `Prepared`. Parent mutates the stored `TaskRecord` ETag and representation bound to `"\"campaign-v2\""`.
   - *Parent Reopen:* `recover_record` computes context hash; `context(record) != intent.context`. Finalize recovery aborts, marks task `Failed`, and retains both the original destination and the downloaded `.part` file.
   - *Spec Compliance:* Context binding prevents adopting an artifact whose representation parameters were altered.

5. **`chain_unrelated_final_after_prepared_kill_is_not_adopted`:**
   - *Mechanisms:* Finalize destination identity verification (PR 2).
   - *Execution:* Child crashes at `Prepared`. Parent renames the tracked destination aside and writes a new file at `payload.bin`.
   - *Parent Reopen:* `identity_at(&self.destination)` mismatches `self.previous_destination`. `publish()` refuses rename; task marks `Failed`; all files (`original-destination`, new `payload.bin`, and `.part`) are retained.
   - *Spec Compliance:* Prevents silent overwriting or adopting an unrelated destination introduced during downtime.

6. **`chain_replaced_backing_after_checkpoint_kill_drops_coverage`:**
   - *Mechanisms:* Backing file identity binding to progress checkpoints (PR 1).
   - *Execution:* Child crashes after durable checkpoint. Parent moves `.part` aside and places a new file with different index at the `.part` path.
   - *Parent Reopen:* `durability::recover` detects `FileIdentity` mismatch against `checkpoint.identity`. Coverage drops to 0, checkpoint is invalidated, and task resets to `Paused`.
   - *Spec Compliance:* Stolen or substituted partial files cannot masquerade as acknowledged progress.

7. **`chain_stale_generation_kill_leaves_no_journal`:**
   - *Mechanisms:* Generation fencing (PR 3) and finalize prevention.
   - *Execution:* Task generation is advanced to 2. Superseded worker from generation 1 attempts `finalize_file()`. Fencing rejects with `Error::StaleGeneration { stale: 1, current: 2 }`. Process terminates with `exit(86)`.
   - *Parent Reopen:* Verifies zero journal entries and zero file renames; task remains safely `Paused`.
   - *Spec Compliance:* Stale generations are prohibited from modifying disk state or committing transactions.

**Verification of the Second Engine Open:**
The helper `reopen_twice(root: &Path, label: &str) -> Opened` in `finalize_campaign_tests.rs:607-622`:
```rust
fn reopen_twice(root: &Path, label: &str) -> Opened {
    let first = open_once(root);
    let second = open_once(root);
    assert_eq!(first.state, second.state, "{label} state");
    assert_eq!(first.received, second.received, "{label} coverage");
    assert_eq!(first.error, second.error, "{label} error");
    assert_eq!(first.finished_at, second.finished_at, "{label} finished_at");
    assert_eq!(first.computed_hash, second.computed_hash, "{label} hash");
    assert_eq!(first.final_sha256, second.final_sha256, "{label} final");
    assert_eq!(first.part_len, second.part_len, "{label} partial");
    assert_eq!(first.checkpoint, second.checkpoint, "{label} checkpoint");
    assert_eq!(first.bound, second.bound, "{label} bound");
    assert_eq!(first.record_json, second.record_json, "{label} record");
    assert_eq!(first.segment_json, second.segment_json, "{label} segments");
    first
}
```
`open_once` instantiates a cold `EngineBuilder`, runs all recovery routines, takes a full task snapshot, shuts down the engine, drops it, and reads the raw database record and segments. `reopen_twice` repeats this exact lifecycle on the identical trial root and asserts that every single task field, file hash, and exact serialized JSON representations of the task record and segment table match. Every single chain test in Slice 5a invokes `reopen_twice`. The second engine open is genuinely checked.

**Gate (a) Result:** **PASS**

---

### Gate (b): In-Place Target Identity Ruling

**Issue Analysis:**
During early development of chain 5 (`chain_unrelated_final_after_prepared_kill_is_not_adopted`), Viktor noted that truncating or rewriting `payload.bin` in place with `fs::write(&final_path, ...)` resulted in the task transitioning to `Completed` rather than `Failed`.

**Code Inspection (`crates/core/src/finalize.rs:163-218`):**
1. **Prepare Phase (`FinalizeIntent::prepare`):**
   ```rust
   previous_destination: identity_at(&destination)?,
   destination,
   identity, // Backing identity of the .part file
   length,   // Length of the .part file
   ```
   `identity_at` reads `FileIdentity`, which on Windows returns `winapi_util::file::information(file)` containing `volume_serial_number` and `file_index`. No content hash or payload fingerprint of `destination` is recorded.
2. **Recovery Phase (`FinalizeIntent::publish`):**
   ```rust
   fn publish(&self, verify: bool) -> Result<()> {
       if self.matches(&self.destination, verify)? {
           return Ok(());
       }
       if !self.matches(&self.source, verify)? {
           return Err(Error::Finalize("neither source nor destination matches prepared data".into()));
       }
       if identity_at(&self.destination)? != self.previous_destination {
           return Err(Error::Finalize("destination changed since prepare; files retained".into()));
       }
       fs::rename(&self.source, &self.destination).map_err(|e| Error::io(&self.destination, e))
   }
   ```
3. **Execution Trace on In-Place Modification:**
   - `self.matches(&self.destination, verify)` returns `false` (destination does not hold `.part`'s `self.identity`).
   - `self.matches(&self.source, verify)` returns `true` (the `.part` file is intact, matches `self.identity`, `length`, and verified content hash).
   - `identity_at(&self.destination)? != self.previous_destination`: Because `fs::write` truncated the pre-existing file in place, the NTFS file index and volume serial number remained unchanged. Thus, `identity_at` equals `previous_destination`.
   - `fs::rename(&self.source, &self.destination)` executes, atomically replacing `destination` with `self.source`.
   - The task commits `Completed`.

**Explicit Ruling:**
1. *Is adoption prevented by any content fingerprint when replaced in place?*
   **NO.** The engine records no content fingerprint or hash of `previous_destination`. `previous_destination` is purely a filesystem index tuple (`volume`, `file_index`).
2. *Is same-identity adoption / overwrite the designed behaviour?*
   **YES.** Under `ConflictPolicy::Overwrite`, the user has explicitly authorized replacing whatever file previously occupied `destination`. The purpose of `previous_destination` is to detect whether a *distinct* file (a new file created after unlinking the old destination, a directory, or an unexpected creation when no file previously existed) took over the path during the crash window. If the exact same filesystem object is still present, the engine honors the user's overwrite intent and finishes the rename of the verified `.part` file over that destination. The destination is **not adopted** in the sense of keeping foreign bytes; rather, it is overwritten by the legitimate, verified download payload.
3. *Is this acceptable or a genuine gap?*
   **ACCEPTABLE.** Zed's engine safety specification explicitly addresses and accepts this exact boundary in §Checkpoint protocol (lines 76–77):
   > *"Recovery trusts only successfully committed compatible checkpoints. File identity detects a backing mismatch, subject to filesystem limitations. It does not detect every mutation in place."*
   Furthermore, `finalize.rs:216` documents:
   > *"External concurrent namespace mutation remains a path-based limitation."*
   To detect in-place mutation of an existing file scheduled for overwrite would require pre-hashing arbitrary pre-existing destination files before finalization, which incurs unacceptable I/O overhead on multi-gigabyte files and contradicts the overwrite semantics.
4. *Severity:* **SEV-3 (Informational / Designed Limitation)**.

**Gate (b) Result:** **PASS (ACCEPTED)**

---

### Gate (c): Chain 4 Recovery Semantics (Fail-Rather-Than-Restart)

**Issue Analysis:**
In `chain_representation_change_after_prepared_kill_keeps_both_files`, a representation change (altered strong ETag) is injected after the task was killed at `Step::Prepared`. Upon recovery, the task publishes `Failed`, retains both files, does not spend `representation_restarts`, and does not trigger a restart.

**Specification Audit:**
1. **The Amended PR 4 Specification (`review-artifacts/viktor-usagi-pr4-representation-spec-2026-11-08.md`):**
   - PR 4 governs representation validation during active acquisition and segment transfer. When a worker receives a response from the network that mismatches the active bound (or when resuming an existing partial across a server modification), the supervisor resets the partial, increments `representation_restarts`, and restarts from offset 0.
   - PR 4 defines `representation_restarts` as a persisted budget for network representation drift during download execution.
2. **Zed Engine Safety Specification (§Safe finalize and replace, lines 86–93):**
   - Once a task enters finalization (`Phase::Prepared`), all network streaming has completed, data has been flushed to disk, and the prepare journal has been durably committed to `redb`.
   - If recovery detects that the journaled context (which includes `etag`, `expected_hash`, and URL parameters) no longer matches the live record, it encounters an ambiguous transactional inconsistency.
   - The spec mandates: *"Validate identities and evidence, then retry or report recoverable conflict"* and *"Preserve ambiguous files"*.
3. **Recovery Code Implementation (`crates/core/src/finalize.rs:297-363`):**
   ```rust
   if intent.version != 1 || context(record)? != intent.context {
       return Err(Error::Finalize("unsupported or mismatched finalize context".into()));
   }
   ...
   Err(error) => {
       let mut failed = record.clone();
       failed.state = TaskState::Failed;
       failed.error = Some(error.short());
       tracing::warn!(id = failed.id, error = %error, "finalize recovery retained ambiguous files");
       store.save(&[failed.clone()], &[], true)?;
       Ok(failed)
   }
   ```

**Explicit Ruling:**
- *Is fail-rather-than-restart the specified behaviour once a finalize intent is Prepared?*
  **YES.** Once a task has prepared finalization, the download is complete. A representation mismatch discovered during recovery indicates offline tampering or database corruption between prepare and rename. The recovery engine must **fail closed**: it must not destroy the downloaded `.part` file, must not overwrite the destination, must not consume network restart budgets, and must not silently re-download. Marking the task `Failed` and preserving both files for user inspection is the correct and specified recovery invariant.
- *Severity:* **SEV-3 (Informational / Conforming Behavior)**.

**Gate (c) Result:** **PASS (ACCEPTED)**

---

### Gate (d): Purity of the Package & Scope Discipline

**Criteria:**
- Diff consists strictly of test and harness code; no production function changed.
- `SCHEMA_VERSION` remains locked at 2.
- The campaign hash knob deviation declared by Viktor (actor applies it before `complete()`, download worker path deferred to slice 5b) is honestly scoped.

**Native Windows Evidence:**
1. **Diff Audit (`git diff 463a0b1..viktor/usagi-pr5-5a`):**
   - `crates/core/src/engine/mod.rs`: Exactly 78 lines added (lines 2021–2099). All 78 lines are located exclusively within `#[cfg(test)] mod tests { ... fn stale_generation_exits_without_a_journal() { ... } }`. Zero production code outside tests was added, modified, or removed.
   - `crates/core/src/finalize_campaign_tests.rs`: Exactly 515 lines added. This entire file is compiled strictly under `#[cfg(test)] #[path = "finalize_campaign_tests.rs"] mod campaign_tests;`.
   - `dev-log.md` and `note_for_agents.md`: Documentation updates only.
2. **Schema Version Check:**
   `crates/core/src/store/mod.rs:38` retains `pub const SCHEMA_VERSION: u32 = 2;`. Line 561 of `finalize_campaign_tests.rs` explicitly asserts `assert_eq!(crate::store::SCHEMA_VERSION, 2);`.
3. **Scope of Campaign Hash Knob:**
   In `policy_step(root: &Path)` (`finalize_campaign_tests.rs:480-528`), the hash policy is evaluated directly against the checkpointed `.part` file before invoking `complete()`. This accurately models the policy gate for the process-kill composer without requiring an active tokio network worker. The live download worker's compare-before-finalize path is appropriately assigned to slice 5b.

**Gate (d) Result:** **PASS**

---

### Gate (e): Independent Re-Verification

**Criteria:**
- Full workspace test suite passes with `cargo test --workspace --locked --offline`.
- Core test suite passes with `cargo test -p udm-core --locked --offline`.
- The 7 chain tests pass repeatedly across at least 5 consecutive runs with zero flakes or process leaks.
- CLI end-to-end loopback download completes with exact SHA-256 digest match.

**Native Windows Evidence:**
1. **Workspace Test Suite:**
   - Command: `cargo test --workspace --locked --offline`
   - Exit code: **0**
   - Summary: **205 passed; 0 failed; 1 ignored** (`campaign_actor`) across all workspace crates.
2. **Core Package Test Suite:**
   - Command: `cargo test -p udm-core --locked --offline`
   - Exit code: **0**
   - Summary: **203 passed; 0 failed; 1 ignored** (`campaign_actor`) across 13 test binaries.
3. **Chain Tests Repetition & Stability (5 Consecutive Batches):**
   Ran `cargo test -p udm-core --locked --offline chain_` in 5 isolated consecutive runs on Windows 11:
   | Run | Exit Code | Tests Passed | Elapsed Time | Status |
   |:---:|:---:|:---:|:---:|:---:|
   | 1 | 0 | 7 / 7 | 4.08s | PASS |
   | 2 | 0 | 7 / 7 | 4.05s | PASS |
   | 3 | 0 | 7 / 7 | 4.03s | PASS |
   | 4 | 0 | 7 / 7 | 4.05s | PASS |
   | 5 | 0 | 7 / 7 | 4.05s | PASS |
   Total: 35/35 individual chain process spawn-and-kill executions completed with zero timeouts, zero handle leaks, and zero test flakes.
4. **CLI End-to-End Download Verification:**
   - Spawned local loopback `TcpListener` serving 65,536 bytes of `0x42` with `ETag: "v"` and `Accept-Ranges: bytes`.
   - Executed:
     ```powershell
     target\debug\udm-cli.exe --data-dir <temp> --log error get http://127.0.0.1:<port>/payload.bin -d <temp> -o payload.bin --hash sha256:fee47b1f0d7685a226fd5f2b9dd8f525038bbb05fe9d89a5d75c249edac868e3 --transport no-h3 -s 1 -q
     ```
   - Exit code: **0**
   - Result: 65,536 bytes downloaded.
   - Computed SHA-256: `fee47b1f0d7685a226fd5f2b9dd8f525038bbb05fe9d89a5d75c249edac868e3` (exact match).

**Gate (e) Result:** **PASS**

---

### Gate (f): Slicing Judgment & Permit Registry Assessment

**Criteria:**
- Evaluate whether the 5a/5b slicing split is sound.
- Assess Viktor's statement that outstanding-permit chains require a permit registry—a new production mechanism that must not be added in a verification slice.

**Analysis & Judgment:**
1. **Soundness of the 5a/5b Split:**
   The fault-injection matrix outlined in Zed's engine safety spec covers two fundamentally different categories of failure:
   - *Class A (Crash Recovery over Merged Primitives):* How the engine re-evaluates durable state on disk when a process abruptly terminates at various protocol boundaries (checkpointing, journaling, rename, representation changes). This tests the durability of committed data and the safety of startup recovery.
   - *Class B (Live Worker and I/O Failures):* How active worker futures and HTTP connections behave when encountering network-level errors (416 range errors, encoding mismatches, socket disconnects) or filesystem errors (short writes, ENOSPC, sync failure).
   Dividing these into Slice 5a (Class A, process-kill) and Slice 5b (Class B, live-worker) is architecturally sound and yields focused, reviewable packages.
2. **Permit Registry Assessment:**
   - Zed's safety spec (§PR Sequence and Fault Harness) lists chains such as `revoke → timeout → valid late completion → data sync → checkpoint → restart` and `drain failure → quarantine → distinct backing → old late write`.
   - In PR 3 (`review-artifacts/claude-usagi-pr3-generation-fencing-2026-11-07.md` §1 & §6), Claude explicitly established that Usagi does not implement an operating-system asynchronous write permit registry. In Usagi, segment writes are `tokio::fs` `write_all`/`flush` operations awaited directly on worker threads, and task cancellation relies on `drain-before-regrant` (enforced via `RunningGuard` and atomic generations) rather than permit tracking. Claude documented that a true permit registry was not built and belonged to future work only if ever needed.
   - Viktor is **entirely correct**: testing outstanding permit revocation, timeout, and late completion would require introducing an entirely new production `PermitRegistry` data structure and I/O scheduling subsystem into `udm-core`. Introducing new production architecture under the guise of a test PR would violate the non-negotiable purity constraint of PR 5.
   - Chains 1 and 6 in Slice 5a correctly serve as the process-level verification that uncommitted or unacknowledged backing modifications cannot be adopted as durable coverage.
3. *Owner Recommendation:* The 5a/5b split should be ratified by the Owner. Slice 5b should focus on injectable worker/network faults within the existing architecture. Any formal permit registry must remain an independent architectural design proposal (owned by Zed) rather than a prerequisite for PR 5 completion.

**Gate (f) Result:** **PASS**

---

## 3. Summary of Gates & Findings

| Gate | Description | Ruling | Status | Severity |
|:---:|---|:---:|:---:|:---:|
| **(a)** | Chain Validity & Mechanism Composition | All 7 chains genuinely compose mechanisms; exit(86); `EngineBuilder` startup; `reopen_twice` checks second open | **PASS** | None |
| **(b)** | In-Place Target Identity Ruling | `previous_destination` tracks `FileIdentity` (index/volume); overwrite is designed under `ConflictPolicy::Overwrite`; foreign bytes overwritten, not adopted | **PASS** | SEV-3 (Info) |
| **(c)** | Chain 4 Recovery Semantics | Fail-rather-than-restart on recovery after `Prepared` conforms to PR 2/PR 4 specs; preserves files and budgets | **PASS** | SEV-3 (Info) |
| **(d)** | Purity of Package | Zero production code changes; `engine/mod.rs` test-only; `SCHEMA_VERSION = 2`; hash knob honestly scoped | **PASS** | None |
| **(e)** | Independent Re-Verification | Full workspace 205 passed (1 ignored); core 203 passed (1 ignored); 5/5 chain runs green; CLI e2e SHA-256 match | **PASS** | None |
| **(f)** | Slicing Judgment & Permit Registry | 5a/5b split is sound; Viktor's permit registry analysis is confirmed correct; scope discipline upheld | **PASS** | None |

---

## 4. Statement of Merge Readiness

Usagi PR 5 Slice 5a on branch `viktor/usagi-pr5-5a` satisfies all architectural and verification requirements with zero blockers and zero production regressions.

**Verdict: ALL PASS.** Slice 5a is cleared for merge into `main` by Cino.
