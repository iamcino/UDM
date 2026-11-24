# Sona QA gate — UDM 0.3.3 updater rebuilt in EasyKey's shape

- Gate role: Sona, independent QA. I did not write this code and did not fix anything.
- Date: 2026-11-24
- Gated spec: `C:\projects\udm-033\spec.md` (v2, Zed design gate CONFIRM 2026-11-24)
- Design-gate conditions integrated: `C:\projects\udm-033\zed-gate-verdict.md` (nine conditions)
- Worktree: `C:\projects\UDM-033W`
- Branch: `garen/0.3.3-easykey-updater`
- Base: `580fcc8a2a465d56a7e9af02e059b7c70a2cb752`
- Head: `711d98d81e0069b5cee752183138fb64b174e818`
- Worktree state at gate: clean (`git status` = nothing to commit)
- Platform: Windows (win32), cargo `--offline`.

## Verdict

**PASS** — U1, U2, U3, U4, U5 pass against the gated spec. Two non-blocking
findings and one NOT RUN sub-check are recorded below; none changes a unit
verdict on this head. The known 0.3.4 live-discovery obligation stands.

## Independent suite runs (exact counts)

All cargo runs used `--offline` on this machine. The core run set
`UDM_TEST_SIGNED_EXE=C:\projects\e2e-b2\udm.exe` so the real-artifact signature
test executed rather than returning early.

| Command | Result |
|---|---|
| `cargo test -p usagi --offline --no-fail-fast` (with `UDM_TEST_SIGNED_EXE`) | **353 passed, 0 failed, 4 ignored** |
| `cargo test -p udm-gui --offline --no-fail-fast` | **71 passed, 0 failed, 0 ignored** |
| `cargo test -p udm-gui --offline --no-fail-fast --no-default-features` | **71 passed, 0 failed, 0 ignored** |
| `cargo test -p usagi --offline updater::tests::` (spot-run) | **37 passed, 0 failed, 0 ignored** |
| `powershell -File tools\test-release-sidecar.ps1` | exit 0, `sidecar rules ok` |

Core-suite breakdown: lib 183 passed + 1 ignored; 22 integration binaries
170 passed + 3 ignored; doc-tests 0. Ignored are the pre-existing
`campaign_actor`, `a12_probe_not_pass_case`, `s1_crash_actor`, and
`s3_crash_actor` — none in the updater module. The
`updater::tests::real_artifact_signed_accepts_and_tampered_rejects` test ran and
passed (handle-based WinTrust against the shipped signed `udm.exe`, plus a
byte-flipped copy rejected as `Failure::Signature`).

## Per-unit verdicts

### U1 — Discovery via version.json — PASS

- `version.json` at repo root has the exact EasyKey shape and `versionCode` 1:
  `version.json:1-6`. Client reads only `versionName`.
- Both hosts fetched in parallel over HTTPS: `crates/core/src/updater.rs:491-511`
  (`std::thread::scope`, GitHub + GitLab `version_json_url` at `:78-83`).
- EasyKey version validation (three decimal components, no `v`/whitespace,
  ≤16 chars, major ≤65535, minor/patch ≤255, packed compare):
  `updater.rs:167-195`. Discovery uses it (`:222`, `:453`); the permissive
  `parse_version` remains only for compatibility (`:138-151`) and is not used
  by discovery.
- Object-bound parsing: `versionName` is taken only from the `latestWinVersion`
  object (`updater.rs:215-226`, `:320-368`), not a sibling object.
- Compiled floor `MIN_ACCEPTED_VERSION = "0.3.2"`: `updater.rs:161`.
- Preferred-source snapshot taken before combining; ties follow the snapshot;
  `PREFERRED` set on the winner: `updater.rs:445-511`. Download updates it on a
  fetched pair: `:1364-1366`.
- Outcomes: below-floor-only ⇒ `NoAcceptableUpdate`, version None, non-error
  notice, reasons logged; neither valid ⇒ `Failed`: `updater.rs:445-484`,
  `:710-732`, `:687-705`. Checks OFF opens no socket and still logs:
  `:711-731`. Log carries the per-host reasons (`detail`).
