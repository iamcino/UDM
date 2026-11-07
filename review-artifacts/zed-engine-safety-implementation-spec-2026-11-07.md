# UDM engine safety implementation spec

## Product and engine naming

Owner decision 2026-11-07. The software is **Universal Download Manager (UDM)**.
Use **UDM** in prose and `udm` for applicable technical identifiers. Its desktop
binary is `udm` and CLI binary is `udm-cli`. After this upgrade the core engine
is **Usagi**, with `usagi` as its technical name.

The audited implementation below is the current `udm-core` package. Plan its
technical rename as an explicit migration item alongside the engine upgrade,
covering Cargo dependencies, imports, build/test commands, CI and documentation.
Record the final package and API mapping in the implementation handoff. Software
documentation must distinguish Universal Download Manager (UDM) from its Usagi
core engine and describe whether a referenced implementation is current or planned.

Zed, 2026-11-07. Baseline audited at main 56a386f. Owner-approved design direction from the architecture discussion. This document defines implementation and acceptance work. Source ownership must be claimed in note_for_agents.md before implementation. Zed owns critical engine architecture and integration, Darius owns independent Windows verification, and Cino owns merge decisions.

## Contract

Reuse within a running session requires acknowledged coverage, compatible representation evidence and drained overlapping writes. Recovery after crash additionally requires a durable checkpoint bound to the backing file generation, identity and request context. Integrity and durability are independent. Timeout and generation quarantine do not resolve outstanding I/O. Finalization preserves the old destination on replacement failure and recovers idempotently across rename and completion-record boundaries. Multi-path remains gated until the safety acceptance matrix passes.

The current engine has no central chunk enum to remove. Migration introduces explicit axes around SegmentState.done/finished and TaskRecord hashes. Keep existing records readable, but do not relabel legacy progress as proof of the new durability protocol. Choose and document a conservative legacy resume policy before enabling the new record format. No unbounded memory structures or unused migration types.

## Source mapping

| Area | Current entry point | Required change |
|---|---|---|
| Progress | engine/task.rs run_segment, mark_finished | Write receipts and separate acknowledged versus checkpointed coverage |
| Persistence | engine/mod.rs persist, persist_staged, flush_dirty, flush_all | Capture an exact coverage snapshot, sync data for that snapshot, then persist it durably |
| File ownership | engine/mod.rs open_partial, partial_key | Preserve existing task ownership and add backing generation/identity binding |
| Cancellation | task.rs transfer, run_segment, RunningGuard | Track actual outstanding writes through revoke, drain and quarantine |
| Finalize | task.rs finish | Durable prepare record, safe platform replacement and idempotent completion recovery |
| Recovery | EngineBuilder::build, Store::recover_interrupted | Validate generation, identity, context and finalization milestones before trusting coverage |
| Representation | ProbeInfo::validator, validate_response, RequestSpec | Strong validator policy, actual encoding gate and raw effective target context |
| Budget | settings, supervisor, worker buffers | Bound total in-flight bytes, permit count and queue depth |

## State transitions

Only WriteAuthority mutates the authoritative range coverage and permit registry. Workers produce data and write outcomes. Implement that authority using existing coordination where possible. A dedicated single writer thread is optional.

