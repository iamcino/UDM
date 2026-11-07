# Usagi PR 2 safe finalize and recovery handoff

Zed, 2026-11-07. Branch `codex/usagi-finalize-pr2`, base `cdea8958e38ed507728228b5ce19977ac19a649d`. Claim `01f3263` was filed before source edits. Implementation `5017e99`; follow-up `16f60a1` adds child-process crash tests only. Garen supplied the source handoff after PR 14 merged Usagi PR 1.

## Implemented transaction

The task holds its partial ownership through finalization. Under the shared persistence mutex and live record lock, capture the claimed backing identity, source and chosen destination, previous destination identity, size, content digest and request context. Sync backing data and durably save a Prepared intent in TaskRecord before altering filesystem names. Native same-directory replacement publishes the final file directly. The destination is never deleted first.

After rename, sync the final file. Unix additionally syncs the parent directory. Commit the Completed record, empty segment layout and Committed intent together in a durable redb transaction. Only then publish Completed into the live record and emit completion events. A failing completion save leaves the live record Prepared. Late failure/state saves retain the intent and do not invent progress proofs from a missing partial.

Overwrite uses Rust's native fs::rename replacement. Fail and UniqueSuffix are selected under the same persistence mutex, which serializes engine finalizations. No backup-rename sequence is involved in this implementation. Source and destination must share a directory. The intent detects destination identity changes between prepare and publication, subject to the documented external namespace race limit.

When the user supplies a checksum and verification is enabled, retain that verified hash in the intent. Otherwise compute a local BLAKE3 digest for recovery evidence. This local digest provides no publisher authentication. Hashing reports Verifying/progress through the existing model.

## Recovery and compatibility

Engine startup and CLI list call Store::recover_finalizations before exposing task states. Explicit retry of a journaled task attempts local reconciliation before any network request. A Prepared transaction whose final backing matches the source identity is hash-verified and adopted. Otherwise a matching source is hash-verified and publication retried only if the old destination expectation still matches. Ambiguous files remain untouched and the task reports Failed. Missing/replaced journaled Completed artifacts become Failed. A correctly restored backing can be reconciled again. Valid committed history uses identity/length checks and avoids another DB commit on ordinary startup.

Manual Move is refused while Prepared; an explicit later destination change drops evidence belonging to the earlier artifact. Cancellation observed before entering the finalize critical section stops publication. Once local transaction publication has begun, it is reconciled to completion or an explicit recoverable error. Remove still waits for the worker to release ownership.

**Schema decision:** schema 2 retains existing v1 tables, tasks and segments while upgrading the marker. Older schema-1 binaries reject this DB instead of ignoring pending intents. Downgrade requires an appropriate pre-upgrade DB copy. Test only on isolated data or a backed-up test copy. Legacy records missing finalization metadata remain readable. Usagi PR 1's legacy-progress policy remains in effect.

## Source scope

- New `crates/core/src/finalize.rs` contains transaction/recovery logic and 14 test entries, including the child harness entry and its four-cut driver.
- TaskRecord journal metadata and Store recovery API/schema migration test.
- Engine finalize/recovery coordination and task finish/retry wiring.
- One CLI list call to the shared recovery API, since list reads Store directly.
- Durability receipt exclusion for journaled finalization and fatal Finalize error classification.
- Dev log, notes and private handoff/manifest.

## Verification

Environment is native Windows build 26300, rustc/cargo 1.99.1, x86_64-pc-windows-msvc. All reported runs are outside the sandbox.

| Check | Evidence |
|---|---|
| Final core suite, default threads | `cargo test -p udm-core --locked --offline`, exit 0, **117/117 PASS** |
| Final workspace suite, default threads | `cargo test --workspace --locked --offline`, exit 0, **119/119 PASS**. Core lib 88, checksum 1, G2 10, integrity 9, privacy 3, regressions 6, GUI locale 2 |
| Release | `cargo build --workspace --release --locked --offline`, exit 0. Candidate built from production implementation 5017e99. Test-only follow-up does not alter engine code |
| Native PE | AMD64 PE signature/machine, 8 MB stack reserve, asInvoker and Common-Controls markers checked |
| CLI release loopback | Exit 0, 131072 bytes, SHA256 feb1e4409d009e0ec502eaabe321f86b5197a881e9b765252ec8a75d6957596d matches served data |
| CLI missing/restored artifact | Move generated payload aside, list reports Failed; restore the same backing, list reports Completed. Isolated data under udm-artifacts/usagi-pr2-cli |
| Old binary guard | PR 1 candidate CLI on the isolated schema-2 test DB returns exit 1 with newer-schema refusal |
| Source checks | git diff --check PASS |

New coverage includes successful replacement, failed prepare commit, all four prepare/rename/metadata/completion cuts, failed completion save, changed destination, altered renamed content, missing committed artifact, collision policies, unknown length, engine-startup adoption, changed request context, native Windows source sharing violation, schema migration and four abrupt child exits. Child exit skips Rust destructors/Store::drop. It proves process-exit recovery at those committed boundaries, not physical power-loss durability.

## Candidate artifacts

Local folder `C:/projects/UDM/udm-artifacts/usagi-pr2-5017e99`. Archive `usagi-pr2-5017e99-portable.zip`. Includes portable marker, licenses and BUILD metadata. Archive entry hashes match staged binaries.

| Artifact | Bytes | SHA-256 |
|---|---|---|
| udm.exe | 23930368 | 07F53EFF30DA5B228D0A6D6146879427AA86BC63969AE1FE8514A021031538DC |
| udm-cli.exe | 9201152 | 25009AF056C5394F606EB973AFCCD82369985D2AD7E6F286F4413BD05032DF84 |
| Portable ZIP | Local archive | 034A46185378F3383357D50F49839CA18C5968F8547191BE83C47CC1F157A20E |

Binary artifacts/logs remain local. Garen can fetch the branch and build on garen-pc. Compare hashes of supplied identical artifacts directly; record independent-build hashes separately.

## Limits and independent review requests

- Windows final-file sync and retained journal do not establish directory-entry durability under physical power loss. There is no portable directory fsync implementation here on Windows. Startup validates the final backing, and pending recovery hashes it. Windows power-loss/VM hard-reset is **NOT RUN**. Unix directory sync implementation is **NOT RUN** in this Windows session.
- Native GUI visual/headless Xvfb QA and Linux Windows cross-build are **NOT RUN**. Existing Slint deprecation warnings remain. Native MSVC release is the build evidence.
- External concurrent junction/namespace mutation remains a path-based check limitation. Committed-history identity/length checks do not detect arbitrary same-length in-place mutation. Pending adoption does verify the stored digest.
- Generation/permit fencing, multi-path and representation gates remain later packages. Application/binary/package naming is unchanged by this PR.
- Hash fallback adds one full sequential BLAKE3 read when no verified user checksum is available. Recovery of large pending files also reads their contents. Measure latency and cancellation responsiveness on the VM.
- Schema 2 and the changed status for missing journaled Completed artifacts are intentional compatibility/behavior choices for review.

Garen should run workspace/default-thread tests, release/CLI checks, native rename failure and startup/retry recovery scenarios on garen-pc. Darius should inspect record publication ordering, completion-save failure, target preservation, collision serialization, schema migration/downgrade protection and Windows namespace durability limits. Verify the new head rather than transferring PR 1 acceptance.

Zed retains source ownership for review corrections. Garen collects VM evidence without source edits, Darius reviews independently, and Cino approves merge. No merge performed.
