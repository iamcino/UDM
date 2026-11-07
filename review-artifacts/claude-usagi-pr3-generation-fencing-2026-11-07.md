# Usagi PR 3: generation fencing and prompt revocation (design note + handoff)

**Date**: 2026-11-07
**Author**: Claude (Usagi architecture role; claim in `note_for_agents.md`)
**Branch**: `claude/usagi-pr3-fencing`, base `main` @ `c04a469`
**Authority**: `zed-engine-safety-implementation-spec-2026-11-07.md` (PR 3 row and state table), PR 1/PR 2 deferred lists, finding F1 in `claude-review-transfer-counters-13b4a9b-2026-11-07.md`. Cino approved implementing PR 3 with the F1 fix on 2026-11-07 (project thread).
**Status**: READY FOR VERIFICATION (revised after the garen-pc run, see §8). The Qwen rebuttal pass is still **PENDING**: Qwen is waiting for quota, so this design has not been challenged yet, and it should be before merge.

## 1. Reconciling the spec with the code as merged

The spec describes a general WriteAuthority with leases, permits, drain and quarantine. That machinery is meant for a world where OS writes can be outstanding independently of worker futures, and where a regrant could overlap them. The merged engine is narrower, and the code is the baseline:

| Spec concept | What the merged engine actually has | PR 3 decision |
|---|---|---|
| Lease per task run | `spawn_task` sets `running`, issues a fresh `CancellationToken`, and spawns one run | **Generation**: `TaskCell.generation` is bumped once per granted run, under the segments lock, only after `running` swaps from false |
| Revoke | `pause/cancel/remove/shutdown` cancel the token | Unchanged signal. **F1 fix**: revocation now actually interrupts what workers wait on (see §3) |
| Drain | `transfer` joins every segment task; `RunningGuard` clears `running` only after `run` returns | Kept, and made explicit as the drain-before-regrant invariant. No new regrant path exists |
| Permit outstanding / unknown write | Segment writes are `tokio::fs` `write_all`/`flush` awaited to completion. Futures are never aborted mid-write, except by runtime teardown at process exit | **Invariant**: only the network read races revocation. A submitted write is always awaited, so a drained run leaves no unknown write |
| Quarantine | No in-process regrant without drain, so quarantine only arises at shutdown when the 6 s wait expires | A run that has not drained is logged as quarantined. It is never regranted because the process exits, and the following `flush_all` checkpoints only synced data (PR 1 proof) |
| Old backing isolated | PR 1 binds each checkpoint to the backing's native identity; PR 2 binds finalize to the held backing | A stale generation cannot install its handle as the checkpoint backing (`open_partial` fence) |

**Persistence and schema:** the generation is **runtime-only**, so there is no schema bump and `SCHEMA_VERSION` stays 2. Three reasons. First, redb takes an exclusive lock, and a second engine on the same DB is refused (existing test `a_second_engine_on_the_same_database_is_refused_cleanly`). Second, process exit ends every write of its runs. Third, recovery trusts only durable checkpoints bound to backing identity (PR 1) and journaled finalize intents (PR 2). A persisted generation would add no fencing that these do not already give across restarts.

## 2. Fence points (where a superseded generation is refused)

`TaskCell::fence(generation)` returns `Error::StaleGeneration { stale, current }`. Each check runs while the segments lock is held, and `spawn_task` bumps the generation under that same lock, so a check and the write it guards cannot straddle a bump.

1. **Coverage**: `mark_finished`, both `seg.done` advances in `run_segment`, and the layout install in `build_plan`.
2. **Partial claim / checkpoint backing**: `open_partial` refuses before it creates, opens or installs `checkpoint_file`, and before it records ownership.
3. **Finalize prepare/commit**: `finalize_file` checks under the persistence mutex plus the record and segments locks, before `finalize::complete` writes the Prepared intent. `recover_finalization` checks under the persistence mutex.
4. **Progress reset**: `reset_progress` returns without resetting or deleting when the run is stale.
5. **Run publication**: after `execute` returns, a stale run exits without `stopped`/`fail`/retry, so it cannot overwrite the current life's state or error.
6. **Byte writes (narrow defense)**: `fence` is checked before each `write_all`. This narrows a window but does not close one. Overlap is already excluded by drain-before-regrant, and the check is documented as defense in depth only.

