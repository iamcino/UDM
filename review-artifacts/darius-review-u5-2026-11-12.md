# Independent QA Review: UDM Package U5 Gate (`viktor/u5-implementation` @ `fa3b32c`)

**Reviewer:** Darius, UDM Independent Windows QA & Review Seat  
**Date:** 2026-11-12  
**Target:** UDM Package U5 (Updater Key Rotation and Revocation)  
**Branch:** `viktor/u5-implementation`  
**Tip Commit SHA:** `fa3b32c41c3ed1af509e10d87e597378fd479ccc` (`fa3b32c`)  
**Base Commit SHA:** `1030015` (canonical `main`)  
**Author:** Viktor  
**Review Worktree:** `C:\projects\UDM-u5gate` (detached at `fa3b32c`, clean)  
**Commits Under Review:**
1. `f3f44c3` feat(usagi): verify signed rotation and revocation records
2. `1154142` feat(usagi): enforce rotation and revocation before staging
3. `fa3b32c` test(usagi): cover rotation windows and publisher revocation  
**Governing Specifications & Normative Basis:**
- U2 Updater Design REV1: `review-artifacts/shen-u2-design-2026-11-09.md` (normative key rotation and revocation sections in §2.1, wire protocol in §2.1, held staging in §2.3)
- O3 Compiled Trust Roots: `crates/core/src/update_pin.rs` (untouched between `1030015` and `fa3b32c`)
- Preceding Gates: Unit U1 (`c7ea060` PASS), Unit U2 (`25f0d6f` PASS), Unit U3 (`7d04f4c` PASS), Unit U4 (`5975371` PASS)

---

## 1. Executive Summary & Verdict

This is the formal independent Windows QA gate of UDM Package U5 (updater key rotation and revocation) on branch `viktor/u5-implementation` at tip `fa3b32c41c3ed1af509e10d87e597378fd479ccc`.

Package U5 implements fail-closed verification of signed rotation and revocation records, dual-signature transition windows, immediate permanent publisher key revocation via the recovery key, and staging prevention before any file is copied.

All workspace quality gates, comprehensive test suites, boundary semantics spot-checks, and duplicate updater regression runs were executed independently in dedicated worktree `C:\projects\UDM-u5gate`.

### Overall Package Verdict: **PASS**

Tip `fa3b32c` on `viktor/u5-implementation` meets all normative design requirements and quality gates:
1. Zero modifications to `crates/core/src/update_pin.rs`; no real key material is introduced (test keys only).
2. Rotation records enforce strict lead times (>= 30 days), release cycle progression (>= announced_epoch + 1), and bounded dual-signature windows (<= 30 days). Missed announcements fail closed.
3. Revocation records signed by the recovery key immediately and permanently revoke the targeted publisher pin while preserving the installed build.
4. The recovery key is strictly forbidden from signing manifests or rotation records, and cannot be revoked in-band. Compromise of both keys has no in-band recovery path.
5. Staging validates the trust decision before any file copy or filesystem mutation occurs.

### Gate Summary Table

| Gate | Command / Target | Exit Code | Status | Details |
|:---:|---|:---:|:---:|---|
| **Gate 1** | `git diff 1030015..fa3b32c --stat` & Code Review | `0` | **PASS** | 8 files changed, +2399/-26 lines. `update_pin.rs` diff is 0. Ephemeral test keys only. |
| **Gate 2a** | `cargo fmt --all -- --check` | `0` | **PASS** | Clean. Zero formatting discrepancies across workspace. |
| **Gate 2b** | `cargo clippy --workspace --all-targets` | `0` | **PASS** | Clean. 0 errors, baseline warnings only. |
| **Gate 2c** | `cargo build --workspace` | `0` | **PASS** | Clean native Windows build of all targets in 2m 18s. |
| **Gate 2d** | `cargo test --workspace` | `0` | **PASS** | 382 passed, 0 failed, 4 ignored across 25 suites. |
| **Gate 3a** | `cargo test -p usagi --lib update_` (Run 1) | `0` | **PASS** | 69 passed, 0 failed in 1.19s (137 filtered out). |
| **Gate 3b** | `cargo test -p usagi --lib update_` (Run 2) | `0` | **PASS** | 69 passed, 0 failed in 1.11s (137 filtered out). |
| **Gate 4** | Boundary Semantics Spot-Check | `0` | **PASS** | All 5 boundary invariants verified in code and tests. |

---

## 2. Gate 1: Diff Stat, Code Review & Cryptographic Pin Invariants

### 1.1 Git Diff Stat (`1030015..fa3b32c`)
```text
 crates/core/src/lib.rs                  |    1 +
 crates/core/src/update_apply.rs         |  104 ++-
 crates/core/src/update_apply_tests.rs   |  112 ++-
 crates/core/src/update_fetch.rs         |  190 +++++-
 crates/core/src/update_fetch_tests.rs   |   35 +
 crates/core/src/update_manifest.rs      |  210 +++++-
 crates/core/src/update_records.rs       | 1135 +++++++++++++++++++++++++++++++
 crates/core/src/update_records_tests.rs |  638 +++++++++++++++++
 8 files changed, 2399 insertions(+), 26 deletions(-)
```

### 1.2 Compiled Pin Untouched
- `git diff 1030015..fa3b32c -- crates/core/src/update_pin.rs` is completely empty (0 diff lines).
- The compiled O3 publisher public key, publisher pin (`56d4202f...`), recovery public key, and recovery pin (`43567989...`) remain exactly as anchored.

