# Independent QA Review: U2 Implementation Unit U1 & Tree-Wide Format (shen/u2-implementation)

**Reviewer:** Darius, UDM Independent Windows QA & Review Seat  
**Date:** 2026-11-10  
**Package Branch:** `shen/u2-implementation`  
**Package Head SHA:** `2e3d85b18e54b3f8a1e592ab695974bfba50fc63` (`2e3d85b`)  
**Unit U1 SHA:** `c7ea060873f6582d9cf28cfb920094546f6120f2` (`c7ea060`)  
**Claim SHA:** `32f1c363c46e398188ea9b9aa5dbebaea88d7486` (`32f1c36`)  
**Base SHA:** `1c04ec6a824a84f4d7552c427f1c10f78ee19166` (`1c04ec6`)  
**Author Worktree:** `C:\projects\UDM-u2` (read-only audit, left clean and unmodified)  
**Reviewer Worktree:** `C:\projects\UDM-u2gate` (independent review worktree, detached at `2e3d85b`)  
**Governing Documents:** Merged U2 REV1 Design (`review-artifacts/shen-u2-design-2026-11-09.md`), Garen Dispatch Ticket, O3 Public Key Handoff (`20261110T054547-c005f2`)  

---

## 1. Executive Summary & Verdicts

Independent Windows-native QA evaluation of the two commits submitted by Shen on branch `shen/u2-implementation` (base `1c04ec6`):
1. **Commit `2e3d85b`**: Companion mechanical tree-wide `cargo fmt` reformat (34 files).
2. **Commit `c7ea060`**: U2 Unit U1 implementation — publisher pin module, CLI first-trust command, CI validation, and installer pin wiring.

Per review instructions, the two commits are judged **SEPARATELY**:

| Commit | Scope / Description | Verdict | Summary Finding |
|---|---|:---:|---|
| **`2e3d85b`** | Companion tree-wide `cargo fmt` reformat (34 files) | **PASS** | Strictly mechanical whitespace, multiline attribute folding (`#[derive(Args, Clone)]`), and line-wrap reformatting. Zero semantic or behavioral changes. `cargo fmt --all -- --check` clean (exit 0). |
| **`c7ea060`** | U2 Unit U1: publisher pin module, CLI command, packaging wiring | **FAIL** | **Finding U1-1 (Packaging Script Runtime Defect):** `packaging/windows/build.ps1` lines 38–46 fail at runtime on Windows with an uncaught exception (`could not read PUBLISHER_PIN_SHA256 from crates/core/src/update_pin.rs`, exit 1) due to single-line regex matching over a rustfmt-split constant. All core cryptographic and CLI invariants pass. |

---

## 2. Separate Commit Judgments

### 2.1. Commit `2e3d85b` — Tree-Wide `cargo fmt` Reformat: PASS

#### Diff Nature & Spot-Check Across Crates
- **Scope:** 34 files changed, 1118 insertions(+), 462 deletions(-).
- **Crate Inspections:**
  - `crates/cli/src/main.rs`: Multi-line derives merged (`#[derive(Args)] \n #[derive(Clone)]` → `#[derive(Args, Clone)]`), `println!` arguments wrapped cleanly to column limits.
  - `crates/core/src/`: Long function signatures in `engine/mod.rs`, `engine/task.rs`, `store/mod.rs`, and `handoff.rs` reformatted with standard Rust 2021/2024 rustfmt indentations.
  - `crates/core/tests/`: Assertions, test setup closures, and struct initializers wrapped cleanly across `e2e_checksum.rs`, `g2_category_routing.rs`, `generation_fencing.rs`, `handoff_gates.rs`, `integrity_boundaries.rs`, `live_worker_chains.rs`, `regression_integrity.rs`, and `representation_gates.rs`.
  - `crates/host/src/`: Match expressions and Win32 registry import lists wrapped cleanly.
- **Verification of Invariance:** Audited `git diff -w c7ea060 2e3d85b` and inspected token sequences. Every single diff hunk is purely mechanical whitespace and attribute grouping. Zero logic, types, functions, control flows, or data constants were altered.
- **Format Gate:**
  ```powershell
  cargo fmt --all -- --check
  ```
  **Exit code:** `0` (clean, zero formatting discrepancies).

---

### 2.2. Commit `c7ea060` — U2 Unit U1 Publisher Pin Module: FAIL

#### Finding U1-1: Packaging Build Script Regex Runtime Exception (BLOCKER)
- **Defect Description:** When executing the Windows installer packaging script `packaging/windows/build.ps1`, the script terminates immediately with an unhandled runtime error:
  ```text
  could not read PUBLISHER_PIN_SHA256 from crates/core/src/update_pin.rs
  At C:\projects\UDM-u2gate\packaging\windows\build.ps1:41 char:23
  + ... pinMatch) { throw "could not read PUBLISHER_PIN_SHA256 from crates/co ...
  ```