Checkpoint saves (`persist`, `flush_dirty`, `flush_all`, `persist_staged`) are not run-bound; the supervisor calls them. Fencing therefore sits at the sources of coverage (points 1, 2 and 4), so a snapshot can only contain coverage written by the current generation.

## 3. F1 fix: prompt revocation

`run_segment` previously waited on `net.open` (connect/headers) and on `timeout(stall, body.chunk())` without watching the token. A stalled server therefore held a revoked run open for up to `stall_timeout` (30 s by default). That delayed drain, and with it pause/cancel completion, `remove` reaping and shutdown, past the 6 s shutdown wait.

Both waits now `select!` (biased) against `token.cancelled()`:
- a request that has not opened yet is dropped, which touches no file;
- a body read is abandoned, after which the buffered bytes are flushed and coverage advances (fenced, same generation), as on any cancel.

File writes are deliberately **not** raced; see the invariant in §1.

## 4. Changes

| File | Change |
|---|---|
| `crates/core/src/error.rs` | `Error::StaleGeneration { stale, current }` |
| `crates/core/src/engine/mod.rs` | `TaskCell.generation` + `fence`; generation bump in `spawn_task`; fenced `open_partial`/`finalize_file`/`recover_finalization`; shutdown logs undrained runs; unit test |
| `crates/core/src/engine/task.rs` | `RunCtx.generation`; fenced coverage, layout, reset, publication; cancellable open/body read; unit test |
| `crates/core/tests/generation_fencing.rs` | New deterministic fixtures: gate-held responses, `stall_timeout_secs = 120`, 5 s bounds |

No GUI, transport, store schema or finalize-journal format change. No new dependency.

## 5. Verification

Environment: Linux container, rustc 1.97.0, x86_64-unknown-linux-gnu. This is **not** the Windows reference.

| Check | Result |
|---|---|
| `cargo build -p udm-core --locked` | PASS, no new warnings in touched code |
| `cargo test -p udm-core --locked` | **exit 0**: lib 90 + 1 ignored, e2e 2, g2 9, generation_fencing 4, integrity 9, telemetry 3, regression 6 (123 passed + 1 ignored) |
| New fixtures on this branch | pause drained in 5.1 ms, cancel in 5.1 ms, header-held pause → resume → completed in 22.7 ms, remove reaped in 174 ms; regrant after a released stale round completed with 8/8 segments and the exact bytes |
| **Same fixtures on base `c04a469`** | **4/4 FAIL** (each bound of 5 s not reached). This shows the fixtures detect F1 |
| Fence mutation check (`fence` forced to `Ok`) | both unit tests FAIL; restored → PASS. This shows the tests exercise the fences |
| `cargo fmt --check` | NOT gating: base `main` is already not fmt-clean (`category.rs`); new code follows the surrounding style |
| Native Windows 11 build/tests, release CLI SHA-256 loopback, GUI | **NOT RUN yet**. Requested on garen-pc (§7) |
| H2/H3 runtime | **NOT RUN**. The select points are transport-independent (`NetStack::open`, `Body::chunk`) |

## 6. Remaining risks / deferred

- Tokio file I/O runs in the blocking pool. If a runtime is torn down while a worker sits in `write_all`, that OS write can complete after the future is gone. This happens only at process exit, after `flush_all`, and PR 1's sync-before-commit means such bytes are never claimed as checkpointed. Still, a true pending-I/O registry, the spec's "Permit Outstanding" with an injectable I/O boundary, is **not** built here. It belongs to the fault-harness work (spec PR 5) if it is ever needed.
- The shutdown wait remains 6 s. With F1 fixed it is normally milliseconds; disk-bound drains (slow `write_all`/`flush`) are still unmeasured (orientation §7-D).
- The per-write `fence` before `write_all` is check-then-act, as documented. The guarantee comes from drain-before-regrant.
- The 416 `done >= len` branch the spec calls unreachable is unchanged; that is representation work (PR 4).
- Qwen rebuttal pending.

