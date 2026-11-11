# Independent QA Review: Transport Slice S0 (zed/transport-s0)

**Reviewer:** Darius, UDM Independent Windows QA & Review Seat  
**Date:** 2026-11-10  
**Branch Under Review:** `zed/transport-s0`  
**Package Head SHA:** `1ab73290d9e105a9374a0d0a97ab2c6e06642c4d` (`1ab7329`)  
**Implementation Commit:** `ec7a5a8103a70fca1f2f2250d9dc61177e9f7795` (`ec7a5a8`)  
**Fmt Baseline Commit:** `1bd49200220d9d857a77534619facfc9a5e98948` (`1bd4920`)  
**Claim Commit:** `0ba13c5`  
**Base SHA:** `1c04ec6` (local `main`, restore-repaint fix merge)  
**Author Worktree:** `C:\projects\UDM-s0` (read-only audit, never edited)  
**Reviewer Worktree:** `C:\projects\UDM-s0review` (independent worktree created at branch head `1ab7329`)  
**Governing Design Spec:** `zed/transport-design` @ `6ce198c`, `review-artifacts/zed-transport-design-2026-11-10.md` in `C:\projects\UDM-tdesign` (confirmed by Viktor at `3b41e2b`, S0 authorized by Cino)  
**Author Status Artifact:** `review-artifacts/zed-transport-s0-status-2026-11-10.md`  
**Scope Ruling:** Garen coordinator disposition: S0 is fixture plus Proof A harness plus lane observability groundwork ONLY. Pass cases A1–A13 activate in later slices (S1 reclaim and family scheduling; S2 logical H3 routing and migration); marking NOT RUN with correct slice attribution is correct; any claim of PASS without slice machinery would be a defect.

---

## 1. Executive Summary & Verdict

Independent Windows native QA review of Zed's Transport Slice S0 package on branch `zed/transport-s0` at head `1ab7329` (claim `0ba13c5`, format baseline `1bd4920`, implementation `ec7a5a8`, docs `1ab7329`, base `1c04ec6`).

All verification commands and test suites were executed on the dedicated, isolated review worktree `C:\projects\UDM-s0review` using target directory `C:\projects\UDM-s0review-target`. The author's worktree `C:\projects\UDM-s0` was kept strictly unedited.

### Verdict Table

| Gate | Description | Status | Evidence Summary |
|:---:|---|:---:|---|
| **Gate 1** | **Scope & Boundaries** | **PASS** | Diff vs `1c04ec6` stays strictly within S0 boundaries (fixture, Proof A harness, lane table groundwork, fmt baseline). No S1/S2 code. `EngineConnections` remains strictly `Unavailable` and untouched. |
| **Gate 2** | **Tooling & Build Hygiene** | **PASS** | `cargo fmt --all --check` clean (exit 0); `cargo clippy --workspace --all-targets --locked --offline` clean (exit 0, zero warnings in touched/new files); `cargo test --workspace --locked --offline` clean (exit 0, 251 passed, 0 failed, 14 ignored). |
| **Gate 3** | **Fixture Controls** | **PASS** | All 3 S0 fixture control tests passed in review worktree: dual-stack preflight and overlapping barriers, Quinn H3 fixture and 4 engine barriers across 3 repetitions, route-loss kill controls for both directions and all 3 stages. |
| **Gate 4** | **Ledger Audit & Proof A** | **PASS** | Complete audit of A1–A13 in `crates/core/tests/transport_proof_a.rs` and author status artifact. Every case explicitly accounted for; NOT RUN cases carry exact slice attributions (S1 vs S2 vs historical option b for A12); exactly zero false PASS claims. |
| **Gate 5** | **Lane Observability** | **PASS** | Per-segment lane recording at `NetStack::open_observed` captures task, generation, segment, range, transport pref, open-to-headers duration, protocol, and peer family (without IPv4-mapped deception). Bounded 64-entry ring buffer in `LaneTable`. Tests pass. Visual checks NOT RUN (no GUI surface). |