| Object and state | Event and precondition | Result |
|---|---|---|
| Lease Granted | Revoke | Revoking, prohibit new permits atomically with revocation |
| Lease Revoking | Begin drain | Draining, continue ingesting valid existing-permit completions |
| Lease Draining | All relevant physical writes conclusively ended | Drained, compute reusable and regrantable intervals |
| Lease Draining | Timeout with unresolved write | Quarantined, retain permit and generation references |
| Lease Drained | Release | Released, eligible intervals may be regranted |
| Permit Issued | OS write submission | Outstanding, retain buffer/handle until physical completion |
| Permit Outstanding | Exact terminal completion | Resolve once, validate bounds and account actual bytes |
| Permit Outstanding | Timeout or ambiguous cancel | Remain unresolved/outstanding, mark affected coverage Suspect |
| Permit Resolved | Duplicate completion | Idempotent, no coverage or counter change |
| Generation Active | Drain cannot complete | Quarantined, retain backing and handles, prohibit new writes |
| Generation Quarantined | Late valid physical completion | Retire matching old resources, leave current coverage unchanged |
| Generation Quarantined | All permits ended and owned handles closed | Close, then permit cleanup under retention policy |
| Chunk Missing | Valid write completion | Acknowledged for exactly the confirmed subrange |
| Chunk Acknowledged | Ambiguous overlapping write or invalidation | Suspect, remove from reusable coverage |
| Chunk Unchecked | Hash verifies under matching context and content version | Verified, durability unchanged |
| Chunk Verified | Mutation or representation invalidation | Invalidate verification before reuse |
| Chunk Volatile | Exact acknowledged snapshot synced successfully | DataFlushed for that snapshot |
| Chunk DataFlushed | Matching durable DB transaction succeeds | Checkpointed for that generation and sequence |

Acknowledged intervals may coexist with outstanding writes to disjoint intervals. Reuse/regrant must exclude every overlapping unresolved write. A revoked lease's valid permit may still produce usable completion during drain. Validate permit ownership and its issuance epoch, rather than rejecting every completion because the coordinator epoch advanced. Unknown is a diagnostic outcome, not a terminal OS completion.

Represent integrity, coverage and durability independently. Do not infer Verified from a successful write or Checkpointed from a successful hash. Bind hash evidence to the interval/content version it examined. Do not allow later writes to retain stale hash evidence.

## Checkpoint protocol

1. Capture generation, request/representation context and exact acknowledged interval snapshot S. Ensure no outstanding overlapping writer can invalidate S.
2. Flush all relevant userspace buffers. Await physical write completion for S, then sync_data or sync_all using the handle for the same backing file. Determine platform guarantees explicitly.
3. Commit S with its generation, file identity, context, verification evidence and monotonic checkpoint sequence using durable redb persistence.
4. Publish the checkpoint result for S only. Later received counters or acknowledged intervals must not leak into that checkpoint.

Every persistence path, including pause, cancel, retry, shutdown and background flush, must respect this ordering for progress it records. A sync failure prevents advancement of durable coverage. Previously acknowledged session coverage may remain acknowledged if its actual writes are conclusive. Previously valid durable coverage remains unless new evidence invalidates it. DB errors do not promote new durable intervals.

Recovery trusts only successfully committed compatible checkpoints. File identity detects a backing mismatch, subject to filesystem limitations. It does not detect every mutation in place. Per-part digests require revalidation when used to detect external changes. Freeze suspect or mismatched data before deciding whether to re-fetch or quarantine it.

## Safe finalize and replace

Stages are DataFlushed, IntegritySatisfied, ReadyToFinalize, RenameApplied and CompletionRecorded. IntegritySatisfied records whether policy required a hash and which evidence passed. Optional checksum behavior remains explicit.

Persist a durable prepare record with transaction id, generation/file identity, source path, intended destination, conflict policy and evidence. Keep partial ownership until the durable completion record succeeds. A path match alone never authorizes adopting an existing final file.

Use a platform replacement primitive that preserves the destination on failure when the filesystem and API provide the required guarantee. POSIX same-filesystem replacement and Windows replacement need separate verified implementations. Directory/metadata durability support and limitations must be recorded per platform. If a backup transaction is used, journal the exact backup path and phases, retain the backup until completion commits, and recover without deleting an unrelated destination. Deny cross-volume replacement or use a separately specified transaction.

| Crash observation | Recovery |
|---|---|
| Prepare exists, source exists, final unchanged | Validate identities and evidence, then retry or report recoverable conflict |
| Final absent, tracked backup exists | Restore tracked backup or complete the prepared transaction according to validated state |
| Final exists, completion absent | Adopt only with transaction identity/evidence or successful verification under policy |
| Completion exists, final absent/mismatched | Report missing/suspect artifact, retain recoverable data |
| Final and backup exist, transaction unresolved | Verify transaction participants, commit or restore under policy, preserve ambiguous files |

