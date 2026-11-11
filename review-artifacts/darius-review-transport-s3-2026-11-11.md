# Independent QA Review: Transport Slice S3 (`zed/transport-s3`)

**Reviewer:** Darius, UDM Independent Windows QA & Review Seat  
**Date:** 2026-11-11  
**Branch Under Review:** `zed/transport-s3`  
**Package Head SHA:** `36a9e8a` (`36a9e8aca9ff18fb3e6055dfa457b391180ed70b`)  
**Source Delivery SHA:** `dfefafb` (`dfefafbab8ddcf6f9179b5f973040b21ec42f913`)  
**Base SHA:** `d9a0963` (`d9a09638711e4d15d560de7cd7a8b212816ea8a1`)  
**Author Worktree:** `C:\projects\UDM-s3` (read-only audit, never edited)  
**Reviewer Worktree:** `C:\projects\UDM-s3gate` (independent review worktree created from branch `zed/transport-s3` at `36a9e8a`)  
**Governing Design Spec:** `review-artifacts/zed-transport-design-2026-11-10.md` (`6ce198c`, Viktor CONFIRMED `3b41e2b`, Cino authorized)  
**Fidelity Guidance:** `review-artifacts/viktor-fidelity-u3-s3-drafts-2026-11-11.md` (`a5b7f27`)  
**Author Evidence Artifact:** `review-artifacts/zed-transport-s3-evidence-2026-11-11.md`  

---

## 1. Executive Summary & Verdict

Independent Windows native QA review of Zed's Transport Slice S3 implementation on branch `zed/transport-s3` at head `36a9e8a` (source delivery commit `dfefafb`, base `d9a0963`).

All verification commands, test suites, proof reruns, and build hygiene checks were executed on the dedicated, isolated review worktree `C:\projects\UDM-s3gate`. The author's worktree `C:\projects\UDM-s3` was audited in read-only mode and kept strictly unedited. Sequential execution hygiene was strictly maintained across all Cargo commands (`CARGO_INCREMENTAL=0`, `--locked --offline`).

### Verdict Table

| Gate | Description | Status | Evidence Summary |
|:---:|---|:---:|---|
| **Gate 1** | **Workspace Tooling & Build** | **PASS** | `cargo fmt --all -- --check` clean (exit 0); `cargo clippy --workspace --all-targets --locked --offline` clean (exit 0, baseline Slint deprecations and test warnings only, no new warnings in S3 code); `cargo test --workspace --locked --offline` clean (exit 0, **312 passed, 0 failed, 4 attributed ignores** across 25 test summaries); `cargo build --workspace --locked --offline` clean (exit 0, native PE x86-64 `usagi.lib`, `udm.exe`, `udm-cli.exe`, `udm-host.exe`). |
| **Gate 2** | **S3 Proof Suite Rerun & Session Multiplicity** | **PASS** | `cargo test -p usagi --test transport_s3 --locked --offline -- --nocapture` executed with exit 0 in 37.16s: **11 parent tests passed**, **316 scenario PASS records** independently verified. Genuinely distinct server connections confirmed via **six distinct H2 ALPN/accept-ID pairs** with unique ephemeral peer ports (3 V4 and 3 V6 repetitions). **24 crash recoveries** (3 reps x 2 families x 4 cuts: before-sync, synced-uncommitted, committed-unacknowledged, reclaim) exited with code 86 and validated authoritative post-death redb receipts. |
| **Gate 3** | **Budget & Path Cap Enforcement** | **PASS** | Product path cap held at **at most 2 paths per task / 1 per family**. Section 7 bounded budget held in implementation: exactly **one experimental payload transfer per engine** enforced via `h2_experiment_task` mutex lease; serialized pre-ALPN request entry enforced via `headers_gate`; 2 range slots per task; metadata probes reuse pool one. |
| **Gate 4** | **Design Invariants Audit** | **PASS** | (a) **Proxy ineligibility**: Proxy configuration rejects experimental installation and causes runtime transfers to fail closed. (b) **I5 Unavailable**: `NetStack::engine_connections()` returns `EngineConnections::from_protocols(ProtocolGauge::Unknown, ProtocolGauge::Unknown, h3)`, with `.active()` strictly `None` (`Unavailable`). (c) **Section 2.3 logical URL**: Logical/effective separation completely preserved; relative redirect changes logical path without spurious restarts or cross-origin leakage. (d) **Reclaim discipline**: Range reclaim in `reclaim_range` is strictly keyed to the committed redb durability checkpoint plus allocation-epoch incrementing; live uncommitted bytes are never used for handoff. |
| **Gate 5** | **Experiment Scoping Audit** | **PASS** | S3 capability is implemented as a hidden local-proof adapter (`#[doc(hidden)] NetStack::install_h2_experiment(Family)`). It is **not reachable** in any CLI flag, GUI view, host IPC method, or production engine workflow. Zero multi-session product defaults or cross-origin dial policies are enabled. |
| **Gate 6** | **Proof Ledger & Honesty Audit** | **PASS** | Proof A cases attributable to S3 (A1, A2, A3, A4, A5, A6, A9, A10, A11) fully covered and passing. 4 attributed ignores (`campaign_actor`, `a12_probe_not_pass_case`, `s1_crash_actor`, `s3_crash_actor`) honest and verified. S4 multi-QUIC, S5 full cross-transport mux, WAN campaigns, and owner-line benefit benchmarks are honestly attributed as **NOT RUN**. |

