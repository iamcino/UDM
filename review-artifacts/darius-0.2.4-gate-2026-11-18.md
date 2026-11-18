# Darius QA Gate — UDM 0.2.4 Yeager-Style Updater

- **Repository:** `iamcino/udm-private`
- **Branch under review:** `garen/0.2.4-yeager-updater` at tip `70edf37` (base `a1947fa`)
- **Gate branch:** `darius/0.2.4-gate`
- **Date:** 2026-11-18
- **Overall Verdict:** **PASS**

---

## Executive Summary

This independent gate assessed the wholesale replacement of the manifest/epoch updater apparatus with the Yeager-style updater across two commits:
- `4332682`: `0.2.4 core: Yeager-style updater replaces the manifest/epoch apparatus`
- `70edf37`: `0.2.4 wiring: CLI + GUI run on the Yeager-style updater`

All standard and specialized quality gates passed without exceptions or flakes:
- `cargo fmt --check` cleanly formatted (exit code 0).
- `cargo test --workspace --offline --locked --no-fail-fast` completed across all 26 test suites: **352 passed, 0 failed, 4 ignored** (transport actors / historical probe). The transport_s1 test run was clean on first pass.
- `cargo test -p udm-gui --no-default-features --offline --locked --no-fail-fast`: **14 passed, 0 failed**.
- `tools/check-update-pin.py`: **12/12 passed**.
- Environment-gated real artifact test `updater::tests::real_artifact_signed_accepts_and_tampered_rejects` ran against the shipped v0.2.3 `udm.exe` and passed.
- Field bug reproduction: live execution of branch-built `udm-cli update check` against published v0.2.3 yielded identical "Already current" responses across consecutive invocations, writing solely to `update-check.log` and maintaining zero epoch/monotonicity state.

---

## Gate Commands Executed

| Check | Command | Result | Notes |
|---|---|---|---|
| Code Formatting | `cargo fmt --check` | **PASS** | Exit code 0 |
| Workspace Test Suite | `cargo test --workspace --offline --locked --no-fail-fast` | **PASS** | 26 suites: 352 passed, 0 failed, 4 ignored (matches tip numbers) |
| GUI Headless Tests | `cargo test -p udm-gui --no-default-features --offline --locked --no-fail-fast` | **PASS** | 14 passed, 0 failed |
| Update Pin Checker | `python tools/check-update-pin.py` | **PASS** | 12/12 checks passed (exit code 0) |
| Real Artifact Authenticode/SPKI Test | `UDM_TEST_SIGNED_EXE=... cargo test --package usagi --lib updater::tests::real_artifact_signed_accepts_and_tampered_rejects -- --exact` | **PASS** | Ran with shipped 0.2.3 `udm.exe`: authentic file accepted, single-bit flip rejected as `Failure::Signature` |
| CLI Live Field Bug Check | `target/debug/udm-cli.exe update check` | **PASS** | Ran twice from clean isolated directory; returned rc=0 both times; wrote only `update-check.log` |

---

## Unit-by-Unit Verification

### Unit 1: Check Semantics (Field Bug Resolution) — `PASS`

- **Finish condition:** Checks query GitHub (`iamcino/udm`) and GitLab (`cino-group/udm`) latest-release redirects concurrently in parallel, choose the newest version, and behave as a pure read. No epoch, sequence number, or monotonicity state is stored anywhere. Consecutive runs against the same environment yield identical results.
- **Code inspection:**
  - `crates/core/src/updater.rs` (`latest`, lines 226–237): invokes `std::thread::scope` to spawn concurrent queries against `Source::GitHub` and `Source::GitLab` in parallel via `latest_from()`.
  - Redirect handling (`http::redirect_target`, lines 987–1009): sends GET with `WINHTTP_DISABLE_REDIRECTS` and parses the `Location` header to retrieve the release tag without following the redirect or fetching payload data.
  - State isolation (`run_check`, lines 383–398): pure function evaluating `is_newer()`. Side effects are strictly confined to appending one line to `update-check.log` via `log_check()`. Zero epoch files, database tables, or monotonically increasing counters exist in the module.
- **Live verification:**
  - `udm-cli.exe` was copied to an isolated directory `target/test-scratch` with no prior state.
  - Run 1: `udm-cli.exe update check` returned `Already current: version 0.2.3 is the latest published version.` (exit code 0).
  - Run 2: `udm-cli.exe update check` returned identical output: `Already current: version 0.2.3 is the latest published version.` (exit code 0).
  - Scratch directory inspection: contained exclusively `udm-cli.exe` and `update-check.log` (two lines recorded). No `update-epoch`, `updater-trust.json`, or temporary download directory was created.

### Unit 2: Acceptance Gate Order and Pin — `PASS`

