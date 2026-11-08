# Browser-handoff IPC contract freeze

Zed, 2026-11-08. Branch `zed/ipc-handoff-freeze`, base `main`
`ef26492dc7f7dee0db091347fa39343aac4d681a`; claim `c7005cb`.
Cino authorized this document-only slot in the current assignment. Viktor keeps
the architecture seat and PR 4 source lane. This is a reviewable contract, not
implemented IPC, browser API verification, or authorization to start G4/G5 code.

## 1. Authority and evidence

Inherited requirements below are frozen for this package. Details newly proposed
here are explicitly **DRAFT CHOICE**; they are not historical owner decisions and
need design review before implementation.

- [Expanded dispatch](agent-work-dispatch-windows-vm-2026-11-05.md), “Package
  Codex giữ chính”, I1: prepare/commit/abort/query, expiry/crash recovery,
  host-to-GUI ACL, single coordinator, opaque string IDs, no stdout diagnostics.
  G4 owns extension adapters; G5 owns framing/registration, not the engine DB.
- [Zed's 2026-11-05 disposition](codex-tray-multipath-disposition-2026-11-05.md),
  accepted directions and correction 8: durable tombstone/idempotence, preserve
  intent after browser cancellation and lost commit, recover visibly to the user,
  no automatic start or orphan deletion on timeout, no unproven exactly-once claim.
  [Earlier disposition](codex-pre-release-feedback-assessment-2026-11-05.md)
  rejects silently adding persisted engine `HandoffPending` from research.
- [Qwen memo C1](qwen-tray-multipath-memo-2026-11-05.md) supplies the two-phase
  sequence and payload binding; [pre-release response §§3.3–4](qwen-pre-release-response-2026-11-05.md)
  supplies thin-host/ACL proposals. These are research inputs, not runtime proof.
  Its ambiguous “Task ID opaque string” does not change the engine ID type.
- [Cino's expansion decisions](pre-release-expansion-plan-2026-11-05.md),
  “Quyết định mới” and “Product contract”, plus [AGENTS §7](../AGENTS.md):
  auto-capture when the extension is enabled, with exclusions, is already chosen.
  The disclosed, opt-in HKCU Native Messaging exception is already chosen;
  no silent portable registration, HKLM, admin rights or services. We do not
  re-decide either policy. This package writes **no HKCU keys**; registration,
  exact registry paths, manifests and exact browser IDs belong to G5.
- [Notes](../note_for_agents.md): 2026-11-05 owner scope/expanded dispatch;
  2026-11-08 post-PR-20 queue (freeze previously blocked); and “Owner decisions
  on the overnight report”, item 4: schema stays 2. Current assignment opens
  only this document slot. [Architecture §3](../docs/ARCHITECTURE.md) records
  exclusive redb ownership and the older absence of IPC; it is not proof this
  contract already exists. `docs/` and `review-artifacts/` were searched for
  handoff, IPC and Native Messaging material before drafting.

## 2. Identity and ownership invariants

1. `transaction_id` (also called handoff ID) is an **opaque string**, stable
   across retries and restarts. Do not parse it as an integer or derive engine
   identity from it. A fresh handoff gets a fresh ID; it is not a task ID.
2. Engine task IDs remain **u64**, as in `crates/core/src/store/records.rs`
   (`TaskRecord.id`) and `crates/core/src/engine/mod.rs`. Any browser-facing
   task reference must preserve all u64 values without JavaScript number loss.
   **DRAFT CHOICE:** return an optional decimal string `task_ref` at the wire
   boundary; internally its association is `Option<u64>`. This does not make
   transaction IDs numeric or change engine types.
3. `SCHEMA_VERSION` remains **2** (`crates/core/src/store/mod.rs`). No engine
   state variant, table, migration, schema bump, crate or engine hook is designed
   or written here. Wire compatibility is separate from the engine DB version;
   DRAFT CHOICE: use an explicit wire-contract discriminator, with its value/encoding
   deferred to adapter review.
4. One GUI/engine coordinator owns authoritative handoff transitions and engine
   DB access for a user/data-directory instance. Multiple hosts forward to that
   coordinator; they cannot race independent coordinators into existence.
   The host never opens/owns the engine DB, allocates task IDs, or calls Add as
   a substitute for an unavailable coordinator. Unavailable before prepare ACK:
   browser retains the download. A different/locked data directory is not fallback.

## 3. Four operations and idempotency

All requests carry the opaque ID and authenticated caller identity. Prepare also
carries the immutable download intent; commit carries confirmation that this
browser download was successfully cancelled for handoff. Observing an unrelated
cancel, completion, interruption, timeout, or disconnect is not that confirmation.
Browser-specific proof and restart persistence must be demonstrated by G4/G5.

**DRAFT CHOICE — logical states and response vocabulary:** `Prepared`,
`Committed`, `Aborted`, `Expired`; replies also distinguish `not_found`,
`conflict`, `unavailable`, and `recovery_required`. These are handoff states,
not engine `TaskState` values. Every reply identifies the transaction and current
authoritative state. Transport timeout is an unknown outcome, never an abort.

| Operation | Required transition and retry rule |
|---|---|
| `prepare` | Validate eligibility, caller and payload; durably record intent before ACK. No engine transfer starts. Same caller/ID and identical bound intent returns current state, original deadline and existing association; it does not extend the lease or create another task. Same key with different intent returns conflict without mutation, even after termination. |
| `commit` | Only matching Prepared intent and valid cancellation confirmation may be accepted. Persist the commitment before reporting success or permitting transfer. Duplicate commit returns the recorded commitment/association, never creates a second task. Commit against Aborted conflicts; unknown ID is not implicitly prepared. DRAFT CHOICE: Expired returns recovery_required, with no automatic start; a late packet alone cannot resolve whether the browser resumed. |
| `abort` | Before commitment, persist Aborted and stop eligibility for handoff when relinquishing the promise is safe. Repeated abort returns Aborted. After Committed, return that state/conflict and leave the task alone; abort is not engine Cancel/Remove. DRAFT CHOICE: require matching, explicit browser-retains-download confirmation for Prepared or Expired; otherwise retain recovery intent. Abort of an unknown authenticated key creates an Aborted tombstone so a delayed prepare cannot resurrect it. |
| `query` | Read authoritative current state and any association; never create/start a task, renew a deadline, or infer cancellation. Repeats reflect any intervening serialized transition, not a cached earlier result. Unknown is not_found, not permission to mint a replacement ID for an unresolved handoff. Expiry can be materialized by coordinator reconciliation before the read. |

The idempotency namespace binds caller identity plus transaction ID; no other
extension may inspect or mutate that transaction. **DRAFT CHOICE:** bind an
exact validated intent snapshot and deterministic fingerprint to this key;
canonicalization/hash algorithm and wire limits remain adapter details requiring
review, not permission to ignore differences. URL, method, destination intent and
browser download identity are material. Do not normalize away security or semantic
differences. Terminal entries retain this binding, so deletion of a task cannot
turn a replay into a new Add. Concurrent operations serialize at the coordinator:
commit vs abort vs expiry has one durable winner, returned to all retries.
DRAFT CHOICE: once the original deadline is due, reconcile Prepared to Expired
before accepting a commit; receipt of a queued late packet does not renew it.

## 4. Durable logical record and tombstone

Freeze the required information and semantics, not its physical representation.
**DRAFT CHOICE — field names/grouping:**

| Logical field | Meaning |
|---|---|
| `transaction_id`, `caller` | Opaque string and verified browser/extension identity, scoped to this coordinator/data instance |
| `intent`, `intent_fingerprint` | Validated immutable request sufficient for recovery and replay comparison; URL, supported method, suggested filename/size hints, source/browser download identity and destination intent as applicable |
| `state`, `created_at`, `expires_at`, `transition_at` | Durable handoff phase and original lease/deadline evidence; no reset on retry/restart |
| `browser_disposition` | Confirmation/evidence distinguishing retained, cancelled-for-handoff, or unresolved browser ownership; never fabricate from host exit |
| `engine_task_id` | Optional associated u64; absent is allowed before task materialization, not evidence that Add is safe to repeat |
| `outcome`, `recovery_reason` | Durable terminal result or unresolved recovery condition, sufficient for query and deterministic retries |

Only validated necessary metadata belongs here: no body, profile scraping,
cookies/auth headers by default, arbitrary executable command, or diagnostics.
Existing G2 destination/routing rules remain authoritative and unchanged; this
record does not select a new routing algorithm or reroute an existing partial.

A **tombstone** preserves key, caller, immutable-intent binding, terminal phase,
association (if ever assigned), terminal time/reason, and enough outcome to answer
replays after abort, expiry reconciliation, or task removal. Expired unresolved
intent must retain recovery metadata, not merely a hash that cannot recover the
download. Task removal does not erase handoff history or recreate that task on
query/commit. Secrets and full URLs must not leak into diagnostic logs.
For the draft unknown-key abort case, there is no accepted intent to fingerprint;
record that absence explicitly and reject every later prepare for that key.

**DRAFT CHOICE:** no automatic tombstone garbage collection in the initial
contract. A later bounded retention/compaction policy needs a proven replay
horizon and explicit review; do not invent one in G5 or drop unresolved promises.
This is a logical record only: no new redb table or physical journal format is
proposed. Durable storage location and implementation feasibility remain a gate.

## 5. Expiry, crashes, and task creation boundary

The lease duration is **OPEN (Viktor question; Cino decision)**. No numerical
default, hidden timeout budget, or retry-based renewal is chosen here. Persist
the original deadline so restarting a host/GUI cannot grant a fresh lease.
**DRAFT CHOICE:** on uncertain clock/deadline recovery, block for reconciliation
rather than extend or start. Deadline clock/rollback handling needs implementation
evidence. Committed transactions do not expire back to Prepared.

| Failure boundary | Required recovery |
|---|---|
| Before durable prepare | No acceptance promise; browser keeps handling. Retry same ID if outcome uncertain. |
| Durable prepare, ACK lost | Query/reprepare same ID returns the original intent/deadline. Do not cancel without matching durable ACK; never start from Prepared. |
| Browser cancel fails, completes independently, or is uncertain | Do not commit based on that event. Reconcile browser state; abort only when safe. No assumption that interruption means handoff succeeded. |
| Browser cancelled, extension/host dies or commit request is lost | Keep Prepared/Expired intent recoverable, query same ID after restart, reconcile actual browser disposition. Never orphan-delete or auto-start on expiry; browser might have resumed. |
| Durable commit, reply lost | Query/duplicate commit returns Committed and the existing association or pending reconciliation status. It never repeats Add blindly. |
| GUI crashes during task materialization/association | Recover authoritative commitment and association before accepting new work for that ID; ambiguity blocks automatic Add. An in-memory task ID or successful IPC write is not durable association evidence. |
| Task later removed, old packets replayed | Tombstone returns the recorded outcome; no replacement task. |

An accepted commit is a durable promise to reconcile delivery, not a claim of
Completed download. At most one engine task may be associated with that handoff.
The future implementation must prove a recoverable task-creation/association
boundary before enabling auto-capture. Separate “write commitment; call Add;
write task ID” without recovery evidence has a duplicate-task crash gap and does
not satisfy this freeze. This document does **not** claim the current Engine API
can meet that requirement, and does not design the missing hook or storage.
If feasibility would require an engine schema bump, record the question for
**Cino and stop that thread**; schema remains 2. Do not use this freeze as a
schema migration design or weaken the promise to fit current code.

Whether a lost commit becomes a **user-visible row is OPEN (Viktor question;
Cino decision)**. The inherited user-visible recovery requirement remains;
its presentation might be a row or another explicit recovery surface. This
freeze chooses neither, adds no `HandoffPending` engine state, and makes no
claim that recovery UI exists. Explicit recovery must recheck browser ownership
before starting; no new recovery operation or UI policy is silently added here.

## 6. Host-to-GUI trust and channels

Freeze: local-only IPC; deny remote clients; restrict the endpoint ACL to the
intended current-user coordinator boundary; reject other users, wrong data
instances, unapproved browser/extension callers and invalid messages. Host is a
thin authenticated bridge, never an alternative DB writer. No shell execution
of browser-supplied URL/path. No stdout banners, logs, panic text, progress or
diagnostics: **Native Messaging stdout carries framed protocol replies only**.
Diagnostics use local redacted file/stderr paths; they must not corrupt framing.

**DRAFT CHOICE:** a coordinator-held Windows named pipe, current-user SID ACL,
remote-client rejection and per-instance pairing/authentication are the proposed
mechanism. An unpredictable pipe name alone is not authentication. Bind caller
identity to validated browser/extension allow-lists; do not trust a JSON caller
field. G5 must demonstrate endpoint discovery, anti-spoofing, exact ACL/session
behavior and authenticated bootstrap, bounded framing/validation/rate/timeout
handling, and safe rejection on mismatch. Exact limits, credentials and browser
allow-list IDs are not invented here. Same-user full compromise is outside the
claimed protection; an ACL alone cannot authenticate an extension.

## 7. Review handoff and remaining gates

Viktor reads this document once, without editing it, for three invariants:
opaque string transaction IDs; engine task IDs u64; engine schema stays 2.
Darius then design-reviews operation races, idempotency, tombstones, crash gaps
and ACL/stdout boundaries. Fresh DRAFT CHOICE details require that review;
the freeze is not an implementation PASS. No sub-agent or external message was
sent by this package; Garen relays the committed artifact and results.

Cino decisions needed: expiry duration and whether lost commit recovery creates
a user-visible row. Any discovered need for a schema bump must return to Cino;
none is proposed here. Physical durability/association feasibility, wire encoding,
browser cancellation evidence and G5 trust/bootstrap details remain implementation
gates, not settled historical decisions. PR 4, instrumentation design and G2
routing are unchanged. No tests/builds/GUI captures were run for this Markdown-only
package; no binaries/deliverables were refreshed and no behavior changed.