- **Reproduction:**
  ```powershell
  cd C:\projects\UDM-u2gate
  powershell -ExecutionPolicy Bypass -File packaging/windows/build.ps1 -Profile debug -SkipBuild -SkipInstaller
  ```
  **Exit code:** `1`.
- **Root Cause Analysis:**
  In `packaging/windows/build.ps1` lines 38–46:
  ```powershell
  $pinSource = Join-Path $root "crates\core\src\update_pin.rs"
  $pinMatch = Select-String -Path $pinSource -Pattern '^pub const PUBLISHER_PIN_SHA256: &str = "([0-9a-f]{64})";' | Select-Object -First 1
  if (-not $pinMatch) { throw "could not read PUBLISHER_PIN_SHA256 from crates/core/src/update_pin.rs" }
  $updatePin = $pinMatch.Matches[0].Groups[1].Value
  $pubkeyMatch = Select-String -Path $pinSource -Pattern '^pub const PUBLISHER_PUBLIC_KEY_HEX: &str = "([0-9a-f]{64})";' | Select-Object -First 1
  if (-not $pubkeyMatch) { throw "could not read PUBLISHER_PUBLIC_KEY_HEX from crates/core/src/update_pin.rs" }
  $updatePubkey = $pubkeyMatch.Matches[0].Groups[1].Value
  ```
  `Select-String` evaluates the input file line-by-line. However, in `crates/core/src/update_pin.rs`, both constants exceed rustfmt's standard 100-character line width limit (108 chars for `PUBLISHER_PIN_SHA256`, 110 chars for `PUBLISHER_PUBLIC_KEY_HEX`), causing rustfmt to split the declaration and literal across two lines:
  ```rust
  pub const PUBLISHER_PIN_SHA256: &str =
      "56d4202f4c6c715ea14809e62bddd7b504ce4e78b9412c7ac076e3276ee46538";
  ```
  Because the string literal is on line 43 while `pub const ...: &str =` is on line 42, `Select-String`'s single-line pattern `^pub const ... "..."` never matches. `$pinMatch` evaluates to `$null`, and line 41 throws. Furthermore, line 44 for `$pubkeyMatch` suffers from the identical defect.
- **Why CI Missed It:** `tools/check-update-pin.py` only checked substring presence (`"PUBLISHER_PIN_SHA256" in ps1`), without evaluating whether `build.ps1`'s extraction logic actually functions.
- **Verified Remediation for Author:**
  In `packaging/windows/build.ps1`, read the file content as a complete raw string and apply multiline regex matching:
  ```powershell
  $pinSource = Join-Path $root "crates\core\src\update_pin.rs"
  $pinText = [System.IO.File]::ReadAllText($pinSource)
  $pinMatch = [regex]::Match($pinText, 'pub const PUBLISHER_PIN_SHA256: &str =\s*"([0-9a-f]{64})";')
  if (-not $pinMatch.Success) { throw "could not read PUBLISHER_PIN_SHA256 from crates/core/src/update_pin.rs" }
  $updatePin = $pinMatch.Groups[1].Value
  $pubkeyMatch = [regex]::Match($pinText, 'pub const PUBLISHER_PUBLIC_KEY_HEX: &str =\s*"([0-9a-f]{64})";')
  if (-not $pubkeyMatch.Success) { throw "could not read PUBLISHER_PUBLIC_KEY_HEX from crates/core/src/update_pin.rs" }
  $updatePubkey = $pubkeyMatch.Groups[1].Value
  ```
  Tested in Windows QA scratch environment; successfully extracts `updatePin = 56d4202f4c6c715ea14809e62bddd7b504ce4e78b9412c7ac076e3276ee46538` and `updatePubkey = 4f06bdaf79eeef81ccbd9b03e071fbc75d3afcbfc68ec7f5fd34919b365b8ce2`.

---

#### Detailed Audits of Passed U1 Sub-Requirements

1. **O3 Cryptographic Materials & Cross-Check (PASS):**
   - Independent verification performed via SHA-256 computation over the raw 32-byte public keys:
     - **Publisher Public Key:**
       - Hex: `4f06bdaf79eeef81ccbd9b03e071fbc75d3afcbfc68ec7f5fd34919b365b8ce2`
       - Raw bytes length: 32 bytes
       - Computed SHA-256: `56d4202f4c6c715ea14809e62bddd7b504ce4e78b9412c7ac076e3276ee46538`
       - O3 Material / Expected Pin: `56d4202f4c6c715ea14809e62bddd7b504ce4e78b9412c7ac076e3276ee46538`
       - **Match:** `TRUE` (identical)
     - **Recovery Public Key:**
       - Hex: `58d8a455fb9ca3edbd9d3d5805f8673567372fffea372e99e34eec1902e4640f`
       - Raw bytes length: 32 bytes
       - Computed SHA-256: `43567989750f298cc6bab0180ba82ff3fdf6d943dc34892a302fd4a688448b3f`
       - O3 Material / Expected Recovery Pin: `43567989750f298cc6bab0180ba82ff3fdf6d943dc34892a302fd4a688448b3f`
       - **Match:** `TRUE` (identical)
   - Verified that the compiled constant set in `crates/core/src/update_pin.rs` precisely embeds these exact byte arrays, hex strings, and fingerprint constants.
   - Distinctness confirmed: publisher and recovery keys and pins are distinct.
   - Anchor ruling confirmed: Authenticode 40-hex SHA-1 thumbprint (`9FEE47A0...`) does NOT enter the module. Pins are verified 64-hex SHA-256 strings.