- Consumers: manual GUI clears below-floor offer (`gui/src/state.rs:2901-2909`,
  `:2965-2978`); automatic GUI clears offer and badge without an error
  (`state.rs:2911-2924`, `:3071-3096`, badge refresh at `:3020-3028`); CLI check
  exits 0 except `Failed` (`cli/src/main.rs:671-686`); CLI apply maps
  `NoAcceptable` to a successful no-op and discovery error to exit 1
  (`cli/src/main.rs:693-715`). `releases/latest`, `latest_url`,
  `version_from_tag_url`, `redirect_target` are gone from `crates/`.

### U2 — Download + per-file sidecar — PASS

- From the winning host, zip + `.sha256` from GitHub/GitLab bases:
  `updater.rs:86-96`, `:858-884`.
- Floor/invalid target refused before network or disk: `updater.rs:1350-1354`
  (test `floor_refusal_does_no_network_or_disk_work`).
- Fallback boundary: the loop retries only while a complete pair is missing;
  after a pair is fetched, checksum/extract/signature/install failures return
  through `stage(..)?` / `swap_tree(..)?` and do not try the other host:
  `updater.rs:1355-1378`. `set_preferred` is recorded when the pair is in hand,
  before the checksum (`:1364-1367`).
- Sidecar rule: exactly the first 64 bytes, hexadecimal, case-insensitive, no
  trim/prefix skip; bytes after 64 ignored: `updater.rs:370-381`. Checksum is
  compared before `read_zip`/extraction: `:1271-1276`.
- `MAX_DOWNLOAD` unchanged at 128 MiB: `updater.rs:135`. `checksum_for` /
  `SHA256SUMS.txt` parsing is absent from the client (only a stale doc comment,
  see Findings).

### U3 — Payload contract + signature gate — PASS

- Payload contract: exactly one root `udm.portable`, exactly one direct
  `extension/udm-extension-firefox-<target-version>.zip`, plus the three root
  exes, checked before staging/swap; missing/duplicate/mismatched rejected:
  `updater.rs:897-935`, called at `:1275-1276`. `safe_relative` rules retained
  (`:1651+`).
- SPKI pin and trust policy retained (one primary signer, SHA-256, Authenticode
  chain policy, system-trusted RFC 3161 timestamp): `updater.rs:813-856`,
  `:2261-2390`; policy callback unchanged in substance.
- Recomputed-sidecar tampering rejected with a real signed artifact:
  `gate_rejects_tampered_zip_with_recomputed_sums` and the real-artifact test
  (`updater.rs:3313-3382`, `:3350-3382` drives `stage(..., true)` so the
  handle-based verifier runs).

### U4 — Verified-file identity, apply, startup cleanup, Firefox sweep — PASS

- Fresh unpredictable staging with exclusive creation: `updater.rs:992-1016`.
- Each executable written with `CREATE_NEW`, a handle denying write/delete
  sharing (`GENERIC_READ|WRITE|DELETE`, `FILE_SHARE_READ`), kept open through
  verification and handle-based rename: `updater.rs:1086-1156`, `:1293-1304`,
  `:1496-1503`. WinTrust receives the live handle and the signer blob is read
  through it: `updater.rs:2269-2367` (`file_info.hFile = file`).
- Per-file `.old` backups, reverse-order rollback, accurate restoration
  reporting: `updater.rs:1423-1494`, `:937-942`, `:772-800`.
- Startup cleanup wired on GUI and CLI (including check/apply), synchronously
  one pass for short-lived CLI then retries off-thread; GUI retries off the UI
  thread: `gui/src/main.rs:96-98`, `cli/src/main.rs:306-314`,
  `updater.rs:1586-1609`. 120 attempts × 500 ms: `updater.rs:560-561`.
- Same-process apply/cleanup serialization and active-staging protection:
  `updater.rs:944-1016`, `:1537-1573`.
