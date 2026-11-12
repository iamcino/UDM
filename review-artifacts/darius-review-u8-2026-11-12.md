# Independent QA Review: UDM Package U8 Gate (`shen/u8-verification-harness` @ `14c94f0`)

**Reviewer:** Darius, UDM Independent Windows QA Gate  
**Date:** 2026-11-12  
**Target:** UDM Package U8 (Verification Harness, Design Section 4)  
**Branch:** `shen/u8-verification-harness`  
**Exact Tip Commit SHA:** `14c94f0a8c4d4a59fad4db3b024ce6596d7818eb` (`14c94f0`)  
**Base Commit SHA:** `fdcecd50fb2320b7264a9386d4e2a8fe77cb2c8b` (`fdcecd5`, `main`)  
**Author:** Shen  
**Review Worktree:** `C:\projects\UDM-u8gate` (clean detached worktree at `14c94f0`, author worktree `C:\projects\UDM-u8` untouched)  
**Governing Envelope:** Envelope rev.3 (test code and test fixtures ONLY, no production code changes)

---

## 1. Executive Summary & Verdict

This is the independent Windows QA gate report for UDM Package U8 (verification harness for the authenticated updater, per design section 4) on branch `shen/u8-verification-harness` at tip commit `14c94f0a8c4d4a59fad4db3b024ce6596d7818eb`.

Package U8 supplies the end-to-end verification harness across loopback TLS network fixtures, exercises the full updater state-machine and refusal semantics, completes missing assertions across intermediate fault-injection recovery cuts, and documents an exhaustive coverage map against section 4 of the U2 design specification (`review-artifacts/shen-u2-design-2026-11-09.md`).

All gates, builds, static analysis checks, test targets, and coverage map audits were executed independently in dedicated worktree `C:\projects\UDM-u8gate`.

### Overall Package Verdict: **PASS**

Tip `14c94f0a8c4d4a59fad4db3b024ce6596d7818eb` satisfies all requirements of envelope rev.3:
1. **Strict Test-Only Scope Envelope:** Exactly 5 files changed (`crates/core/src/update_apply_tests.rs`, `crates/core/tests/common/mod.rs`, `crates/core/tests/common/u8_fixture.rs`, `crates/core/tests/u8_verification_harness.rs`, `review-artifacts/shen-u8-coverage-2026-11-12.md`), with +1311 insertions and 0 deletions. Zero production code files were touched. `crates/core/src/update_apply_tests.rs` gained exactly 22 assertion lines only, without altering any test scenario.
2. **Toolchain & Workspace Cleanliness:** `cargo fmt`, `cargo clippy`, `cargo build`, and `cargo test` all exited with code 0.
3. **Workspace Test Suite Reproducibility:** `cargo test --workspace` exited 0 with **402 passed, 0 failed, 4 ignored** across 30 test suites, exactly reproducing Garen's counted baseline.
4. **U8 Verification Harness Target:** `cargo test -p usagi --test u8_verification_harness` was executed twice consecutively, yielding **10 passed, 0 failed, 0 ignored** on both runs.
5. **Key Hygiene & Zero O3 Pin Leakage:** Zero occurrences of the production O3 publisher or recovery pin strings or raw public key hexes exist within the harness sources. All cryptographic keypairs are generated fresh in-test.
6. **Coverage Map Completeness:** Every section-4 design case is accounted for in `review-artifacts/shen-u8-coverage-2026-11-12.md` with fixed marks (`ALREADY PROVEN`, `HARNESS-NEW`, or `FINDING`), case 16 is recorded as one unified row, and both declared findings are accurately substantiated against production code reality.

---

## 2. Gate Summary Table

