# Zed completed-file lock fix - 2026-11-10

Owner: Cino; dispatch: Garen; seat: Zed (architecture/integration, Type C).
Worktree: `C:\projects\UDM-lockfix`; branch: `zed/completed-file-lock-fix`.
Pinned base: `97a799622b793fa504ba0ea6207b69a60f8ddd7d`.
Local main had advanced to `dbd278b` at preflight; this package deliberately uses the dispatched base. Sole writer; no merge, push, release or publication.

## Root cause confirmed before source edits

At base, `TaskCell.checkpoint_file` (`engine/mod.rs:256`) is an owned write handle. `open_partial` installs a cloned writer at line 488. Checkpoint preparation borrows it at line 605; `finalize_file` borrows it at line 784 throughout `finalize::complete`. The latter syncs the backing file, journals Prepared, renames, syncs the namespace, and durably saves Completed with empty segments before returning. `completed()` (`engine/task.rs:1583`) releases the partial-owner map entry but never takes/drops the handle. Source search found no handle clear. On Windows the retained writer follows the renamed file and conflicts with consumers that disallow sharing writes.

The characterization uses the real HTTP engine harness with a 64 KiB payload and SHA-256 verification. It waits for TaskCompleted publication, opens the finished file with read/write access and FILE_SHARE_READ | FILE_SHARE_DELETE (thus refusing an existing writer), closes that consumer handle, renames and deletes the file, and confirms the task still exists before shutting down the engine. Ordinary Windows OpenOptions permits sharing writes and would miss this defect; the sharing restriction reproduces the executable-consumer constraint. On other platforms the same test exercises write/rename/delete, but the Windows sharing assertion is platform-specific.

## Changes and review map

- `3c90e66`: characterization only, production engine unchanged.
- `7dbbaf8`: lifecycle fix and startup constructor regression test.
- `2cbb320`: mechanical `cargo fmt` cleanup, isolated because the dispatched base fails the required workspace format gate (242 diff hunks). This touches 33 existing Rust files; review behavior in the preceding fix commit separately. No manual behavior edits in this formatting commit.
- `fda09bb`: correct startup fixture to contain four bytes of acknowledged progress, so it actually creates a checkpoint.
- Claim commit: `5cc6177`.

Final source locations (after formatting):

- `crates/core/src/engine/task.rs:1611-1620`: `completed()` takes/drops `checkpoint_file` after finalize/recovery has returned from its durable Completed save, before emitting completion events. The handle stays alive throughout transfer, checksum work and the entire finalize transaction. No early drop and no finalize protocol changes.
- `crates/core/src/engine/mod.rs:271`: startup constructor only reinstalls checkpoint handles when state is not Completed.
- `crates/core/src/engine/mod.rs:2111`: regression fixture checks a paused record reinstalls its handle and the identical record marked Completed does not, even with an existing partial and checkpoint.
- `crates/core/tests/completed_file_lock.rs:11`: failing-before/passing-after engine characterization.

## Startup audit and paused/stopped reading

Normal finalization already clears `progress_checkpoint`; startup first recovers finalization journals, then loads cells. The old constructor opens `record.part_path()`, not `final_path()`. Thus normal Completed reloads ordinarily acquire no handle, and the audit does NOT show normal startup reopening the finished pathname. However, the constructor had no Completed guard: a stale/legacy/inconsistent Completed record with a checkpoint and an existing partial could acquire a writer (including a partial alias to the finished file). The explicit state guard closes that gap. The constructor regression intentionally supplies such a record and exercises the exact startup handle-installation function.

Paused/stopped/resumable records retain their checkpoint handle: data sync and durable progress proof still need it, and resume may reuse the claimed backing. No pause, stop, cancel, failure, retry or removal lifecycle was changed. The paused half of the startup regression checks this retention. Failure during finalize also keeps its handle; success/recovery alone reaches `completed()`.

## Verification evidence

Environment: native Windows MSVC host; rustc 1.99.1 (58cf8f9c3 2026-10-13), cargo 1.99.1 (5f94df478 2026-08-27). Commands run from the package worktree with `CARGO_TARGET_DIR=C:\projects\UDM\target`; dependencies locked and offline.

