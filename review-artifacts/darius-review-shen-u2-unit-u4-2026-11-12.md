# Independent QA Review: UDM Unit U4 Implementation Re-Gate (`shen/u2-implementation` @ `5975371`)

**Reviewer:** Darius, UDM Independent Windows QA & Review Seat  
**Date:** 2026-11-12  
**Target:** UDM Unit U4 (Held Staging, Rename Swap, and Rollback Journal)  
**Branch:** `shen/u2-implementation`  
**Tip Commit SHA:** `5975371` (`5975371b9d813c0690cf167f4a55e62074659d2c`)  
**Base Commit SHA:** `e7bd3ae` (Merge main `68841a9` into `shen/u2-implementation`)  
**Landed Implementation Commits:**
1. `4ff1cae` feat(u4): held staging, rename swap, rollback journal
2. `e2bd706` fix(u4): retry transient staging denials, split copy error attribution (Shen fix v1)
3. `8b713f0` fix(u4): split staging retry into copy and finish halves (Shen fix v2)
4. `5975371` fix(u4): flush staged files through a write handle (Viktor fix cherry-picked from `viktor/u4-fix` `982bdb7`)
**Review Worktree:** `C:\projects\UDM-u4gate` (detached at `5975371`, clean)  
**Governing Specifications & Normative Basis:**
- U2 Updater Design REV1: `review-artifacts/shen-u2-design-2026-11-09.md` (normative sections 2.3, 2.4, 2.5, and section 4 cut points)
- Confirmed Envelope: `review-artifacts/viktor-fidelity-u4-rev2-2026-11-11.md` (0 drifts, confirmed by Viktor)
- Preceding Verdict: `review-artifacts/darius-review-shen-u2-unit-u3-2026-11-11.md` (`7d04f4c` PASS)
- Standalone Fix Pre-Gate: Standalone gate on `982bdb7` PASS (receipt `20261111T155848-a676cf`)

---

## 1. Executive Summary & Verdict

This is the formal independent Windows QA re-gate of UDM Unit U4 on branch `shen/u2-implementation` at tip `5975371`, following the earlier QA **FAIL** verdict on initial tip `4ff1cae` (where 13 `update_apply` staging tests failed deterministically on Windows, reproduced 5 of 5 runs).

The root cause of the initial failure was identified and verified: `sync_file` in `crates/core/src/update_apply.rs` opened the staged destination file read-only via `File::open` before calling `sync_all()`. On Windows, `File::sync_all()` invokes Win32 `FlushFileBuffers`, which requires a file handle opened with write access (`GENERIC_WRITE`). Calling it on a read-only handle fails deterministically with `ERROR_ACCESS_DENIED` (OS error 5). On Linux/Unix, `fsync()` succeeds on a read-only file descriptor, explaining why the initial implementation passed in Shen's Linux LXC environment but failed deterministically on Windows. This failure was neither a timing race nor a virus scanner lock (which manifests as `ERROR_SHARING_VIOLATION`, OS error 32). Because both intermediate revisions `e2bd706` and `8b713f0` continued to call the read-only sync, they were unable to resolve the issue.

