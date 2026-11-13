# Independent QA Review: UDM Fast Gate on Record-Signing Package (`shen/recordsign-tool` @ `cb18a18`)

**Reviewer:** Darius, UDM Independent Windows QA Gate  
**Date:** 2026-11-13  
**Target:** Record-signing commands on `crates/publisher-tool` (`sign-rotation` and `sign-revocation`)  
**Branch Under Review:** `shen/recordsign-tool`  
**Tip Commit SHA:** `cb18a1898632314534b38a0e5b7947bb9dd05876` (`cb18a18`)  
**Base / Parent Commit SHA:** `da7936bec778a1b89aa911847eb8a9c9e189cee4` (`da7936b`, `origin/main`)  
**Author:** Shen <shen@udm.local> (commit `940c8033` landed by Garen via `git am`)  
**Review Worktree:** `C:\projects\UDM-rsgate` (branch `darius/recordsign-gate` at `cb18a18`)  
**Governing Envelope:** CONFIRMED envelope rev.2 (`review-artifacts/viktor-fidelity-recordsign-rev2-2026-11-13.md`, Viktor fidelity CONFIRM, artifact on `main`)

---

## 1. Executive Summary & Verdict

This is the independent Windows QA gate report for the record-signing package on commit `cb18a1898632314534b38a0e5b7947bb9dd05876` (`cb18a18`), branched from `main` at `da7936bec778a1b89aa911847eb8a9c9e189cee4` (`da7936b`).

The package closes the producer gap left by the landed U5 updater client: while the client verifies and accepts rotation and revocation records (`crates/core/src/update_records.rs`), repository tooling previously lacked the ability to emit them. The commit adds two offline commands to `crates/publisher-tool`:
- `sign-rotation`: signs a `RotationRecord` with the current publisher key file, accepting the successor as a public-key file (the `keygen` `.pub` format) where the pin is computed from the key bytes;
- `sign-revocation`: signs a `RevocationRecord` with the recovery key file, naming the publisher pin to revoke.

Per confirmed envelope rev.2, the tool conforms strictly to the client (never the reverse), using the client's own `verify` methods as refusal oracles.

All 5 gate verification checks mandated by the audit instructions were executed independently in dedicated worktree `C:\projects\UDM-rsgate`.

### Overall Verdict: **PASS**