- Sweep uses the target version after apply and the running version at startup;
  direct regular files only, keep-name excluded, no recursion/support-dir
  removal: `updater.rs:1505-1532`, `:1371-1373`, `:1541`. No sweep after a
  failed gate or rolled-back swap (`download_inner` returns before
  `sweep_firefox`, `:1367-1374`).
- Restart behavior is UDM's own: GUI shutdown-then-spawn (unchanged); CLI apply
  prints restart advice and does not relaunch (`cli/src/main.rs:716-720`).

### U5 — Release flow — PASS

- Version-bump set documented as ten files including `version.json`
  (`docs/BUILD.md` bump section; `tools/release-gitlab.ps1:6-9`). No separate
  bump script enumerating nine files exists.
- Sidecar generated from the final signed zip, after the signature check, and
  published on GitLab with the versioned direct path:
  `tools/release-gitlab.ps1:238-247`, link test `:282-286`.
- GitHub mirror verifies the sidecar and the versioned link:
  `tools/release-github.ps1:104-113`.
- `SHA256SUMS.txt` remains published (still written and mirrored).
- Offline rule test passes (`sidecar rules ok`). Additionally, the generator
  was run read-only against the real shipped signed artifact
  `C:\projects\e2e-b2\udm.exe`: `udm.exe.sha256` generated
  (`hash16=f52cf9b4890f6902`) and a tampered sidecar was rejected.
- **NOT RUN:** hashing the actual final 0.3.3 signed portable zip and a live
  GitHub mirror publication. No 0.3.3 release artifact exists in this package;
  brief check 5 scopes the gate to the offline rule test plus diff inspection.
  This is a release-time action, not evidence I can produce here.

## Acceptance evidence — coverage and spot-runs

Every acceptance case is driven through production orchestration with injected
fetch/verify closures; compiled production hosts are unchanged. Load-bearing
rows were re-run in the `updater::tests::` spot-run (37/37).

| Case | Test(s) | Spot-run |
|---|---|---|
| Valid/invalid version boundaries and sibling-object parsing | `easykey_version_boundaries`, `version_json_is_bound_to_latest_win_object` | PASS |
| Parallel newest/tie for both preferred values | `discover_fetches_in_parallel_and_keeps_the_snapshot_on_a_tie`, `combine_picks_newest_and_breaks_ties_with_the_snapshot` | PASS |
| Below-floor + good/failed host, both-unreadable | `combine_classifies_floor_and_unreadable_hosts`, `run_check_classifies_and_logs_each_outcome` | PASS |
| Checks OFF, zero fetches, one log per outcome | `checks_off_fetches_nothing_and_still_logs`, `run_check_classifies_and_logs_each_outcome` | PASS |
| CLI apply no-offer / automatic GUI stale-offer clearing | `apply_choice_does_not_invent_a_version`; `gui::state` `manual_check_clears_a_below_floor_offer`, `automatic_check_clears_a_stale_offer_without_an_error_notice` | PASS (decision level; CLI handler wiring inspected) |
| Floor refusal, zero network/disk effects | `floor_refusal_does_no_network_or_disk_work` | PASS |
| Host-pair fallback vs terminal gate failure | `host_fallback_stops_once_a_pair_is_complete` | PASS |
| Malformed/uppercase sidecar, checksum-before-extraction | `sidecar_reads_the_first_64_hex_bytes_only`, `uppercase_sidecar_is_accepted_and_a_prefix_is_not`, `gate_checks_sums_before_signature` | PASS |
| All three exes, marker, target Firefox archive | `gate_accepts_and_stages_the_tree`, `gate_rejects_missing_exe_unsafe_path_and_duplicates` | PASS |
| Recomputed-sidecar tampering + real signed artifact | `gate_rejects_tampered_zip_with_recomputed_sums`, `real_artifact_signed_accepts_and_tampered_rejects` | PASS |
| Write/delete denial from verify through rename | `held_handle_denies_write_and_delete_through_rename` | PASS |
| Swap / rollback failure | `swap_rolls_back_on_failure`, `unrestored_swap_does_not_promise_the_previous_build`, `failed_gate_and_rolled_back_swap_do_not_sweep` | PASS |
| GUI and short-lived CLI cleanup, locked-file retry | `gui_and_cli_cleanup_do_not_block_the_caller`, `locked_old_file_is_retried_without_blocking_startup`; production rig below | PASS |
| Both sweep keep-version rules | `startup_cleanup_keeps_the_running_version`, `successful_swap_sweeps_older_firefox_archives_only` | PASS |

