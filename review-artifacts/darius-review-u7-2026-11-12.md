# Independent QA Review: UDM Package U7 Gate (`shen/u7-privacy-docs` @ `a9ee02e`)

**Reviewer:** Darius, UDM Independent Windows QA Gate  
**Date:** 2026-11-12  
**Target:** UDM Package U7 (Privacy and Docs Closure)  
**Branch:** `shen/u7-privacy-docs`  
**Exact Tip Commit SHA:** `a9ee02e5663efa18f324a00220be3d8947b1dfaf` (`a9ee02e`)  
**Base Commit SHA:** `58d91513e0961208ff74db327f6af70d41b7d29d` (`main`)  
**Author:** Shen  
**Review Worktree:** `C:\projects\UDM-u7gate` (clean detached worktree at `a9ee02e`, author worktree `C:\projects\UDM-u7` untouched)  
**Governing Envelope:** Envelope rev.2 (exactly 4 files, docs only, +97/-14 lines, no behaviour change)

---

## 1. Executive Summary & Verdict

This is the independent Windows QA gate report for UDM Package U7 (privacy and docs closure for the landed updater) on branch `shen/u7-privacy-docs` at tip commit `a9ee02e5663efa18f324a00220be3d8947b1dfaf`.

Package U7 closes documentation and privacy disclosures across `docs/PRIVACY.md`, `README.md`, `AGENTS.md` (section 7), and `crates/core/src/lib.rs`. It documents the landed authenticated updater engine (fetch, manifest verification, staging, atomic rename swap, rollback journal, key rotation, and key revocation) while maintaining the explicit privacy invariants: zero automatic background checks, zero background sockets during idle, manual updates only, and no updater invocation outside tests and the offline `udm-cli update pin` command.

All workspace quality gates, static analysis checks, test suites, and spot-checks of documentation claims against production code were executed independently in dedicated worktree `C:\projects\UDM-u7gate`.

### Overall Package Verdict: **PASS**

Tip `a9ee02e5663efa18f324a00220be3d8947b1dfaf` satisfies all gate requirements:
1. **Strict Scope Envelope:** Exactly 4 files changed (`AGENTS.md`, `README.md`, `crates/core/src/lib.rs`, `docs/PRIVACY.md`) with exactly +97/-14 lines diff. Pure documentation and doc-comments; zero production code or behavioral changes.
2. **Toolchain & Workspace Cleanliness:** `cargo fmt`, `cargo clippy`, `cargo build`, and `cargo test` all exited with code 0.
3. **Factual Code Correspondence:** Every statement regarding updater networking, verification rules, key governance, file locations, and invocation boundaries was verified against the code at the tip.
4. **Author's Known Finding Audited:** Confirmed the author's note regarding `crates/core/src/update_apply.rs` lines 26–27 (`recover_updater` startup claim). The code has no production caller at startup; `docs/PRIVACY.md` accurately documents reality ("startup does not run updater recovery").

---

## 2. Gate Summary Table

| Gate | Description / Command | Exit Code | Status | Details |
|:---:|---|:---:|:---:|---|
| **Gate 1** | Scope & Git Diff Audit (`58d9151..a9ee02e`) | `0` | **PASS** | Exactly 4 files changed, +97/-14 lines. Documentation and doc-comments only. |
| **Gate 2a** | `cargo fmt --all -- --check` | `0` | **PASS** | Clean formatting across entire workspace. 0 diffs. |
| **Gate 2b** | `cargo clippy --workspace --all-targets` | `0` | **PASS** | Clean. 0 errors, baseline deprecation warnings only. |
| **Gate 2c** | `cargo build --workspace` | `0` | **PASS** | Clean native Windows build of all targets (`udm`, `udm-cli`, `udm-host`, `udm-publisher-tool`, `usagi`). |
| **Gate 2d** | `cargo test --workspace` | `0` | **PASS** | **392 passed, 0 failed, 4 ignored** across 29 test suites. |
| **Gate 3** | Code Correspondence & Privacy Audit | `0` | **PASS** | All technical claims verified against code; 0 unverified statements. |
| **Finding** | Known finding in `update_apply.rs` doc comments | — | **AUDITED** | Confirmed doc comment in `update_apply.rs` is ahead of wiring; `PRIVACY.md` correctly states reality. |

