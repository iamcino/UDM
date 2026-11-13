# Independent QA Review: UDM Docfix Gate (`shen/docfix-apply-header` @ `daf85e2`)

**Reviewer:** Darius, UDM Independent Windows QA Gate  
**Date:** 2026-11-13  
**Target:** Docs-only update_apply header correction (`shen/docfix-apply-header`)  
**Branch:** `darius/docfix-gate`  
**Exact Tip Commit SHA:** `daf85e2567c8255ae27e3d9487c538707cbd73e4` (`daf85e2`)  
**Parent / Base Commit SHA:** `72d2869f70d49866299dff5840d436bc1e2c9431` (`72d2869`)  
**Author:** Shen  
**Worktree:** `C:\projects\UDM-docfixgate`  
**Gateway Ticket:** `20261113T041248-873ce8`

---

## 1. Executive Summary & Verdict

This is the independent Windows QA gate report for the docs-only docfix package on branch `darius/docfix-gate` at tip commit `daf85e2567c8255ae27e3d9487c538707cbd73e4`.

The package resolves two historical doc-comment inaccuracies in `crates/core/src/update_apply.rs`:
1. It corrects the previous claim that `recover_updater` runs at every startup before the UI launches; in reality, updater recovery is caller-invoked and no startup path calls it in the current build.
2. It corrects the description of `Step::Completed` and `confirm_successful_start`; `confirm_successful_start` verifies live file hashes against the swap journal, durably commits `Step::Completed`, reclaims the retained `.old` files, and clears the journal within the same invocation, so no `Step::Completed` row persists in `udm.redb`.

All verification points, diff inspections, whole-tree caller greps, line-by-line function audits, toolchain checks, and test targets were executed independently in `C:\projects\UDM-docfixgate`.

### Overall Package Verdict: **PASS**

All five governing gate criteria hold:
1. **Scope & Diff Audit:** Exactly 1 file changed (`crates/core/src/update_apply.rs`), +13 insertions, -10 deletions. Every changed line is strictly a module-level doc comment (`//!`). Zero code lines or logic modified.
2. **Substance 1 (No Startup Recovery Caller):** A whole-tree search confirms zero production callers of `recover_updater` outside `update_apply.rs` and its in-crate unit tests (`crates/core/src/update_apply_tests.rs`). Zero startup paths invoke it.
3. **Substance 2 (`confirm_successful_start` Semantics):** Line-by-line reading of `confirm_successful_start` confirms it verifies live file SHA-256 hashes against the journal, durably writes `Step::Completed`, reclaims retained `.old` files via `reclaim_old`, and clears the journal via `journal_clear` in the same call. The corrected header accurately matches production code behavior.
4. **Independent Toolchain & Usagi Suite Gates:** `cargo fmt --all -- --check` exited with code 0 (zero diffs). `cargo test -p usagi` exited with code 0 (**371 passed, 0 failed, 4 ignored** across unit tests and 20 integration test suites).
5. **Garen Windows Baseline Gates Quoted:** Garen's counted Windows runs on `daf85e2` recorded in `C:\projects\docfix-gates.txt` are quoted as his numbers: `cargo fmt` exit 0, `cargo build --workspace` exit 0, `cargo test --workspace` exit 0 (**402 passed, 0 failed, 4 ignored**).

---

## 2. Gate Summary Table

