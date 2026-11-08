# Darius Independent Review: Browser-Handoff IPC Schema Freeze

| | |
|---|---|
| **Date** | 2026-11-08 |
| **Reviewer** | Darius (Independent Windows QA & Review Agent) |
| **Product** | Universal Download Manager (UDM); core engine Usagi |
| **Subject** | Browser-Handoff IPC Schema & Contract Freeze (Design Review) |
| **Document Target** | `review-artifacts/zed-ipc-handoff-freeze-2026-11-08.md` |
| **Source Location** | Zed clone at `C:\projects\UDM-zed-ipc`, branch `zed/ipc-handoff-freeze` |
| **Base Commit** | `ef26492dc7f7dee0db091347fa39343aac4d681a` (`main`) |
| **Claim Commit** | `c7005cbfa8f5a612c22ce31f1ffc028396baeb36` (Zed) |
| **Document Commit** | `cc4356c4eb9c661f92988aafd11b91ac2c9bd8a2` (Zed) |
| **Result Commit** | `c356369284cbc30a6253e8f80945c57f90559d32` (Zed) |
| **Pre-Check Status** | Viktor pre-check confirmed INVARIANTS HOLD (opaque IDs, u64 engine IDs, schema 2) |
| **Overall Verdict** | **ALL PASS** (5/5 Gates PASS; 0 Blockers; 3 Informational Findings) |

---

## 1. Executive Summary

This report delivers the independent design review of Zed's browser-handoff IPC contract freeze (`zed-ipc-handoff-freeze-2026-11-08.md`), evaluated on branch `zed/ipc-handoff-freeze` (`cc4356c`, result `c356369`, base `ef26492`). This package is purely a design and schema specification; no application code or runtime gates were altered.

The document has been audited as the governing contract against which G4 (Extension UI / background) and G5 (Native Messaging host adapter) will be implemented. Viktor's initial pre-check confirmed the three non-negotiable invariants: transaction IDs are opaque strings, engine task IDs remain `u64`, and `SCHEMA_VERSION` remains 2. 

The contract establishes a sound two-phase handoff protocol (`prepare`, `commit`, `abort`, `query`) with rigorous crash-recovery semantics across 7 failure boundaries, single-coordinator ownership, durable tombstone persistence preventing replay resurrection, local current-user ACL enforcement, and framed-only stdout communication.

All 5 review gates **PASS**. Three minor Informational findings (SEV-3) are recorded to guide G5 implementation. The freeze is **READY** for Cino's formal acceptance.

---

## 2. Gate-by-Gate Evaluation

### Gate (a): Completeness Against the Dispatch

**Criteria:**
The four operations `prepare`, `commit`, `abort`, and `query` must each be fully specified (inputs, outputs, error conditions), along with lease expiry, crash recovery, and idempotency rules for each operation. There must be nothing a G4 or G5 implementer would have to invent at the protocol semantic level.

**Audit & Findings:**
1. **Four Operations Specification (§3):**
   - **`prepare`**:
     - *Inputs*: Opaque string `transaction_id`, authenticated `caller`, validated immutable `intent` (URL, supported method, suggested filename/size hints, source/browser download identity, destination intent).
     - *Transition & Semantics*: Validates caller eligibility and payload; durably records intent before ACK. Zero engine transfer starts.
     - *Outputs / Errors*: Returns authoritative state `Prepared`, original lease deadline (`expires_at`), and existing association if present.
     - *Idempotency*: Repeated prepare with identical intent returns current state and original deadline without lease extension or duplicate task creation. Same key with altered intent returns `conflict` without mutation.
   - **`commit`**:
     - *Inputs*: `transaction_id`, `caller`, `browser_disposition` (valid confirmation that browser download was cancelled for handoff).
     - *Transition & Semantics*: Requires matching `Prepared` state and valid cancellation confirmation. Persists commitment before reporting success or permitting transfer.
     - *Outputs / Errors*: Returns `Committed` with associated `task_ref` (or pending reconciliation status). Commit against `Aborted` returns `conflict`. Unknown ID returns `not_found`. Commit against `Expired` returns `recovery_required` with no automatic start.
     - *Idempotency*: Duplicate commit returns recorded commitment and existing association; never triggers a second engine `Add`.
   - **`abort`**:
     - *Inputs*: `transaction_id`, `caller`, explicit `browser_disposition` (browser retains download).
     - *Transition & Semantics*: Before commitment, persists `Aborted` and stops handoff eligibility. Abort of an unknown authenticated key creates an `Aborted` tombstone to prevent late-arriving `prepare` resurrection.
     - *Outputs / Errors*: Returns `Aborted`. After `Committed`, returns that state with `conflict` and does not cancel/remove the engine task (abort is not engine `Cancel`/`Remove`).
     - *Idempotency*: Repeated abort returns `Aborted`.
   - **`query`**:
     - *Inputs*: `transaction_id`, `caller`.
     - *Transition & Semantics*: Pure read of authoritative state and association. Never creates or starts a task, never extends deadlines, never infers cancellation.
     - *Outputs / Errors*: Returns current authoritative logical state (`Prepared`, `Committed`, `Aborted`, `Expired`), association (`task_ref`), outcome, and recovery reason. Unknown ID returns `not_found`.
