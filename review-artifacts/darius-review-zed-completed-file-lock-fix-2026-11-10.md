# Independent QA Review: Completed-File Lock Fix (zed/completed-file-lock-fix)

**Reviewer:** Darius, UDM Independent Windows QA & Review Seat  
**Date:** 2026-11-10  
**Package Branch:** `zed/completed-file-lock-fix`  
**Package Head SHA:** `1b82d3b722e303e75576ef468053d154d45a47f8` (`1b82d3b`)  
**Source Head SHA:** `fda09bb021015d4fdfc2c6eb15f1e6919e3c2db9` (`fda09bb`)  
**Base SHA:** `97a799622b793fa504ba0ea6207b69a60f8ddd7d` (`97a7996`)  
**Author Worktree:** `C:\projects\UDM-lockfix` (read-only audit, never edited)  
**Reviewer Worktree:** `C:\projects\UDM-lockfixreview` (independent worktree created at branch head `1b82d3b`)  
**Author Artifact:** `review-artifacts/zed-completed-file-lock-fix-2026-11-10.md`  

---

## 1. Executive Summary & Verdict

Independent Windows native QA review of Zed's completed-file lock fix package on branch `zed/completed-file-lock-fix` at head `1b82d3b` (claim `5cc6177`, characterization `3c90e66`, fix `7dbbaf8`, format baseline `2cbb320`, fixture correction `fda09bb`, ready docs `1b82d3b`, base `97a7996`).

All verification commands, test characterizations, static analysis, workspace tests, and live CLI process spot checks were executed independently on the dedicated review worktree `C:\projects\UDM-lockfixreview`. The author's worktree `C:\projects\UDM-lockfix` was kept strictly unedited.

### Verdict Table

| Gate | Description | Status | Evidence Summary |
|:---:|---|:---:|---|
| **Gate 1** | **Characterization** | **PASS** | `completed_download_releases_file_while_engine_lives` independently confirmed to **FAIL** at base `3c90e66` (exit 101, panic: `Os { code: 32 ... The process cannot access the file because it is being used by another process. }`) and **PASS** at branch head `1b82d3b` (exit 0, 1 passed, 0.09s). |
| **Gate 2** | **Fix Review & Startup Audit** | **PASS** | Write handle in `TaskCell.checkpoint_file` is borrowed throughout transfer and durable `finalize_file` transaction; released via `take()` inside `completed()` immediately after durable persist and prior to completion event emissions. Startup constructor `TaskCell::new` guards against Completed records (`record.state != TaskState::Completed`). Paused records retain handle as required. |
| **Gate 3** | **Standard Gates & Tooling** | **PASS** | `cargo fmt --check` exit 0 (clean). Mechanical reformat commit `2cbb320` verified via `diff -w` to be strictly formatting with zero behavioral edits. `cargo clippy --workspace --all-targets --locked --offline` exit 0 (zero errors; only pre-existing Slint/crate warnings). `cargo test --workspace --locked --offline` exit 0 (**248 passed, 0 failed, 1 ignored** across 20 targets). |
| **Gate 4** | **Live Spot Check** | **PASS** | Native Windows CLI spot check completed via `C:\projects\darius-live-spotcheck.ps1`. Built `udm-cli.exe` downloaded a fast file while held by a concurrent slow file; while the CLI process was actively running (live engine), the completed file was opened with exclusive write access (`FileShare::None`), appended to, renamed, and deleted. CLI then completed cleanly with exit code 0. |

**Overall Package Verdict:** **PASS** (Gates 1–4 all PASS).  
Branch `zed/completed-file-lock-fix` is verified and ready for merge into `main` pending owner decision. Branch was not merged or pushed.

---

## 2. Gate-by-Gate Verification & Evidence

### Gate 1: Characterization — PASS
**Criteria:** The author added an engine characterization test (`crates/core/tests/completed_file_lock.rs`) that drives a task to completion and asserts the completed file can be opened with write access (rejecting existing writers via Windows sharing modes) and renamed or deleted while the engine lives. Confirm it FAILS on the base engine (`97a7996`) and PASSES at the branch head (`1b82d3b`).

**Independent Verification:**
1. **Base Run (commit `3c90e66`, engine unchanged from base `97a7996`):**
   - Checked out `3c90e66` in review worktree `C:\projects\UDM-lockfixreview`.
   - Command:
     ```powershell
     $env:CARGO_TARGET_DIR="C:\projects\UDM\target"; $env:CARGO_INCREMENTAL="0"; cargo test -p usagi --test completed_file_lock --locked --offline
     ```
   - **Exit Code:** `1` (cargo test exit 101)
   - **Output:**
     ```text
     running 1 test
     test completed_download_releases_file_while_engine_lives ... FAILED

     failures:

     ---- completed_download_releases_file_while_engine_lives stdout ----

     thread 'completed_download_releases_file_while_engine_lives' panicked at crates\core\tests\completed_file_lock.rs:109:10:
     completed file still has an engine write handle: Os { code: 32, kind: Uncategorized, message: "The process cannot access the file because it is being used by another process." }

     failures:
         completed_download_releases_file_while_engine_lives

     test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.15s
     ```
   - **Result:** Defect reproduced exactly. Windows file locking error 32 confirmed on the finalized file due to the retained write handle following rename.