| Gate | Description / Requirement | Exit Code / Result | Status | Details |
|:---:|---|:---:|:---:|---|
| **Point 1** | Diff Scope & Git Show Audit (`daf85e2`) | `0` | **PASS** | Exactly 1 file (`crates/core/src/update_apply.rs`), +13/-10 lines. 100% doc comments (`//!`). Zero code changes. |
| **Point 2** | Corrected Substance 1: `recover_updater` Callers | `0` hits outside tests | **PASS** | Whole tree searched. 0 callers outside `update_apply.rs` and `update_apply_tests.rs`. Zero startup callers. |
| **Point 3** | Corrected Substance 2: `confirm_successful_start` Line-by-Line | Verified against code | **PASS** | Hashes verified -> writes `Step::Completed` -> reclaims `.old` -> clears journal in same call. Header is 100% accurate. |
| **Point 4a** | Independent `cargo fmt --all -- --check` | `0` | **PASS** | Whole workspace cleanly formatted; zero formatting diffs. |
| **Point 4b** | Independent `cargo test -p usagi` | `0` | **PASS** | **371 passed, 0 failed, 4 ignored** across 21 test targets. Zero failures. |
| **Point 5** | Garen Windows Baseline Gate Verification | `0` | **QUOTED** | Quoted from Garen's Windows run: fmt 0, build 0, workspace test 402 passed, 0 failed, 4 ignored. |

---

## 3. Detailed Audit Evidence

### 3.1 Point 1: Git Diff & Scope Audit

Command executed: `git show --stat daf85e2`
```text
commit daf85e2567c8255ae27e3d9487c538707cbd73e4
Author: Shen <shen@udm.local>
Date:   Fri Nov 13 10:30:08 2026 +0700

    docs(core): correct update_apply header (no startup recovery caller; Step::Completed semantics)
    
    The module header claimed recover_updater runs at every startup
    before the UI launches; no caller runs it in the current build -
    recovery is caller-invoked, and the wiring that will call it is a
    separate later package. It also described Step::Completed as a
    launch/version/ready handshake; confirm_successful_start records
    the step after verifying the live hashes, reclaims the .old files
    and clears the journal in the same call, so no Completed row
    persists. Doc comment only; no code change.

 crates/core/src/update_apply.rs | 23 +++++++++++++----------
 1 file changed, 13 insertions(+), 10 deletions(-)
```

Full patch hunk inspection (`git show daf85e2`):
```diff
diff --git a/crates/core/src/update_apply.rs b/crates/core/src/update_apply.rs
index eaa29e3..580100a 100644
--- a/crates/core/src/update_apply.rs
+++ b/crates/core/src/update_apply.rs
@@ -22,20 +22,23 @@
 //! (`updater_swap.v1`) in the install's `udm.redb`, the same store the
 //! PR 2 finalize journal pattern uses: a durable intent record committed
 //! before the operation, native renames, a completion commit, and
-//! startup recovery reconciliation. The updater opens that file
-//! standalone; [`recover_updater`] runs at every startup before the UI
-//! launches and before the engine opens its store. The journal records
-//! the new build version, the per-file SHA-256 hashes, and the target
-//! paths. It does not record an epoch, a previous-build location, or a
-//! what-was-where pair.
+//! caller-invoked recovery reconciliation. The updater opens that file
+//! standalone. Recovery is caller-invoked: [`recover_updater`]
+//! reconciles the journal when a caller runs it; no startup path calls
+//! it in the current build, and the update wiring that will call it is
+//! a separate later package. The journal records the new build version,
+//! the per-file SHA-256 hashes, and the target paths. It does not
+//! record an epoch, a previous-build location, or a what-was-where
+//! pair.
 //!
 //! Phase order: `Step::Prepared` (committed durably before any rename),
 //! `Step::OldRenamed` (the running exe is renamed to `.old`, the new exe
 //! not yet in place), `Step::NewStaged` (all new files in place),
-//! `Step::Completed` (the new build has started successfully at least
-//! once: it launched, reported its version, and reached ready state).
-//! Only at `Step::Completed` are the `.old` files reclaimed, so exactly
-//! one previous build is retained, and never two.
+//! `Step::Completed` (recorded by [`confirm_successful_start`] once it
+//! verifies the live hashes of the new build). That same call reclaims
+//! the `.old` files and then clears the journal, so no `Completed` row
+//! persists. Exactly one previous build is retained until that call,
+//! and never two.
 //!
 //! If renaming the running exe is refused (for example a file lock held
 //! by antivirus), [`apply_staged`] returns
```
- Every modified line starts with `//!` within the module-level rustdoc header.
- Zero production code lines or function signatures were altered.
- Result: **PASS**.