**Overall Package Verdict:** **PASS** across all gates.  
Branch `zed/transport-s3` remains unmerged on local disk. Merge authority rests exclusively with Cino.

---

## 2. Gate-by-Gate Independent Verification

### Gate 1: Workspace Tooling & Build Hygiene — PASS
All commands executed in `C:\projects\UDM-s3gate` with `CARGO_INCREMENTAL=0` and `--locked --offline`:

1. **Format Check:**
   - Command: `cargo fmt --all -- --check`
   - Exit code: **0** (clean, no formatting diffs).

2. **Clippy Static Analysis:**
   - Command: `cargo clippy --workspace --all-targets --locked --offline`
   - Exit code: **0**.
   - Analysis: Completed in 1m 57s. Zero errors. Only pre-existing baseline warnings observed:
     - Slint compiler property deprecations (`viewport-width`, `viewport-height`, `viewport-x` in `downloads.slint`).
     - Test suspicious open options in `representation_gates.rs`.
     - Non-functional warnings in `store/mod.rs` and single-match in `tray.rs`.
     - Zero new clippy warnings in `crates/core/src/net/http12.rs`, `crates/core/src/net/stack.rs`, `crates/core/src/engine/task.rs`, or `crates/core/tests/transport_s3.rs`.

3. **Workspace Test Suite:**
   - Command: `cargo test --workspace --locked --offline`
   - Exit code: **0**.
   - Test Totals: **312 passed, 0 failed, 4 ignored across 25 summaries**.
   - The 4 ignored tests are strictly attributed:
     - `finalize::campaign_tests::campaign_actor`: explicit isolated trial root required; not part of normal test passes.
     - `a12_probe_not_pass_case`: historical Http12-only option (b) probe; countersigned option (a) retained.
     - `s1_crash_actor`: child process actor launched only by `a10_s1_process_kill_recovery`.
     - `s3_crash_actor`: child process actor launched 24 times by `s3_a10_process_exit_recovery`.

4. **Native Workspace Build:**
   - Command: `cargo build --workspace --locked --offline`
   - Exit code: **0**.
   - Output: Valid PE x86-64 native Windows binaries produced for `usagi.lib`, `udm.exe`, `udm-cli.exe`, `udm-host.exe`.

---

### Gate 2: S3 Proof Suite Rerun & Session Multiplicity — PASS
- Command: `cargo test -p usagi --test transport_s3 --locked --offline -- --nocapture`
- Execution time: 37.16s.
- Exit code: **0**.
- Result: **11 passed, 0 failed, 1 ignored**.
- Total scenario PASS outcomes: **316** (verified by log extraction).

#### Scenario Outcome Ledger Breakdown

| Scenario Category | Count | Verification Details |
|---|:---:|---|
| **S3 A1 PASS** | 6 | Structural two-session proof on one fixed path across 3 reps x 2 families (V4, V6). Exact 262,281-byte payload SHA-256 match `fb3d5a35c00c26e01976ea5a7b9bcab564b72c90ff2a36eda06a05f391152be1`. |
| **S3 A2/A9 PASS** | 36 | Same-family session-to-sibling reclaim across both session-loss directions at headers, 1,024 bytes, and complete body barriers. Joined-before-reclaim verified. |
| **S3 A3/A4/A5/A6 PASS** | 144 | Representation fault matrix: bad/weak/missing validator (A3); changed total, wrong interval, 200 on range, 416 (A4); transfer-coding and Vary (A5); relative redirect (A6). |
| **S3 A9 checkpoint** | 36 | Checkpoint boundary invariants and committed prefix retention across range completions. |
| **S3 A9 GOAWAY** | 12 | GOAWAY on victim session leaves sibling session functional and capable of carrying transfer. |
| **S3 A9 complete-unflushed** | 12 | Unflushed body drain cleanly transitions without redundant double-reclaim. |
| **S3 A10 process-exit** | 24 | Subprocess exit-86 recoveries across 4 cuts (before-sync, synced-uncommitted, committed-unacknowledged, reclaim). Authoritative redb receipts verified post-death. |
| **S3 A10 drain** | 12 | Pause and cancel drain both writers without route repair or spurious restart. |
| **S3 A10 storage** | 12 | Storage IO/redb errors fail closed definitively without retrying, even when `max_retries = 2`. |
| **S3 A11 unbound** | 18 | Unbound/weak tasks strictly reject experimental multi-session admission. |
| **S3 A11 wrong-family** | 1 | Mismatched family routes fail closed immediately. |
| **S3 A11 proxy** | 1 | Proxy enablement cleanly rejects experiment installation and execution. |
| **S3 budget PASS** | 1 | Engine-level lease serializes concurrent tasks; task 2 completes metadata but waits for task 1 to finish payload transfer. |
| **S3 H1 SEPARATE** | 1 | HTTP/1.1 negotiation is cleanly separated and rejected by H2 experiment validator. |
| **Total** | **316** | Exactly matches author's handoff claim. |

