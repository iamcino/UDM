# Independent QA Review: Transport Slice S1 (zed/transport-s1)

**Reviewer:** Darius, UDM Independent Windows QA & Review Seat  
**Date:** 2026-11-10  
**Branch Under Review:** `zed/transport-s1`  
**Package Head SHA:** `487747d9c509858b50c6414405f754b998882fcc` (`487747d`)  
**Production Commit:** `7ce297f94b2132fccff41cc44d34b305e37bdd3b` (`7ce297f`)  
**Proof-Test Commit:** `2c620675dac87a24cb0634c3bbab872f7bfc778e` (`2c62067`)  
**Evidence Commit:** `487747d9c509858b50c6414405f754b998882fcc` (`487747d`)  
**Base SHA:** `08b260719957f689d45fb6e48c836242fc2cf753` (`08b2607`)  
**Author Worktree:** `C:\projects\UDM-s1` (read-only audit, never edited)  
**Reviewer Worktree:** `C:\projects\UDM-s1gate` (independent review worktree created at branch head `487747d`)  
**Governing Design Spec:** `zed/transport-design` @ `6ce198c`, `review-artifacts/zed-transport-design-2026-11-10.md` in `C:\projects\UDM-tdesign` (confirmed by Viktor at `3b41e2b`, S1 authorized by Cino)  
**Author Evidence Artifact:** `review-artifacts/zed-transport-s1-evidence-2026-11-10.md`  

---

## 1. Executive Summary & Verdict

Independent Windows native QA review of Zed's Transport Slice S1 implementation on branch `zed/transport-s1` at head `487747d` (base `08b2607`).

All verification commands, test suites, and end-to-end CLI scenarios were executed on the dedicated, isolated review worktree `C:\projects\UDM-s1gate`. The author's worktree `C:\projects\UDM-s1` was audited in read-only mode and kept strictly unedited.

### Verdict Table

| Gate | Description | Status | Evidence Summary |
|:---:|---|:---:|---|
| **Gate 1** | **Workspace Tooling & Build Hygiene** | **PASS** | `cargo fmt --all -- --check` clean (exit 0); `cargo clippy --workspace --all-targets --locked --offline` clean (exit 0); `cargo test --workspace --locked --offline` clean (exit 0, 272 passed, 0 failed, 8 ignored across 22 test suites); `cargo build --workspace --locked --offline` clean (exit 0, native PE x86-64 `usagi`, `udm-cli`, `udm-gui`, `udm-host`). |
| **Gate 2** | **S1 Proof Subset & Fault Matrix** | **PASS** | Dedicated S1 proof test suite `cargo test -p usagi --test transport_s1 --locked --offline -- --nocapture` executed with exit 0: 14 parent tests passed, 1 isolated actor ignored (`s1_crash_actor`), 177 scenario PASS outcomes verified, 24 child process exits at 4 durability cut points (exit code 86) + 3 proxy child exits (exit code 87). |
| **Gate 3** | **Dual-Family CLI E2E Checksum** | **PASS** | Native debug `udm-cli.exe` configured with `dual_stack_paths=true use_system_proxy=false http3_enabled=false min_segment_bytes=65536 segments_per_task=4`. Downloaded 262,281-byte payload over local dual-stack HTTP/1.1 listeners. Exit code 0, SHA-256 match `fb3d5a35c00c26e01976ea5a7b9bcab564b72c90ff2a36eda06a05f391152be1`. Server event log verified 1-byte conditional probes on v4 and v6, followed by disjoint range requests on v4 and v6 with `If-Range`. |
| **Gate 4** | **Design Contract & Invariant Audit** | **PASS** | Independently built family connectors (`Http12Client::family`), actual `Response::remote_addr` verification (IPv4-mapped v6 rejected, missing/mismatched peer fails closed), DNS filtering via `FamilyResolver`, proxy ineligibility enforced, range reclaim keyed exclusively on committed redb progress checkpoints with allocation epoch checks in workers/commit routines, path cap at most 2 per task (1 per family, 1 queue slot), `EngineConnections::Unavailable` untouched. |
| **Gate 5** | **Proof A Case Ledger Audit** | **PASS** | Proof A cases A2 and A9 are confirmed GENUINELY EXERCISED in `transport_s1.rs` (18 join/reclaim runs + 18 checkpoint boundary runs + 6 complete-unflushed runs + 6 GOAWAY/reset runs). S2 and historical cases (A1 mixed, A6, A7, A8, A12, A13) remain explicitly NOT RUN in `transport_proof_a.rs` with exact slice attributions. Zero false PASS claims. |

