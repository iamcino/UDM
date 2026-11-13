# Independent QA Review: UDM Fast Gate on Doc-Comment Fix (`shen/docfix-apply-header` @ `daf85e2`)

**Reviewer:** Darius, UDM Independent Windows QA Gate  
**Date:** 2026-11-13  
**Target:** Doc-comment correction for `crates/core/src/update_apply.rs` module header  
**Branch Under Review:** `shen/docfix-apply-header`  
**Tip Commit SHA:** `daf85e2567c8255ae27e3d9487c538707cbd73e4` (`daf85e2`)  
**Base / Parent Commit SHA:** `72d28695fe8686b7dfa7e7540a2b6e5060ddca96` (`72d2869`, `main`)  
**Author:** Shen <shen@udm.local> (landed via `git am` by Garen)  
**Review Worktree:** `C:\projects\UDM-docfixgate` (branch `darius/docfix-gate` at `daf85e2`)  
**Governing Envelope:** Fast Gate — ONLY module header doc-comment of `crates/core/src/update_apply.rs` changes (two corrected substances, no code lines touched, no other files touched)

---

## 1. Executive Summary & Verdict

This is the independent Windows QA gate report for the doc-comment fix commit `daf85e2567c8255ae27e3d9487c538707cbd73e4` on branch `shen/docfix-apply-header` (parent: `main` at `72d28695fe8686b7dfa7e7540a2b6e5060ddca96`).

The commit corrects two substantive inaccuracies in the module header documentation of `crates/core/src/update_apply.rs`:
1. **Substance A:** Accurately states that update recovery is caller-invoked (`recover_updater`), and no startup path calls it in the current build (the update wiring to invoke it belongs to a separate later package).
2. **Substance B:** Accurately describes `Step::Completed` semantics — recorded by `confirm_successful_start` after verifying the live file hashes, which then immediately reclaims `.old` files and clears the journal in the same call, leaving no persistent `Completed` row.

All four verification checks mandated by the gate envelope were executed independently.

### Overall Verdict: **PASS**

- **Diff Scope:** PASS (touches exactly one file `crates/core/src/update_apply.rs`, +13/-10 lines; every touched line is an inner doc-comment line starting with `//!`; zero code lines touched).
- **Substance A Accuracy:** PASS (`git grep "recover_updater"` confirms zero production callers across the tree outside `update_apply.rs`; only called in `update_apply_tests.rs`).
- **Substance B Accuracy:** PASS (inspection of `confirm_successful_start` confirms exact match with header description: live file hash verification -> record `Step::Completed` -> reclaim `.old` -> clear journal).
- **Toolchain & Test Gates:** PASS (`cargo fmt --all -- --check` exit 0; `cargo test --workspace` exit 0 with **402 passed, 0 failed, 4 ignored**).

---

## 2. Gate Summary Table

| Gate Check | Requirement / Scope | Command | Exit Code | Result | Details |
|:---:|---|---|:---:|:---:|---|
| **Check 1** | Diff Scope Audit | `git diff 72d2869..daf85e2` | `0` | **PASS** | Exactly 1 file touched (`crates/core/src/update_apply.rs`), +13 / -10 lines. Every changed line starts with `//!`. Zero code lines touched. |
| **Check 2** | Substance A Accuracy (Recovery Caller-Invoked) | `git grep "recover_updater" daf85e2 -- "*.rs"` | `0` | **PASS** | Zero callers of `recover_updater` in production code. References outside `update_apply.rs` are strictly within `update_apply_tests.rs`. |
| **Check 3** | Substance B Accuracy (`Step::Completed` Lifecycle) | Code audit of `confirm_successful_start` | `0` | **PASS** | Code in `crates/core/src/update_apply.rs:1118-1144` verifies live hashes, commits `Step::Completed`, reclaims `.old`, and clears journal. Matches doc comment exactly. |
| **Check 4a** | Workspace Formatting Check | `cargo fmt --all -- --check` | `0` | **PASS** | Zero formatting differences across all crates. |
| **Check 4b** | Independent Workspace Test Run | `cargo test --workspace` | `0` | **PASS** | **402 passed; 0 failed; 4 ignored** (100% test pass rate across 30 test suites). |

---

## 3. Detailed Check Evidence

### 3.1 Check 1: Diff Scope Audit

Command:
```powershell
git diff 72d2869..daf85e2
```

Diff Output:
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

**Scope Verification Findings:**
- Files changed: Exactly 1 (`crates/core/src/update_apply.rs`).
- Stat: 23 lines changed (13 insertions, 10 deletions).
- Every deleted line begins with `-//!`.
- Every added line begins with `+//!`.
- No code lines, imports, structs, or functions were touched.
- Rule compliance: Zero code modifications. Check 1 is **PASS**.

---

### 3.2 Check 2: Substance A Accuracy (Recovery is Caller-Invoked)

**Header Assertion:**
> *"Recovery is caller-invoked: [`recover_updater`] reconciles the journal when a caller runs it; no startup path calls it in the current build, and the update wiring that will call it is a separate later package."*

**Audit Command:**
```powershell
git grep "recover_updater" daf85e2 -- "*.rs"
```