#### Structural Session Multiplicity Evidence (Six Distinct Pairs)
In `s3_a1_two_sessions_one_path_disjoint_durable_coverage`, the test harness captures server-side accept records, negotiated ALPN, peer socket addresses, and engine lane snapshots:

```
[Rep 0 V4]: accepts=[Accept { connection: 268, local: 127.0.0.1:49216, peer: 127.0.0.1:49307, alpn: [104, 50] }, Accept { connection: 271, local: 127.0.0.1:49216, peer: 127.0.0.1:49311, alpn: [104, 50] }]
[Rep 0 V6]: accepts=[Accept { connection: 629, local: [::1]:49331, peer: [::1]:49432, alpn: [104, 50] }, Accept { connection: 640, local: [::1]:49331, peer: [::1]:49436, alpn: [104, 50] }]
[Rep 1 V4]: accepts=[Accept { connection: 915, local: 127.0.0.1:49452, peer: 127.0.0.1:49522, alpn: [104, 50] }, Accept { connection: 908, local: 127.0.0.1:49452, peer: 127.0.0.1:49518, alpn: [104, 50] }]
[Rep 1 V6]: accepts=[Accept { connection: 1162, local: [::1]:49533, peer: [::1]:49596, alpn: [104, 50] }, Accept { connection: 1155, local: [::1]:49533, peer: [::1]:49595, alpn: [104, 50] }]
[Rep 2 V4]: accepts=[Accept { connection: 1362, local: 127.0.0.1:49608, peer: 127.0.0.1:49658, alpn: [104, 50] }, Accept { connection: 1353, local: 127.0.0.1:49608, peer: 127.0.0.1:49655, alpn: [104, 50] }]
[Rep 2 V6]: accepts=[Accept { connection: 1550, local: [::1]:49673, peer: [::1]:49726, alpn: [104, 50] }, Accept { connection: 1556, local: [::1]:49673, peer: [::1]:49727, alpn: [104, 50] }]
```

Independent verification confirms:
1. `alpn: [104, 50]` (`"h2"`) negotiated on all accepts.
2. In each repetition, connection IDs are strictly distinct (e.g., 268 != 271; 629 != 640).
3. Ephemeral peer ports are strictly distinct (e.g., 49307 != 49311; 49432 != 49436), proving two genuine OS TCP sockets and independent H2 sessions.
4. Exactly two accepts on the target family; zero accepts on the opposing family; zero H3 events.
5. In every case, the engine reports `paths.len() == 1` ("two sessions on ONE path"), with `active_ranges == 2` and `active_requests == 2`. Two sessions are not mapped to two paths.

---

### Gate 3: Budget & Path Cap Enforcement — PASS
1. **Product Path Cap:**
   - The design invariant of at most 2 paths per task, one per family, is strictly maintained.
   - In S3, the two independently built pool instances are assigned to the **same family**, aggregating into a single `PathSnapshot`. No third route slot or unkeyed family is created.
2. **Section 7 Bounded Budget:**
   - `NetStack` enforces serialization of experimental payload transfers per engine via `h2_experiment_task: Arc<tokio::sync::Mutex<()>>`.
   - `transfer()` acquires `ctx.state.net.h2_experiment_lease()` before admitting experimental workers.
   - Pre-ALPN request entries per client are gated by `headers_gate: Arc<tokio::sync::Mutex<()>>`.
   - Proved by `s3_budget_serializes_experimental_transfers`: when two tasks are launched concurrently, the second task completes its metadata probe but remains at 0 active requests with empty allocations until the first task relinquishes its transfer lease.

---

### Gate 4: Design Contract & Invariant Audit — PASS
1. **Proxy Ineligibility:**
   - `Http12Client::h2_experiment` rejects proxy configurations (`settings.use_system_proxy`).
   - `NetStack::install_h2_experiment` and `build_h2_experiment_paths` return `Error::Unsupported` if proxy is active.
   - `engine::task::transfer` confirms `!ctx.settings.use_system_proxy && !settings.use_system_proxy`.