**Overall Package Verdict:** **PASS** across all gates.  
Branch `zed/transport-s1` remains unmerged on local disk. Merge authority rests exclusively with Cino.

---

## 2. Explicit Ruling on Limiter per Design Text

### Question Dispatched
> "The design S1 cell names a task aggregate limiter among its validation items; the author reports the limiter ABSENT per design. Rule whether S1 as designed requires the limiter (implemented or validated) or whether its absence is compliant, and cite the design lines behind your ruling. A silent pass on this point is not acceptable."

### Formal Ruling
The absence of a task speed limiter in Slice S1 is **COMPLIANT** with the confirmed design (`review-artifacts/zed-transport-design-2026-11-10.md` @ `6ce198c`, Viktor CONFIRMED).

The design explicitly establishes that no task speed limiter exists in `crates/core` today, that Slice S1 is NOT required to implement one, and that mentions of an aggregate limiter serve solely as an architectural constraint governing any future limiter if one is introduced.

### Direct Design Citations

1. **Section 3, Candidate Sequencing Table, Row S1 (Line 71):**
   > *"S1 waits on finding 2's reclaim work and Cino's start, not an unresolved family-evidence acquisition. **No limiter implementation is required.**"*

2. **Section 2.2, Item 6 (Line 49):**
   > *"Start with one in-flight range per admitted family (two total), using disjoint planner intervals with existing minimum range size. One task stays one queue slot. **No task speed limiter exists in `crates/core` today. One aggregate task limiter covering both paths and probes/fallback is a constraint on a future limit, if introduced; S1 need not implement one.**"*

3. **Section 4, Scheduler Lane Table, Budgets and I5 (Line 93):**
   > *"One task occupies one queue/per-origin task slot. **There is no task speed limiter in `crates/core` today; one aggregate limit covering probes and both paths constrains a future limiter if introduced.** Cross-task socket/dial caps remain the N1 policy decision, not an accidental multiplication by the number of lanes."*

4. **Section 6.2, Proof B Specification (Line 145):**
   > *"**No task speed limiter exists in `crates/core`; Proof B holds that absent limiter constant across every arm.** A future limit must be one aggregate task limit, including probes and both paths."*

5. **Viktor Confirmation Artifact (`review-artifacts/viktor-confirm-zed-transport-design-2026-11-10.md`), §5 (Line 62) and §Decisions Item 3 (Line 72):**
   > §5: *"The limiter sentences in section 2.2 item 6, section 4, the S1 row, and Proof B now say **no task speed limiter exists in `crates/core`**. One aggregate task limit, covering probes and both paths, is a constraint on a future limit if one is introduced. **S1 does not implement one.**"*  
   > §Decisions Item 3: *"Section 8 item 3 still says 'aggregate limiting' in one phrase. **Read that phrase through section 2.2 item 6, section 4, and section 6.2: no limiter exists today, and a future limit is one aggregate task limit if one is introduced.** ... the old 'obeys one aggregate limiter' requirement is gone."*

**Conclusion:** The author's report that the limiter is absent is fully faithful to the confirmed specification. S1 implementation and proof pass this gate.

---

## 3. Independent Verification & Gate Evidence

### Gate 1: Workspace Tooling & Build Hygiene — PASS
All checks executed on `C:\projects\UDM-s1gate`:

1. **Code Formatting:**
   ```powershell
   cargo fmt --all -- --check
   ```
   - **Exit code:** `0`
   - **Result:** Workspace cleanly formatted. Zero diff.

2. **Clippy Static Analysis:**
   ```powershell
   cargo clippy --workspace --all-targets --locked --offline
   ```
   - **Exit code:** `0`
   - **Duration:** 3m 35s
   - **Result:** Clean exit. Zero warnings in any new or modified S1 files (`crates/core/src/net/http12.rs`, `crates/core/src/net/stack.rs`, `crates/core/src/engine/task.rs`, `crates/core/src/engine/mod.rs`, `crates/core/tests/transport_s1.rs`). Only pre-existing Slint/tray warnings present in `udm-gui`.

3. **Workspace Test Suite:**
   ```powershell
   cargo test --workspace --locked --offline
   ```
   - **Exit code:** `0`
   - **Total Test Counts:** **272 passed, 0 failed, 8 ignored across 22 result summaries** (finished in 6m 56s).
   - Author's claim of 272 passed, 0 failed, 8 ignored verified exactly.
   - The 8 ignored tests are:
     - 6 deferred S2/historical Proof A cases in `transport_proof_a.rs` (`a1_s2_mixed_not_run`, `a6_not_run`, `a7_not_run`, `a8_not_run`, `a12_probe_not_pass_case`, `a13_not_run`)
     - 1 isolated actor in `transport_s1.rs` (`s1_crash_actor`)
     - 1 isolated actor in `engine/campaign.rs` (`campaign_actor`)