**Overall Package Verdict:** **PASS** (Gates 1–5 PASS; Visual/Native checks NOT RUN due to no GUI surface).  
Branch `zed/transport-s0` is not merged and remains local.

---

## 2. Gate-by-Gate Verification & Evidence

### Gate 1: Scope & Boundaries — PASS
**Criteria:** Diff vs base `1c04ec6` stays inside the S0 boundary assigned by the design (`zed-transport-design-2026-11-10.md` §3); `EngineConnections` remains `Unavailable` and untouched; no premature S1 or S2 implementation.

**Audit Findings:**
- The diff against base `1c04ec6` spans 42 files, consisting of:
  1. Commit `1bd4920`: baseline `cargo fmt` formatting across existing workspace files to satisfy format checks.
  2. Commit `ec7a5a8`: S0 implementation touching strictly core networking, engine observability, fixture, and tests:
     - `crates/core/src/engine/mod.rs` (adds `proof` module, `TaskCell.lanes`, `proof_gate`, barrier integration in `save_locked`)
     - `crates/core/src/engine/proof.rs` (new: `ProofBarrier`, `ProofPoint` definitions)
     - `crates/core/src/engine/task.rs` (observes `NetStack::open_observed`, inserts `BeforeWrite` barrier)
     - `crates/core/src/net/h3.rs` (stores `remote_addr` on `H3Response`)
     - `crates/core/src/net/lane.rs` (new: `LaneTable`, `OpenObservation`, `OpenOutcome`, bounded ring buffer)
     - `crates/core/src/net/mod.rs` (re-exports `lane`)
     - `crates/core/src/net/stack.rs` (adds `Opened.remote_addr`, `open_observed` wrapper, `Response::remote_addr` acquisition)
     - `crates/core/tests/common/transport_fixture.rs` (new: dual-stack loopback fixture, in-memory CA, barriers, kill controls)
     - `crates/core/tests/transport_proof_a.rs` (new: Proof A harness, 3 S0 control tests, 13 explicit NOT RUN cases)
  3. Commit `1ab7329`: docs tracking (`dev-log.md`, `note_for_agents.md`, `review-artifacts/zed-transport-s0-status-2026-11-10.md`, `PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md`).
- **I5 Invariant:** `EngineConnections` remains strictly `Unavailable`. Lane observations are per-request observation records, not socket censuses or scheduler connection totals. Verified in code (`crates/core/src/net/lane.rs`), engine tests, and explicit assertion in `transport_proof_a.rs`:
  ```rust
  assert_eq!(
      engine.net().engine_connections(),
      usagi::net::EngineConnections::Unavailable
  );
  ```
- **Boundary Adherence:** No multipath worker scheduling, no family-filtered dual client allocation (S1), no range reclaim logic across paths (S1), no Alt-Svc rewrite / logical URL separation (S2), and no synthetic URL migration (S2).

---

### Gate 2: Workspace Tooling & Build Hygiene — PASS
**Criteria:** `cargo fmt --check`, `cargo clippy --workspace --all-targets`, `cargo test --workspace` on review worktree; record exit codes and counts.

**Verification on `C:\projects\UDM-s0review`:**
1. **Formatting Check:**
   ```powershell
   cargo fmt --all --check
   ```
   - **Exit code:** `0`
   - **Result:** Workspace cleanly formatted; zero format violations.
2. **Clippy Static Analysis:**
   ```powershell
   cargo clippy --workspace --all-targets --locked --offline --target-dir C:/projects/UDM-s0review-target
   ```
   - **Exit code:** `0`
   - **Duration:** 5m 42s
   - **Result:** Clean compilation. Zero warnings in any new or modified transport/engine/fixture files. Only pre-existing GUI/tray warnings and Slint build-script deprecations present.
3. **Workspace Test Suite:**
   ```powershell
   cargo test --workspace --locked --offline --target-dir C:/projects/UDM-s0review-target
   ```
   - **Exit code:** `0`
   - **Total Test Counts:** **251 passed, 0 failed, 14 ignored** (13 Proof A deferred cases + 1 existing campaign actor test `campaign_actor`).
   - All 20 test binaries across all crates passed.