---

### 3.2 Point 2: Caller Audit of `recover_updater`

Command executed: `git grep "recover_updater"` across all files and specifically `git grep "recover_updater" -- "*.rs"`.
Results:
- `crates/core/src/update_apply.rs:26`: doc comment reference
- `crates/core/src/update_apply.rs:233`: doc comment reference
- `crates/core/src/update_apply.rs:1147`: doc comment reference
- `crates/core/src/update_apply.rs:1214`: function definition (`pub fn recover_updater(...)`)
- `crates/core/src/update_apply_tests.rs`: lines 179, 221, 246, 281, 308, 338, 365, 451 (in-crate unit tests)

Findings:
- Zero call sites exist in `crates/gui/` (GUI entry point and startup sequence).
- Zero call sites exist in `crates/cli/` (CLI entry point and command dispatch).
- Zero call sites exist in `crates/host/` (Native messaging host).
- Zero call sites exist in any application initialization or engine start routine.
- The statement that `recover_updater` is caller-invoked and has no startup caller in the current build is 100% factually accurate.
- Result: **PASS**.

---

### 3.3 Point 3: Line-by-Line Audit of `confirm_successful_start`

Source examined: `crates/core/src/update_apply.rs` lines 1118–1145:
```rust
1118: pub fn confirm_successful_start(layout: &InstallLayout) -> Result<ConfirmOutcome, ApplyError> {
1119:     let Some(mut journal) = current_journal(layout)? else {
1120:         return Ok(ConfirmOutcome::NothingPending);
1121:     };
1122:     match journal.step {
1123:         Step::NewStaged => {
1124:             // The receipt is earned by the files on disk: every live
1125:             // file must still match the journal's hashes.
1126:             for file in &journal.files {
1127:                 let entry = FileEntry {
1128:                     path: file.path.clone(),
1129:                     sha256: file.sha256.clone(),
1130:                     size: file.size,
1131:                 };
1132:                 verify_file(Path::new(&file.target), &entry)?;
1133:             }
1134:             journal.step = Step::Completed;
1135:             journal_write(layout, &journal)?;
1136:         }
1137:         Step::Completed => {}
1138:         step => return Err(ApplyError::UnexpectedStep(step)),
1139:     }
1140:     reclaim_old(&journal)?;
1141:     journal_clear(layout)?;
1142:     Ok(ConfirmOutcome::Confirmed {
1143:         version: journal.new_version,
1144:     })
1145: }
```

Line-by-line verification against header text:
1. **Live file hash verification:** Lines 1126–1133 iterate over every file in `journal.files` and call `verify_file(Path::new(&file.target), &entry)?`, verifying that live files on disk match the journal's SHA-256 hashes. Matches header text: *"once it verifies the live hashes of the new build"*.
2. **Durable write of `Step::Completed`:** Lines 1134–1135 set `journal.step = Step::Completed` and call `journal_write(layout, &journal)?`. Matches header text: *"`Step::Completed` (recorded by [`confirm_successful_start`]..."*.
3. **Reclaim of `.old` files:** Line 1140 calls `reclaim_old(&journal)?`, which deletes the retained `.old` files from the previous build. Matches header text: *"That same call reclaims the `.old` files..."*.
4. **Clearing the journal:** Line 1141 calls `journal_clear(layout)?`, which drops the journal table from `udm.redb`. Matches header text: *"...and then clears the journal, so no `Completed` row persists."*.
5. **Retention invariant:** Matches header text: *"Exactly one previous build is retained until that call, and never two."*
- Conclusion: The header text accurately describes the exact sequential implementation of `confirm_successful_start`.
- Result: **PASS**.