### 1.3 Key Material Audit
- No private key literals or real public keys appear in the diff.
- All tests construct ephemeral Ed25519 keypairs via `ring::signature::Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new())`.
- Tests assert that generated test keys are distinct from compiled publisher and recovery pins.

---

## 3. Gate 2: Workspace Quality Gates

Executed in review worktree `C:\projects\UDM-u5gate`:

1. **Formatting:**
   - Command: `cargo fmt --all -- --check`
   - Exit Code: **0**
   - Output: Clean.

2. **Clippy Static Analysis:**
   - Command: `cargo clippy --workspace --all-targets`
   - Exit Code: **0**
   - Output: 0 errors; baseline warnings only (Slint deprecations and tray pattern matching).

3. **Workspace Build:**
   - Command: `cargo build --workspace`
   - Exit Code: **0**
   - Output: Built all workspace targets (`udm.exe`, `udm-cli.exe`, `udm-host.exe`, `usagi.lib`) in 2m 18s.

4. **Workspace Test Suite:**
   - Command: `cargo test --workspace`
   - Exit Code: **0**
   - Output: **382 passed; 0 failed; 4 ignored** across 25 suites (including `tests/transport_s1.rs`, `tests/transport_s2.rs`, `tests/transport_s3.rs`). The 4 ignored tests are the historical attributed test-actors and probes.

---

## 4. Gate 3: Updater Test Groups Rerun

Executed targeted updater tests `cargo test -p usagi --lib update_` twice in succession:
- **Run 1:** 69 passed; 0 failed; 0 ignored; 137 filtered out; finished in **1.19 s**
- **Run 2:** 69 passed; 0 failed; 0 ignored; 137 filtered out; finished in **1.11 s**

All 69 unit tests covering `update_pin`, `update_manifest`, `update_records`, `update_fetch`, and `update_apply` passed deterministically sub-second.

---

## 5. Gate 4: Boundary Semantics Spot-Check

Independent audit of the 5 boundary requirements in code and tests:

1. **Lead-Time Equality at Exactly 30 Days:**
   - Code: `update_records.rs:358-367` computes `earliest = issued_at.checked_add(MIN_ROTATION_LEAD_SECS)`. `cutover_at < earliest` returns `RecordError::LeadTimeTooShort`. Exactly `cutover_at == earliest` passes.
   - Tests: `update_records_tests.rs:207-220` verifies that `ISSUED + MIN_ROTATION_LEAD_SECS` passes while `ISSUED + MIN_ROTATION_LEAD_SECS - 1` fails.

2. **Announced Epoch Relative to Last Seen Epoch:**
   - Code: `update_records.rs:1017-1025` (`epoch_is_bound`) accepts only `announced_epoch == last_seen_epoch` or `announced_epoch == last_seen_epoch + 1`. All other epochs return `RecordError::AnnouncedEpochUnbound`.
   - Tests: `update_records_tests.rs:574-592` verifies unaligned epoch refusal.

3. **Window Until Bound & Closing Semantics:**
   - Code: `update_records.rs:378-393` enforces `cutover_at < window_until <= cutover_at + MAX_DUAL_WINDOW_SECS` (30 days).
   - In `ClientTrust::decision` (`update_records.rs:748-758`): when `now_unix >= window_until`, if `manifest_epoch < cutover_epoch`, `authorizing` is empty and phase is `TrustPhase::NoPublisher`. If the window closes before reaching the cutover epoch, no key is trusted (fail closed).
   - Tests: `update_records_tests.rs:191-220` verifies window bounds and acceptance.

4. **Revocation Naming the Recovery Key Refused:**
   - Code: `RevocationRecord::verify` (`update_records.rs:468-470`) rejects `self.key_id == recovery.pin || self.key_id == update_pin::RECOVERY_PIN_SHA256` with `RecordError::RevokesRecoveryKey`.
   - Tests: `update_records_tests.rs:419-425` verifies rejection. Both-key compromise has no in-band path.

5. **Rotation Signed by the Recovery Key Refused:**
   - Code: `RotationRecord::verify` (`update_records.rs:333-341`) rejects `signer.is_compiled_recovery()` or `self.signer_key_id == update_pin::RECOVERY_PIN_SHA256` with `RecordError::RecoveryKeyForbidden`. Furthermore, `accept_rotation` enforces that the signer must match the required publisher identity.
   - Tests: `update_records_tests.rs:395-401` verifies that a rotation signed by recovery key is rejected.

6. **Staging Refusal Before File Copy:**
   - Code: `update_apply.rs:509-522` calls `trust.allows_staging(now_unix, manifest.manifest_epoch, &key_ids)?` at the entry of `stage()`, strictly prior to any file copy or staging directory preparation.
   - Tests: `update_apply_tests.rs:588-677` (`a_revoked_signer_is_not_staged_and_the_live_build_stays`) verifies that staging returns `ApplyError::StagingRefused`, live build is untouched, and staging candidate is `None`.

---

## 6. Review Conclusion

The UDM Package U5 implementation on branch `viktor/u5-implementation` at tip `fa3b32c` passes all independent Windows QA quality gates.

- **Gate Verdict:** **PASS**
- **Merge Readiness:** Fully verified and eligible for integration to canonical `main`.