## 7. Next

Garen/Claude on garen-pc: `cargo test --workspace --locked` with default threads, a release build, a CLI loopback SHA-256 check, and the new fixtures 20× for flake evidence. Then a Darius gate: fence placement against §2, the drain invariant, and Windows pause/cancel/remove/shutdown on a held server. Cino merges.

## 8. Native Windows run on garen-pc (head `486a444`) and the fix it led to

Run by Claude over Remote Control in a separate clone, `C:\projects\UDM-pr3-verify`. `C:\projects\UDM` and `udm-artifacts` were not touched. Toolchain: rustc/cargo 1.99.1 MSVC, Windows 11.

| Step | Result |
|---|---|
| `cargo test --workspace --locked` (default threads) | **PASS**, exit 0: core lib 92 + 1 ignored, e2e 2, g2 10, generation_fencing 4, integrity 9, telemetry 3, regression 6, GUI 2 |
| `generation_fencing` ×20 | **FAIL 18/20**: runs 3 and 14 exited 101 |
| `cargo build --workspace --release --locked` | **PASS**: `udm.exe` 23937536 B, SHA-256 `988fdc4f…e101c`; `udm-cli.exe` 9209856 B, SHA-256 `faaefe6d…2d48b` (built from `486a444`) |
| Release CLI loopback, 8 MiB random file, `--hash sha256:…` over a local PowerShell HttpListener with Range support | **PASS**: exit 0, size and SHA-256 `0917eb3d…47d3b` match |

Passing-run timings: pause drained in 5.1–16.3 ms, cancel in 5.1–11.3 ms, header-held pause → resume → completed in 51.7–119.5 ms, remove reaped in 142.7–185.0 ms. Run 3 also showed one drain/reap of about 1.2 s, still inside the 5 s bound.

**Root cause of the two failures (F2, pre-existing, not a flake).** Both runs that failed call `resume` right after the revoked run's requests reach zero, while that run is still draining: `running` is still set and `stopped()` has not published yet. `resume_task` sets `Queued`, then the draining run's `stopped()` overwrote `Queued` with `Paused`. The resume was lost and the task never restarted. That fits both failing waits: "resumed run completed" (run 3) and "second run holding" (run 14). The race is older than this PR. Before F1 it was much harder to hit, because the drain took up to `stall_timeout`.

**Fix.** `stopped()` no longer overwrites `Queued`. A resume or retry that arrives during drain wins, and the next run is admitted once `running` clears. A terminal state set by the supervisor still wins as before.

**Deterministic regression test.** `engine::task::tests::resume_during_drain_is_not_overwritten_by_stop` holds `running` to model the drain, queues the task, then publishes the stop. It **fails on `486a444`** (state `Paused`) and passes with the fix. On Linux, `cargo test -p udm-core --locked` exits 0 with 124 passed + 1 ignored, and `generation_fencing` passes 20/20. The original 2/20 did not reproduce on Linux in 40 runs, which is why the deterministic test is the oracle.

### Rerun on garen-pc at `b2a48c9`

| Step | Result |
|---|---|
| `cargo test --workspace --locked` | **PASS**, exit 0: core lib 93 + 1 ignored, e2e 2, g2 10, generation_fencing 4, integrity 9, telemetry 3, regression 6, GUI 2 |
| `resume_during_drain_is_not_overwritten_by_stop` | **PASS** |
| `generation_fencing` ×40, default threads, `RUST_BACKTRACE=1` | **PASS 40/40**. Min/max: pause drained 5.1/67.0 ms, cancel drained 5.1/11.5 ms, header-held pause→resume→completed 49.7/120.7 ms, remove reaped 87.7/184.2 ms |

The release binaries were not rebuilt at `b2a48c9`. The only change after `486a444` is to `stopped()` plus a test, and the `486a444` release build and CLI loopback PASS stand as recorded above. Next: Darius gate, then the Qwen rebuttal when quota returns. Cino merges.