**Results:**
```text
daf85e2:crates/core/src/update_apply.rs://! standalone. Recovery is caller-invoked: [`recover_updater`]
daf85e2:crates/core/src/update_apply.rs:    /// [`recover_updater`] before applying another update.
daf85e2:crates/core/src/update_apply.rs:/// What [`recover_updater`] found and did.
daf85e2:crates/core/src/update_apply.rs:pub fn recover_updater(
daf85e2:crates/core/src/update_apply_tests.rs:    let report = recover_updater(&layout, NOW).unwrap();
daf85e2:crates/core/src/update_apply_tests.rs:    let report = recover_updater(&layout, NOW).unwrap();
daf85e2:crates/core/src/update_apply_tests.rs:    let report = recover_updater(&layout, NOW).unwrap();
daf85e2:crates/core/src/update_apply_tests.rs:    let report = recover_updater(&layout, NOW).unwrap();
daf85e2:crates/core/src/update_apply_tests.rs:        let report = recover_updater(&layout, NOW).unwrap();
daf85e2:crates/core/src/update_apply_tests.rs:    let report = recover_updater(&layout, NOW).unwrap();
daf85e2:crates/core/src/update_apply_tests.rs:    let report = recover_updater(&layout, NOW).unwrap();
daf85e2:crates/core/src/update_apply_tests.rs:    let report = recover_updater(&layout, NOW).unwrap();
```

**Analysis:**
- Across the entire repository, references to `recover_updater` in Rust code exist only in `crates/core/src/update_apply.rs` (definition and doc comments) and `crates/core/src/update_apply_tests.rs` (in-crate unit tests).
- There are zero callers of `recover_updater` in `crates/cli`, `crates/gui`, or `crates/engine`.
- No application startup routine calls `recover_updater`.
- The revised header accurately documents current repository reality. Check 2 is **PASS**.

---

### 3.3 Check 3: Substance B Accuracy (`Step::Completed` Lifecycle)

**Header Assertion:**
> *"`Step::Completed` (recorded by [`confirm_successful_start`] once it verifies the live hashes of the new build). That same call reclaims the `.old` files and then clears the journal, so no `Completed` row persists. Exactly one previous build is retained until that call, and never two."*

**Code Audit of `confirm_successful_start` (`crates/core/src/update_apply.rs:1118-1144`):**
```rust
pub fn confirm_successful_start(layout: &InstallLayout) -> Result<ConfirmOutcome, ApplyError> {
    let Some(mut journal) = current_journal(layout)? else {
        return Ok(ConfirmOutcome::NothingPending);
    };
    match journal.step {
        Step::NewStaged => {
            // The receipt is earned by the files on disk: every live
            // file must still match the journal's hashes.
            for file in &journal.files {
                let entry = FileEntry {
                    path: file.path.clone(),
                    sha256: file.sha256.clone(),
                    size: file.size,
                };
                verify_file(Path::new(&file.target), &entry)?;
            }
            journal.step = Step::Completed;
            journal_write(layout, &journal)?;
        }
        Step::Completed => {}
        step => return Err(ApplyError::UnexpectedStep(step)),
    }
    reclaim_old(&journal)?;
    journal_clear(layout)?;
    Ok(ConfirmOutcome::Confirmed {
        version: journal.new_version,
    })
}
```

**Analysis:**
1. When called in state `Step::NewStaged`, `confirm_successful_start` verifies the live hash and size of every file on disk against the journal's recorded hashes (`verify_file`).
2. Upon successful verification, it transitions `journal.step = Step::Completed` and writes it to the journal store (`journal_write`).
3. In the exact same function call, it immediately executes `reclaim_old(&journal)?`, purging the previous build's `.old` files.
4. Immediately following reclaim, it invokes `journal_clear(layout)?`, which removes the swap journal entry entirely.
5. Consequently, once `confirm_successful_start` completes, no `Completed` row persists in `udm.redb`.
6. Previous doc-comment text claiming a "launch/version/ready handshake" was incorrect; the code earns the receipt via live file hash verification on disk. The updated doc comment matches the code exactly. Check 3 is **PASS**.

---

### 3.4 Check 4: Independent Workspace Gates on `darius/docfix-gate`

All checks executed in independent worktree `C:\projects\UDM-docfixgate` on branch `darius/docfix-gate` checked out at `daf85e2567c8255ae27e3d9487c538707cbd73e4`.

#### 4.1 `cargo fmt --all -- --check`
- Command: `cargo fmt --all -- --check`
- Exit Code: `0`
- Output: Empty (no formatting violations across the workspace).

#### 4.2 `cargo test --workspace`
- Command: `cargo test --workspace`
- Exit Code: `0`
- Test Summary: **402 passed; 0 failed; 4 ignored; 0 measured; 0 filtered out** across 30 test binaries and integration test suites.
- Attributed Ignored Tests (4):
  1. `test core_tests ... ignored` (lib doc test harness placeholder)
  2. `test a12_probe_not_pass_case ... ignored` (historical Http12-only option b probe; countersigned option a retained)
  3. `test s1_crash_actor ... ignored` (test-binary actor launched only by a10_s1_process_kill_recovery)
  4. `test s3_crash_actor ... ignored` (isolated process actor invoked by s3_a10_process_exit_recovery)
- Comparison with Garen's baseline (`fmt 0 / build 0 / test 402/0/4`): Exact match. Check 4 is **PASS**.

---

## 4. Deliverables & Branch Registration

- **Review Artifact:** `review-artifacts/darius-docfix-gate-2026-11-13.md`
- **Gate Branch:** `darius/docfix-gate`
- **Tip Under Review:** `daf85e2`
- **Origin Push:** `origin/darius/docfix-gate`
- **Gateway Dispatch:** One-line verdict sent to `garen` via `gw post` using seat key `gw-darius.key`.

**Final Fast Gate Verdict:** **PASS**