---

## 3. Gate 1: Git Diff & Scope Audit

### 3.1 Git Diff Stat (`58d91513e0961208ff74db327f6af70d41b7d29d..a9ee02e5663efa18f324a00220be3d8947b1dfaf`)
```text
 AGENTS.md              |  2 +-
 README.md              | 19 +++++++----
 crates/core/src/lib.rs |  4 ++-
 docs/PRIVACY.md        | 86 +++++++++++++++++++++++++++++++++++++++++++++++---
 4 files changed, 97 insertions(+), 14 deletions(-)
```

### 3.2 Scope Analysis
- **`AGENTS.md` (+1, -1):** Updates Section 7 to record that the engine contains an authenticated updater (fetch, verify, stage, apply, rotation, revocation records), that no GUI control and no CLI command other than `udm-cli update pin` invokes it, that `pin` uses no network, and that user-facing check and apply remain a later package.
- **`README.md` (+11, -8):** Clarifies that UDM never checks for updates automatically and makes no background connections; notes that `udm-cli update pin` only prints compiled fingerprints and uses no network; reinforces manual updates from release pages.
- **`crates/core/src/lib.rs` (+3, -2):** Registers `update_records` in module documentation table ("U5 rotation and revocation records, verified from caller-supplied bytes. No network.") and updates module summary noting that rotation and revocation records are implemented while N2/N3 remain measurement-gated.
- **`docs/PRIVACY.md` (+82, -3):** Advances baseline to `5f08efd`, source version 0.1.0; details network and security properties if updater fetch is invoked (origins, TLS, nonce, User-Agent, proxy, order of checks); documents on-disk paths for updater artifacts (`updater-trust.json`, `udm.redb` journal, `staging\`, `updater-recovery.log`, `.old` files).
- **Strict Compliance:** Exactly 4 files touched. No code changes, no Cargo dependency changes, no build script changes.

---

## 4. Gate 2: Workspace Toolchain Verification

All commands executed natively on Windows in `C:\projects\UDM-u7gate`:

1. **`cargo fmt --all -- --check`**
   - **Exit Code:** `0`
   - **Result:** Workspace is cleanly formatted.

2. **`cargo clippy --workspace --all-targets`**
   - **Exit Code:** `0`
   - **Result:** Zero clippy errors. Pre-existing Slint property deprecation warnings and tray match lint only.

3. **`cargo build --workspace`**
   - **Exit Code:** `0`
   - **Result:** Successfully built all workspace binaries and libraries (`udm.exe`, `udm-cli.exe`, `udm-host.exe`, `udm-publisher-tool.exe`, `usagi.lib`).

4. **`cargo test --workspace`**
   - **Exit Code:** `0`
   - **Test Totals:** **392 passed, 0 failed, 4 ignored** across 29 test suites.
   - Breakdown of suites:
     - `crates/core` unit tests (`usagi` lib): 205 passed, 0 failed, 1 ignored
     - `crates/publisher-tool` unit & integration tests: 10 passed, 0 failed
     - `crates/cli` tests: 3 passed, 0 failed
     - `crates/gui` tests: 11 passed, 0 failed
     - `crates/host` tests: 7 passed, 0 failed
     - Integration test suites (24 suites): 156 passed, 0 failed, 3 ignored
       - `completed_file_lock.rs`: 1 passed
       - `connection_matrix.rs`: 2 passed
       - `direct_stream.rs`: 2 passed
       - `disk_space.rs`: 10 passed
       - `error_surface.rs`: 4 passed
       - `h12_pool_observability.rs`: 6 passed
       - `h3_instrumentation.rs`: 12 passed
       - `handoff_gates.rs`: 21 passed
       - `network_cancel.rs`: 1 passed
       - `observability.rs`: 9 passed
       - `pause_resume_matrix.rs`: 13 passed
       - `privacy_audits.rs`: 3 passed
       - `regression_integrity.rs`: 6 passed
       - `representation_gates.rs`: 18 passed
       - `state_matrix.rs`: 10 passed
       - `transport_proof_a.rs`: 3 passed, 1 ignored
       - `transport_s1.rs`: 14 passed, 1 ignored
       - `transport_s2.rs`: 10 passed
       - `transport_s3.rs`: 11 passed, 1 ignored
       - Doc-tests: 0 passed (none defined)
     - Total: 392 passed, 0 failed, 4 ignored.

---

## 5. Gate 3: Verification of Documentation Claims Against Code

Every statement added or amended in the 4 files was audited against the tip code:

1. **No Application Invocation of Updater:**
   - Code verification: Confirmed via full-codebase grep that neither `crates/gui` nor `crates/cli` invokes `update_fetch`, `update_apply`, or `update_manifest` verification pipelines.
   - The GUI has no update check buttons, timers, or menu items (`crates/gui/ui/views/about.slint` explicitly declares no automatic update checks or bundled updater).
   - The CLI has exactly one subcommand under `update`: `udm-cli update pin`, which calls `update_pin::pins_self_consistent()`, `publisher_pin()`, `publisher_public_key_hex()`, and `recovery_pin()`. It initiates no network connections, downloads nothing, and performs no filesystem staging.

2. **Caller-Supplied Bytes for Rotation & Revocation:**
   - In `crates/core/src/update_records.rs` and `update_fetch.rs`: `accept_rotation_record(&self, bytes: &[u8], ...)` and `accept_revocation_record(&self, bytes: &[u8], ...)` take byte slices directly from the caller. The fetch layer does not download rotation or revocation records from origins.

3. **Two Configured HTTPS Manifest Origins & Memory-Only Preference:**
   - In `crates/core/src/update_fetch.rs`: `Origin::new` rejects any URL with a scheme other than `https`. `FetchSession` accepts a 2-element array `[Origin; 2]`, has no hard-coded origins and no third slot. When origin 1 succeeds after origin 0 fails, `preferred` is updated in memory (`Mutex<usize>`), with zero persistent disk state.

4. **HTTPS Enforcement & Redirect Policy:**
   - In `crates/core/src/update_fetch.rs` (`build_client` and `https_redirect_policy`): `https_only(true)` is set; the custom redirect policy strictly errors if any redirect target has a non-HTTPS scheme (`attempt.url().scheme() != "https"`). HTTPS redirects are followed up to 10 hops.

5. **Nonce Query Parameter:**
   - In `crates/core/src/update_fetch.rs` (`fetch_manifest`): draws 16 bytes using `SystemRandom` (`NONCE_LEN = 16`), appends `nonce=<32-hex-chars>` to the manifest request URL. Payload requests via `download_archive` do not add a nonce.

6. **Payload Range Requests:**
   - In `crates/core/src/update_fetch.rs` (`download_archive`): checks existing partial file size via `file_len(partial)`. If `offset > 0`, it sends `Range: bytes=N-`; otherwise starts at byte 0 without a Range header.

7. **User-Agent String:**
   - In `crates/core/src/update_fetch.rs`: client builder sets `.user_agent(DEFAULT_USER_AGENT)`. In `crates/core/src/lib.rs`, `DEFAULT_USER_AGENT` is defined as `concat!("udm/", env!("CARGO_PKG_VERSION"))`. It does not use the user-configurable download User-Agent setting.

8. **Proxy Handling & TLS Transport:**
   - In `crates/core/src/update_fetch.rs`: updater uses `build_client` with default system proxy support and does not inspect download configuration proxy disables. TLS uses `rustls` with `rustls-platform-verifier` (OS native trust store). Connections are negotiated over HTTP/1.1 or HTTP/2 only (no HTTP/3 quic endpoint configured for updater). The publisher pin is not used as a TLS CA root.

9. **Strict Order of Manifest Verification:**
   - In `crates/core/src/update_manifest.rs` (`verify_governed` and `accept_body`):
     1. Signature check against allowed publisher pins (rejects revoked pin immediately).
     2. `manifest_epoch > last_seen_epoch`.
     3. `version > installed_version`.
     4. `installed_version >= min_version`.
     5. Validity window: `valid_until - issued_at <= MAX_VALIDITY_SECS` (14 days), `now <= valid_until` (not expired), and `issued_at <= now + MAX_ISSUED_AHEAD_SECS` (1 day skew).

10. **Durable Epoch Write Before Payload Download:**
    - In `crates/core/src/update_fetch.rs` (`fetch_manifest`): `store_epoch(input.epoch_path, verified.epoch())?;` commits the new epoch to disk immediately upon manifest acceptance, before `fetch_payload` begins downloading archive bytes. A subsequent payload failure leaves the updated epoch file intact.

11. **Archive & Member Verification:**
    - In `crates/core/src/update_fetch.rs` (`archive_targets`): the expected SHA-256 is parsed from the signed manifest payload URL's `sha256` parameter, which is stripped prior to fetching. In `update_apply.rs` (`place_members`): each extracted member is verified against manifest `path`, `sha256`, and `size` in both directions (no missing files, no unexpected archive members).

12. **On-Disk File Layout for Updater:**
    - Verified against `crates/core/src/update_apply.rs` (`InstallLayout`):
      - Epoch file: JSON file at caller-specified path (`FetchInput.epoch_path`).
      - Trust state: `updater-trust.json` on `InstallLayout.base` (`%LOCALAPPDATA%\Programs\UDM` or portable directory).
      - Rollback journal: table `updater_swap.v1` in `udm.redb` on `InstallLayout.base` (distinct from application DB at `%LOCALAPPDATA%\udm`).
      - Recovery & rollback artifacts: `staging\`, `updater-recovery.log`, and `.old` files on `InstallLayout.base`.
      - Incomplete payload download: `.u3-payload.partial` in destination directory.

---

## 6. Audit of Author's Known Finding

**Finding:** Doc comment in `crates/core/src/update_apply.rs` lines 26–27 states:
> `[`recover_updater`] runs at every startup before the UI launches and before the engine opens its store.`

**Audit Result:**
- **Code Reality:** A full grep of the workspace confirms that `recover_updater` is called **only** in `crates/core/src/update_apply_tests.rs`. Neither `crates/gui/src/main.rs` nor `crates/cli/src/main.rs` contains any call to `recover_updater`.
- **Finding Confirmation:** The author's assessment is **100% accurate**. The doc comment in `update_apply.rs` reflects planned future startup wiring rather than current reality.
- **Privacy Policy Fidelity:** `docs/PRIVACY.md` correctly avoids perpetuating this doc comment discrepancy, stating accurately:
  > *"Staging and the rollback journal run only when a caller invokes them, and startup does not run updater recovery."*
- **Action:** Per gate instructions, this discrepancy is noted in this verdict and not modified in this gate.

---

## 7. Conclusion & Merge Readiness

Package U7 achieves full documentation and privacy closure for the landed updater engine. The diff strictly adheres to the rev.2 envelope (+97/-14 across exactly 4 files). All documentation claims accurately mirror the implementation in code, and the entire workspace compiles cleanly and passes all test suites.

Branch `shen/u7-privacy-docs` at tip `a9ee02e5663efa18f324a00220be3d8947b1dfaf` is **READY FOR MERGE**.

**Verdict:** **PASS**