4. **Native Windows Build:**
   ```powershell
   cargo build --workspace --locked --offline
   ```
   - **Exit code:** `0`
   - **Result:** All binaries (`usagi`, `udm-cli`, `udm-gui`, `udm-host`) built successfully as native PE x86-64 executables.

---

### Gate 2: S1 Proof Test Suite Rerun — PASS
Command executed on `C:\projects\UDM-s1gate`:
```powershell
cargo test -p usagi --test transport_s1 --locked --offline -- --nocapture
```
- **Exit code:** `0`
- **Result:** **14 passed, 0 failed, 1 ignored** (`s1_crash_actor`), finished in 79.48s.

#### Scenario Outcomes Breakdown (Verified 177 / 177 PASS):
- `a1_s1_two_real_families_disjoint_ranges`: 3 repetitions = **3 PASS**
- `a2_a9_s1_join_reclaim_both_directions_three_stages`: 3 reps × 2 victims × 3 barrier stages = **18 PASS**
- `a3_a4_a5_s1_reject_bad_family_responses`: 3 reps × 2 victims × 11 faults (`etag`, `weak`, `missing`, `total`, `interval`, `short`, `excess`, `200`, `416`, `coding`, `vary`) = **66 PASS**
- `a10_s1_cancel_and_pause_drain_both_writers`: 3 reps × 2 actions (cancel, pause) = **6 PASS**
- `a10_s1_sync_and_store_failures_stop_without_route_repair`: 3 reps × 2 faults (`CheckpointSync`, `CheckpointStore`) = **6 PASS**
- `a11_s1_single_family_and_proxy_enabled_ineligible`: 3 reps × 2 settings (proxy off, proxy on) = **6 PASS**
- `a9_s1_checkpoint_boundaries_keep_committed_prefix`: 3 reps × 2 victims × 3 cut points (`AfterWriteBeforeSync`, `AfterSyncBeforeTransaction`, `TransactionCommittedBeforeAcknowledgment`) = **18 PASS**
- `a9_s1_complete_unflushed_drain_without_redundant_reclaim`: 3 reps × 2 victims = **6 PASS**
- `a10_s1_process_kill_recovery`: 3 reps × 2 victims × 4 cuts (`before-sync`, `synced-uncommitted`, `committed-unacknowledged`, `reclaim`) = **24 PASS**
- `s1_two_paths_consume_one_queue_slot`: **1 PASS**
- `a10_s1_periodic_checkpoint_failure_drains_both_paths`: 3 reps × 2 faults = **6 PASS**
- `a5_a11_s1_unbound_tasks_never_admit_family_paths`: 3 reps × 3 faults (`no-validator`, `weak-bound`, `vary-bound`) = **9 PASS**
- `a9_s1_goaway_and_reset_reclaim_on_other_family`: 3 reps × 2 victims = **6 PASS**
- `a11_s1_configured_proxy_is_used_without_origin_bypass`: 3 reps = **3 PASS**

Total scenario outcomes logged: **177**.  
Total abrupt child process exits: **24** in `a10_s1_process_kill_recovery` (exit code 86) + **3** in `a11_s1_configured_proxy_is_used_without_origin_bypass` (exit code 87).

---

### Gate 3: Dual-Family CLI E2E Checksum — PASS
Executed standalone test `darius-cli-test.ps1` against newly built `C:\projects\UDM-s1gate\target\debug\udm-cli.exe`:
- **Configuration:**
  ```powershell
  udm-cli settings dual_stack_paths=true use_system_proxy=false http3_enabled=false min_segment_bytes=65536 segments_per_task=4
  ```
- **Execution:**
  ```powershell
  udm-cli get http://localhost:63154/proof.bin -d $downloads --hash sha256:fb3d5a35c00c26e01976ea5a7b9bcab564b72c90ff2a36eda06a05f391152be1 -q
  ```
- **CLI Exit code:** `0`
- **Output:**
  - File size: `262,281` bytes.
  - Computed SHA-256: `FB3D5A35C00C26E01976EA5A7B9BCAB564B72C90FF2A36EDA06A05F391152BE1`.