2. **CLI First-Trust Command `udm-cli update pin` (PASS):**
   - Executed native Windows binary `C:\projects\UDM\target\debug\udm-cli.exe update pin`:
     ```text
     publisher pin (SHA-256): 56d4202f4c6c715ea14809e62bddd7b504ce4e78b9412c7ac076e3276ee46538
     publisher public key:    4f06bdaf79eeef81ccbd9b03e071fbc75d3afcbfc68ec7f5fd34919b365b8ce2
     recovery pin (SHA-256):  43567989750f298cc6bab0180ba82ff3fdf6d943dc34892a302fd4a688448b3f
     ```
   - **Exit code:** `0`.
   - Guaranteed offline: opens zero network sockets, downloads nothing, stages nothing. Output is guarded by `usagi::update_pin::pins_self_consistent()`.

3. **Consistency Verification Script `tools/check-update-pin.py` (PASS):**
   - Executed via Python 3:
     ```powershell
     & "C:\Users\Garen\.cache\codex-runtimes\codex-primary-runtime\dependencies\python\python.exe" tools/check-update-pin.py
     ```
   - **Exit code:** `0`. All 28 programmatic condition checks reported `ok`.

4. **Installer Defines Guard `packaging/windows/installer.nsi` (PASS):**
   - Direct invocation without defines tested via `makensis.exe /V2 installer.nsi`:
     ```text
     !error: UDM_UPDATE_PIN is required: build via packaging/windows/build.ps1, which reads it from crates/core/src/update_pin.rs
     ```
     **Exit code:** `1` (aborted as designed).
   - Invocation with only `UDM_UPDATE_PIN`: aborted with `!error: UDM_UPDATE_PUBKEY_HEX is required`.
   - Confirmed `installer.nsi` carries no literal publisher or recovery pins, and writes `$INSTDIR\update-pin.txt` at install time.

5. **CI Workflow Wiring `.github/workflows/ci.yml` (PASS):**
   - CI step `Update-pin consistency` added to test job, running `python3 tools/check-update-pin.py` prior to tests.

6. **Scope Invariance & Absence of Telemetry (PASS):**
   - Reviewed complete diff of `c7ea060`. Zero modifications outside U1 scope.
   - `crates/core/src/lib.rs` exports `update_pin` and explicitly documents the trust boundary.
   - `udm-cli doctor` confirmed privacy, database schema (schema 2), and storage invariants intact.

---

## 3. Standard Workspace Gates Summary (Branch Head `2e3d85b`)

All standard gates were executed in reviewer worktree `C:\projects\UDM-u2gate`:

1. **`cargo fmt --all -- --check`:**
   - **Exit code:** `0` (clean)
2. **`cargo clippy --workspace --all-targets`:**
   - **Exit code:** `0` (clean, zero compiler errors, pre-existing Slint property deprecations only)
3. **`cargo test --workspace`:**
   - **Exit code:** `0`
   - **Summary:** **250 passed, 0 failed, 1 ignored** (`campaign_actor`) across 19 suites.
   - **Known Flake Recheck:** `pinned_h3_goaway_refusal_display_strings` ran and passed cleanly on the initial parallel run (`test pinned_h3_goaway_refusal_display_strings ... ok`).
   - **U1 Unit Tests:** All 4 tests in `update_pin::tests` passed (`pins_are_lowercase_hex`, `pins_are_not_a_40_hex_thumbprint`, `pins_match_their_public_keys`, `publisher_and_recovery_keys_are_distinct`).
4. **Native Windows Build (`cargo build --workspace`):**
   - **Exit code:** `0` (`udm.exe`, `udm-cli.exe`, `udm-host.exe` compiled successfully).
5. **Installer Wiring Test (`packaging/windows/build.ps1`):**
   - **Exit code:** `1` (FAIL per Finding U1-1).

---

## 4. Gate Scorecard & Actions

- **Deliverables Prepared:**
  1. Review artifact registered in `review-artifacts/darius-review-shen-u2-unit-u1-2026-11-10.md`.
  2. Registered in `PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md`.
  3. Recorded in `note_for_agents.md`.
  4. Verdict committed on local `main` (`C:\projects\UDM`).
  5. Gateway status dispatched to `garen` via `gw post`.
- **Branch Disposition:** Branch `shen/u2-implementation` remains **unmerged**. Handoff returned to coordinator Garen for author remediation of Finding U1-1. No merge performed.