---

### Gate 3: Fixture Controls — PASS
**Criteria:** The three S0 fixture control tests the author reports as PASS must pass on the review worktree.

**Verification Command:**
```powershell
cargo test -p usagi --test transport_proof_a --locked --offline --target-dir C:/projects/UDM-s0review-target -- --nocapture
```
**Results:** **3 passed, 0 failed, 13 ignored** (Duration: 13.08s).

1. `s0_dual_stack_same_representation_preflight_and_barriers ... ok`
   - **Preflight:** Validates both IPv4 (`127.0.0.1`) and IPv6 (`[::1]`) listeners on the same logical TLS port with test CA, HTTP/2 negotiation, 206 status, ETag `"fixed"`, identity encoding, content-range `bytes 0-1023/262281`.
   - **Overlapping Fixture Activity:** Enforces explicit barriers at headers, 1024 bytes sent, and complete body. Both family paths are held at barriers simultaneously.
   - **Baseline Transfer:** 4 disjoint intervals with uneven tail (size 262281 bytes, seed 17) verified with exact byte match and SHA-256 `fb3d5a35c00c26e01976ea5a7b9bcab564b72c90ff2a36eda06a05f391152be1`.
2. `s0_h3_fixture_and_single_path_engine_barriers ... ok`
   - **H3 Endpoint:** Independent Quinn server endpoint on IPv4 UDP port with dev CA.
   - **Engine Barriers:** Evaluates four real engine barriers (`BeforeWrite`, `AfterWriteBeforeSync`, `AfterSyncBeforeTransaction`, `TransactionCommittedBeforeAcknowledgment`) across 3 repetitions.
   - **Verification:** Redb checkpoint records inspected while held; task completes cleanly after barrier release; payload on disk byte-identical; lane open evidence verified (zero pending, zero dropped); `EngineConnections::Unavailable` confirmed.
3. `s0_fixture_route_loss_controls_both_directions ... ok`
   - **Matrix:** 3 repetitions × 2 victim families (v4, v6) × 3 barrier stages (headers, 1024 bytes, body complete) = 18 controlled failure injections.
   - **Kill Control:** Killing the victim listener and terminating its accepted connections aborts the victim request with an error; the survivor family listener continues to serve its range cleanly without contamination.

---

### Gate 4: Ledger Audit & Proof A Case Accounting — PASS
**Criteria:** Every Proof A case A1–A13 explicitly accounted for; NOT RUN cases carry the right slice attribution per the design; zero false PASS claims.

**Ledger Accounting Table:**

| Case | Status | Attributed Slice | Design Spec Attribution & Audit Rationale |
|:---:|:---:|:---:|---|
| **A1** | **NOT RUN** | **S1 / S2** | Two pinned engine paths (S1) and mixed H3/IPv4 + Http12/IPv6 route (S2). Accurately attributed; requires multipath machinery not in S0. |
| **A2** | **NOT RUN** | **S1** | Joined per-range family fallback/reclaim mid-range. Requires S1 range handoff and allocation epoch increment. |
| **A3** | **NOT RUN** | **S1** | Cross-path validator mismatch across simultaneous paths. Pre-existing single-path representation tests retained. |
| **A4** | **NOT RUN** | **S1** | Cross-path range/body faults across simultaneous paths. Pre-existing range tests retained. |
| **A5** | **NOT RUN** | **S1** | Multipath admission / header scope enforcement across simultaneous paths. Pre-existing coding gates retained. |
| **A6** | **NOT RUN** | **S2** | Logical vs effective H3 redirects (Location authority change fails closed; relative Location preserves logical base). Requires S2 routing split. |
| **A7** | **NOT RUN** | **S2** | Authenticated logical H3 identity, alternate-host Alt-Svc rejection, and endpoint-specific TLS failure handling. Requires S2 Alt-Svc model. |
| **A8** | **NOT RUN** | **S2** | Logical Alt-Svc cache key retention under frozen route epoch. Requires S2 Alt-Svc cache key model. |
| **A9** | **NOT RUN** | **S1** | Range allocation epochs, surviving sibling preservation, and checkpoint prefix resume without restart. Requires S1 reclaim fences. |
| **A10** | **NOT RUN** | **S1** | Multipath commit/reclaim crash barriers and storage failure handling. Requires S1 dual-worker commit orchestration. |
| **A11** | **NOT RUN** | **S1** | Family pin enforcement, redirected DNS hop filtering, and peer address acquisition verification. Requires S1 client builders. |
| **A12** | **NOT RUN** | **Historical (b)** | Historical Http12-only option (b) probe. Retained as reference probe; not an option (a) pass case per design §6.1. |
| **A13** | **NOT RUN** | **S2** | Synthetic stored H3 final URL recovery migration without consuming representation restart budget. Requires S2 migration logic. |