2. **Response Vocabulary (§3):**
   - States: `Prepared`, `Committed`, `Aborted`, `Expired`.
   - Status/Error replies: `not_found`, `conflict`, `unavailable`, `recovery_required`.
   - Transport timeout is explicitly defined as an unknown outcome, never an abort.
3. **Lease Expiry Rules (§3 & §5):**
   - Lease duration is tied to an immutable deadline (`expires_at`) persisted with the intent.
   - Coordinator reconciles `Prepared` to `Expired` once the original deadline passes before accepting any commit. A queued late packet does not renew the lease.
   - Expired transactions never auto-start or delete orphans; commit returns `recovery_required`.
4. **Crash Recovery Matrix (§5):**
   - The document explicitly enumerates all 7 failure boundaries in a dedicated recovery table (pre-prepare, prepare ACK lost, uncertain browser cancel, host death/lost commit, lost commit ACK, GUI crash during materialization, task removal replay).
5. **Idempotency Scope (§3 & §4):**
   - Strictly scoped to the composite key `(caller, transaction_id)` bound to an immutable intent fingerprint.

**Verdict:** **PASS**. The protocol operations, transitions, idempotency rules, and failure modes are comprehensively specified. G4 and G5 implementers do not need to invent protocol semantics.

---

### Gate (b): Internal Consistency and Soundness

**Criteria:**
The durable record and its tombstone semantics cannot resurrect a committed or aborted handoff; crash recovery at each protocol step lands in a defined state; the single-coordinator claim is enforced by the contract, not merely asserted; replay and duplicate delivery are handled by idempotency rules.

**Audit & Findings:**
1. **Resurrection Prevention & Tombstones (§4):**
   - A tombstone preserves the composite key, caller, immutable intent binding, terminal phase, association, and outcome.
   - Once a transaction is `Committed`, it is irreversible from the handoff channel: `abort` returns `Committed` / `conflict` and leaves the engine task untouched; committed transactions cannot expire back to `Prepared`.
   - Once a transaction is `Aborted`, it cannot be prepared or committed.
   - Pre-emptive abort for an unknown key creates an `Aborted` tombstone explicitly recording the absence of intent, permanently rejecting any delayed or reordered `prepare` for that key.
   - Deleting an engine task does not delete the handoff tombstone; replays cannot turn into a new `Add`.
2. **Crash Recovery State Determinism (§5):**
   - Each entry in the §5 failure table resolves to a well-defined durable state:
     - Unacknowledged prepare -> Browser retains download.
     - Lost prepare ACK -> Coordinator has `Prepared`; browser queries and recovers original intent/deadline.
     - Lost commit -> Prepared/Expired intent remains recoverable; browser queries after restart; no orphan deletion or auto-start.
     - Lost commit reply -> Duplicate commit/query returns `Committed` + association; no duplicate task.
     - Crash during task association -> Ambiguity blocks automatic `Add`; coordinator recovers authoritative commitment before accepting new work.