2. **I5 Connection Reporting Untouched:**
   - In `NetStack::engine_connections`, the H1 and H2 gauges remain `ProtocolGauge::Unknown`.
   - `EngineConnections::active()` remains `None` (`Unavailable`).
   - Asserted in test completions (`assert_eq!(e.net().engine_connections(), EngineConnections::Unavailable)`).
3. **Section 2.3 Logical vs Effective URL Handling:**
   - Logical URL representation and bound fingerprints are unchanged.
   - Verified in `s3_a3_a4_a5_a6_reject_invalid_representation` (`fault=redirect`): relative redirects update the logical path correctly without resetting progress or leaking state.
4. **Range Reclaim Discipline:**
   - Reclaim in `engine::mod::reclaim_range` takes exclusively the committed durability checkpoint from redb (`prefix = committed.get(index).filter(|s| stored.progress_checkpoint.is_some() ...)`).
   - In-memory `done` counters are never trusted as handoff offsets.
   - Allocation epochs are incremented (`cell.allocation_epochs.lock()[index] += 1`) and fenced before workers can write.
   - Sibling workers in `transfer_families` are joined before their failed range is requeued.
   - Tested under actual crash conditions in `s3_a10_process_exit_recovery` (24 exit-86 executions): recovered ranges match the authoritative post-death redb receipt byte-for-byte.

---

### Gate 5: Experiment Scoping Audit — PASS
- **Adapter Isolation:** The S3 implementation is exposed solely via `#[doc(hidden)] pub fn install_h2_experiment(&self, family: Family) -> Result<()>`.
- **Zero Production Exposure:**
  - No configuration setting, CLI argument, or GUI element enables this adapter.
  - In `NetStack::new`, `inner.h2_experiment` initializes to `None`.
  - In normal execution, `h2_experiment_lease()` returns `None`, and the engine proceeds with normal single-path or S1/S2 dual-stack execution.
  - The adapter is called exclusively within `crates/core/tests/transport_s3.rs`.
- **Honest Scoping:** S3 satisfies the design intent as a bounded local experiment to prove parallel H2 mechanics without prematurely deploying multi-session dial policies to production.

---

### Gate 6: Proof Ledger & NOT RUN Honesty Audit — PASS

| Area | Status | Attribution | Verification Finding |
|---|:---:|---|---|
| **A1 (S3 H2)** | **PASS** | S3 | Two genuine H2 sessions on one fixed family/path, 6 structural PASS records. |
| **A2 / A9** | **PASS** | S3 | Session-to-sibling reclaim in both directions at three barriers; joined before reclaim. |
| **A3–A6** | **PASS** | S3 | Representation faults, redirects, and coding controls verified across 144 scenarios. |
| **A10** | **PASS** | S3 | Pause/cancel drain, storage fail-closed, and 24 process exit-86 recoveries. |
| **A11** | **PASS** | S3 | Proxy, wrong family, and unbound task ineligibility verified. |
| **A12 Probe** | **NOT RUN** | Historical (b) | Historical option (b) probe retained as attributed ignore. |
| **S4 Multi-QUIC** | **NOT RUN** | Design §3 | Next candidate slice; not part of S3 scope. |
| **S5 Full Mux** | **NOT RUN** | Design §3 | Future proposal requiring new start decision. |
| **WAN / Benefit Campaigns** | **NOT RUN** | Design §8 | No owner-line or WAN measurements conducted; equal-concurrency benefit gate remains pending Cino authorization. |
| **Linux Xvfb / GNU Cross** | **NOT RUN** | Windows QA | Host verification performed on Windows host `garen-pc`. |

**Audit Conclusion:** Zero false claims. All attributions strictly match the confirmed design envelope and Viktor fidelity clearance.

---

## 3. Deliverables & Actions Taken

1. **Review Artifact:** Filed on local `main` at [`review-artifacts/darius-review-transport-s3-2026-11-11.md`](file:///C:/projects/UDM/review-artifacts/darius-review-transport-s3-2026-11-11.md).
2. **Manifest Tracking:** Registered artifact in [`PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md`](file:///C:/projects/UDM/PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md).
3. **Agent Handoff Journal:** Appended complete review verdict and gate details to [`note_for_agents.md`](file:///C:/projects/UDM/note_for_agents.md).
4. **Review Worktree:** `C:\projects\UDM-s3gate` retained for audit trail. Author worktree `C:\projects\UDM-s3` left unmodified.
5. **Branch Disposition:** Branch `zed/transport-s3` remains **unmerged** on local disk; merge authority belongs solely to Cino.
6. **Gateway Dispatch:** Posted verdict report to `garen` via `gw post`.