`test-release-sidecar.ps1` uses a synthetic zip for the offline rule test. A
real signed artifact was used separately for the generator check (above).

## Production-path startup-sweep rig (brief check 4)

- Built the branch: `cargo build --offline -p udm-gui -p udm-cli` (succeeded;
  binaries report 0.3.2).
- Scratch rig: `C:\Users\Garen\AppData\Local\Temp\opencode\udm-sweep-rig`
  (isolated; `C:\projects\e2e-b2` was only read, never modified).
- Placed `udm.exe`, `udm-cli.exe`; planted under `extension\`:
  `udm-extension-firefox-0.3.0.zip`, `-0.3.1.zip`, `-0.3.2.zip` (running
  version), `-0.3.3.zip`, and unrelated `unrelated.zip`.
- Ran `udm-cli.exe settings --list` from the rig with
  `UDM_DATA_DIR=<rig>\data` (exit 0).
- Before: 0.3.0, 0.3.1, 0.3.2, 0.3.3, unrelated.
- After: **`udm-extension-firefox-0.3.2.zip` and `unrelated.zip` only.**
  Terminated: 0.3.0, 0.3.1, 0.3.3.

Result: **PASS** — the running version's archive and the unrelated zip remain;
non-running stale Firefox archives are gone. This exercises the production
`finish_previous_update_for_cli` wiring, not a test-only path.

## Scope discipline (brief check 6)

- `.github/workflows`: **no files changed** (`git diff --name-only base..head -- .github` empty).
- Version: **not bumped** — workspace `0.3.2`, no `Cargo.toml`/`Cargo.lock` diff.
- Firefox support: **kept** — `extension/` untouched; Linux/Windows packaging
  still emits `manifest.firefox.json`; the sweep removes only stale versioned
  Firefox archives and preserves support directories (tests cover this).
- `git diff --check` clean.

## Findings (non-blocking)

1. **Stale comment** — `crates/gui/src/state.rs:3102` describes Apply as
   "(SHA256SUMS hash, then the Authenticode + SPKI gate ...)". The actual gate
   is the per-file `.sha256` sidecar and the `SHA256SUMS.txt` parser is gone.
   Documentation only; no behavioral effect.
2. **Version-literal test** — `crates/core/src/updater.rs:3538` asserts
   `VERSION == "0.3.2"`. The suite is green on this head, and the diff is
   correctly not bumping the version. But the mandated 0.3.3 release bump flips
   `VERSION` to `0.3.3`, so this assertion will fail in the bump commit's CI.
   The bump commit must make it version-agnostic (for example, derive the
   keep/seed names from `VERSION` and assert only the target-vs-running sweep
   rule). This is a release-commit action item, not a U4 behavior failure on
   the gated head.
3. **U5 live verification NOT RUN** — see U5 above. The offline rules are
   verified; hashing the final 0.3.3 signed zip and a live GitHub mirror are
   release-time actions because no 0.3.3 artifact exists in this package.

## Known accepted limit (from the design gate)

The first live proof of the new discovery path is the 0.3.3 → 0.3.4 upgrade.
The 0.3.2 → 0.3.3 transition proves only old-mechanism compatibility. Live
discovery cannot be exercised until 0.3.4 because the hosts are compiled
constants. Recorded obligation, not a gate failure.

## Gateway delivery

- Claim posted to garen: receipt `20261124T113643-f8bd7d` (ssh printed the
  receipt; the connection idled until the client timeout killed it, which the
  brief allows).
- Verdict posted to garen: receipt `20261124T120940-3f608f` (same idle-close
  behavior after the receipt).