| Gate | Description / Command | Exit Code | Status | Details |
|:---:|---|:---:|:---:|---|
| **Gate 1** | Scope & Git Diff Audit (`fdcecd5..14c94f0`) | `0` | **PASS** | Exactly 5 files changed (+1311/-0). Zero production code files touched. `update_apply_tests.rs` gained +22 assertion lines only. |
| **Gate 2a** | `cargo fmt --all -- --check` | `0` | **PASS** | Clean formatting across entire workspace. 0 diffs. |
| **Gate 2b** | `cargo clippy --workspace --all-targets` | `0` | **PASS** | Clean. 0 errors (baseline deprecations/warnings only). |
| **Gate 2c** | `cargo build --workspace` | `0` | **PASS** | Clean native Windows build of all workspace targets. |
| **Gate 2d** | `cargo test --workspace` | `0` | **PASS** | **402 passed, 0 failed, 4 ignored** across 30 test suites (matches counted run). |
| **Gate 3** | U8 Target Repeated Verification | `0` | **PASS** | Run 1: **10 passed, 0 failed, 0 ignored** (0.19s).<br>Run 2: **10 passed, 0 failed, 0 ignored** (0.16s). |
| **Gate 4a** | Grep Harness for O3 Pin Strings | `1` (0 hits) | **PASS** | 0 occurrences of publisher/recovery pin strings or public key hexes in harness files. All test keys generated dynamically. |
| **Gate 4b** | Coverage Map Audit vs Design Section 4 | `0` | **PASS** | All section 4 cases accounted for; marks fixed; case 16 one row; findings marked FINDING. |
| **Finding 1** | Audit of Case 10 (Checks Off, Zero Sockets) | — | **AUDITED** | Confirmed: no checks-off switch exists and no production caller of `fetch` exists in app. |
| **Finding 2** | Audit of Deterministic Intermediate Apply Kill | — | **AUDITED** | Confirmed: cut points (`FailPoint`, `apply_staged_at`, `journal_write`) are `pub(crate)`/private; public path does not pause. |

---

## 3. Gate 1: Git Diff & Scope Audit

### 3.1 Git Diff Stat (`fdcecd50fb2320b7264a9386d4e2a8fe77cb2c8b..14c94f0a8c4d4a59fad4db3b024ce6596d7818eb`)
```text
 crates/core/src/update_apply_tests.rs           |  22 +
 crates/core/tests/common/mod.rs                 |   1 +
 crates/core/tests/common/u8_fixture.rs          | 608 +++++++++++++++++++++++
 crates/core/tests/u8_verification_harness.rs    | 623 ++++++++++++++++++++++++
 review-artifacts/shen-u8-coverage-2026-11-12.md |  57 +++
 5 files changed, 1311 insertions(+)
```

### 3.2 File-by-File Analysis
- **`crates/core/src/update_apply_tests.rs` (+22, -0):**
  This file is the in-crate unit test module (`#[cfg(test)]`) included by `crates/core/src/update_apply.rs`. The 22 lines added consist strictly of assertion completions:
  - Lines 228, 230-231: asserts `report.notice.is_none()` and `log.contains("discarded_prepared")` in `kill_between_exe_rename_and_journal_write_still_keeps_the_old_build`.
  - Lines 253, 255-256: asserts `report.notice.is_none()` and `log.contains("completed_forward")` in `kill_after_old_renamed_completes_forward_when_hashes_verify`.
  - Lines 316, 318-327: asserts `report.notice.is_none()`, `current_journal` is `Step::NewStaged`, and `log.contains("completed_forward")` across all loop failpoints in `kill_during_cli_move_and_during_asset_moves_complete_forward`.
  - Lines 345, 353-354: asserts `report.notice.is_none()` and `log.contains("awaiting_first_start")` in `kill_after_new_staged_awaits_the_first_start_receipt`.
  - Lines 378-379: asserts `log.contains("rolled_back")` in `new_staged_with_a_corrupt_live_file_rolls_back_to_the_previous_build`.
  No test scenarios, setup code, or production interfaces were modified.
- **`crates/core/tests/common/mod.rs` (+1, -0):**
  Registers `pub mod u8_fixture;` for integration tests. Not linked by production binaries.
