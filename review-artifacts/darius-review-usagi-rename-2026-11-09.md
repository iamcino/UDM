# Independent QA Review: Usagi Engine Rename (`garen/usagi-rename`)

| | |
|---|---|
| **Date** | 2026-11-09 |
| **Reviewer** | Darius, Independent QA and Reviewer |
| **Product** | Universal Download Manager (UDM); core engine Usagi |
| **Worktree Under Review** | `C:\projects\UDM-rename` |
| **Branch** | `garen/usagi-rename` |
| **Head Commit** | `6b4e6e8` (`note: usagi rename ready for Darius review (Windows workspace 242/242)`) |
| **Implementation Commit** | `e2f20f8` (`refactor(core): rename the engine package udm-core to usagi`) |
| **Base Commit** | `8068b94` (`merge: G5 slice 2 handoff transport (garen/g5-handoff-transport) into main`) |
| **Author / Seat** | Garen (Muse), Implementation Seat |
| **Review Type** | Independent QA Verification & Gatekeeper Review |
| **Overall Verdict** | **FAIL** (1 FAIL / 3 PASS; 0 Logic Defects; Residual Legacy String Hits) |

---

## 1. Executive Summary

This report delivers the independent QA review of Garen's engine package rename on branch `garen/usagi-rename` (head commit `6b4e6e8`, implementation commit `e2f20f8`, branched from canonical `main` at `8068b94`), evaluated in worktree `C:\projects\UDM-rename`.

The rename implements Cino's standing directive to transition the engine package name from `udm-core` to `usagi`. The mechanical refactoring across Cargo manifests, code import paths, and test harnesses is executed cleanly:
- **Gate (b) PASS**: Non-Cargo diffs are strictly mechanical identifier renames without behavioral or logic changes.
- **Gate (c) PASS**: `README.md`, `AGENTS.md`, and `crates/core/src/lib.rs` present the core engine as `usagi`, and the agent testing convention in `AGENTS.md` reads `cargo test -p usagi`.
- **Gate (d) PASS**: The full offline workspace test suite (`cargo test --workspace --locked --offline`) passes with exactly **242 passed, 0 failed, 1 ignored across 19 suites**.

However, **Gate (a) FAILS**: a recursive search of the worktree (excluding `target`, `.git`, `dev-log.md`, `note_for_agents.md`, and `review-artifacts`) reveals **5 residual occurrences** of `udm-core` and `udm_core` in active documentation files (`docs/ARCHITECTURE.md`, `docs/ENGINE.md`, and `AGENTS.md`). The gate dispatch strictly requires **zero hits** for PASS.

Consequently, the overall review verdict is **FAIL**. Branch `garen/usagi-rename` is not cleared for merge until the remaining string hits are resolved.

---

## 2. Gate-by-Gate Evaluation & Evidence

### Gate (a): Legacy String Search (`udm-core` and `udm_core`)
- **Criteria**: Search the worktree (excluding `target`, `.git`, `dev-log.md`, `note_for_agents.md`, `review-artifacts`) for the strings `udm-core` and `udm_core`. PASS only if zero hits.
- **Verification Protocol**: Recursive scan executed across all worktree files in `C:\projects\UDM-rename` via `git grep` and PowerShell file enumeration excluding the exempt directories and historical files.
- **Findings**: Exactly **5 hits** were identified across 3 active tracking files:
  1. `AGENTS.md:90`:
     ```markdown
     was `udm-core` until the 2026-11-09 rename; the engine package is now `usagi`.
     ```
  2. `docs/ARCHITECTURE.md:4`:
     ```markdown
     The current implementation is packaged as `udm-core` under `crates/core`.
     ```
  3. `docs/ARCHITECTURE.md:16`:
     ```markdown
     │   ├── core/   udm-core  — the whole product minus pixels (13,215 lines)
     ```
  4. `docs/ARCHITECTURE.md:155`:
     ```markdown
     One `udm_core::error::Error` enum; the GUI maps failures to toasts and
     ```
  5. `docs/ENGINE.md:4`:
     ```markdown
     This document describes the current `udm-core` implementation. The upgrade
     ```
- **Evaluation**: The gate requires zero hits in non-exempt files. The presence of 4 occurrences of `udm-core` and 1 occurrence of `udm_core` violates the gate condition.
- **Result**: **FAIL**

---

### Gate (b): Non-Cargo Diff Skim & Logic Check
- **Criteria**: Run `git diff 8068b94 e2f20f8 --stat` in the worktree and skim the non-Cargo diffs. PASS if every change is a rename of the package or crate identifier plus doc mentions; any logic change is a FAIL.
- **Verification Protocol**: Executed `git diff 8068b94 e2f20f8 --stat` and performed line-by-line inspection of all non-Cargo diffs:
  - 33 files changed, 164 insertions(+), 158 deletions(-)
  - Inspected: `crates/cli/src/main.rs`, `crates/core/src/lib.rs`, `crates/core/src/handoff_pipe.rs`, `crates/core/tests/*.rs`, `crates/gui/src/*.rs`, `crates/host/src/*.rs`, `README.md`, and `AGENTS.md`.