1. **Diff Scope:** **PASS**. `git diff da7936b..cb18a18` touches strictly 3 files within `crates/publisher-tool` (`lib.rs`, `main.rs`, `tests/record_signing_tests.rs`). Zero files modified outside `crates/publisher-tool`.
2. **Round-Trip Truth:** **PASS**. The test suite drives generated records through real client acceptance APIs (`accept_rotation_record` / `accept_revocation_record` via `FetchSession::with_tls` + `set_recovery_key` on fresh TEST keys), followed by `Manifest::verify_governed`. Publisher-tool tests: **32 passed, 0 failed, 0 ignored** (10 existing + 22 new). Code inspection confirms genuine client verifier invocation with zero verifier re-implementation.
3. **Refusal Coverage:** **PASS**. All refusal conditions and boundary acceptances specified in envelope rev.2 are honored in both code and tests (computed successor pin from raw public key, strict window inequality and 30-day cap, zero epoch refusal, successor == signer refusal, compiled recovery key refusals, exact 30-day boundaries accepted, 64-character lowercase hex revocation targets, and client `FetchError::Trust` on cross-wired TEST keys).
4. **Non-interference & Key Hygiene:** **PASS**. Zero behavioral modifications to `sign-manifest` or `keygen`. No real key material or real production records exist anywhere in the diff (only dynamic ephemeral TEST keys generated in-test; compiled public constants referenced solely for negative refusal checks).
5. **Toolchain & Workspace Gates:** **PASS**.
   - `cargo fmt --all -- --check`: Exit `0` (clean).
   - `cargo test --workspace`: Exit `0`, with **424 passed; 0 failed; 4 ignored; 0 measured; 0 filtered out** across 31 test suites (independently reproducing Garen's 424/0/4 test baseline).
   - Clippy check: `cargo clippy -p udm-publisher-tool --no-deps -- -D warnings` and `cargo clippy -p udm-publisher-tool --tests --no-deps -- -D warnings` both exited `0` with 0 warnings/errors. Workspace clippy fails exclusively on pre-existing engine lints in `crates/core` that are present on `main` (recorded finding, not part of this gate).

---

## 2. Gate Summary Table

| Check | Requirement / Scope | Command / Verification | Exit Code | Result | Details |
|:---:|---|---|:---:|:---:|---|
| **Check 1** | Diff Scope Audit | `git diff --stat da7936b..cb18a18` | `0` | **PASS** | Touches only 3 files inside `crates/publisher-tool`: `lib.rs`, `main.rs`, `tests/record_signing_tests.rs` (+1097/-2). Zero changes outside tool crate. |
| **Check 2** | Round-Trip Client Verification & Test Counts | `cargo test -p udm-publisher-tool` & source audit | `0` | **PASS** | **32 passed, 0 failed, 0 ignored** (10 existing + 22 new). Tests call real `accept_rotation_record` / `accept_revocation_record` on `FetchSession` and assert governed manifest verification. |
| **Check 3** | Refusal & Boundary Coverage Audit | Code audit of `lib.rs` / `main.rs` & 22 unit tests | `0` | **PASS** | Full refusal list honored: computed pin from `.pub`, exact 30-day lead/window accepted, epoch 0 refused, identical key refused, recovery pin revoking refused, cross-wire `FetchError::Trust`. |
| **Check 4** | Non-interference & Key Hygiene | Diff inspection & regex scan | `0` | **PASS** | `sign-manifest` and `keygen` untouched in behavior. Zero real keys, seeds, or records in diff. |
| **Check 5a** | Formatting Check | `cargo fmt --all -- --check` | `0` | **PASS** | Workspace clean. Exit code 0. |
| **Check 5b** | Independent Workspace Test Run | `cargo test --workspace` | `0` | **PASS** | **424 passed; 0 failed; 4 ignored** across 31 test suites (100% pass rate, reproduces Garen's count). |
| **Check 5c** | Clippy Audit (`crates/publisher-tool`) | `cargo clippy -p udm-publisher-tool --no-deps -- -D warnings` | `0` | **PASS** | 0 warnings, 0 errors in tool crate (production code and tests). |

---

## 3. Detailed Verification Evidence

### 3.1 Check 1: Diff Scope Audit

Command:
```powershell
git diff --name-status da7936b..cb18a18
git diff --stat da7936b..cb18a18
```

Output:
```text
M       crates/publisher-tool/src/lib.rs
M       crates/publisher-tool/src/main.rs
A       crates/publisher-tool/tests/record_signing_tests.rs

 crates/publisher-tool/src/lib.rs                   | 175 ++++-
 crates/publisher-tool/src/main.rs                  | 145 +++-
 .../publisher-tool/tests/record_signing_tests.rs   | 779 +++++++++++++++++++++
 3 files changed, 1097 insertions(+), 2 deletions(-)
```

**Audit Findings:**
- Exactly 3 files modified, all located strictly in `crates/publisher-tool/`.
- Zero touched files in `crates/core`, `crates/gui`, `crates/cli`, `crates/host`, or repository root.
- Check 1 is **PASS**.

---

### 3.2 Check 2: Round-Trip Truth & Tool Test Counts

Command:
```powershell
cargo test -p udm-publisher-tool
```

Output:
```text
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

running 10 tests
test keygen_writes_files_prints_pin_and_refuses_overwrite ... ok
test epoch_rules_and_previous_manifest_required ... ok
test signing_is_deterministic_with_fixed_inputs ... ok
test manifest_signed_with_key_a_fails_under_trust_root_b ... ok
test round_trip_verifies_under_the_client_verifier ... ok
test tampered_member_fails_the_signed_file_entry ... ok
test validity_window_is_exactly_fourteen_days ... ok
test url_rules ... ok
test directory_entries_skipped_and_unsafe_paths_refused ... ok
test second_key_flag_is_refused_by_the_cli ... ok
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.10s

running 22 tests
test revocation_refused_when_key_id_is_not_lowercase_hex ... ok
test revocation_refused_when_key_id_is_the_signing_key ... ok
test cross_wired_revocation_signed_by_the_publisher_key_fails_client_trust ... ok
test revocation_happy_path_writes_a_record_the_client_verifier_accepts ... ok
test cross_wired_rotation_signed_by_the_recovery_key_fails_client_trust ... ok
test rotation_boundaries_exactly_30_day_lead_and_window_are_accepted ... ok
test revocation_refused_when_key_id_is_the_compiled_recovery_pin ... ok
test cli_sign_rotation_with_a_short_lead_fails_and_writes_nothing ... ok
test rotation_refused_when_dual_window_is_longer_than_30_days ... ok
test rotation_refused_when_announced_epoch_is_zero ... ok
test rotation_refused_when_cutover_epoch_is_not_past_announced ... ok
test rotation_refused_when_a_timestamp_is_negative ... ok
test rotation_happy_path_writes_a_record_the_client_verifier_accepts ... ok
test rotation_refused_when_output_already_exists ... ok
test cli_sign_rotation_and_revocation_end_to_end ... ok
test rotation_refused_when_successor_file_is_not_a_public_key ... ok
test rotation_refused_when_dual_window_is_empty ... ok
test rotation_refused_when_successor_is_the_signing_key ... ok
test rotation_refused_when_lead_is_shorter_than_30_days ... ok
test rotation_refused_when_successor_is_the_compiled_recovery_key ... ok
test round_trip_revocation_then_the_client_refuses_that_publisher ... ok
test round_trip_rotation_then_dual_signed_manifest_verifies_with_both_pins ... ok
test result: ok. 22 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.51s
```

**Verification of Genuine Client Verifier Invocation:**
Inspection of `crates/publisher-tool/tests/record_signing_tests.rs` confirms:
1. `session()` instantiates a real `FetchSession::with_tls` with origin URLs, installs root trust for key A (`trust_root_of(&keys.a_pub)`), and installs recovery key C via `session.set_recovery_key(pub_bytes(&keys.c_pub), &pin_of_pub(&keys.c_pub))`.
2. `round_trip_rotation_then_dual_signed_manifest_verifies_with_both_pins`:
   - Tool executes `sign_rotation`, writing raw `rotation.json`.
   - Client imports raw bytes via `session.accept_rotation_record(&bytes, T0 + DAY, 5)`.
   - A dual-signed manifest is produced with `tool_sign_manifest` using both key A and successor key B.
   - Client verifies the manifest with `manifest.verify_governed(&decision, ...)`, asserting `verified.signer_pins()` contains both the retiring pin and successor pin during the dual window.
3. `round_trip_revocation_then_the_client_refuses_that_publisher`:
   - Manifest signed by publisher A verifies prior to revocation.
   - Tool executes `sign_revocation` with recovery key C for publisher pin A.
   - Client imports raw bytes via `session.accept_revocation_record(&bytes, T0)`.
   - Subsequent `verify()` of publisher A's manifest immediately fails with `Refusal::RevokedKey { key_id }`.
4. Neither the client parser nor verification rules are mocked or duplicated in the test suite; they are imported directly from `usagi::update_fetch`, `usagi::update_manifest`, and `usagi::update_records`.

Check 2 is **PASS**.

---

### 3.3 Check 3: Refusal & Boundary Coverage Audit

Code and test audit confirms exhaustive coverage of the envelope rev.2 refusal list:

1. **Successor Input Format & Pin Computation:**
   - Code: `load_public_key` in `lib.rs:522-535` parses 64 lowercase hex characters and validates 32 Ed25519 public key bytes. `sign_rotation` computes `Ed25519Identity::from_public_key(successor_bytes)`. No declared pin is accepted as an input.
   - Wire format: `rotation_to_json` writes `"new_public_key": hex::encode(record.successor.public_key())`.
   - Test: `rotation_refused_when_successor_file_is_not_a_public_key` asserts refusal and zero file written.
2. **Dual-Signature Window Boundaries:**
   - Window requirement: `cutover_at < window_until <= cutover_at + 30 days`.
   - CLI: `--window-until` is required; no default window is provided.
   - Tests:
     - `rotation_refused_when_dual_window_is_empty` (`window_until == cutover_at`): refused, no file written.
     - `rotation_refused_when_dual_window_is_longer_than_30_days` (`window_until == cutover_at + 30*DAY + 1`): refused, no file written.
     - `rotation_boundaries_exactly_30_day_lead_and_window_are_accepted` (`window_until == cutover_at + 30*DAY`): **accepted**, file written.
3. **Lead Time Boundaries:**
   - Test `rotation_refused_when_lead_is_shorter_than_30_days` (`cutover_at == T0 + 29*DAY`): refused, no file written.
   - Test `rotation_boundaries_exactly_30_day_lead_and_window_are_accepted` (`cutover_at == T0 + 30*DAY`): **accepted**, file written.
4. **Epoch Constraints:**
   - Test `rotation_refused_when_announced_epoch_is_zero`: refused, no file written.
   - Test `rotation_refused_when_cutover_epoch_is_not_past_announced` (`cutover_epoch == announced_epoch`): refused, no file written.
   - Test `rotation_boundaries_...` with `cutover_epoch == announced_epoch + 1`: **accepted**.
5. **Key Separation & Forbidden Keys in Rotation:**
   - Test `rotation_refused_when_successor_is_the_signing_key`: refused, no file written.
   - Test `rotation_refused_when_successor_is_the_compiled_recovery_key`: refused, no file written.
   - Signer compiled recovery check: `RotationRecord::verify` returns `RecoveryKeyForbidden`.
   - Test `cross_wired_rotation_signed_by_the_recovery_key_fails_client_trust`: tool signs with provided key, but client's `accept_rotation_record` refuses with `FetchError::Trust(_)`.
6. **Revocation Refusals:**
   - Hex validation: `lib.rs:623-625` checks `is_lower_hex(revoked_key_id, 64)`.
   - Test `revocation_refused_when_key_id_is_not_lowercase_hex` (tests uppercase `A`, non-hex `z`, short string): all refused, no file written.
   - Test `revocation_refused_when_key_id_is_the_signing_key`: refused ("cannot name the recovery key"), no file written.
   - Test `revocation_refused_when_key_id_is_the_compiled_recovery_pin`: refused ("cannot name the recovery key"), no file written.
   - Test `cross_wired_revocation_signed_by_the_publisher_key_fails_client_trust`: revocation signed by publisher A is refused by client `accept_revocation_record` with `FetchError::Trust(_)`.
7. **Negative Timestamps & Overwrite Protection:**
   - Test `rotation_refused_when_a_timestamp_is_negative`: refused, no file written.
   - Tests `rotation_refused_when_output_already_exists`: existing output is never overwritten.

Check 3 is **PASS**.

---

### 3.4 Check 4: Non-interference & Key Hygiene

**Non-interference with Existing Commands:**
- In `crates/publisher-tool/src/lib.rs`:
  - `keygen` (lines 141–160): Unaltered.
  - `sign_manifest` (lines 182–266): Unaltered.
- In `crates/publisher-tool/src/main.rs`:
  - `cmd_keygen` and `cmd_sign`: Unaltered.
  - `parse_flags`: Unaltered.
- Existing tests: All 10 tests in `crates/publisher-tool/tests/publisher_tool_tests.rs` continue to pass without alteration.

**Key Hygiene Audit:**
- Diff search for private keys, PEM blocks, or embedded secret seeds:
  ```powershell
  git diff da7936b..cb18a18 | Select-String -Pattern "BEGIN|PRIVATE KEY"
  ```
  Result: Only matching line is the crate doc-comment in `lib.rs`.
- All keys in `crates/publisher-tool/tests/record_signing_tests.rs` are ephemeral TEST keys generated in a temporary directory via `keygen()`.
- Compiled constants from `usagi::update_pin` (`RECOVERY_PUBLIC_KEY`, `RECOVERY_PIN_SHA256`) are public values referenced strictly to assert negative refusal behavior. No private keys corresponding to compiled identities exist in the repository.

Check 4 is **PASS**.

---

### 3.5 Check 5: Workspace Gates & Build Integrity

#### 5.1 Formatting Gate
Command:
```powershell
cargo fmt --all -- --check
```
Exit Code: `0` (clean, zero formatting discrepancies).

#### 5.2 Workspace Test Suite Gate
Command:
```powershell
cargo test --workspace
```
Exit Code: `0`

**Test Result Summary:**
- **Passed:** 424
- **Failed:** 0
- **Ignored:** 4 (`s1_crash_actor`, `a12_probe_not_pass_case`, `s3_crash_actor`, `engine_sync_recovers_after_crash`)
- **Total Test Suites:** 31

The independent test count (**424 passed / 0 failed / 4 ignored**) exactly confirms Garen's execution count.

#### 5.3 Clippy Static Analysis Gate
Command:
```powershell
cargo clippy -p udm-publisher-tool --no-deps -- -D warnings
cargo clippy -p udm-publisher-tool --tests --no-deps -- -D warnings
```
Exit Code: `0`

**Clippy Audit Findings:**
- Production code in `crates/publisher-tool`: **0 warnings, 0 errors**.
- Test targets in `crates/publisher-tool`: **0 warnings, 0 errors**.
- Workspace clippy note: As documented in previous gate reports, `cargo clippy -D warnings` across the full workspace fails on pre-existing engine lints in `crates/core` that are identical on `main`. Zero clippy issues originate from or exist within `crates/publisher-tool`.

Check 5 is **PASS**.

---

## 4. Final Conclusion & Recommendation

Commit `cb18a1898632314534b38a0e5b7947bb9dd05876` on branch `shen/recordsign-tool` meets every requirement of the confirmed envelope rev.2:
- Diff is strictly isolated to `crates/publisher-tool`.
- Both new commands conform cleanly to the landed U5 verifier without altering client code or prior publisher commands.
- Negative test refusal coverage and positive round-trip integration with `FetchSession` and `Manifest::verify_governed` are proven.
- Workspace test suite and toolchain gates pass cleanly.

**Verdict: PASS.** The package is ready for merge into `main`.
