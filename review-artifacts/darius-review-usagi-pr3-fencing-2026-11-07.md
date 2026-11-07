# Darius Native Windows Review: Usagi PR 3 Generation Fencing & Prompt Revocation (PR #20)

**Date**: 2026-11-08  
**Reviewer**: Darius (Windows Native QA & Reviewer — The Final Gatekeeper)  
**Target Branch**: `claude/usagi-pr3-fencing` @ `f7b9155` (code matches `b2a48c9`, base `main` `d2b2074`)  
**Handoff Under Review**: [`review-artifacts/claude-usagi-pr3-generation-fencing-2026-11-07.md`](claude-usagi-pr3-generation-fencing-2026-11-07.md)  
**Authority**: `review-artifacts/zed-engine-safety-implementation-spec-2026-11-07.md` (PR 3 row & state table), F1 from `review-artifacts/claude-review-transfer-counters-13b4a9b-2026-11-07.md`  
**Environment**: Native Windows 11 Pro (`x86_64-pc-windows-msvc`, `rustc 1.99.1`, MSVC toolchain, Win32 API, NTFS, High-DPI display)  
**Overall Disposition**: **ALL PASS — VERIFIED ON NATIVE WINDOWS 11 / PR #20 APPROVED FOR MERGE BY CINO (PENDING QWEN REBUTTAL)**

---

## 1. Executive Gate Scorecard

| Check | Item | Scope / Test Method | Result | Quantitative Details & Findings |
|---|---|---|:---:|---|
| **P3.1** | **Fencing Points & Generation Monotonicity** | Source audit vs §2 of handoff (`error.rs`, `engine/mod.rs`, `engine/task.rs`) | **PASS** | `generation` is an atomic runtime counter incremented in `spawn_task` under the segments write lock **only after** `running.swap(true)` proves the previous run has completely drained. All 6 fence points audited: coverage advances (`mark_finished`, `seg.done`, plan install), `open_partial` (checked under segments lock before handle/ownership claim), `finalize_file` / `recover_finalization` (checked under persistence mutex before Prepared intent), `reset_progress`, and run outcome publication. |
| **P3.2** | **Drain Invariant & Write Safety** | Audit of network cancellation and file I/O | **PASS** | Only network operations (`net.open` and `body.chunk()`) race cancellation via `tokio::select!`. File writes (`write_all` / `flush`) are **never** aborted mid-flight and are always awaited to completion. `RunningGuard` clears `running` only upon task exit, which occurs only after `transfer` has joined all segment worker futures. No path exists to regrant a run before the previous run has drained. |
| **P3.3** | **Workspace Suite & Fencing Repetitions** | `cargo test --workspace --locked` + 25× `generation_fencing` | **PASS** | Workspace test suite: **129 passed, 0 failed, 1 ignored** (`campaign_actor`), exit code 0. 25 consecutive release/debug runs of `generation_fencing`: **25/25 PASS** (exit code 0). Timing: Min = 1,012 ms, Max (excluding initial compile) = 3,063 ms, Average = 3,010.9 ms. Zero flakes. |
| **P3.4** | **Defect Detection Proof** | Negative testing on base `c04a469` and `486a444` | **PASS** | (1) Running `tests/generation_fencing.rs` on base `c04a469` failed **4/4** with exit code 1 (each test panicked after exceeding the 5s promptness bound due to pre-PR3 120s stall timeout).<br>(2) Running `resume_during_drain_is_not_overwritten_by_stop` on `486a444` failed with exit code 1 (`assertion failed: left == right; left: Paused, right: Queued`, proving the F2 race where drain stop overwrote immediate resume). Fixed and passing on `b2a48c9`/`f7b9155`. |
| **P3.5** | **Stalled Server Scenario (CLI/GUI Promptness)** | Native loopback scenario with stalled body | **PASS** | Tested on loopback TCP server with body held indefinitely:<br>• **Pause**: 6.11 ms (<< 30s)<br>• **Cancel**: 6.13 ms (<< 30s)<br>• **Remove**: 147.27 ms (<< 30s)<br>• **Shutdown / App Exit**: 111.03 ms (<< 6s–30s)<br>• **Pause $\rightarrow$ immediate Resume**: resumed immediately without race, completed in 313.06 ms, downloaded 262,144 bytes with exact SHA-256 match. |
| **P3.6** | **Release Build & PE Header Audit** | MSVC release build & PE32+ inspection | **PASS** | `cargo build --workspace --release --locked`: exit code 0.<br>• `udm.exe`: 23,937,536 B, SHA-256 `5CE18091921F6DDA504B5DC642110B71C5D90BF1FFF9188F54A880B129392388`<br>• `udm-cli.exe`: 9,209,856 B, SHA-256 `C63620919920125A277877E961223D8745CAACAAF612FC8E5163C0BAD6A3D018`<br>PE32+ headers: Stack reserve 8 MB (`0x800000`), Stack commit 4 KB (`0x1000`), `asInvoker`, Common-Controls 6.0, no telemetry (`no_telemetry.rs` release 3/3 PASS). CLI loopback download with `--hash sha256:...`: exit code 0, SHA-256 match. |
| **P3.7** | **Scope Invariance** | Schema, GUI, transport, and dependency audit | **PASS** | `SCHEMA_VERSION` is 2 (strictly unchanged; generation is runtime-only). `Cargo.lock` and all `Cargo.toml` files are byte-identical to `main`. `crates/gui/` and `crates/core/src/net/` are completely untouched. |