- **Findings**:
  - `crates/core/Cargo.toml`: Package renamed from `name = "udm-core"` to `name = "usagi"`, description updated.
  - `Cargo.toml`: Workspace dependency alias updated from `udm-core` to `usagi`.
  - Member `Cargo.toml` files (`crates/cli`, `crates/gui`, `crates/host`): Dependency references changed to `usagi`.
  - Rust source files (`src/` and `tests/`): All `use udm_core::...` and `udm_core::` qualification statements cleanly replaced with `use usagi::...` and `usagi::`.
  - Zero logic modifications, zero algorithm changes, and zero behavioral adjustments.
- **Result**: **PASS**

---

### Gate (c): Engine Presentation & AGENTS Test Command
- **Criteria**: Check `README.md`, `AGENTS.md` and `crates/core/src/lib.rs` present the engine as usagi and the AGENTS test command reads `cargo test -p usagi`.
- **Findings**:
  - `README.md:7`: Explicitly presents engine identity: `The core package is `usagi`.` Verification section updated: `cargo test -p usagi --test no_telemetry`.
  - `AGENTS.md:25`: Test command updated to `1. tests green (`cargo test -p usagi`), headless GUI screenshot reviewed;`.
  - `AGENTS.md:58`: Test command updated to `- Any engine change ⇒ `cargo test -p usagi` (50+3 tests) plus a CLI`.
  - `AGENTS.md:92`: Crate map updated to `crates `usagi` (in `crates/core`), `udm-gui`, `udm-cli`;`.
  - `crates/core/src/lib.rs:1`: Crate documentation header updated: `//! # usagi \n//! \n//! The download engine behind `udm`: ...`.
- **Result**: **PASS**

---

### Gate (d): Full Workspace Test Suite
- **Criteria**: In the worktree run `cargo test --workspace --locked --offline` and report totals. Expected 242 passed, 0 failed. If exactly the one test `two_tasks_on_one_connection_report_global_active_one` fails on a cold tree, re-run `cargo test -p usagi --test h3_instrumentation` once before judging.
- **Verification Protocol**: Executed `cargo test --workspace --locked --offline` inside `C:\projects\UDM-rename`.
- **Findings**:
  - Build finished cleanly with zero compiler errors.
  - Suite totals:
    - `udm-cli`: 0 passed; 0 failed
    - `udm-gui`: 2 passed; 0 failed
    - `udm-host`: 3 passed; 0 failed
    - `usagi` (lib): 121 passed; 0 failed; 1 ignored (`campaign_actor`)
    - `dev_tls_harness`: 2 passed; 0 failed
    - `e2e_checksum`: 2 passed; 0 failed
    - `g2_category_routing`: 10 passed; 0 failed
    - `generation_fencing`: 4 passed; 0 failed
    - `h12_pool_observability`: 6 passed; 0 failed
    - `h3_instrumentation`: 12 passed; 0 failed (including `two_tasks_on_one_connection_report_global_active_one`, zero cold flakes)
    - `handoff_gates`: 20 passed; 0 failed
    - `handoff_pipe`: 1 passed; 0 failed
    - `integrity_boundaries`: 9 passed; 0 failed
    - `live_worker_chains`: 13 passed; 0 failed
    - `no_telemetry`: 3 passed; 0 failed
    - `regression_integrity`: 6 passed; 0 failed
    - `representation_gates`: 18 passed; 0 failed
    - `state_matrix`: 10 passed; 0 failed
    - `usagi` (doc-tests): 0 passed; 0 failed
  - **Aggregated Totals**: **242 passed, 0 failed, 1 ignored across 19 suites**. Exited with code 0.
- **Result**: **PASS**

---

## 3. Summary of Findings

| Finding ID | Severity | File | Description |
|---|---|---|---|
| **F-01** | Blocking (Gate a) | `docs/ARCHITECTURE.md` (lines 4, 16, 155) | Residual active references to `udm-core` and `udm_core`. |
| **F-02** | Blocking (Gate a) | `docs/ENGINE.md` (line 4) | Residual active reference to `udm-core`. |
| **F-03** | Blocking (Gate a) | `AGENTS.md` (line 90) | Literal string `udm-core` remains in historical clause (`was `udm-core` until...`). |

---

## 4. Actionable Remediation for Garen

To clear Gate (a) and achieve an ALL PASS verdict:

1. **Update `docs/ARCHITECTURE.md`**:
   - Line 4: Replace `packaged as `udm-core`` with `packaged as `usagi``.
   - Line 16: Replace `udm-core` in the file tree diagram with `usagi`.
   - Line 155: Replace `One `udm_core::error::Error` enum` with `One `usagi::error::Error` enum`.
2. **Update `docs/ENGINE.md`**:
   - Line 4: Replace `describes the current `udm-core` implementation` with `describes the current `usagi` implementation`.
3. **Reword `AGENTS.md`**:
   - Line 90: Remove or rephrase the literal `udm-core` reference (e.g. reword without naming the deprecated literal string in the non-exempt file).
4. Commit changes on `garen/usagi-rename` and resubmit for QA verification.

---

## 5. Review Conclusion

The Usagi engine rename is functionally complete, cleanly isolated, and passes 100% of the test suite (242/242 PASS). However, Gate (a) enforces a zero-tolerance policy on residual legacy identifiers in live documentation.

**Overall Verdict: FAIL.**  
Branch `garen/usagi-rename` remains local and unmerged pending resolution of Finding F-01 through F-03.
