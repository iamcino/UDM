# Darius Independent QA Review: Campaign Actor Knobs Extension (`b5ca299`)

**Date**: 2026-11-08  
**Reviewer**: Darius (Windows Native QA & Review Gate — The Final Gatekeeper)  
**Authority**: Cino's overnight auto-approval order relayed by Garen; local `main` at `1a729f5` + review `0d35062`.  
**Target Under Review**: Commit `b5ca299` (`test(core): let the campaign actor select finalize policy and hash`), authored by Viktor / cursoragent.  
**File Changed**: `crates/core/src/finalize_campaign_tests.rs` (+130, -9).  
**Environment**: Native Windows 11 Pro (`x86_64-pc-windows-msvc`, `rustc 1.99.1`, MSVC toolchain, Win32 API, NTFS).  
**Overall Verdict**: **ALL PASS (5/5 Gates PASS)**.  

---

## 1. Executive Summary & Verdict

Darius has conducted a comprehensive, independent Windows native QA review of commit `b5ca299` on local `main`. This commit extends the test-only campaign actor in `crates/core/src/finalize_campaign_tests.rs` to accept `UDM_CAMPAIGN_POLICY` and `UDM_CAMPAIGN_HASH` environment controls, replaces unwrap panics on `complete()` failure with structured `FinalizeRejected` JSON events, and includes the resolved `final_path` in `FinalizeComplete` events.

All 5 evaluation gates have been verified on native Windows with zero regressions, zero test leakage into production binaries, strict knob validation, and 100% test pass rates.

### Gate Scorecard

| Gate | Category | Requirement / Verification Target | Result | Evidence Summary |
|---|---|---|:---:|---|
| **A** | **Scope & Isolation** | Diff touches strictly `cfg(test)` file; no production source changed; actor remains `#[ignore]`; fresh release binaries contain 0 `UDM_CAMPAIGN` strings. | **PASS** | `git diff` touches only `crates/core/src/finalize_campaign_tests.rs`. Byte scan of freshly built release binaries `udm.exe` (23,937,536 B) and `udm-cli.exe` (9,209,856 B) confirmed 0 occurrences of `UDM_CAMPAIGN`. Actor gated behind `#[ignore]`. |
| **B** | **Default Behavior** | Unset `UDM_CAMPAIGN_POLICY` and `UDM_CAMPAIGN_HASH` retain existing behavior; release regression `campaign_process_cuts_recover_twice` passes all 5 cuts with 1 MiB payload SHA-256 `95140f1f...`. | **PASS** | Executed under `--release`: all 5 cuts (`Prepared`, `Renamed`, `MetadataSynced`, `BeforeCompletion`, `CompletionRecorded`) exited 86, recovered twice cleanly, matched payload SHA-256 `95140f1fc2c37dc6d586a2c50a701be86dc4e4ae1b0ab95b688d5705482caa6d`, exit code 0. |
| **C** | **Knob Strictness** | Only documented tokens accepted (`Overwrite`, `UniqueSuffix`, `Fail`; `Blake3`, `Sha256`, `Wrong`, `WrongSha256`); case-sensitive; empty string rejected; unknown value rejected rather than defaulting. | **PASS** | Exhaustive matrix of 13 invalid values (`""`, lowercase `overwrite`, `uniquesuffix`, `fail`, `blake3`, `sha256`, `wrong`, `wrongsha256`, `InvalidPolicy`, `Ignore`, `MD5`, `Sha512`) all panicked with exit 101 and specific `unknown UDM_CAMPAIGN_*` panic messages. |
| **D** | **Reporting & Resolution** | Rejection prints `FinalizeRejected` with error string instead of panicking; `FinalizeComplete` carries resolved `final_path`; `UniqueSuffix` resolves to `payload (1).bin`; hash corruption detected on recovery. | **PASS** | `UDM_CAMPAIGN_POLICY=Fail` cleanly emitted `FinalizeRejected` with conflict error and exited 0. `UDM_CAMPAIGN_POLICY=UniqueSuffix` cleanly emitted `FinalizeComplete` with `payload (1).bin` and recovered cleanly. Corrupted hashes (`Wrong`, `WrongSha256`) correctly failed recovery with `TaskState::Failed`. |
| **E** | **Suite Health** | Full `udm-core` test suite remains completely green. | **PASS** | `cargo test -p udm-core`: 127 passed, 1 ignored (`campaign_actor`), 0 failed; exit code 0 across all 7 test modules. |

---

## 2. In-Depth Gate Verification & Evidence

### 2.1. Gate A: Scope and Isolation (PASS)
- **Source Tree Audit**:
  `git show --stat b5ca299` confirms:
  ```text
  crates/core/src/finalize_campaign_tests.rs | 139 +++++++++++++++++++++++++++--
  1 file changed, 130 insertions(+), 9 deletions(-)
  ```
  Zero production files under `crates/core/src/`, `crates/cli/src/`, or `crates/gui/src/` were touched.