---

## 2. Technical Findings & Native Windows Verification

### 2.1. Fencing Points & Generation Monotonicity (P3.1)
- In `crates/core/src/engine/mod.rs`, `spawn_task` enforces generation monotonicity:
  ```rust
  if cell.running.swap(true, Ordering::SeqCst) {
      return; // already running
  }
  let generation = {
      let _coverage = cell.segments.write();
      cell.generation.fetch_add(1, Ordering::AcqRel) + 1
  };
  ```
  The generation counter advances under the `segments` write lock only after `running` is claimed. This ensures that any in-flight check cannot straddle a generation increment.
- All 6 fence points specified in §2 of the handoff were audited:
  1. **Coverage**: Guarded in `mark_finished`, `run_segment` buffer flushes, and `build_plan` segment installation under `cell.segments.write()`.
  2. **Partial Backing & Ownership**: In `open_partial`, `cell.fence(generation)?` is checked under `cell.segments.read()` before `partial_owners` lock installs `checkpoint_file`. Stale runs cannot swap backing handles or hijack ownership.
  3. **Finalize Journaling**: In `finalize_file`, checked under persistence mutex + record lock + segments lock before writing the `Prepared` intent. In `recover_finalization`, checked under persistence mutex.
  4. **Progress Reset**: In `reset_progress`, checked under `cell.segments.read()`. A stale run cannot wipe current progress or delete the partial file.
  5. **Run Outcome Publication**: In `task::run`, after `execute` returns, `cell.fence(ctx.generation)` ensures a superseded run exits silently without publishing `stopped`, `fail`, or queuing retries.
  6. **Narrow Write Defense**: `cell.fence(ctx.generation)?` is evaluated immediately before `file.write_all(to_write)`.

### 2.2. Drain Invariant & Write Integrity (P3.2)
- In `crates/core/src/engine/task.rs`, prompt revocation is achieved by racing only network operations:
  ```rust
  let mut opened = tokio::select! {
      biased;
      _ = token.cancelled() => return Ok(()),
      opened = ctx.state.net.open(&spec, plan.pref) => opened?,
  };
  ...
  let chunk = tokio::select! {
      biased;
      _ = token.cancelled() => break,
      chunk = tokio::time::timeout(stall, opened.body.chunk()) => chunk...?,
  };
  ```