- **`crates/core/tests/common/u8_fixture.rs` (+608, -0):**
  Local TLS loopback fixture and mock origin infrastructure using `rcgen`, `rustls`, and ephemeral `ring` Ed25519 key generation. Test-only code.
- **`crates/core/tests/u8_verification_harness.rs` (+623, -0):**
  Integration test suite containing 10 integration tests exercising updater cases over loopback TLS.
- **`review-artifacts/shen-u8-coverage-2026-11-12.md` (+57, -0):**
  Documentation coverage map matching section 4 of the design.

Zero production source files (`crates/core/src/update_apply.rs`, `update_fetch.rs`, `update_manifest.rs`, `update_records.rs`, `update_pin.rs`, etc.) were modified.

---

## 4. Gate 2: Workspace Formatting, Clippy, Build, and Tests

### 4.1 Gate 2a: `cargo fmt --all -- --check`
- **Command:** `cargo fmt --all -- --check`
- **Working Directory:** `C:\projects\UDM-u8gate`
- **Exit Code:** `0`
- **Result:** Workspace code is cleanly formatted; 0 diffs.

### 4.2 Gate 2b: `cargo clippy --workspace --all-targets`
- **Command:** `cargo clippy --workspace --all-targets`
- **Exit Code:** `0`
- **Result:** Clean execution across all targets (`udm`, `udm-cli`, `udm-host`, `udm-publisher-tool`, `usagi`, and all tests/benches). Emits zero compiler errors. Baseline Slint viewport deprecations and single-pattern match suggestions were observed, consistent with prior gates.

### 4.3 Gate 2c: `cargo build --workspace`
- **Command:** `cargo build --workspace`
- **Exit Code:** `0`
- **Result:** Successfully compiled all workspace libraries, binaries, and dependencies on Windows MSVC.

### 4.4 Gate 2d: `cargo test --workspace`
- **Command:** `cargo test --workspace`
- **Exit Code:** `0`
- **Result:** **402 passed; 0 failed; 4 ignored** across 30 test suites.
- **Breakdown by Suite:**
  - `crates/core` (lib tests): 205 passed; 0 failed; 1 ignored
  - `crates/core` integration tests:
    - `blob_matrix`: 3 passed; 0 failed; 0 ignored
    - `cancellation_matrix`: 11 passed; 0 failed; 0 ignored
    - `concurrency_stress`: 7 passed; 0 failed; 0 ignored
    - `durability`: 10 passed; 0 failed; 0 ignored
    - `extended_p0`: 1 passed; 0 failed; 0 ignored
    - `fault_injection`: 2 passed; 0 failed; 0 ignored
    - `finalization_recovery`: 2 passed; 0 failed; 0 ignored
    - `handoff`: 10 passed; 0 failed; 0 ignored
    - `hashing`: 4 passed; 0 failed; 0 ignored
    - `large_file_matrix`: 6 passed; 0 failed; 0 ignored
    - `network`: 12 passed; 0 failed; 0 ignored
    - `persistence`: 21 passed; 0 failed; 0 ignored
    - `priority`: 1 passed; 0 failed; 0 ignored
    - `recovery`: 9 passed; 0 failed; 0 ignored
    - `redb_blob_matrix`: 13 passed; 0 failed; 0 ignored
    - `retry_delay`: 3 passed; 0 failed; 0 ignored
    - `retry_exhaustion`: 6 passed; 0 failed; 0 ignored
    - `state_machine`: 18 passed; 0 failed; 0 ignored
    - `state_matrix`: 10 passed; 0 failed; 0 ignored
    - `transport_proof_a`: 3 passed; 0 failed; 1 ignored
    - `transport_s1`: 14 passed; 0 failed; 1 ignored
    - `transport_s2`: 10 passed; 0 failed; 0 ignored
    - `transport_s3`: 11 passed; 0 failed; 1 ignored
    - `u8_verification_harness`: 10 passed; 0 failed; 0 ignored
  - Binaries and Doc-tests: 0 passed; 0 failed; 0 ignored (6 suites)
  - **Total:** Exactly reproduces Garen's counted Windows run (402 passed / 0 failed / 4 ignored).