- **Module Enclosure**:
  In `crates/core/src/finalize.rs`:
  ```rust
  #[cfg(test)]
  #[path = "finalize_campaign_tests.rs"]
  mod campaign_tests;
  ```
  The file is compiled strictly within unit/integration test profiles.
- **Opt-in Test Invariance**:
  In `crates/core/src/finalize_campaign_tests.rs`:
  ```rust
  #[test]
  #[ignore = "explicit isolated trial root and action required; never part of normal tests"]
  fn campaign_actor() { ... }
  ```
  The actor requires `--ignored` and explicit environment variables; it is never executed during default test runs.
- **Production Binary String Audit**:
  Rebuilt shipping MSVC release candidate binaries:
  - `target/release/udm.exe` (23,937,536 bytes, SHA-256 `9F66CB7E2984CB0FBB47655B9D4993D55FE038B65D0890E0890AF70CC3AE05B8`)
  - `target/release/udm-cli.exe` (9,209,856 bytes, SHA-256 `908B928448920CF01B88055CB5E50A1CDA5424D98D76A015D0CB2833D774693D`)
  Byte scan across both executables for `UDM_CAMPAIGN` confirmed:
  - `udm.exe contains UDM_CAMPAIGN: False`
  - `udm-cli.exe contains UDM_CAMPAIGN: False`
  Zero test harness hooks or campaign strings leak into release distributions.

### 2.2. Gate B: Default Behavior Unchanged (PASS)
- Executed release regression:
  `cargo test --release -p udm-core -- finalize::campaign_tests::campaign_process_cuts_recover_twice --nocapture`
- Test structure in `b5ca299`:
  The regression explicitly clears any inherited knob environment variables:
  ```rust
  child.env_remove("UDM_CAMPAIGN_POLICY")
       .env_remove("UDM_CAMPAIGN_HASH");
  ```
- Observed Execution Trace:
  ```text
  running 1 test
  UDM_CAMPAIGN {"bytes":1048576,"event":"SetupComplete"}
  UDM_CAMPAIGN {"bytes":1048576,"event":"RecoveryVerified","idempotent":true,"recovery_us":7181,"sha256":"95140f1fc2c37dc6d586a2c50a701be86dc4e4ae1b0ab95b688d5705482caa6d"}
  UDM_CAMPAIGN {"bytes":1048576,"event":"SetupComplete"}
  UDM_CAMPAIGN {"bytes":1048576,"event":"RecoveryVerified","idempotent":true,"recovery_us":3501,"sha256":"95140f1fc2c37dc6d586a2c50a701be86dc4e4ae1b0ab95b688d5705482caa6d"}
  UDM_CAMPAIGN {"bytes":1048576,"event":"SetupComplete"}
  UDM_CAMPAIGN {"bytes":1048576,"event":"RecoveryVerified","idempotent":true,"recovery_us":3580,"sha256":"95140f1fc2c37dc6d586a2c50a701be86dc4e4ae1b0ab95b688d5705482caa6d"}
  UDM_CAMPAIGN {"bytes":1048576,"event":"SetupComplete"}
  UDM_CAMPAIGN {"bytes":1048576,"event":"RecoveryVerified","idempotent":true,"recovery_us":3692,"sha256":"95140f1fc2c37dc6d586a2c50a701be86dc4e4ae1b0ab95b688d5705482caa6d"}
  UDM_CAMPAIGN {"bytes":1048576,"event":"SetupComplete"}
  UDM_CAMPAIGN {"bytes":1048576,"event":"RecoveryVerified","idempotent":true,"recovery_us":352,"sha256":"95140f1fc2c37dc6d586a2c50a701be86dc4e4ae1b0ab95b688d5705482caa6d"}
  test finalize::campaign_tests::campaign_process_cuts_recover_twice ... ok
  ```
  - Cuts evaluated: `Prepared`, `Renamed`, `MetadataSynced`, `BeforeCompletion`, `CompletionRecorded`.
  - All 5 cuts exited 86 and double-recovered with identity preservation.
  - Final payload SHA-256 is strictly verified as `95140f1fc2c37dc6d586a2c50a701be86dc4e4ae1b0ab95b688d5705482caa6d`.