## Representation and request policy

Preserve original user input separately from the actual request target emitted by the HTTP stack. Keep signed path/query semantics. Identity uses structured, unambiguous fields, including origin, method, effective target and relevant credential/header scopes. Credential scope identifiers must track changes that can affect representation without logging secrets.

Gate new multi-path assembly on a matching strong validator or trusted per-part manifest. Same connection/session and final checksum alone are insufficient. Reject weak ETag as If-Range. Last-Modified needs its own qualified policy. Disable automatic decompression on segment readers and verify actual Content-Encoding. Validate supported 206 unit/start/end/total and exact body length before accepting coverage. A full 200 must never be appended at an old offset. Existing safe full-body restart remains a separate path.

416 never adds coverage or bypasses finalization. The existing done>=len branch after 416 is unreachable after the worker's earlier completed-segment return. Replace it with explicit range/context evaluation and a regression fixture.

## PR sequence and gates

| PR | Scope | Required gate |
|---|---|---|
| 1 | Durable progress primitive and checkpoint compatibility | All progress paths obey exact-snapshot data sync before DB commit, sync and DB failures covered |
| 2 | Safe replacement and finalize recovery | Failure preserves prior destination, crash boundaries recover idempotently |
| 3 | Permit, lease and generation ownership | Unknown writes retain permits, no overlapping regrant until drained, old backing isolated |
| 4 | Representation and encoding gates | Weak validator and changed context cannot authorize new multi-path merge |
| 5 | Cross-component fault chains | All combined chains below pass deterministically |
| Later | Adaptive dual-stack scheduler | Safety gates, resource budgets and measured path benefit pass before activation |

Each PR includes its own necessary fault fixtures. PR 5 combines them. Avoid postponing all failure testing until PR 5. Test count is a regression inventory, not a fixed target that prevents adding coverage.

## Fault harness requirements

Use an injectable I/O/store boundary to schedule write submission, partial completion, sync result, DB commit and rename/replace outcomes. A fake I/O pending operation remains pending independently of worker future cancellation. Provide deterministic barriers for concurrent flush, pause and cancel. Record submitted/completed permit ids and exact backing identity to assert the oracle without sleep-based ordering.

Persistence cut tests reopen from the last durable model snapshot. Real filesystem subprocess-kill tests complement the model. Process termination is not proof of OS crash or power-loss behavior. Windows QA verifies actual replacement and handle behavior on NTFS.

Mandatory chains cover revoke → timeout → valid late completion → data sync → checkpoint → restart, drain failure → quarantine → distinct backing → old late write, prepare replace → crash at each phase → restore/adopt, Verified+Volatile → crash, and Checkpointed+Unchecked → recovery → policy verification. Also cover duplicate completion, wrong permit/epoch/generation, short writes, ENOSPC, sync failure, store failure, existing unrelated final, 416, encoding mismatch and representation changes.

## Baseline test evidence and flake investigation

At 56a386f the sandbox run stopped with 63 lib PASS and four failures. Exact tests were category::tests::missing_root_is_created_under_a_plain_ancestor, category::tests::plain_dir_verification_accepts_a_real_tree, category::tests::missing_root_beneath_a_junction_is_refused_before_creation and paths::tests::discover_yields_a_writable_layout. Outside sandbox with --test-threads=1, all 96 core tests passed, including loopback checksum and store-failure injection.

Both environment and thread count changed. Cause is not isolated. Before declaring stability, compare sandbox/default, sandbox/single, outside/default and outside/single under recorded temp paths and environment. Start with focused batches of 100 repetitions and retain per-run results, failing seed/order and permission diagnostics. Broaden to 1000 only where evidence warrants. Keep current reports separate from the existing G2 timing flake. No completed repetition campaign or power-loss test is claimed by this spec.

## Handoff

This is documentation preparation only. No engine implementation or source claim is made by this document. Next is an explicit engine implementation claim with a current base SHA and compatibility policy. Darius verifies resulting Windows candidates independently. Multi-path activation and merge remain separate owner gates.