- **Finish condition:** SHA-256 validation against `SHA256SUMS.txt` precedes any extraction or signature verification; tampered archives with recomputed hashes must still fail closed at the signature verification step. Every executable (`udm.exe`, `udm-cli.exe`, `udm-host.exe`) must satisfy WinVerifyTrust Authenticode verification and match the compiled SPKI SHA-256 pin (`a4019dd8e3687adfa5658233c98f2f87182b3fa6350121925215337179dc1a87`). Mandatory RFC 3161 timestamping evaluated at signing time.
- **Code & cryptographic verification:**
  - Order of verification (`accept_and_stage`, lines 538–571): `checksum_for` validates the zip SHA-256 against `SHA256SUMS.txt` upfront before archive member traversal or signature verification.
  - WinVerifyTrust & isolated engine (`crates/core/src/updater.rs`, lines 1328–1437): constructs an isolated chain engine (`CertCreateCertificateChainEngine`) with exclusive root set to the payload's signer certificate (`hExclusiveRoot = roots`), preventing dependency on public root stores for self-issued code signing while avoiding any alteration of host machine/user certificate stores.
  - Policy callback (`spki_policy_callback`, lines 1139–1246): asserts single signer, SHA-256 digest algorithm, Authenticode policy validation (`CERT_CHAIN_POLICY_AUTHENTICODE`), matches SPKI DER hash against `PINNED_SPKI_SHA256`, requires RFC 3161 countersignature attribute (`szOID_RFC3161_counterSign`), and verifies timestamp chain against standard Windows trust (`CERT_CHAIN_POLICY_AUTHENTICODE_TS`).
  - Independent SPKI derivation:
    - Published v0.2.3 certificate (`docs/signing/UDM-codesign.cer`): 91-byte DER SubjectPublicKeyInfo (`305930...8dd06`), SHA-256 hash = `a4019dd8e3687adfa5658233c98f2f87182b3fa6350121925215337179dc1a87`.
    - Shipped 0.2.3 executable (`C:\projects\UDM\dist\udm.exe`): embedded signer certificate (`9FEE47A048EB37ABD97751E89DD750F75A38C5D4`) is byte-identical to `UDM-codesign.cer`. SPKI SHA-256 hash = `a4019dd8e3687adfa5658233c98f2f87182b3fa6350121925215337179dc1a87`.
  - Env-gated test: ran `updater::tests::real_artifact_signed_accepts_and_tampered_rejects` with `UDM_TEST_SIGNED_EXE = 'C:\projects\UDM\dist\udm.exe'`. The genuine signed binary passed; single-bit manipulation at midpoint failed with `Failure::Signature`.
  - Unit tests `gate_checks_sums_before_signature` and `gate_rejects_tampered_zip_with_recomputed_sums` passed.

### Unit 3: Payload Hygiene — `PASS`

