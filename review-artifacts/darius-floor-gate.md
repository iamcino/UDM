# Darius Independent Gate — UDM Version Floor (`shen/floor`)

- **Verdict**: **PASS**
- **Candidate**: `shen/floor` at `5094ef6fdcc32a71abbba807bfa302e48fb25cbb`
- **Base**: `main` at `6f3905c`
- **Envelope**: `C:\projects\floor-envelope.md` (rev.2)
- **Gate worktree**: `C:\projects\UDM-floorgate` (branch `darius/floor-gate`)
- **Date**: 2026-11-15

## Per-Check Evidence

### 1. Provenance & Scope
- `git diff --stat 6f3905c..5094ef6fdcc32a71abbba807bfa302e48fb25cbb` touches 7 files:
  - `crates/core/src/update_pin.rs`
  - `crates/core/src/update_manifest.rs`
  - `crates/core/src/update_apply.rs`
  - `crates/core/src/update_check.rs`
  - `crates/core/src/update_apply_tests.rs`
  - `crates/core/src/update_records_tests.rs`
  - `crates/helper/src/main.rs` (disclosed drive-by: 2 lines changed under `#[cfg(unix)] fn wait_for_parent()`, renaming `std::os::unix::process::parent_pid()` to `std::os::unix::process::parent_id()`, nothing else).
- No new document files added.
- `SCHEMA_VERSION` remains `2` (`crates/core/src/store/mod.rs:38`).
- No changes to epoch rules, manifest `min_version` semantics, pins, or origins.

### 2. Local Gates (Candidate Tree)
- `cargo fmt --check`: exit **0**
- `cargo build --workspace --locked`: exit **0** (Windows build green, including `crates/helper`)
- `cargo test --workspace --locked --no-default-features`: exit **0** — **459 passed, 0 failed, 4 ignored across 34 suites** (clean on first run; both `a9_s1_complete_unflushed_drain_without_redundant_reclaim` and `a10_s1_process_kill_recovery` passed without flaking).

### 3. Floor Constant (`crates/core/src/update_pin.rs`)
- `MIN_ACCEPTED_VERSION` is `"0.1.0"` (`crates/core/src/update_pin.rs:72`).
- Accessor `pub fn min_accepted_version() -> &'static str` follows the module's existing style (`crates/core/src/update_pin.rs:105-107`).
- Self-consistency: `pins_self_consistent()` includes `&& SemVer::parse(MIN_ACCEPTED_VERSION).is_ok()` (`crates/core/src/update_pin.rs:127`). An unparseable floor also fails `accept_body` with `Refusal::PinsInconsistent` (`crates/core/src/update_manifest.rs:525-526`) and fails `check_version_floor` in `update_apply.rs` (`crates/core/src/update_apply.rs:733-736`).
- Comments in `update_pin.rs` are public-safe (no ticket IDs, seat/gateway language, machine names, or local paths).

### 4. Manifest Refusal (`crates/core/src/update_manifest.rs`)
- `Refusal::BelowVersionFloor { manifest: String, floor: String }` added (`crates/core/src/update_manifest.rs:200-209`).
- Both verification paths (`Manifest::verify` at line 385 and `Manifest::verify_governed` at line 485) delegate to `accept_body`, which checks `manifest_version < floor` (lines 525-532) immediately after `VersionNotIncreasing` (lines 512-517) and before `BelowMinVersion` (lines 533-538).
- Manifest versions that fail `SemVer::parse` are rejected as `Refusal::Malformed` at entry in both `verify` (lines 348-349) and `verify_governed` (lines 418-419).

### 5. Defense in Depth (`crates/core/src/update_apply.rs`)
- `stage_files_with` (lines 760-772) calls `check_version_floor(version)?` at line 772, before `current_journal(layout)?` and before any filesystem mutation (`remove_dir_all`, `create_dir_all`, or journal write).
- Both `stage` (line 571) and `stage_files` (line 757) funnel through `stage_files_with`.
- Below-floor candidates return `ApplyError::BelowVersionFloor { version, floor }` with nothing staged and no journal written.

### 6. Classification (`crates/core/src/update_check.rs`)
- `CheckKind::BelowVersionFloor` added (`crates/core/src/update_check.rs:121-123`).
- `classify_origins_exhausted` (lines 293-302) returns `CheckKind::BelowVersionFloor` when both origins return the floor refusal, distinct from `AlreadyCurrent` and `Failed`.
- `classify_apply_error` (lines 242-247) maps `ApplyError::BelowVersionFloor` to `CheckKind::BelowVersionFloor`.
- `"is below the minimum accepted version"` is included in `REFUSAL_MARKERS` (line 343), preserving `ManifestRefused` for mixed-refusal outcomes and `Failed` for refusal+transport outcomes. Retry and origin-order semantics are unchanged.

### 7. Tests (8 New Floor Tests, All Passing)
1. `update_pin::tests::version_floor_is_a_parseable_semver`
2. `update_manifest::tests::version_floor_equal_and_above_are_accepted`
3. `update_manifest::tests::version_floor_is_the_only_refusal_for_an_isolated_below_floor_manifest`
4. `update_records_tests::governed_verify_refuses_a_manifest_below_the_version_floor`
5. `update_apply_tests::staging_refuses_a_candidate_below_the_version_floor_and_writes_nothing`
6. `update_check::tests::both_origins_floor_refusal_is_below_version_floor`
7. `update_check::tests::floor_refusal_plus_other_refusal_is_manifest_refused`
8. `update_check::tests::floor_refusal_plus_transport_failure_is_failed`

### 8. Pin Checker
- `python tools/check-update-pin.py`: exit **0** (all checks passed).