3. **Single-Coordinator Enforcement (§2 item 4 & §6):**
   - The single-coordinator guarantee is structurally enforced by an asymmetric architectural boundary:
     - The GUI/engine coordinator is the sole owner of the local named pipe server and the redb database.
     - The Native Messaging host is strictly a thin client/forwarder. It never opens redb, never allocates task IDs, and never acts as a fallback writer.
     - If the coordinator is unavailable or the pipe is locked, the host cannot create an alternate coordinator; the browser retains the download.
     - All concurrent operations serialize through the coordinator's transaction handler.
4. **Replay & Duplicate Delivery (§3):**
   - Replays with identical fingerprints return the authoritative state and existing associations.
   - Replays with altered intent on an existing key return `conflict` without mutating state.

**Verdict:** **PASS**. State transitions are unidirectional, tombstones guarantee non-resurrection, and single-coordinator ownership is architecturally enforced.

---

### Gate (c): Boundaries

**Criteria:**
Host-to-GUI ACL is adequate for a local native-messaging host (current-user, local-only, remote denied); stdout channel carries framed protocol replies only; host does not own engine database; no HKCU keys in this package; engine task IDs stay `u64` and browser-facing `task_ref` loses no precision; `SCHEMA_VERSION` remains 2 and no bump is designed.

**Audit & Findings:**
1. **Host-to-GUI ACL (§6):**
   - Local-only IPC: coordinator-held Windows named pipe with `PIPE_REJECT_REMOTE_CLIENTS`.
   - Endpoint ACL restricted to the current-user SID; cross-user and remote access are denied at OS level.
   - Callers are bound to validated browser/extension allow-lists, rejecting unauthenticated or spoofed JSON caller headers.
2. **Stdout Channel Hygiene (§6):**
   - Strictly framed protocol replies only on stdout (standard 4-byte length-prefixed JSON required by Chrome/Firefox Native Messaging).
   - Zero stdout banners, diagnostic logs, progress lines, or panic traces. Diagnostics strictly route to local redacted files or stderr.
3. **Host / DB Boundary (§2 item 4 & §6):**
   - Explicitly mandated: host never opens or owns the engine redb database, never allocates task IDs, and never calls `Add` directly.
4. **Registry Keys (§1 & §2):**
   - Zero HKCU or HKLM keys are created or designed in this package. Registry registration, manifest placement, and exact extension IDs are strictly assigned to G5.
5. **Task ID Precision (§2 item 2):**
   - Engine task IDs remain internal `u64`.
   - Wire format exports an optional decimal string `task_ref: Option<String>`. This completely avoids JavaScript IEEE 754 floating-point truncation ($2^{53} - 1$ limit) in browser extension runtimes.
6. **Schema Version Invariance (§2 item 3 & §5):**
   - `SCHEMA_VERSION` remains 2 (`crates/core/src/store/mod.rs:15`).
   - No table changes, schema migrations, or new engine states are designed.
   - Physical durability is marked as an implementation gate; Zed establishes a mandatory stop-rule: if implementation reveals the need for a schema bump, stop and escalate to Cino.

**Verdict:** **PASS**. All architectural boundaries and invariants are fully respected.

---

### Gate (d): Honesty of the Open Edges

**Criteria:**
Fresh decisions are clearly marked `DRAFT CHOICE`; the two questions reserved for Cino (expiry duration; whether a lost commit becomes a user-visible row) are genuinely left open and clearly stated; the task-association durability gate Zed flagged is stated as an implementation gate, not silently assumed.

**Audit & Findings:**
1. **DRAFT CHOICE Labeling:**
   - 12 separate design choices across §§1–6 are explicitly designated as `DRAFT CHOICE` (e.g., decimal string `task_ref`, wire discriminator, logical states/vocabulary, unknown-key abort tombstone, lack of auto-GC in v1, Windows named pipe transport). None are misrepresented as historical owner mandates.
2. **Two Reserved Cino Questions:**
   - *Expiry Duration*: §5 lines 136–137 and §7 line 200 explicitly state lease duration is OPEN ("Viktor question; Cino decision"). No hidden default timeout is assumed.
   - *Lost-Commit User-Visible Row*: §5 lines 164–169 and §7 lines 200–201 state that whether lost commit recovery becomes a user-visible table row or another UI surface is OPEN ("Viktor question; Cino decision"). The document explicitly declines to add a `HandoffPending` engine state or invent recovery UI.