2. **Branch Head Run (commit `1b82d3b`):**
   - Checked out `1b82d3b` in review worktree `C:\projects\UDM-lockfixreview`.
   - Executed identical command.
   - **Exit Code:** `0`
   - **Output:**
     ```text
     running 1 test
     test completed_download_releases_file_while_engine_lives ... ok

     test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s
     ```
   - **Result:** Characterization test passes cleanly. Write handle release, rename, and deletion all succeeded while the engine and task remain live.

---

### Gate 2: Fix Review & Startup Audit — PASS
**Criteria:**
- Verify `TaskCell.checkpoint_file` is released only after `finalize_file` completes and after the final durable persist.
- Verify handle stays alive during transfer and throughout the finalize transaction.
- Verify startup path: a record already Completed must not reacquire a lock on its finished file on engine restart.
- Paused and stopped tasks remain out of scope by owner ruling.

**Code Audit Findings:**
1. **Lifecycle and Handle Retention (`crates/core/src/engine/task.rs:1600-1635`, `crates/core/src/engine/mod.rs:773-815`):**
   - During download execution, `TaskCell.checkpoint_file` holds the write handle acquired at claim time.
   - When entering finalization (`run_task` $\rightarrow$ `ctx.state.finalize_file`), lines 795–798 explicitly lock and borrow `cell.checkpoint_file`:
     ```rust
     let file = cell.checkpoint_file.lock();
     let held = file.as_ref().ok_or_else(|| Error::Finalize("no claimed backing handle".into()))?;
     ```
   - `finalize::complete` receives `held` as the write handle to sync data, write the Prepared journal entry, rename `.part` to final destination, sync directory entries, and execute the durable persist to redb (`store.save(&[completed], ...)`).
   - If the handle had been cleared prematurely, `finalize_file` would abort with `Error::Finalize("no claimed backing handle")`.
   - `cell.checkpoint_file.lock().take()` is executed inside `completed()` (`crates/core/src/engine/task.rs:1620`), which is invoked strictly *after* `finalize_file` (or `recover_finalization`) returns `Ok(final_path)`:
     ```rust
     let final_path = ctx.state.finalize_file(...)?;
     completed(ctx, cell, &plan.part_path, &final_path)
     ```
   - `completed()` drops the handle prior to emitting `Event::TaskStateChanged`, `Event::TaskCompleted`, or `Event::QueueChanged`. Thus, any event subscriber attempting to open or execute the completed file will find the file completely unlocked.
2. **Startup Constructor Audit (`crates/core/src/engine/mod.rs:270-285`):**
   - At startup, `EngineBuilder::build` reloads records and segments from redb and calls `TaskCell::new(record, segments)`.
   - `TaskCell::new` was updated to explicitly guard against Completed state:
     ```rust
     let checkpoint_file =
         if record.state != TaskState::Completed && record.progress_checkpoint.is_some() {
             fs::OpenOptions::new()
                 .write(true)
                 .open(record.part_path())
                 .ok()
         } else {
             None
         };
     ```
   - Normal completion already clears `progress_checkpoint` and renames the file away from `part_path()`. The state guard guarantees that even an inconsistent, legacy, or corrupted Completed record surviving with a checkpoint receipt or partial path will never open or retain a write handle on startup.
   - Startup constructor test `completed_record_does_not_reinstall_checkpoint_handle` (`crates/core/src/engine/mod.rs:2111`) independently executed and passed (exit 0):
     * A record in `TaskState::Paused` with progress checkpoint correctly opens and retains its handle (`assert!(paused.checkpoint_file.lock().is_some())`).
     * An identical record with `TaskState::Completed` does not open a handle (`assert!(completed.checkpoint_file.lock().is_none())`).
3. **Paused/Stopped Invariance:**
   - Tasks in `Paused`, `Stopped`, or `Failed` states retain their checkpoint handles for progress syncing and resumption. Zero changes to pause, stop, cancel, or retry lifecycles.

---

### Gate 3: Standard Gates on Review Worktree — PASS
**Criteria:** `cargo fmt --check`, `cargo clippy --workspace --all-targets`, `cargo test --workspace` on review worktree; record exit codes and counts. Judge mechanical reformat commit `2cbb320` separately.

**Verification on `C:\projects\UDM-lockfixreview`:**
1. **Formatting Check (`cargo fmt --check`):**
   - Command:
     ```powershell
     cargo fmt --all --check
     ```
   - **Exit code:** `0`
   - **Result:** Clean; zero formatting errors.
   - **Mechanical Reformat Commit Audit (`2cbb320`):**
     * Base commit `97a7996` fails `cargo fmt --check` under current rustfmt with 242 diff hunks across 33 files.
     * Inspected `git diff -w 7dbbaf8 2cbb320`: every hunk is strictly mechanical whitespace, multi-line derive folding (`#[derive(Args, Clone)]`), line wrapping, and argument formatting.
     * Confirmed: purely mechanical reformat; zero semantic or behavioral changes.