- **Server Event Log (`cli-server-events.log`):**
  1. `v6 HEAD /proof.bin HTTP/1.1 range= if-range= bytes=262281`
  2. `v4 GET /proof.bin HTTP/1.1 range=bytes=0-0 if-range="fixed" bytes=1` (probe)
  3. `v6 GET /proof.bin HTTP/1.1 range=bytes=0-0 if-range="fixed" bytes=1` (probe)
  4. `v4 GET /proof.bin HTTP/1.1 range=bytes=0-65569 if-range="fixed" bytes=65570`
  5. `v6 GET /proof.bin HTTP/1.1 range=bytes=65570-131139 if-range="fixed" bytes=65570`
  6. `v4 GET /proof.bin HTTP/1.1 range=bytes=131140-196709 if-range="fixed" bytes=65570`
  7. `v6 GET /proof.bin HTTP/1.1 range=bytes=196710-262280 if-range="fixed" bytes=65571`
- Confirms alternating family execution, initial 1-byte conditional probes, disjoint range intervals with `If-Range`, and full byte integrity.

---

### Gate 4: Design Contract & Architectural Invariants — PASS

1. **Per-Family Built Clients & Connectors (Not Clones):**
   - In `crates/core/src/net/stack.rs` (`family_paths`), two distinct instances of `Http12Client::family(&settings, &roots, family)` are constructed. They do not share connectors, TCP pools, or client instances.
   - Connector-level family verification in `crates/core/src/net/http12.rs`:
     - `Family::accepts(peer: Option<SocketAddr>)`: V4 requires `IpAddr::V4(_)`; V6 requires `IpAddr::V6(ip)` with `ip.to_ipv4_mapped().is_none()`. Missing peer or mapped IPv4 fails closed.
     - `FamilyResolver`: custom `reqwest::dns::Resolve` filters DNS lookups per family via `tokio::net::lookup_host`, returning `ErrorKind::NotFound` if no address matches.
     - `local_address` binding binds to unspecified `0.0.0.0` or `::` as an OS constraint, with explicit code comment noting that local bind alone is not evidence.
     - `Http12Client::send`: every response and each manually followed redirect hop validates `family.accepts(response.remote_addr())`. Non-matching or missing peer returns `Error::InvalidResponse("missing or wrong actual peer family")`.

2. **Two Http12 Paths, One per Family:**
   - Admitted route holds at most two paths: one IPv4 and one IPv6.
   - `transfer_families` tracks active state via `busy: [false; 2]` and `alive: [true; 2]`. Each family runs at most one worker concurrently.

3. **Proxy Ineligibility:**
   - `Http12Client::family` rejects construction if `settings.use_system_proxy` is true (`Error::Unsupported`).
   - `transfer` checks `!ctx.settings.use_system_proxy && !settings.use_system_proxy` before admitting family paths. If proxy is configured, execution falls back cleanly to single-path Http12.
   - Child process test `a11_s1_configured_proxy_is_used_without_origin_bypass` confirmed that when HTTPS proxy env is present, both HEAD and probe requests hit the local proxy with `CONNECT` and zero origin requests bypass.

4. **Range Reclaim Keyed ONLY on Committed Durability Checkpoint:**
   - In `reclaim_range` (`crates/core/src/engine/mod.rs`):
     - Acquired under `_persistence` mutex lock.
     - Reads task and segments directly from `self.store` (redb).
     - Checks `stored.representation_bound == record.representation_bound`.
     - Reclaim offset `range.done` is set strictly to `prefix.map_or(0, |s| s.done)` where `prefix` requires `stored.progress_checkpoint.is_some()`.
     - Flushed but uncommitted bytes in live memory are completely discarded and overwritten.
   - Allocation epochs:
     - `epochs[index] += 1` increments `range.allocation_epoch`.
     - In worker `run_segment`: `cell.allocation_fence(index, plan.allocation_epoch)` is checked before every `file.write_all`, in `note_flushed_progress`, and in `mark_finished_epoch`.
     - Worker join in `transfer_families` calls `file.drain().await` on exit, guaranteeing Tokio file operations complete before new epoch assignment.

5. **Path Cap at Most 2 per Task & Queue Slot Safety:**
   - `s1_two_paths_consume_one_queue_slot` proves that a task utilizing two dual-family paths occupies exactly one scheduler queue slot; a concurrent task remains queued when concurrency limit is 1.

6. **Crash & Cancel Safety:**
   - 24 abrupt process terminations at 4 distinct cut points recover cleanly from redb checkpoint prefix, resume, and complete to exact SHA-256.
   - Pause and cancel cleanly drain active workers (`active_requests == 0`) without leaving corrupted destination files. Storage errors are never disguised as route failures.