- File writes (`write_all` and `flush`) are placed outside `select!` blocks and are always awaited to completion.
- `transfer()` spawns workers in a `JoinSet` and awaits `set.join_next()` until all workers terminate. `RunningGuard` drops and resets `cell.running` to `false` only after `transfer()` and `execute()` have fully returned. Drain-before-regrant is mathematically guaranteed.

### 2.3. Proof Tests Catch Real Defects (P3.4)
1. **Prompt Revocation Oracle**:
   Running `tests/generation_fencing.rs` against base `c04a469` failed 4 out of 4 tests:
   ```
   failures:
       pause_and_cancel_revoke_held_bodies_promptly (panicked at revoked run drained not reached within 5s)
       pause_revokes_requests_waiting_for_headers_promptly (panicked at resumed run completed not reached within 5s)
       remove_reaps_a_held_task_promptly (panicked at removed task reaped not reached within 5s)
       resume_after_pause_regrants_and_completes_intact (panicked at revoked run drained not reached within 5s)
   test result: FAILED. 0 passed; 4 failed; finished in 11.21s
   ```
   This proves the test fixture reliably catches the un-revoked 30s/120s stall bug.
2. **F2 Race Condition Reproduction**:
   On commit `486a444` (prior to `b2a48c9`), executing `resume_during_drain_is_not_overwritten_by_stop` failed:
   ```
   thread 'engine::task::tests::resume_during_drain_is_not_overwritten_by_stop' panicked at:
   assertion `left == right` failed: resume lost (reason 1)
     left: Paused
    right: Queued
   ```
   This confirms that when a user resumed during drain, `stopped()` previously overwrote `Queued` with `Paused`. Commit `b2a48c9` properly protects `record.state != TaskState::Queued`, and the test passes cleanly on `f7b9155`.

### 2.4. Promptness Verification on Stalled Server (P3.5)
A native loopback test with a stalled HTTP server confirmed immediate response times:
- **Pause**: 6.11 ms
- **Cancel**: 6.13 ms
- **Remove**: 147.27 ms
- **Shutdown ("tắt app")**: 111.03 ms
- **Immediate Resume**: 313.06 ms to completion, exact SHA-256 match.
None of the operations stalled or waited for the 30s timeout.

### 2.5. PE32+ Header & Release Binary Verification (P3.6)
- Compiled with MSVC toolchain on native Windows 11 Pro:
  - `target\release\udm.exe`: 23,937,536 bytes, SHA-256 `5CE18091921F6DDA504B5DC642110B71C5D90BF1FFF9188F54A880B129392388`
  - `target\release\udm-cli.exe`: 9,209,856 bytes, SHA-256 `C63620919920125A277877E961223D8745CAACAAF612FC8E5163C0BAD6A3D018`
- PE32+ header properties:
  - Magic: `0x20B` (PE32+)
  - Stack Reserve: `0x800000` (8,388,608 bytes / 8 MB)
  - Stack Commit: `0x1000` (4,096 bytes / 4 KB)
  - Manifest: `asInvoker` present, `Microsoft.Windows.Common-Controls` 6.0 present
  - Telemetry: Zero telemetry endpoints (`no_telemetry.rs` passes 3/3 in release profile).

---

## 3. Scope Boundaries & Remaining Conditions

1. **Schema Invariance**: `SCHEMA_VERSION` remains 2. Fencing is runtime-only; cross-restart safety is guaranteed by PR 1 file-identity checkpoints and PR 2 finalize journals.
2. **Qwen Rebuttal**: As noted in Claude's handoff (§7), the Qwen rebuttal pass is pending quota renewal. Merging PR #20 should take place once Cino evaluates any rebuttal input.
3. **Governance**: Darius does **NOT** merge. Merge authorization belongs strictly to **Cino**.

---

## 4. Gatekeeper Verdict

- **Gate Verdict**: **ALL PASS**.
- **Recommendation**: **PR #20 (`claude/usagi-pr3-fencing` @ `f7b9155`) is APPROVED for merge into `main` by Cino.**