- **Finish condition:** Zip members must be relative root-level paths separated strictly by `/`. Rejects empty names, absolute paths, backslashes, `.` or `..` traversals, duplicate paths, and archives omitting any of `udm.exe`, `udm-cli.exe`, or `udm-host.exe` (`Failure::Mismatch`). A rejected archive leaves the live install base untouched and purges `update-staging`.
- **Code & test verification:**
  - `safe_relative` (lines 748–760) enforces `/` separation, rejecting empty segments, `\`, `.`, and `..`.
  - `accept_and_stage` (lines 547–576) tracks processed filenames in `seen`, rejecting duplicates. It checks presence of all executables in `PAYLOAD_EXES = ["udm.exe", "udm-cli.exe", "udm-host.exe"]`.
  - Cleanup on error (line 573): `std::fs::remove_dir_all(&staging)` runs unconditionally upon any failure before returning. The install directory is never modified during payload staging.
  - Unit test `gate_rejects_missing_exe_unsafe_path_and_duplicates` passed: successfully asserts rejection of missing `udm-host.exe`, traversal path `../evil.txt`, duplicate entries, and backslash paths (`extension\chrome\handoff.js`).

### Unit 4: Swap, Rollback, and Cleanup — `PASS`

- **Finish condition:** Swap mechanism renames each target to a `.old` sibling and moves new files into position; failure restores original files in reverse order. `finish_previous_update` runs at startup to delete `.old` files and leftover staging directories. Failure windows critically reviewed.
- **Code verification:**
  - `swap_tree` (lines 642–687): sorts staged files, iterates to back up existing targets to `.old` via `std::fs::rename`, and moves staged files into place. If any rename fails, `attempt` unwinds in reverse (`swapped.iter().rev()`), deleting newly swapped targets and restoring backups.
  - Startup cleanup (`finish_previous_update`, lines 692–710): spawns a non-blocking background thread executing up to 50 attempts with 200 ms intervals (10 s total window) to sweep `.old` files via `remove_old_files` and remove `update-staging`, accommodating processes still releasing file locks.
  - Unit tests `swap_replaces_files_and_keeps_backups`, `swap_rolls_back_on_failure`, and `cleanup_removes_old_files` passed.
- **Critical failure window analysis:**
  - Per-file rollback on error: If an error occurs during rename (e.g. access denied, disk full), the in-process rollback restores the replaced files.
  - System crash / hard kill window: The implementation deliberately uses per-file swap without a persistent multi-phase transactional journal table (the old redb journal has been retired). If a hard process termination or system power crash occurs midway through file renames, the directory is left partially swapped. Upon the next start, `finish_previous_update` sweeps `.old` files rather than reconstructing prior state. This behavior accurately matches the specified Yeager model.

### Unit 5: Front-end Wiring (CLI & GUI) — `PASS`

- **Finish condition:**
  - CLI: `update check` runs synchronously (exiting 1 only on `Failed`); `update apply` exits 0 without downloading when already current, or downloads/gates/swaps when newer; `update pin` prints the SPKI SHA-256 pin; `update checks on|off` toggles `update-checks-enabled` flag.
  - GUI: Update offer is session-only (starts cleared, re-found by startup auto-check); Apply runs on background thread, sets relaunch atomic flag, and exits event loop; failure renders error message; tray `Check for Updates` routes to the same check handler.
- **Code & live verification:**
  - Live CLI tests in isolated scratch directory:
    - `udm-cli update pin` printed `code-signing key pin (SPKI SHA-256): a4019dd8e3687adfa5658233c98f2f87182b3fa6350121925215337179dc1a87` (rc=0).
    - `udm-cli update checks off` wrote `off\n` to `update-checks-enabled` and reported `(resolved: off)` (rc=0).
    - `udm-cli update check` with checks disabled printed `Update checks are disabled.` (rc=0).
    - `udm-cli update checks on` wrote `on\n` and reported `(resolved: on)` (rc=0).
    - `udm-cli update apply` on current version printed `Already current: version 0.2.3 is the latest published version.` without download (rc=0).
  - GUI inspection:
    - `crates/gui/src/main.rs`: `finish_previous_update` invoked at launch; `relaunch_after_apply` atomic checked after event loop exit to spawn `udm.exe` with forwarded CLI arguments.
    - `crates/gui/src/state.rs`: `setup` initializes `update_available` to `false` and clears badge; `start_update_check` resets `update_offered` and dispatches worker thread; `apply_update` executes background download with `update_apply_running` single-flight guard, setting `relaunch_after_apply` and invoking `slint::quit_event_loop()` on success, or updating `update_result` text on error; tray action `CheckForUpdates` delegates to `start_update_check(g)`.

### Unit 6: Removal Completeness — `PASS`

- **Finish condition:** No live code, build scripts, installer definitions, or documentation reference the deleted updater modules (`update_manifest`, `update_fetch`, `update_check`, `update_pin`, `update_records`, `update_apply`, `MIN_ACCEPTED_VERSION`, `last_seen_epoch`, publisher Ed25519 keys). Workspace members limited to core, gui, cli, host. Helper and publisher tool crates removed. `tools/check-update-pin.py` passes 12/12.
- **Verification evidence:**
  - `Cargo.toml`: workspace members are exactly `["crates/core", "crates/gui", "crates/cli", "crates/host"]`. `crates/helper` and `crates/publisher-tool` directories are completely removed.
  - Comprehensive source audit: zero occurrences of deleted module names or legacy constants across `crates/`, `packaging/`, `.github/`, and `docs/` (excluding historical changelogs/dev logs).
  - `packaging/windows/build.ps1`: parses `PINNED_SPKI_SHA256_HEX` directly from `crates/core/src/updater.rs` via regex and passes `/DUDM_SPKI_PIN=$updatePin` to makensis.
  - `packaging/windows/installer.nsi`: asserts `!ifndef UDM_SPKI_PIN`, writes `signing_key_pin_spki_sha256=${UDM_SPKI_PIN}` into `update-pin.txt`, and contains no hardcoded literal pin.
  - `python tools/check-update-pin.py`: all 12 checks passed.

### Unit 7: PRIVACY.md Accuracy — `PASS`

- **Finish condition:** Shipped documentation in `docs/PRIVACY.md` accurately describes the Yeager-style updater mechanism (parallel queries, redirect target inspection without following on check, WinHTTP with system proxy, `UDM/<version>` user agent, checksum + Authenticode + SPKI pin gate, exact written files: `update-checks-enabled`, `update-check.log`, `update-staging`, `.old` backups). No stale claims regarding manifests, epochs, or trampoline helpers.
- **Textual audit:**
  - Lines 52–129 of `docs/PRIVACY.md` audited line-by-line:
    - Queries: correctly describes parallel requests to GitHub and GitLab latest-release endpoints, reading redirect targets without following them during checks.
    - Network stack: specifies WinHTTP using system proxy configuration and User-Agent `UDM/<version>`.
    - Cryptographic gate: specifies SHA-256 checksum matching against `SHA256SUMS.txt`, extraction, and Authenticode signature verification of every payload executable with SPKI SHA-256 key pin and RFC 3161 timestamping.
    - Files written: explicitly enumerates `update-checks-enabled`, `update-check.log`, temporary `update-staging`, and `.old` backups.
    - Next-start cleanup: details automatic deletion of `.old` backups and staging remnants on the subsequent launch.
    - Zero references remain to `update-epoch`, `updater-trust.json`, `udm.redb` journal tables, or `udm-updater-helper.exe`. No false claims or discrepancies detected.

---

## Conclusion & Verdict

Branch `garen/0.2.4-yeager-updater` (tip `70edf37`) satisfies all QA gate requirements and finish conditions across all seven evaluation units.

**Overall Verdict: PASS**