7. **Engine Connection Total Reporting (Owner Disposition 2026-11-10):**
   - Inspected `NetStack::engine_connections` in `crates/core/src/net/stack.rs`:
     ```rust
     EngineConnections::from_protocols(ProtocolGauge::Unknown, ProtocolGauge::Unknown, h3)
     ```
   - Connection total reporting is completely untouched; `EngineConnections::active()` remains `None` (`Unavailable`).

---

### Gate 5: Proof A Case Ledger Audit — PASS

| Case | Status | Attribution | Verification & Review Finding |
|:---:|:---:|:---:|---|
| **A1** | **PASS** (Http12) / **NOT RUN** (Mixed H3) | **S1** / **S2** | Http12 dual-family pair passed across 3 repetitions; 4 disjoint intervals, full byte equality. Mixed H3-v4/Http12-v6 explicitly deferred to S2. |
| **A2** | **PASS** | **S1** | **Genuinely exercised** in `a2_a9_s1_join_reclaim_both_directions_three_stages` (18 runs: 3 reps × 2 victims × 3 stages). Sibling continues without restart; victim joined; offset read from committed redb checkpoint; second request resumes on replacement family. |
| **A3** | **PASS** | **S1** | Covered in `a3_a4_a5_s1_reject_bad_family_responses` across 3 reps × 2 victims × 3 validator faults (`etag`, `weak`, `missing`). Rejected headers publish zero coverage. |
| **A4** | **PASS** | **S1** | Covered across 3 reps × 2 victims × 6 range/body faults (`total`, `interval`, `short`, `excess`, `200`, `416`). Malformed bodies never finish range. |
| **A5** | **PASS** | **S1** | Covered across 3 reps × 2 victims × 2 faults (`coding`, `vary`) and 9 unbound runs (`no-validator`, `weak-bound`, `vary-bound`). Family paths refused; single path fallback completes cleanly. |
| **A6** | **NOT RUN** | **S2** | S2 logical/effective H3 redirects. Explicitly marked `NOT RUN` in `transport_proof_a.rs`. |
| **A7** | **NOT RUN** | **S2** | S2 Alt-Svc authenticated alternative/certificate/host cases. Explicitly marked `NOT RUN`. |
| **A8** | **NOT RUN** | **S2** | S2 frozen alternative epoch/cache key cases. Explicitly marked `NOT RUN`. |
| **A9** | **PASS** | **S1** | **Genuinely exercised** across 48 scenario runs: 18 join/reclaim runs, 18 checkpoint boundary runs (3 commit points), 6 complete-unflushed drain runs, and 6 GOAWAY/reset runs. Allocation epoch fences enforced; representation restarts stay 0. |
| **A10** | **PASS** | **S1** | 6 pause/cancel runs, 6 final storage fault runs, 6 periodic checkpoint storage fault runs, and 24 process exit/kill recoveries (4 cut points). Durability and recovery verified. |
| **A11** | **PASS** | **S1** | Ineligibility on missing AAAA, proxy configured, absent/weak validator, and rejecting proxy bypass test. All fail closed without proxy leakage. |
| **A12** | **NOT RUN** | **Historical (b)** | Historical option (b) reference probe only; not a pass case under countersigned option (a). |
| **A13** | **NOT RUN** | **S2** | S2 synthetic H3 URL migration. Explicitly marked `NOT RUN`. |

**Audit Conclusion:** Proof A cases A2 and A9 are thoroughly and genuinely exercised with exhaustive fault injection and assertion of allocation epochs, worker joins, and committed checkpoint offsets. All S2 and historical cases remain explicitly NOT RUN.

---

## 4. Summary of Deliverables & Actions

1. Review artifact registered: [`review-artifacts/darius-review-zed-transport-s1-2026-11-10.md`](file:///C:/projects/UDM/review-artifacts/darius-review-zed-transport-s1-2026-11-10.md).
2. Manifest updated: [`PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md`](file:///C:/projects/UDM/PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md).
3. Handoff log updated: [`note_for_agents.md`](file:///C:/projects/UDM/note_for_agents.md).
4. Review worktree `C:\projects\UDM-s1gate` created at `487747d` and preserved for audit trail. Author worktree `C:\projects\UDM-s1` left untouched.
5. Branch `zed/transport-s1` remains unmerged. Merge decision belongs solely to Cino.
6. Gateway verdict report posted to Garen.