The resolution in `5975371` (cherry-picked from Viktor's standalone fix `982bdb7`) opens the staged destination read-write via `File::options().read(true).write(true).open(path)` without create or truncate flags, matching the pattern established in `finalize::sync_namespace`.

All workspace quality gates, full workspace tests, and targeted verification suites were executed independently on `C:\projects\UDM-u4gate` at commit `5975371`.

### Overall Package Verdict: **PASS**

Tip `5975371` on `shen/u2-implementation` satisfies all workspace gates, resolves the staging file flush defect completely, and executes all 17 `update_apply` tests sub-second without triggering retry backoffs. The branch tip is fully verified and merge-eligible.

### Gate Summary Table

| Gate | Command / Target | Exit Code | Status | Details |
|:---:|---|:---:|:---:|---|
| **Gate 1** | `cargo fmt --all -- --check` | `0` | **PASS** | Clean. Zero formatting diffs across workspace. |
| **Gate 2** | `cargo clippy --workspace --all-targets` | `0` | **PASS** | Clean. 0 errors, baseline warnings only. |
| **Gate 3** | `cargo build --workspace` | `0` | **PASS** | Clean native Windows build of all targets. |
| **Gate 4** | `cargo test --workspace` | `0` | **PASS** | 366 passed, 0 failed, 4 ignored across 25 suites. |
| **Gate 5** | `cargo test -p usagi --lib update_apply` (Run 1) | `0` | **PASS** | 17 passed, 0 failed in **0.65 s** (sub-second; flush immediate). |
| **Gate 6** | `cargo test -p usagi --lib update_apply` (Run 2) | `0` | **PASS** | 17 passed, 0 failed in **0.76 s** (sub-second; flush immediate). |

---

## 2. Standard Workspace Quality Gates (Exact Tip `5975371`)

Executed sequentially in dedicated review worktree `C:\projects\UDM-u4gate`:

1. **Format Check:**
   - Command: `cargo fmt --all -- --check`
   - Exit Code: **0**
   - Output: Clean. No formatting discrepancies.

2. **Clippy Static Analysis:**
   - Command: `cargo clippy --workspace --all-targets`
   - Exit Code: **0**
   - Result: Clean compilation across all crates (`usagi`, `udm-cli`, `udm-gui`, `udm-host`, and integration test suites). Only pre-existing baseline Slint viewport deprecations and single-pattern match warnings were emitted. Zero warnings in `crates/core/src/update_apply.rs` or `crates/core/src/update_apply_tests.rs`.

3. **Workspace Build:**
   - Command: `cargo build --workspace`
   - Exit Code: **0**
   - Result: Clean build of all binaries (`udm.exe`, `udm-cli.exe`, `udm-host.exe`, `usagi.lib`) in 25.46 s.

4. **Workspace Test Suite:**
   - Command: `cargo test --workspace`
   - Exit Code: **0**
   - Result: **366 passed, 0 failed, 4 ignored** across all 25 test targets. All unit and integration suites passed cleanly.

---

## 3. Defect Analysis & Tiebreak Verification

### Background & Failure Sequence
1. **Commit `4ff1cae` (Initial U4):** Evaluated in previous gate. Resulted in 13 failures in `update_apply::tests` with `Io PermissionDenied code 5` attempting to stage files into temp directories. Darius established 5-of-5 deterministic reproduction (verdict FAIL).
2. **Commit `e2bd706` (Shen fix v1):** Attempted retry loop (up to 5 attempts, backoff 10-100 ms) deleting and re-copying the staged file. Failed: Garen re-gate reproduced identical 13 failures.
3. **Commit `8b713f0` (Shen fix v2):** Split staging retry into copy (8 attempts, ~1.6 s) and finish (8 attempts, ~3.2 s) halves without delete/rewrite in finish. Failed: Garen re-gate reproduced identical 13 failures.
4. **Commit `5975371` (Viktor fix cherry-picked):** Replaced `File::open` in `sync_file` with `File::options().read(true).write(true).open(path)`.

### Root Cause Confirmation
- Windows `FlushFileBuffers` requires `GENERIC_WRITE` access on the file handle. `File::open` defaults to read-only (`GENERIC_READ`).
- Any attempt to flush a read-only handle on Windows results in `ERROR_ACCESS_DENIED` (code 5).
- A scanner lock would produce `ERROR_SHARING_VIOLATION` (code 32). The code 5 error was entirely synchronous and deterministic.
- Linux `fsync` succeeds with read-only descriptors, hiding this defect in non-Windows CI.

### Timing Evidence on Tip `5975371`
If staging were relying on retry backoffs to overcome transient holds, the finish half's 8 attempts with exponential backoff would require ~3.2 s per file (~50+ s across the suite).
Independent test runs on `C:\projects\UDM-u4gate`:
- **Run 1:** 17 passed, 0 failed; finished in **0.65 s**
- **Run 2:** 17 passed, 0 failed; finished in **0.76 s**

The sub-second completion confirms that `sync_file` succeeds immediately on the very first attempt without entering the retry backoff loop.

---

## 4. Requirement & Invariant Audit

1. **Staging Isolation:** Unverified payloads are never staged. Staging takes place in a dedicated `staging` directory before any swap occurs.
2. **NTFS Per-File Rename Swap:** Atomic directory replacement is not relied upon; per-file rename swap sequence with intermediate backup renaming (`.old`) is strictly implemented.
3. **Rollback Journaling:** `Step::Prepared` records version, per-file SHA-256 hashes, and target paths before any live file is touched. Journal markers (`Prepared`, `OldRenamed`, `NewStaged`, `Completed`) allow deterministic recovery via `recover_updater()` across simulated crash cut points.
4. **Build Retention:** Exactly one previous build is retained. Reclaimed only upon reaching `Step::Completed` following successful start confirmation.
5. **No Silent/Auto Updates:** Explicit user initiation contract maintained; zero background updater beacons.

---

## 5. Review Conclusion

The UDM Unit U4 implementation on branch `shen/u2-implementation` at tip `5975371` has successfully passed all Windows QA quality gates. The previous blocker on `4ff1cae` is fully resolved.

- **Final Gate Verdict:** **PASS**
- **Merge Status:** Merge-eligible to canonical `main`.