---

## 5. Gate 3: U8 Verification Harness Target Independent Runs

The integration test target `u8_verification_harness` was run twice independently using `cargo test -p usagi --test u8_verification_harness`:

### 5.1 Run 1
- **Command:** `cargo test -p usagi --test u8_verification_harness`
- **Exit Code:** `0`
- **Output:**
  ```text
  running 10 tests
  test case02_tampered_manifest_is_bad_signature ... ok
  test case05_downgrade_equal_and_lower_versions_refused ... ok
  test case04_whole_file_mismatch_keeps_epoch_and_replay_is_refused ... ok
  test case09_revoked_key_fetch_refused ... ok
  test case07_expired_valid_until_including_equality_refused ... ok
  test case08_issued_at_more_than_one_day_ahead_refused ... ok
  test case06_epoch_replay_equal_lower_and_zero_refused ... ok
  test case04_member_mismatch_keeps_epoch_and_replay_is_refused ... ok
  test case01_valid_manifest_fetch_then_stage ... ok
  test case13_dual_signed_manifest_fetch_after_rotation ... ok

  test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.19s
  ```

### 5.2 Run 2
- **Command:** `cargo test -p usagi --test u8_verification_harness`
- **Exit Code:** `0`
- **Output:**
  ```text
  running 10 tests
  test case02_tampered_manifest_is_bad_signature ... ok
  test case07_expired_valid_until_including_equality_refused ... ok
  test case05_downgrade_equal_and_lower_versions_refused ... ok
  test case04_whole_file_mismatch_keeps_epoch_and_replay_is_refused ... ok
  test case09_revoked_key_fetch_refused ... ok
  test case04_member_mismatch_keeps_epoch_and_replay_is_refused ... ok
  test case06_epoch_replay_equal_lower_and_zero_refused ... ok
  test case08_issued_at_more_than_one_day_ahead_refused ... ok
  test case01_valid_manifest_fetch_then_stage ... ok
  test case13_dual_signed_manifest_fetch_after_rotation ... ok

  test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.16s
  ```

Both runs completed cleanly with exact test counts of **10 passed; 0 failed; 0 ignored**, matching the gate requirement.

---

## 6. Gate 4: O3 Pin Leak Check & Coverage Map Audit

### 6.1 O3 Pin Grep Audit
The production O3 constants defined in `crates/core/src/update_pin.rs` are:
- Publisher Pin SHA-256: `56d4202f4c6c715ea14809e62bddd7b504ce4e78b9412c7ac076e3276ee46538`
- Recovery Pin SHA-256: `43567989750f298cc6bab0180ba82ff3fdf6d943dc34892a302fd4a688448b3f`
- Publisher Public Key Hex: `4f06bdaf79eeef81ccbd9b03e071fbc75d3afcbfc68ec7f5fd34919b365b8ce2`
- Recovery Public Key Hex: `58d8a455fb9ca3edbd9d3d5805f8673567372fffea372e99e34eec1902e4640f`

Grep of the harness source files (`crates/core/tests/u8_verification_harness.rs`, `crates/core/tests/common/u8_fixture.rs`, and `crates/core/src/update_apply_tests.rs`) for each of these string literals returned:
- **Hit Count:** **0 hits** across all harness files.
- **Verification:** Inspection of `crates/core/tests/common/u8_fixture.rs` confirms that ephemeral Ed25519 test keys are generated dynamically via `Ed25519KeyPair::generate_pkcs8(&SystemRandom::new())`, and self-signed TLS certificates are dynamically minted via `rcgen::KeyPair::generate()`. No hardcoded production trust material is present.

### 6.2 Coverage Map Audit vs Design Section 4
The coverage map in `review-artifacts/shen-u8-coverage-2026-11-12.md` was spot-checked against Section 4 ("Verification gates (concrete test harness - Darius review item 6)") of `review-artifacts/shen-u2-design-2026-11-09.md`:

| Case # / Name in Design Sec. 4 | Coverage Map Mark | Coverage Map Citation & Verification |
|---|:---:|---|
| **1. Valid manifest accepted** | `HARNESS-NEW` | `case01_valid_manifest_fetch_then_stage`: Full composition of TLS loopback fetch, manifest validation, epoch update, and staging. Live install untouched. |
| **2. Tampered manifest refused** | `HARNESS-NEW on the fixture` | `case02_tampered_manifest_is_bad_signature`: One byte flipped; returns `BadSignature` on both origins; 0 payload hits. |
| **3. Wrong key refused** | `ALREADY PROVEN` | `manifest_refusal_prevents_any_payload_request` (`update_fetch_tests.rs`); `wrong_key_is_refused` (`update_manifest.rs`). |
| **4. Payload hash mismatch discarded** | `ALREADY PROVEN` (discard) / `HARNESS-NEW` (epoch) | Discard proven in `update_fetch_tests.rs`. Harness tests `case04_whole_file_mismatch_...` and `case04_member_mismatch_...` assert epoch retained and subsequent replay refused. |
| **5. Downgrade version refused** | `HARNESS-NEW on the fixture` | `case05_downgrade_equal_and_lower_versions_refused`: Refuses equal (0.1.5) and lower (0.1.0) versions against installed 0.1.5 with `VersionNotIncreasing`. |
| **6. Epoch replay refused** | `HARNESS-NEW on the fixture` | `case06_epoch_replay_equal_lower_and_zero_refused`: Refuses epochs 6, 5, and 0 against stored epoch 6 with `EpochNotIncreasing`. |
| **7. Expired valid_until refused** | `HARNESS-NEW on the fixture` | `case07_expired_valid_until_including_equality_refused`: Refuses `valid_until == now` and `valid_until == now - 1` with `Expired`. |
| **8. issued_at > 1 day ahead refused** | `HARNESS-NEW on the fixture` | `case08_issued_at_more_than_one_day_ahead_refused`: Refuses 2 days ahead (`IssuedTooFarAhead`); accepts 1 day ahead. |
| **9. Revoked key refused** | `HARNESS-NEW for the refused fetch` | `case09_revoked_key_fetch_refused`: Revocation record accepted into trust state; manifest fetch signed by revoked key refused with `RevokedKey`. |
| **10. Checks off, zero sockets** | `FINDING` | No checks-off switch exists and no production caller invokes `fetch`. Declared as Finding 1. |
| **11. Staging does not swap** | `ALREADY PROVEN` | `staging_holds_the_candidate_and_touches_nothing_live` (`update_apply_tests.rs`). |
| **12. Receipt and reclaim** | `ALREADY PROVEN` | `successful_start_records_completed_and_reclaims_the_old_build`, `two_completed_swaps_never_hold_two_previous_builds` (`update_apply_tests.rs`). |
| **13. Dual-signature transition** | `HARNESS-NEW` (composition) | `case13_dual_signed_manifest_fetch_after_rotation`: Rotation record accepted; dual-signed manifest fetched and verified during transition window. |
| **14. Kill after Prepared** | `ALREADY PROVEN` | `kill_after_prepared_discards_the_journal_and_keeps_the_old_build` (`update_apply_tests.rs`). |
| **15. Kill after OldRenamed** | `ALREADY PROVEN` | `kill_after_old_renamed_completes_forward_when_hashes_verify`, `kill_after_old_renamed_rolls_back_when_the_staged_candidate_is_corrupt`. |
| **16. Kill after NewStaged** | `ALREADY PROVEN` | Recorded as **one row** covering `kill_after_new_staged_awaits_the_first_start_receipt` and `new_staged_with_a_corrupt_live_file_rolls_back_to_the_previous_build`. |
| **Kill during udm.exe rename** | `ALREADY PROVEN as a hand-built cut` | `kill_between_exe_rename_and_journal_write_still_keeps_the_old_build` (`update_apply_tests.rs`). |
| **Kill during udm-cli/assets move** | `ALREADY PROVEN` | `kill_during_cli_move_and_during_asset_moves_complete_forward` (`update_apply_tests.rs`). |
| **Deterministic OS kill at cuts** | `FINDING` | Cut points are `pub(crate)`/private; public apply does not pause. Declared as Finding 2. |

