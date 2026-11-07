# Darius Native Windows Review: Usagi Verification Harness & Pilot (PR #17)

**Date**: 2026-11-07  
**Reviewer**: Darius (Windows Native QA & Reviewer — The Final Gatekeeper)  
**Target Branch**: `codex/usagi-verification-harness` @ `a7749c8` (PR #17, source `e5e1192`, base `b88b247` via stacked base `7bd54a8`)  
**Base**: `main` @ `b88b247` (PR #15 safe finalize merged)  
**Contract / Plan**: [`review-artifacts/udm-usagi-integrated-implementation-plan-2026-11-07.md`](udm-usagi-integrated-implementation-plan-2026-11-07.md)  
**Handoff Document**: [`review-artifacts/usagi-verification-campaign-initial-handoff-2026-11-07.md`](usagi-verification-campaign-initial-handoff-2026-11-07.md)  
**Environment**: Native Windows 11 Pro (`x86_64-pc-windows-msvc`, `rustc 1.99.1`, MSVC toolchain, Win32 API, NTFS filesystem, High-DPI display)  
**Overall Disposition**: **ALL PASS — VERIFIED ON NATIVE WINDOWS 11 / PR #17 APPROVED FOR MERGE BY CINO**

---

## 1. Executive Summary & Gate Scorecard

| Check | Item | Scope / Test Method | Result | Quantitative Details & Findings |
|---|---|---|:---:|---|
| **V1.1** | **Test-Only Isolation & Zero Production Leakage** | Binary string audit & codebase inspection | **PASS** | `finalize_campaign_tests.rs` is strictly gated behind `#[cfg(test)]`. Fresh MSVC release build verified: zero `UDM_CAMPAIGN` strings or test hooks in production `udm.exe` (23,930,368 bytes) or `udm-cli.exe` (9,202,176 bytes). Production engine code remains 100% untouched. |
| **V1.2** | **Simulated Process Crash Cuts & Double Recovery** | 5 cut boundaries (`Prepared`, `Renamed`, `MetadataSynced`, `BeforeCompletion`, `CompletionRecorded`) | **PASS** | Ran 5 release iterations of `campaign_process_cuts_recover_twice`: **25/25 cuts passed** with dual-recovery hash and identity verification. Direct PowerShell harness execution (`setup` -> `run -Cut Renamed -Mode exit` -> `recover`) confirmed exit code 86 handling and recovery idempotence. |
| **V1.3** | **Windows Semantics & Blocking Socket Fix** | Win32 socket mode in activity fixture | **PASS** | Commit `7bd54a8` ensures accepted sockets on Windows explicitly disable inherited non-blocking mode (`set_nonblocking(false)`) and set a read timeout, eliminating the `WouldBlock` race in `active_requests_are_independent_of_finished_segments` (PASS). Emits `namespace_directory_sync: false` on Windows, accurately documenting Windows NTFS fsync limits. |
| **V1.4** | **Candidate Actor Binary Match** | MSVC release test build | **PASS** | Compiled test actor SHA-256 matches Zed's reported packaged candidate to the exact hash: `F7A4A495E0CC270C8C45BCCD672B25FC620E813BC19AB7EDDB22491322673FAC`. |
| **V1.5** | **Core & Workspace Test Suites** | Default multithreaded test runs | **PASS** | `cargo test -p udm-core`: **120 passed, 1 ignored**. `cargo test --workspace`: **122 passed, 1 ignored** (the ignored test is `campaign_actor`, which requires explicit external trial root parameters). All tests execute cleanly in parallel. |
| **V1.6** | **Release Binary & PE32+ Header Audit** | MSVC release build & PE32+ headers | **PASS** | `udm.exe` (23,930,368 bytes), `udm-cli.exe` (9,202,176 bytes). PE32+ stack reserve 8 MB (`0x800000`), stack commit 4 KB (`0x1000`), `asInvoker`, Common-Controls 6.0, zero telemetry. |

---

## 2. Technical Findings & Native Windows Verification

### 2.1. Test-Only Isolation Invariant
- The campaign harness is isolated to `crates/core/src/finalize_campaign_tests.rs`, included exclusively via `#[cfg(test)] mod finalize_campaign_tests;` in `finalize.rs`.
- Checked production release binaries compiled from `HEAD`:
  ```powershell
  udm_exe_has_UDM_CAMPAIGN     : False
  udm_cli_exe_has_UDM_CAMPAIGN : False
  ```
- No test-control endpoints, telemetry probes, or backdoor commands exist in production builds.

### 2.2. PowerShell Harness & Process Cut Verification
- Executed `packaging/verification/run-finalize-campaign.ps1` with the compiled release test actor (`udm_core-c17025618d070fa0.exe`):
  1. `setup`: Created isolated 1 MiB trial with manifest containing SHA-256 and BLAKE3 ground-truth digests (`UDM_CAMPAIGN {"bytes":1048576,"event":"SetupComplete"}`).
  2. `run` (`-Cut Renamed -Mode exit`): Progressed through `IntegrityVerified` -> `Prepared` -> `Renamed` -> `std::process::exit(86)` bypassing Rust destructors.
  3. `recover`: Successfully reconciled to `TaskState::Completed` with matching payload length and SHA-256 (`UDM_CAMPAIGN {"bytes":1048576,"event":"RecoveryVerified","idempotent":true,"recovery_us":4237,"sha256":"95140f1fc2c37dc6d586a2c50a701be86dc4e4ae1b0ab95b688d5705482caa6d"}`).
- Executed 5 full cycles of `campaign_process_cuts_recover_twice`: **25/25 cut cases passed** cleanly with dual-recovery identity checks.

### 2.3. Socket Nonblocking Fix (`7bd54a8`)
- In `crates/core/tests/e2e_checksum.rs`: on Windows, accepted TCP sockets can inherit the nonblocking state of the listener socket.
- Adding explicit `stream.set_nonblocking(false).unwrap();` and a 10s read timeout eliminates `WouldBlock` errors during parallel worker request processing.

---

## 3. Scope Boundaries & Remaining Open Items

As explicitly noted in Zed's handoff document, PR #17 represents the initial simulated-failure harness package, not full campaign completion:
1. **VM Power-Loss Policy**: Per Cino's directive, Garen-PC VM must NOT be powered off. Process crash simulation at explicit cut boundaries (`exit(86)` and external process termination) is the approved substitute path.
2. **Open Plan Items**:
   - Extended dataset matrix (4 GiB and 16 GiB runs).
   - Real TLS H2/H3 network connection metric instrumentation.
   - User-supplied checksum recovery flows and hash cancellation latency benchmarks.

---

## 4. Gatekeeper Verdict

- **Gate Verdict**: **ALL PASS**.
- **Recommendation**: **PR #17 is APPROVED for merge into `main` by Cino.**
- **Governance**: Darius does NOT merge. Merge authorization belongs strictly to **Cino**. Zed retains source ownership.