### 2.3. Gate C: Knob Strictness (PASS)
- Tested strict validation against `target/release/deps/udm_core-*.exe` test actor:
  - **`UDM_CAMPAIGN_POLICY` Matrix**:
    - `""`: exit 101, matched panic `unknown UDM_CAMPAIGN_POLICY ""; expected Overwrite, UniqueSuffix, or Fail`.
    - `"overwrite"`: exit 101, matched panic `unknown UDM_CAMPAIGN_POLICY "overwrite"; ...`.
    - `"uniquesuffix"`: exit 101, matched panic `unknown UDM_CAMPAIGN_POLICY "uniquesuffix"; ...`.
    - `"fail"`: exit 101, matched panic `unknown UDM_CAMPAIGN_POLICY "fail"; ...`.
    - `"InvalidPolicy"`: exit 101, matched panic `unknown UDM_CAMPAIGN_POLICY "InvalidPolicy"; ...`.
    - `"Ignore"`: exit 101, matched panic `unknown UDM_CAMPAIGN_POLICY "Ignore"; ...`.
  - **`UDM_CAMPAIGN_HASH` Matrix**:
    - `""`: exit 101, matched panic `unknown UDM_CAMPAIGN_HASH ""; expected Blake3, Sha256, Wrong, or WrongSha256`.
    - `"blake3"`: exit 101, matched panic `unknown UDM_CAMPAIGN_HASH "blake3"; ...`.
    - `"sha256"`: exit 101, matched panic `unknown UDM_CAMPAIGN_HASH "sha256"; ...`.
    - `"wrong"`: exit 101, matched panic `unknown UDM_CAMPAIGN_HASH "wrong"; ...`.
    - `"wrongsha256"`: exit 101, matched panic `unknown UDM_CAMPAIGN_HASH "wrongsha256"; ...`.
    - `"MD5"`: exit 101, matched panic `unknown UDM_CAMPAIGN_HASH "MD5"; ...`.
    - `"Sha512"`: exit 101, matched panic `unknown UDM_CAMPAIGN_HASH "Sha512"; ...`.
- Knobs are strictly case-sensitive, reject empty strings, and reject any unrecognized values without silent defaulting.

### 2.4. Gate D: Reporting & Name Resolution (PASS)
1. **Rejection Handling (`FinalizeRejected`)**:
   - Tested under `UDM_CAMPAIGN_POLICY=Fail` with existing destination `payload.bin` (created by `setup`):
   - Result:
     ```json
     UDM_CAMPAIGN {"cut":"Prepared","elapsed_us":3838,"error":"destination already exists: C:\\Users\\Garen\\AppData\\Local\\Temp\\knob_fail_a5b0fa01c9cb43d4af9ce7524bef34be\\payload.bin","event":"FinalizeRejected","hash":"Blake3","policy":"Fail"}
     ```
   - Process did not panic (`unwrap()` removed); actor test returned exit code 0 (`test ... ok`).
2. **Name Resolution (`FinalizeComplete`)**:
   - Tested under `UDM_CAMPAIGN_POLICY=UniqueSuffix` with cut `CompletionRecorded`:
   - Result:
     ```json
     UDM_CAMPAIGN {"cut":"CompletionRecorded","elapsed_us":15422,"event":"FinalizeComplete","final_path":"C:\\Users\\Garen\\AppData\\Local\\Temp\\knob_uniquesuffix_57bcb21da25e495da77059b6d096a11b\\payload (1).bin","hash":"Blake3","policy":"UniqueSuffix"}
     UDM_CAMPAIGN {"elapsed_us":15510,"event":"CompletionRecorded","held":false,"namespace_directory_sync":false}
     ```
   - Exit code 86 observed on cut boundary.
   - Subsequent `recover` action cleanly resolved the task to `TaskState::Completed` at `payload (1).bin`, verified length 1,048,576 bytes, and verified SHA-256 `95140f1fc2c37dc6d586a2c50a701be86dc4e4ae1b0ab95b688d5705482caa6d`.
3. **Digest Corruption Verification**:
   - Tested `UDM_CAMPAIGN_HASH=Wrong` and `UDM_CAMPAIGN_HASH=WrongSha256`:
   - Trial cut ran and exited 86 at `Prepared`.
   - On `recover`, `intent.publish(true)` evaluated `matches(..., verify: true)` against the file content.
   - Mismatched content failed adoption; recovery cleanly transitioned task to `TaskState::Failed` (observed assertion `left: Failed != right: Completed`).

### 2.5. Gate E: Full udm-core Suite Health (PASS)
- Full suite executed: `cargo test -p udm-core`
- Results across crates:
  - `src\lib.rs`: 93 passed, 1 ignored (`campaign_actor`), 0 failed.
  - `tests\e2e_checksum.rs`: 2 passed, 0 failed.
  - `tests\g2_category_routing.rs`: 10 passed, 0 failed.
  - `tests\generation_fencing.rs`: 4 passed, 0 failed.
  - `tests\integrity_boundaries.rs`: 9 passed, 0 failed.
  - `tests\no_telemetry.rs`: 3 passed, 0 failed.
  - `tests\regression_integrity.rs`: 6 passed, 0 failed.
- **Total**: 127 passed, 1 ignored, 0 failed; finished in 9.29s (exit code 0).

---

## 3. Final Disposition & Handoff

- **Target Commit**: `b5ca299`
- **Verdict**: **ALL PASS** (5/5 Gates PASS, 0 FAIL, 0 Open Findings).
- **Recommendation**: Commit `b5ca299` meets all quality, isolation, strictness, and telemetry invariants. Ready for Garen to relay to remote once authorized by Cino.