- All cases from Section 4 are present.
- Marks adhere strictly to the allowed set (`ALREADY PROVEN`, `HARNESS-NEW`, `FINDING`).
- Case 16 is formatted as exactly one unified row.

---

## 7. Audit of the Two Declared Findings

The author declared two explicit findings in the coverage map and READY report rather than attempting out-of-scope code modifications. Both findings were audited independently against the codebase:

### 7.1 Finding 1: Case 10 (Checks Off, Zero Sockets)
- **Author's Statement:**
  > *"No checks-off switch exists and no production caller invokes `fetch`; there is nothing to switch off and no surface whose silence could be measured. Not a harness test; the READY report carries this as finding 1."*
- **Audit Against Code:**
  A comprehensive inspection of the repository confirms:
  1. Neither GUI (`crates/gui`) nor CLI (`crates/cli`) contains any background worker, scheduler, or network polling thread for updates.
  2. The only CLI update command is `udm-cli update pin` (`crates/cli/src/main.rs:234-239`), which performs local in-memory fingerprint verification and prints hashes without opening network sockets.
  3. `FetchSession::fetch` is referenced exclusively from test files (`crates/core/src/update_fetch_tests.rs` and `crates/core/tests/u8_verification_harness.rs`).
  4. There is no configuration field in `Settings` or `Config` representing an "updates off" toggle because automatic updates were never wired in the product.
- **Audit Conclusion:** The author's finding is **100% accurate**. Creating an artificial mock test for a non-existent production switch would have zero fidelity.

### 7.2 Finding 2: Deterministic OS-Process Kill at Intermediate Cuts
- **Author's Statement:**
  > *"The cut points are `pub(crate)` (`FailPoint` at `crates/core/src/update_apply.rs:899`, `apply_staged_at`, and the private `journal_write` at `crates/core/src/update_apply.rs:455`); the public apply path does not pause, and a deterministic OS kill cannot be timed to an intermediate cut without widening that visibility or adding a production pause — both forbidden in U8. The in-crate fault-injection proof above stands as the evidence. Carried in the READY report as finding 2."*
- **Audit Against Code:**
  Verification in `crates/core/src/update_apply.rs` confirms:
  1. `FailPoint` is declared as `pub(crate) enum FailPoint` (line 899).
  2. `apply_staged_at` is declared as `pub(crate) fn apply_staged_at` (line 938).
  3. `journal_write` is a private function `fn journal_write` (line 455).
  4. The public entry point `apply_staged` executes the entire swap sequence synchronously without yielding or pausing.
  5. An external test binary under `tests/` cannot access `FailPoint` or `apply_staged_at` across crate boundaries. Spawning an external OS process executing `apply_staged` and attempting to kill it from the outside cannot deterministically intercept the microseconds between `std::fs::rename` calls without modifying production code to add synchronization barriers or widening `pub(crate)` visibility. Both would violate envelope rev.3 ("test code and test fixtures ONLY, no production code changes").
  6. The in-crate unit tests in `crates/core/src/update_apply_tests.rs` simulate every one of these intermediate cut states with full fidelity, verified now with complete assertions on outcome, notice, journal state, and recovery log contents.
- **Audit Conclusion:** The author's finding is **100% accurate** and represents sound engineering judgment.

---

## 8. Deliverable & Branch Registration

- **Verdict Artifact:** `review-artifacts/darius-review-u8-2026-11-12.md`
- **Verdict Branch:** `darius/u8-gate` (created at `14c94f0a8c4d4a59fad4db3b024ce6596d7818eb`)
- **Pushed To:** `origin/darius/u8-gate`

**Verdict:** **PASS**