| Boundary / command | Exit | Evidence |
|---|---:|---|
| Before fix: `cargo test -p usagi --test completed_file_lock --locked --offline` at characterization `3c90e66` (base engine) | 101 | 0 passed, 1 failed; panic at test line 109: `completed file still has an engine write handle: Os { code: 32, ... The process cannot access the file because it is being used by another process. }` |
| After lifecycle fix: identical characterization command | 0 | 1 passed, 0 failed, 0.12 s; write-open, rename and delete all succeeded with live engine/task |
| Baseline `cargo fmt --check` before production edits | 1 | 242 existing diff hunks, beginning in CLI derives; gateway blocker posted immediately |
| `cargo fmt --check` after isolated formatting cleanup | 0 | Clean |
| Initial `cargo clippy --workspace --all-targets --locked --offline` | 0 | Warnings, no errors |
| First `cargo test --workspace --locked --offline` | 101 | New startup fixture had zero downloaded coverage and created no checkpoint; assertion failed. Corrected in fda09bb; no production change for this test error |

Final verification results and handoff appended below. Raw logs are local scratch outside Git: `C:\projects\lockfix-before.log`, `lockfix-after.log`, `lockfix-fmt-before.log`, `lockfix-fmt-after.log`, `lockfix-clippy.log`, `lockfix-workspace.log`, `lockfix-workspace-final.log`. These are not remote artifacts; the decisive before/after results are embedded above for review without those files.
Disk-space interruption: the fda09bb workspace run passed the new tests and reached state_matrix, then nine database-creation tests failed with Windows os error 112 (disk full). Final clippy and an additional CLI build also exited 101 when the disk filled. No defect assertion was weakened. `cargo clean -p usagi -p udm-cli -p udm-gui` removed 20938 generated files / 6.9 GiB; source and user downloads were untouched. Subsequent verification uses `CARGO_INCREMENTAL=0` and fresh logs `lockfix-workspace-green.log`, `lockfix-clippy-green.log`, `lockfix-cli-build-green.log`. The environment failure is retained here rather than presented as a successful run.

## Final gates and handoff

Candidate source head: `fda09bb021015d4fdfc2c6eb15f1e6919e3c2db9` (the final package commit adds only this evidence, manifest, dev-log and handoff notes).

| Final command | Exit | Result |
|---|---:|---|
| `cargo fmt --check` | 0 | Clean |
| `cargo clippy --workspace --all-targets --locked --offline` | 0 | Finished successfully; existing Rust/Slint warnings remain; no errors |
| `cargo test --workspace --locked --offline` | 0 | 248 passed, 0 failed, 1 pre-existing ignored; core unit tests 125 passed / 1 ignored; new completion test 1/1; startup constructor test passed; H3 12/12; all other integration, CLI, GUI, host and doc-test suites green |
| `cargo build -p udm-cli --locked --offline` | 0 | Native Windows build with updated engine |
| `C:\projects\lockfix-cli-e2e.ps1` (local TCP fixture and built CLI command below) | 0 | Completed 45 KiB download; downloaded bytes SHA-256 equals fixture and supplied expected hash |
| `git diff --check` | 0 | Clean |

Final raw logs (local, outside Git): `C:\projects\lockfix-workspace-green.log`, `lockfix-clippy-green.log`, `lockfix-cli-build-green.log`, `lockfix-cli-e2e-final.log`, `lockfix-fmt-after.log`. Final build/test/clippy retries used `CARGO_INCREMENTAL=0` after the generated-cache cleanup. No source changes followed those successful checks.

CLI command executed by the final harness (dynamic local port and isolated data/download directories):

```text
C:\projects\UDM\target\debug\udm-cli.exe --log off --data-dir C:\projects\lockfix-cli-d966029affd9414ea49ec9a3c8465780\data get http://127.0.0.1:54677/payload.bin --dir C:\projects\lockfix-cli-d966029affd9414ea49ec9a3c8465780\downloads --segments 1 --transport no-h3 --hash sha256:456d0527d3d2349c8814e652e3d0d77b539f574f116fa993cae4fff2e63a6ad5 --quiet
```

The initial ad-hoc CLI fixture stopped serving too early and a subsequent harness revision omitted its stop-signal check. Both harness issues were corrected outside the repository; the final harness and CLI exited 0 and compared SHA-256 successfully. No product change resulted from these fixture issues.

No GUI layout changed; screenshot QA was not applicable. Verification is native Windows, including a freshly built CLI and real Windows sharing semantics; Linux-to-Windows cross-compilation and release packaging were not run for this focused patch. No installed 0.1.0 binary was replaced and no release artifacts were published. Owner execution of an actual downloaded executable remains Darius/owner acceptance, beyond this passing sharing-mode characterization.

Gateway reports sent at claim, characterization-fails, fix, blockers (baseline format and disk full), and gates. READY follows the final documentation commit with base/full head and commands/exit codes. Next seat: Garen routes to Darius for independent gates; Zed does not merge or push.