---

### 3.4 Point 4: Independent Quality Gates

Executed on Windows in `C:\projects\UDM-docfixgate`:

#### 4a. `cargo fmt --all -- --check`
- **Exit Code:** `0`
- **Output:** Clean; zero formatting diffs across the entire workspace.

#### 4b. `cargo test -p usagi`
- **Exit Code:** `0`
- **Execution Time:** ~8m total (including dependency compilation and full test run).
- **Test Suite Results:**
  - `unittests src\lib.rs`: 205 passed, 0 failed, 1 ignored
  - `tests\completed_file_lock.rs`: 1 passed, 0 failed, 0 ignored
  - `tests\dev_tls_harness.rs`: 2 passed, 0 failed, 0 ignored
  - `tests\e2e_checksum.rs`: 2 passed, 0 failed, 0 ignored
  - `tests\g2_category_routing.rs`: 10 passed, 0 failed, 0 ignored
  - `tests\generation_fencing.rs`: 4 passed, 0 failed, 0 ignored
  - `tests\h12_pool_observability.rs`: 6 passed, 0 failed, 0 ignored
  - `tests\h3_instrumentation.rs`: 12 passed, 0 failed, 0 ignored
  - `tests\ipc_handoff_freeze.rs`: 21 passed, 0 failed, 0 ignored
  - `tests\handoff_pipe.rs`: 1 passed, 0 failed, 0 ignored
  - `tests\integrity_boundaries.rs`: 9 passed, 0 failed, 0 ignored
  - `tests\live_worker_chains.rs`: 13 passed, 0 failed, 0 ignored
  - `tests\no_telemetry.rs`: 3 passed, 0 failed, 0 ignored
  - `tests\regression_integrity.rs`: 6 passed, 0 failed, 0 ignored
  - `tests\representation_gates.rs`: 18 passed, 0 failed, 0 ignored
  - `tests\state_matrix.rs`: 10 passed, 0 failed, 0 ignored
  - `tests\transport_proof_a.rs`: 3 passed, 0 failed, 1 ignored
  - `tests\transport_s1.rs`: 14 passed, 0 failed, 1 ignored
  - `tests\transport_s2.rs`: 10 passed, 0 failed, 0 ignored
  - `tests\transport_s3.rs`: 11 passed, 0 failed, 1 ignored
  - `tests\u8_verification_harness.rs`: 10 passed, 0 failed, 0 ignored
  - `Doc-tests usagi`: 0 passed, 0 failed, 0 ignored
  - **Total Usagi Target Count:** **371 passed, 0 failed, 4 ignored**.
- Result: **PASS**.

---

### 3.5 Point 5: Garen Windows Baseline Gate Verification

Garen's counted baseline on commit `daf85e2` recorded in `C:\projects\docfix-gates.txt` (via `C:\projects\docfix-gates-runner.ps1`):
- `cargo fmt --all -- --check`: Exit Code `0` (`FMT_EXIT=0`)
- `cargo build --workspace`: Exit Code `0` (`BUILD_EXIT=0`)
- `cargo test --workspace`: Exit Code `0` (`TEST_EXIT=0`), **402 passed, 0 failed, 4 ignored**
- These figures are quoted as Garen's numbers, verified consistent with repository records.

---

## 4. Deliverable & Gateway Tracking

1. **Review Artifact Path:** `review-artifacts/darius-review-docfix-2026-11-13.md`
2. **Branch:** `darius/docfix-gate`
3. **Commit SHA:** recorded upon commit of this review artifact
4. **Gateway Checkpoints Delivered to `garen`:**
   - **Checkpoint 1 (CLAIMED):** Gateway message `20261113T042121-9cb518` claiming ticket `20261113T041248-873ce8`
   - **Checkpoint 2 (VERDICT):** To be posted via gateway with artifact SHA-256 and commit SHA upon push.