2. **Clippy Static Analysis:**
   - Command:
     ```powershell
     $env:CARGO_TARGET_DIR="C:\projects\UDM\target"; $env:CARGO_INCREMENTAL="0"; cargo clippy --workspace --all-targets --locked --offline
     ```
   - **Exit code:** `0` (Finished in 31.87s)
   - **Result:** Zero compilation errors. No new clippy warnings in the touched engine code. Existing codebase warnings (e.g. Slint `viewport-width` deprecation, pre-existing crate warnings) remain.
3. **Workspace Test Suite:**
   - Command:
     ```powershell
     $env:CARGO_TARGET_DIR="C:\projects\UDM\target"; $env:CARGO_INCREMENTAL="0"; cargo test --workspace --locked --offline
     ```
   - **Exit code:** `0`
   - **Total Test Counts:** **248 passed, 0 failed, 1 pre-existing ignored** (`campaign_actor`) across all 20 test suites:
     - `usagi` (unit tests): 125 passed, 0 failed, 1 ignored
     - `tests/completed_file_lock.rs`: 1 passed, 0 failed
     - `tests/dev_tls_harness.rs`: 2 passed, 0 failed
     - `tests/e2e_checksum.rs`: 2 passed, 0 failed
     - `tests/g2_category_routing.rs`: 10 passed, 0 failed
     - `tests/generation_fencing.rs`: 4 passed, 0 failed
     - `tests/h12_pool_observability.rs`: 6 passed, 0 failed
     - `tests/h3_instrumentation.rs`: 12 passed, 0 failed
     - `tests/handoff_gates.rs`: 21 passed, 0 failed
     - `tests/handoff_pipe.rs`: 1 passed, 0 failed
     - `tests/integrity_boundaries.rs`: 9 passed, 0 failed
     - `tests/live_worker_chains.rs`: 13 passed, 0 failed
     - `tests/no_telemetry.rs`: 3 passed, 0 failed
     - `tests/regression_integrity.rs`: 6 passed, 0 failed
     - `tests/representation_gates.rs`: 18 passed, 0 failed
     - `tests/state_matrix.rs`: 10 passed, 0 failed
     - `udm_cli`: 0 tests
     - `udm_gui`: 2 passed, 0 failed
     - `udm_host`: 3 passed, 0 failed
     - doc-tests: 0 tests

---

### Gate 4: Live Spot Check — PASS
**Criteria:** Complete a small download with the branch build, then open the finished file for writing while the app still runs.

**Verification via Harness (`C:\projects\darius-live-spotcheck.ps1`):**
- Built native Windows `udm-cli.exe` at `C:\projects\UDM\target\debug\udm-cli.exe` from review worktree head.
- Started a local HTTP TCP server serving two endpoints:
  1. `http://127.0.0.1:<port>/fast.bin`: 11 KiB payload, served immediately.
  2. `http://127.0.0.1:<port>/slow.bin`: 11 KiB payload, holds transmission until explicitly signaled.
- Launched `udm-cli.exe` in background process to download both files concurrently into an isolated directory.
- `fast.bin` completed download and reached final status.
- **Process State Check:** Confirmed `udm-cli.exe` process (PID 8608) was actively running with the download engine alive (waiting on `slow.bin`).
- **File Access Assertion:**
  1. Opened `downloads\fast.bin` with exclusive write access (`FileMode::Open`, `FileAccess::ReadWrite`, `FileShare::None`). Succeeded without error.
  2. Appended test bytes to `fast.bin` and flushed. Succeeded.
  3. Renamed `fast.bin` to `fast_renamed.bin`. Succeeded.
  4. Deleted `fast_renamed.bin`. Succeeded.
- **Process State Re-check:** Confirmed `udm-cli.exe` remained alive and undisturbed throughout all file operations.
- Signaled the server to release `slow.bin`. `udm-cli.exe` completed the remaining task and exited cleanly with exit code `0`.

---

## 3. Review Deliverables & Action Log

1. **Review Artifact:** Registered and written to [`review-artifacts/darius-review-zed-completed-file-lock-fix-2026-11-10.md`](file:///C:/projects/UDM/review-artifacts/darius-review-zed-completed-file-lock-fix-2026-11-10.md).
2. **Manifest Tracking:** Appended author and review artifacts to [`PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md`](file:///C:/projects/UDM/PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md).
3. **Agent Notes:** Recorded QA review entry in [`note_for_agents.md`](file:///C:/projects/UDM/note_for_agents.md).
4. **Main Commit:** Committed docs changes on local `main` of `C:\projects\UDM`.
5. **Gateway Dispatch:** Verdict posted to `garen` via `gw post` using seat key `gw-darius.key`.
6. **Worktree Hygiene:** Review worktree `C:\projects\UDM-lockfixreview` retained at branch head `1b82d3b`; author worktree `C:\projects\UDM-lockfix` left unmodified; no branches merged or pushed.