3. **Task-Association Durability Gate (§5 lines 153–163):**
   - Zed explicitly flags that a naive sequence ("write commitment; call Add; write task ID") creates a crash gap that could generate duplicate engine tasks.
   - The contract explicitly treats atomic task association as an unproven implementation gate that must be demonstrated before auto-capture is enabled, without pretending the existing Engine API already provides it.

**Verdict:** **PASS**. The document is transparent regarding open decisions and technical risks.

---

### Gate (e): Implementability Verdict

**Criteria:**
Could Garen implement G5 (Native Messaging host adapter), then G4 (Extension UI / background), against this text without returning for schema decisions? Name anything missing that would force that.

**Audit & Findings:**
1. **G5 Implementation Readiness:**
   - G5 has a complete protocol contract: 4 operations, exact request/response fields, state machine, error vocabulary, named pipe transport with current-user SID ACL, and stdout framing rules.
   - G5 does not require engine database access, redb schema modifications, or custom transaction semantics.
2. **G4 Implementation Readiness:**
   - G4 has clear two-phase handoff semantics: send `prepare`, await ACK, cancel browser download, send `commit`, receive `task_ref` string.
   - G4 understands abort and query semantics, lease expiration behavior, and that `unavailable` from coordinator means the browser should keep handling the download.
3. **Open Edges vs. Schema Decisions:**
   - The two open Cino choices (lease timeout duration and UI row presentation) are runtime configuration / UI display decisions; neither alters the wire schema or transaction states.
   - Wire discriminator encoding and intent fingerprint hashing are flagged as adapter implementation details; they can be finalized in G5's design without altering this core contract.

**Verdict:** **PASS**. Garen has sufficient, unambiguous specification to implement G5 and G4 without returning for schema redesign.

---

## 3. Findings Inventory

| ID | Title | Severity | Location | Description & Guidance |
|---|---|---|---|---|
| **F-01** | Bounded Tombstone Compaction Policy Deferred | **SEV-3 (Informational)** | §4, L128–130 | Zed draft choice retains tombstones indefinitely in v1 to guarantee idempotency. While sound, high-volume production use could accumulate records. G5 and coordinator design should establish a bounded retention/compaction window (e.g. 7-day replay horizon) in a future maintenance cycle. |
| **F-02** | Wire Discriminator & Canonical Hash Standardization | **SEV-3 (Informational)** | §2 L58, §3 L90 | The contract specifies logical fields but defers wire discriminator (`op` / `action`) and canonical JSON hashing to adapter review. Garen should explicitly define the JSON message schema in G5's design handoff so G4 and G5 match bit-for-bit. |
| **F-03** | Named Pipe Endpoint Discovery Mechanism | **SEV-3 (Informational)** | §6, L181–187 | While named pipe current-user ACL is frozen, the exact pipe naming convention for multi-instance/portable discovery is left to G5. G5 should use a deterministic per-user pipe name (e.g. hashed user SID + data directory path) or session rendezvous file. |

*Zero SEV-1 (Blocker) or SEV-2 (Major) findings.*

---

## 4. Disposition on Viktor Invariant Pre-Check

Viktor's pre-check confirmed:
1. `transaction_id` is an opaque string, decoupled from engine task identity: **UPHELD**.
2. Engine task IDs remain `u64` throughout the core, with wire `task_ref` as a decimal string: **UPHELD**.
3. `SCHEMA_VERSION` remains 2 (`crates/core/src/store/mod.rs:15`), with zero schema bumps: **UPHELD**.

---

## 5. Review Verdict & Recommendations for Cino

1. **Overall Verdict:** **ALL PASS** (5/5 Gates PASS).
2. **Readiness:** The contract in `zed-ipc-handoff-freeze-2026-11-08.md` is **READY FOR ACCEPTANCE** by Cino as the frozen browser-handoff contract.
3. **Action Items for Cino:**
   - Decide the lease expiry duration (e.g., 30s or 60s).
   - Decide whether a lost commit during recovery displays as an engine task row or dedicated recovery notification.
4. **Next Steps:**
   - Upon Cino's acceptance of the freeze, Garen may proceed with G5 (Native Messaging framing & adapter), followed by G4 (Extension).
   - The coordinator-side durable task association gate must be validated before enabling automatic capture in production.
