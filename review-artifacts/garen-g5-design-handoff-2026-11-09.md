# G5 design handoff — browser-handoff implementation, slice 1 (coordinator core)

Garen, 2026-11-09. Branch `garen/g5-handoff-core`, base canonical main
`25f0d6f`, claim `92fa763`. Authority: the accepted freeze
`review-artifacts/zed-ipc-handoff-freeze-2026-11-08.md` (Zed; accepted by
Cino 2026-11-08, on main since `c73cca1`) and Cino's overnight order
2026-11-09 02:26 +07 (Garen coordinates and executes all remaining packages;
GitHub flagged — work proceeds on the local canonical tree, public results
merge to GitLab). This document settles the adapter details the freeze
deferred to G5 (Darius freeze-review findings F-02 and F-03) and proves the
one feasibility gate the freeze left open (§5, task-creation boundary).
It does not reopen any frozen invariant: transaction IDs stay opaque
strings, engine task IDs stay `u64`, `SCHEMA_VERSION` stays 2.

## 1. What slice 1 is, and is not

Slice 1 (this branch) implements the coordinator as a core library
(`crates/core/src/handoff/`) plus the minimal engine hook it needs, with
gate tests. Slice 2 (separate branch) implements the transport: the Windows
named-pipe server in the GUI process, the `udm-host` Native Messaging
bridge binary, browser registration (HKCU manifests, disclosed opt-in per
AGENTS §7), and end-to-end tests with a real browser profile. G4 (extension
UI) builds on the wire contract in §2 below and may start from this
document without waiting for slice 2 code.

## 2. F-02 settled — wire discriminator and intent fingerprint

**Wire format.** Every protocol message is one JSON object.

- Request: `{ "v": 1, "op": <op>, "tx": <transaction_id>, ... }` where
  `<op>` is exactly one of `prepare`, `commit`, `abort`, `query`.
  `prepare` adds `intent` (below); `commit` adds
  `confirm: { "browser_cancelled": true }`; `abort` adds
  `confirm: { "browser_retains": true }`. There is deliberately **no
  caller field**: caller identity is established by the transport (§3)
  and never trusted from the payload (freeze §6).
- Reply: `{ "v": 1, "op": <echo>, "tx": <echo>, "status": <status>, ... }`
  where `<status>` is one of `prepared`, `committed`, `aborted`,
  `expired`, `not_found`, `conflict`, `recovery_required` (the freeze §3
  vocabulary; `unavailable` is produced by the transport when the
  coordinator cannot be reached at all, never by the coordinator itself).
  Replies to a successful association add `task_ref`: the engine task ID
  as a **decimal string**, so the full `u64` range survives JavaScript
  numbers (freeze §2.2 draft choice, adopted). Replies about a Prepared
  transaction add `expires_at` (milliseconds since the Unix epoch).
- `v` is the wire-contract version. It is independent of the engine DB
  schema version (freeze §2.3). A peer sending any other `v` is rejected
  by the transport before the coordinator is consulted.

**Intent and fingerprint (freeze §3 draft choice, adopted and pinned).**
The validated intent is exactly:

```json
{
  "url": "https://example.test/file.bin",
  "method": "GET",
  "filename_hint": "file.bin" | null,
  "size_hint": 12345 | null,
  "browser_download_id": "opaque browser-side download identity",
  "dest_dir": "absolute destination intent" | null
}
```

Only `GET` is supported in v1; any other method fails validation at
`prepare` (no record is written). The URL must parse and use `http` or
`https`. No field is normalized beyond method upper-casing and the
engine's own URL validation at Add time: differences that survive are
material by definition (freeze §3).

The fingerprint is `SHA-256` (hex) over the intent's canonical JSON:
keys in alphabetical order (`browser_download_id`, `dest_dir`,
`filename_hint`, `method`, `size_hint`, `url`), no insignificant
whitespace, strings JSON-escaped. Because the canonical form is produced
from the validated struct — never from raw request bytes — any two
requests with equal fingerprints have equal validated intents, and G4/G5
implementations match bit-for-bit by construction.

## 3. F-03 settled — endpoint, discovery, pairing

- The coordinator lives in the GUI/engine process (freeze §2.4: one
  coordinator owns the engine DB). It serves a Windows named pipe named
  `\\.\pipe\udm.handoff.<user-SID>` where `<user-SID>` is the current
  user's SID string (e.g. `S-1-5-21-...`). The name is deterministic per
  user — that is the discovery mechanism; no rendezvous file is needed.
  The name is **not** a credential (freeze §6).