**Audit Conclusion:**
- In `crates/core/tests/transport_proof_a.rs`, all 13 cases are explicitly declared via `deferred!` macro with `#[ignore = "NOT RUN: ..."]`.
- The status artifact `review-artifacts/zed-transport-s0-status-2026-11-10.md` lists all 13 cases with exact matching reasons.
- Per the governing scope ruling, no case is claimed PASS without its required slice machinery. Zero false PASS claims exist.

---

### Gate 5: Lane Observability & Visual/Native Checks — PASS
**Criteria:** Per-segment lane recording at `NetStack::open` exists as specified for S0; tests pass. Visual/native checks explicitly evaluated.

**Audit Findings:**
- **Lane Observability Implementation (`crates/core/src/net/lane.rs`, `crates/core/src/net/stack.rs`):**
  - `NetStack::open_observed` instruments segment requests at the entry point of network operations.
  - Records: task id, run generation, segment index, byte range, transport preference, open-to-headers elapsed duration (`open_to_headers`), transport protocol (`TransportKind`), and peer family (`v4` or `v6`).
  - Peer family extraction strictly checks `remote_addr`:
    ```rust
    self.row.observed_family = peer.and_then(|p| match p.ip() {
        std::net::IpAddr::V4(_) => Some("v4"),
        std::net::IpAddr::V6(v6) if v6.to_ipv4_mapped().is_none() => Some("v6"),
        _ => None,
    });
    ```
    IPv4-mapped IPv6 addresses are explicitly rejected as IPv6 evidence, fulfilling design requirement §2.2 item 1 and Viktor's finding 3.
  - Drop handling correctly records `OpenOutcome::Canceled` if dropped while `Pending`.
  - Memory bounds: `LaneTable` stores a maximum of 64 completed observations in a `VecDeque`, incrementing `dropped` on overflow.
  - Unit tests in `crates/core/src/net/lane.rs` (`canceled_failed_and_successful_opens_are_bounded_and_never_connections`, `netstack_exit_records_invalid_url_and_dropped_pending_open`) pass cleanly (2/2 ok).
- **Visual / Native Checks:**
  - **Status:** **NOT RUN**.
  - **Justification:** Slice S0 is strictly an engine/networking core foundation package with no user interface modifications or graphical presentation layer. Claiming NOT RUN is permitted and appropriate per the review instructions.

---

## 3. Summary of Deliverables & Actions

1. Review artifact created: [`review-artifacts/darius-review-zed-transport-s0-2026-11-10.md`](file:///C:/projects/UDM/review-artifacts/darius-review-zed-transport-s0-2026-11-10.md).
2. Registered in [`PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md`](file:///C:/projects/UDM/PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md).
3. Handoff entry added to [`note_for_agents.md`](file:///C:/projects/UDM/note_for_agents.md).
4. Gateway verdict report posted to Garen.
5. Review worktree `C:\projects\UDM-s0review` remains intact at branch head `1ab7329` for audit trail. Author worktree `C:\projects\UDM-s0` left untouched. No branches merged.
