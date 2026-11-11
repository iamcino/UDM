# Independent QA Re-Gate Review: U2 Unit U1 Finding U1-1 Fix (`shen/u2-implementation`)

**Reviewer:** Darius, UDM Independent Windows QA & Review Seat  
**Date:** 2026-11-10  
**Branch Under Review:** `shen/u2-implementation`  
**Fix Head SHA:** `74c7fcb` (`74c7fcb23ef038a3d4fe6c49baa291f1f9030690`)  
**Base SHA:** `2e3d85b` (`2e3d85bfeb9a02fb4208a113ec4db18dfce39962`)  
**Preceding Verdict:** [`f6b497d`](file:///C:/projects/UDM/review-artifacts/darius-review-shen-u2-unit-u1-2026-11-10.md) (Finding U1-1: `c7ea060` FAIL on packaging extraction defect)  
**Author Worktree:** `C:\projects\UDM-u2` (read-only audit, never edited)  
**Reviewer Worktree:** `C:\projects\UDM-u2gate` (independent review worktree at commit `74c7fcb`)  
**Governing Design Spec:** `docs/shen-u2-design-2026-11-09-REV1.md` (REV1 sec. 2.1 / 2.5)  

---

## 1. Executive Summary & Verdict

Independent Windows native QA re-gate review of Shen's fix for Finding U1-1 on branch `shen/u2-implementation` at commit `74c7fcb` (single commit atop `2e3d85b`, touching only `packaging/windows/build.ps1`, +12 -6 lines).

In verdict `f6b497d`, commit `c7ea060` failed because `packaging/windows/build.ps1` used single-line `Select-String` patterns that could not extract `PUBLISHER_PIN_SHA256` and `PUBLISHER_PUBLIC_KEY_HEX` from `crates/core/src/update_pin.rs` after `rustfmt` wrapped lines exceeding 100 characters, throwing an uncaught exception on Windows (`exit 1`).

The author's remediation in `74c7fcb` reads the raw file text via `Get-Content -Path $pinSource -Raw` and applies `[regex]::Match(..., 'pub const ...: &str\s*=\s*"([0-9a-f]{64})"')`, allowing `\s*` to span newlines and indentation while preserving single-line compatibility.

This re-gate executed the complete extraction path on real Windows on seat `garen-pc`. The fix was tested against live file content, verified through `packaging/windows/build.ps1`, validated with `tools/check-update-pin.py`, tested against built CLI binaries, and validated across all standard workspace quality gates.

### Finding & Unit Verdict

| Item | Prior Status (`f6b497d`) | Re-Gate Status (`74c7fcb`) | Determination |
|---|:---:|:---:|---|
| **Finding U1-1** (build.ps1 multiline pin regex failure) | **OPEN / BLOCKER** | **CLOSED** | Multiline regex extracts pin and pubkey without throwing; packaging pipeline completes cleanly. |
| **U2 Unit U1** (Publisher Pin Module & Packaging Pipeline) | **FAIL** | **PASS** | Unit U1 flips to **PASS** across all requirements. |

---

## 2. Independent Real-Windows Execution & Gate Evidence

### 1. Windows Native Pin Extraction Verification — PASS
Executed the revised extraction logic in `packaging/windows/build.ps1` on `crates/core/src/update_pin.rs`:
- `PUBLISHER_PIN_SHA256` extracted: `56d4202f4c6c715ea14809e62bddd7b504ce4e78b9412c7ac076e3276ee46538`
- `PUBLISHER_PUBLIC_KEY_HEX` extracted: `4f06bdaf79eeef81ccbd9b03e071fbc75d3afcbfc68ec7f5fd34919b365b8ce2`
- Recovery constants verified under same pattern:
  - `RECOVERY_PIN_SHA256` extracted: `43567989750f298cc6bab0180ba82ff3fdf6d943dc34892a302fd4a688448b3f`
  - `RECOVERY_PUBLIC_KEY_HEX` extracted: `58d8a455fb9ca3edbd9d3d5805f8673567372fffea372e99e34eec1902e4640f`
- No exceptions thrown; exit code 0.

### 2. Packaging Build Execution (`build.ps1`) — PASS
Executed `powershell.exe -ExecutionPolicy Bypass -File .\packaging\windows\build.ps1 -Profile debug -SkipInstaller` in `C:\projects\UDM-u2gate`:
- Completed with exit code 0 in 53.41s.
- Created `dist\udm.exe` (45,941,760 bytes), `dist\udm-cli.exe` (17,342,976 bytes), and `dist\udm-0.1.0-portable.zip` (21,218,569 bytes).
- Successfully passed the previously failing line 41 checkpoint with zero errors.

### 3. Built CLI First-Trust Verification — PASS
Executed `dist\udm-cli.exe update pin`:
```text
publisher pin (SHA-256): 56d4202f4c6c715ea14809e62bddd7b504ce4e78b9412c7ac076e3276ee46538
publisher public key:    4f06bdaf79eeef81ccbd9b03e071fbc75d3afcbfc68ec7f5fd34919b365b8ce2
recovery pin (SHA-256):  43567989750f298cc6bab0180ba82ff3fdf6d943dc34892a302fd4a688448b3f
```
Exit code: 0. Zero network activity.

### 4. Consistency Script (`tools/check-update-pin.py`) — PASS
Executed `python tools/check-update-pin.py` using Python 3:
- Result: **All 28 assertion checks passed cleanly** (exit code 0).
- Confirmed: 32-byte public key arrays, 64 lowercase hex pins, exact SHA-256 relation, no literal pins in `installer.nsi`, define guards enforced, and `build.ps1` extraction wired properly.

### 5. Standard Workspace Gates (Branch Head `74c7fcb`) — PASS

| Gate | Command | Exit Code | Result Details |
|---|---|:---:|---|
| **Format** | `cargo fmt --all -- --check` | `0` | Clean (zero formatting diffs) |
| **Clippy** | `cargo clippy --workspace --all-targets` | `0` | Clean (pre-existing Slint property deprecations only) |
| **Tests** | `cargo test --workspace` | `0` | **250 passed, 0 failed, 1 ignored** (`campaign_actor`) across 19 suites. All 4 `update_pin::tests` passed. |
| **Packaging** | `packaging/windows/build.ps1` | `0` | Finding U1-1 fixed; clean packaging execution. |

---

## 3. Scope & Invariant Audit

- **Diff Scope:** Confined strictly to `packaging/windows/build.ps1` (+12, -6 lines). Single commit `74c7fcb`.
- **Zero Rust Code Changes:** `crates/core`, `crates/cli`, `crates/gui`, and `crates/host` remain byte-identical to `2e3d85b`.
- **Zero Behavioral Regressions:** No schema changes (stays 2), network engine untouched, IPC and GUI untouched.

---

## 4. Deliverables & Actions Taken

1. **Review Artifact:** Registered and written to [`review-artifacts/darius-review-shen-u2-unit-u1-fix-2026-11-10.md`](file:///C:/projects/UDM/review-artifacts/darius-review-shen-u2-unit-u1-fix-2026-11-10.md).
2. **Manifest Tracking:** Added to [`PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md`](file:///C:/projects/UDM/PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md).
3. **Agent Notes:** Updated [`note_for_agents.md`](file:///C:/projects/UDM/note_for_agents.md) with closure of Finding U1-1 and U1 PASS verdict.
4. **Verdict Commit on Local `main`:** Committed on local `main` (no push, no merge).
5. **Gateway Dispatch:** Dispatched one-line verdict report to `garen` via `gw post`.
6. **Branch Disposition:** Branch `shen/u2-implementation` remains **unmerged** pending Cino's merge authority.