- The pipe DACL grants access to the current user's SID only; remote
  clients are rejected (`PIPE_REJECT_REMOTE_CLIENTS`). A different user
  on the same machine cannot connect; a different data-directory instance
  fails pairing (next point).
- **Pairing.** At startup the coordinator generates a random 256-bit
  pairing secret and stores it in `<data root>/handoff/pairing.key`
  (file ACL: current user only), replacing it on every coordinator start.
  The host reads the same file and presents the secret in its first
  frame on the pipe, together with its caller identity
  (`chrome:<extension-id>` or `firefox:<extension-id>`). The coordinator
  accepts the connection only if the secret matches the live instance
  and the caller is on the configured allow-list; the caller identity
  for every subsequent frame on that connection is the one established
  at pairing, never a per-message field. This binds a connection to one
  coordinator instance and one data directory: a stale host talking to a
  restarted coordinator, or a host pointed at another instance's data
  directory, fails pairing instead of reaching the wrong engine DB.
- The host's own caller identity is fixed by its registration: separate
  Native Messaging host names per browser (`pw.cino.udm.handoff.chrome`,
  `pw.cino.udm.handoff.firefox`), each manifest allowing exactly one
  extension ID, so the browser itself enforces which extension can start
  the host (freeze §6: an ACL alone cannot authenticate an extension;
  the browser's `allowed_origins` / `allowed_extensions` binding does).
- Bounds (transport, slice 2): frame length cap 1 MiB, one outstanding
  request per connection, 5 s frame read timeout, JSON validated before
  dispatch. Native Messaging stdout carries framed protocol replies
  only; host diagnostics go to a redacted local log file.

## 4. The §5 feasibility gate — commit/task association without a schema bump

The freeze (§5) rejects a naive "write commitment; call Add; write task
ID" sequence: a crash between Add and the association write can duplicate
the task, and no recovery evidence exists. It also forbids solving this
with a schema bump (a bump, if truly required, goes back to Cino).

**The gate is satisfiable inside schema 2**, using the codebase's own
precedent: PR 4 added `representation_bound` to `TaskRecord` as an
additive `#[serde(default)]` optional field without bumping
`SCHEMA_VERSION`. Slice 1 adds the same kind of field:

- `TaskRecord.handoff_tx: Option<String>` (`#[serde(default)]`, `None`
  on every legacy row) and the matching `AddRequest.handoff_tx`.
  `Engine::add` writes the marker into the record **in the same durable
  `put_task` that creates the task** — the marker and the task are one
  atomic store write, not two.
- `Engine::task_by_handoff(tx) -> Option<u64>` scans the store for the
  marker. The marker is the recovery evidence the freeze requires.

Commit then runs as a recoverable protocol at the coordinator:

1. Persist the commitment (`state = Committed`,
   `association_pending = true`, disposition =
   `cancelled-for-handoff`) to the handoff journal and fsync —
   **before** any engine call and before reporting success
   (freeze §5: persist the commitment first).
2. Materialize: if `task_by_handoff(tx)` returns an ID, that is the
   association (a previous attempt already Added). Otherwise call
   `Engine::add` once with the marker set, then persist the association
   (`engine_task_id`, `association_pending = false`).
3. Recovery (coordinator start, and any later commit retry) re-runs
   step 2 for every `Committed` record still pending association. A
   crash between the engine's durable Add and the journal's association
   write heals by marker lookup; a crash before Add leaves no marker,
   so exactly one Add happens. **At most one engine task can ever be
   associated with a handoff**, and a duplicate `commit` returns the
   recorded association without touching the engine.
4. If the engine is unavailable during materialization, the commitment
   stays durable and pending; `query` reports `recovery_required`, and
   nothing auto-starts. This is the freeze's "durable promise to
   reconcile delivery", not a claim of a completed download.

The journal itself is a single JSON document at
`<data root>/handoff/records.json`, replaced atomically (write temp
file, fsync, rename) on every transition — the same discipline as the
PR 2 finalize journal. Tombstones (freeze §4) are records in terminal
states, retained indefinitely in v1; the unknown-key abort tombstone
records the *absence* of an accepted intent explicitly
(`intent = null`, `fingerprint = null`) and rejects every later
`prepare` for that (caller, transaction) key.

## 5. The two OPEN owner decisions — deliberately not decided here

Freeze §5/§7 reserve two decisions to Cino. Slice 1 takes neither:

- **Lease duration.** The coordinator takes `lease` as a required
  configuration parameter; the library ships **no default**, and tests
  inject explicit values. The production value must be chosen by Cino
  before slice 2 wires the coordinator into the GUI (the freeze
  suggested considering 30 s / 60 s; Garen's recommendation, for the
  report: 60 s — the browser-cancel confirmation round-trip involves a
  browser-side cancel that can be slow, and an expired prepare costs a
  recovery flow while a longer lease costs nothing but patience).
- **Lost-commit presentation.** Slice 1 exposes `recovery_required`
  through `query` and nothing else: no engine `HandoffPending` state
  (forbidden by the freeze) and no GUI surface. Whether the GUI later
  renders coordinator recovery entries as rows in the task list (a
  GUI-side presentation of coordinator records, not engine tasks) or as
  a dedicated recovery surface is Cino's call, needed before G4/G5
  slice 2 UI work.

## 6. Coordinator semantics checklist (against freeze §3)

- `prepare`: validate → fingerprint → durable record before ACK; same
  key + identical intent returns current state and the **original**
  deadline (no renewal); same key + different intent → `conflict`,
  no mutation, even after termination; prepare against an abort
  tombstone → `conflict`.
- `commit`: only from `Prepared`, only with the browser-cancelled
  confirmation; against `Aborted` → `conflict`; unknown key →
  `not_found` (never implicitly prepared); against an expired
  `Prepared` → the record reconciles to `Expired` and the reply is
  `recovery_required`, no automatic start.
- `abort`: before commitment, requires the explicit
  browser-retains-download confirmation, else the recovery intent is
  retained and the current state is returned; after `Committed`, the
  recorded state is returned and the engine task is left alone (abort
  is not engine Cancel/Remove); abort of an unknown key writes the
  abort tombstone.
- `query`: read-only — never creates, starts, or renews; materializes
  expiry before reading; a pending association reads
  `recovery_required`.
- Namespace: every lookup is by (caller, transaction); another caller
  cannot observe or mutate the transaction (for them it is
  `not_found`).
- Expiry reconciliation is serialized with commit/abort under the
  coordinator lock: one durable winner, returned to all retries
  (freeze §3).

## 7. Tests (slice 1 gates, `crates/core/tests/handoff_gates.rs`)

Prepare persistence + replay (same deadline, no second record);
conflict on changed intent; caller isolation; commit happy path with
exactly one Add; commit without the cancellation confirmation refused;
the crash-gap pair (marker found → no second Add; marker absent →
exactly one Add) driven through coordinator reopen; duplicate commit
after association returns the recorded `task_ref` and never re-Adds,
even after the engine task is removed; expired commit →
`recovery_required` with zero Adds; abort tombstone blocks a delayed
prepare; abort after commit leaves the task alone; abort without the
retains confirmation preserves the recovery intent; query never
mutates; journal file round-trip across reopen, including the
intent-less tombstone; legacy `TaskRecord` JSON without `handoff_tx`
deserializes with the marker `None` (schema-2 compatibility); real
`Engine` integration: `add` with the marker, `task_by_handoff`
round-trip.

## 8. Non-goals of slice 1

No pipe, host binary, registry writes, GUI changes, Slint changes,
updater or rename work. No telemetry (the coordinator logs nothing off
the machine; journal contents stay in the user data directory). No
schema bump, no new redb table. SCHEMA_VERSION remains 2.

## Slice 2 addendum (2026-11-09, branch garen/g5-handoff-transport)

- **Wire status erratum:** the reply `status` strings are the kebab-case
  serde forms of `HandoffStatus` - `prepared`, `committed`, `aborted`,
  `expired`, `not-found`, `conflict`, `recovery-required`, plus the
  transport-produced `unavailable`. Section 2 above wrote two of them with
  underscores; the coordinator's serialization is the single source of
  truth and G4 implements against these forms.
- **Serialization guarantee (answering Shen's condition on the slice 1
  invariant read):** every coordinator operation, including materialization
  and the open-time recovery pass, runs under the coordinator's single
  lock, and materialization is only ever invoked with that lock held. The
  marker lookup-then-Add sequence cannot interleave inside the one
  coordinator a data instance may have, so at-most-one-task holds against
  concurrent commits as well as sequential crash recovery. Locked by the
  gate test `concurrent_duplicate_commits_add_exactly_once`.
