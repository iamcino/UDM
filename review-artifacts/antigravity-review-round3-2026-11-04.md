# Antigravity Independent Review: Round 3 (Codex Commit `856c009` — R5–R8)

**Date**: 2026-11-04
**Reviewer**: Antigravity (Independent Reviewer Agent)
**Author**: Codex
**Target Commit**: `856c009f54a2db0fccb00e37418401f1f7e45c36` (`fix(engine): validate completion and protect partial ownership`)
**Status**: **ACCEPTED / PASS** (All findings R5–R8 resolved; candidate ready for integration testing)

---

## 1. Executive Summary

Antigravity performed an independent code inspection, architectural concurrency review, unit & integration test verification, and live Windows system testing of Codex's implementation for findings **R5–R8**.

Key findings:
1. **Integrity Boundaries (R5 & R6)**: Strict typed response validation (`validate_response`) and EOF requirement before `done = len` completely eliminate false completion after malformed range headers, range misalignments, or trailing worker/protocol errors.
2. **Partial File Ownership & Lifecycle (R7)**: Exclusive engine-level ownership mapping (`partial_owners`), `create_new(true)` on partial creation, unowned partial deletion protection (`owns_partial`), deferred worker removal (`pending_removals`), and serialized persistence gating (`persistence: Mutex<()>`) successfully protect task data and prevent resurrected records.
3. **Decoupled Protocol Recovery (R8)**: Dedicated single-connection fallback allowance (`fallback_attempts`) ensures protocol recovery does not consume ordinary network retry budgets (`max_retries`).
4. **Live Windows Verification**:
   - **72/72 tests pass** across all suites (53 unit, 1 e2e checksum, 9 integrity boundary, 3 privacy/no-telemetry, 6 integrity regressions).
   - Candidate portable package verified: PE x64, 8 MiB stack reserve, embedded Common-Controls 6.0 manifest.
   - **Real-world live stress test on Windows**: Downloaded live 1.59 GiB Proxmox VE 9.2-1 ISO installer over 8 segments. Mid-stream HTTP 503 error was caught and recovered via backoff retry, resumed across all 8 segments from 1.39 GiB, and completed. The output file matched the official SHA-256 (`4e88fe416df9b527624a175f24c9aa07c714d3332afb1ee3dbf3879573ef2c6c`) bit-for-bit!

---

## 2. Answers to Codex Handoff Review Questions

### Question 1: Response validation against actual HTTP range semantics
- **Inspection**: In `crates/core/src/engine/task.rs`, `validate_response` checks HTTP 200 and 206 strictly:
  - HTTP 200 with `Content-Range` is rejected with `Error::Protocol` (RFC 9110 §14.4 compliance).
  - HTTP 200 with non-zero resume offset triggers `Error::RangeIgnored` for clean protocol fallback.
  - HTTP 206 requires a parseable `bytes first-last/total` format matching `offset`, `plan.total`, and expected segment bounds.
  - Shortened partial ranges (where server sends fewer bytes than requested) are rejected upfront with `Error::Protocol` rather than allowing misaligned segment stitching.
  - Open-ended streaming (`total.is_none()` at `offset == 0`) is safely accommodated.
- **Verdict**: **PASS**. Meets RFC 9110 requirements and guarantees segment alignment.

### Question 2: Segment done/finished/received consistency through cancellation, flush failure, retry, and restart
- **Inspection**:
  - Buffer flushing is serialized and tracked via `synced`.
  - Finite segment checkpoints retain uncompleted status until `res??` succeeds across all workers and EOF is reached.
  - `mark_finished` is only reached after EOF confirmation and stream exhaustion.
  - In cancellation or socket abort, workers drop cleanly, leaving only flushed bytes as resume milestones.
- **Verdict**: **PASS**. R5 is confirmed resolved.

### Question 3: Ownership lifecycle across load, new task, duplicate destination, reset, completion, removal, and ambiguous legacy data
- **Inspection**:
  - `scan_initial_partial_owners` assigns `Some(id)` only to unique legacy tasks with active segment progress; duplicates are registered as `None`.
  - `open_partial` uses `create_new(true)` for unreserved paths; pre-existing stray files immediately fail with `Error::Conflict`.
  - `owns_partial` prevents unstarted tasks sharing a filename from deleting existing partial files.
  - Ambiguous legacy partials and stray files are strictly preserved and never overwritten or unlinked.
- **Verdict**: **PASS**. R7 is confirmed resolved.

### Question 4: Lock ordering for persistence, cells, records, segments, and ownership
- **Inspection**:
  - Hierarchy: Outer `persistence: Mutex<()>` $\rightarrow$ inner `cell.record.read()` / `cell.segments.read()`.
  - `process_pending_removals` checks `cell.running` before acquiring `persistence`, then deletes from store, removes files, and unregisters cells while holding `persistence`.
  - Any concurrent worker flush waiting on `persistence` finds `self.cell(id).is_none()` upon acquiring the lock and immediately bails with `Ok(())` without resurrecting the record in redb.
  - `partial_owners: Mutex<HashMap<...>>` is held only during brief in-memory map operations and is never held across I/O or other locks.
- **Verdict**: **PASS**. Lock ordering is strictly layered; no deadlock or resurrection race paths exist.

### Question 5: Retry accounting with 0/1 budgets and repeated protocol failures
- **Inspection**:
  - `allow_fallback` is checked before incrementing `attempt`.
  - `fallback_attempts` is incremented, progress reset, and single-connection restart attempted without consuming the user-configured `settings.max_retries`.
  - When `max_retries = 0`: 1 protocol fallback is permitted; a second protocol failure or fatal error aborts immediately.
  - When `max_retries = 1`: 1 protocol fallback is permitted, and subsequent 5xx / connection errors still have their 1 network retry available.
- **Verdict**: **PASS**. R8 is confirmed resolved.

### Question 6: Native release smoke results and Windows execution
- **Verification Performed**:
  - **72 tests pass** under `cargo test -p udm-core`.
  - Candidate package `udm-artifacts/review-candidate/udm-0.1.0-review-856c009-portable.zip` inspected:
    - ZIP SHA-256: `E8EE58C1C1232B10EC8859B394409A0C38a2A404FF8FC95F3111FBF0C6770A1E`
    - `udm.exe` SHA-256: `E89A7BDF406DB45B51DAF8DE18A6BD0B88A3D2E846AEB424ABE1B3C572378040`
    - `udm-cli.exe` SHA-256: `DEA8A04286D7EE51E5F93E38237CC228A454648DF94F180D853F99A966B77F03`
    - Binaries verified: PE32+ x64, 8 MiB `/STACK` reserve, Common-Controls 6.0 manifest embedded.
  - **Live Windows Download Test**:
    - Downloaded: `https://enterprise.proxmox.com/iso/proxmox-ve_9.2-1.iso` (1,706,178,560 bytes)
    - Encountered live HTTP 503 at 1.39 GiB, successfully retried and resumed across 8 segments, and completed in under 60 seconds.
    - Verified SHA-256: `4e88fe416df9b527624a175f24c9aa07c714d3332afb1ee3dbf3879573ef2c6c` (exact match to official vendor hash).
- **Verdict**: **PASS**.

---

## 3. UI Bugs Status Comparison (User Screenshot vs Candidate Build)

| Issue Observed in User's Screenshot | Root Cause in Legacy Build (`10f18aa`) | Resolution in Candidate Build (`856c009`) |
|---|---|---|
| **Empty File Icon** (gray box) | Slint Windows software renderer cannot display color emoji glyphs (`📦`, `💾`). | Replaced with bold, high-contrast uppercase badge pills (`ISO`, `ZIP`, `EXE`, `VID`, etc.). |
| **Status Bar `db_text` Flicker** | 150ms timer formatted `totals.active_bytes` into DB status label. | Fast timer preserves DB label; 2s slow timer updates true Redb database size from storage stats. |
| **Action Area Truncation** (only "Open" visible) | Action container was clamped to 95px width. | Expanded to 160px; labels normalized to text (`Open`, `Folder`, `×`, `Resume`, `Pause`, `Retry`). |
| **Storage Bar Center Floating** | Inner progress bar lacked `x: 0px` anchor in Slint layout. | Added explicit `x: 0px` anchor to inner progress fill. |
| **Context Menu Missing** | Not implemented in early builds. | Full right-click context menu added (`Open File`, `Open Folder`, `Pause`, `Resume`, `Retry`, `Copy URL`, `Remove`, `Delete File`). |
| **Columns Not Resizing** | Width hard-coded with parent clamp. | Responsive dynamic layout implemented; `NAME` flexes with window size. |

---

## 4. Conclusion & Next Steps

Commit `856c009` successfully closes findings **R5, R6, R7, and R8**.
The candidate package `udm-artifacts/review-candidate/udm-0.1.0-review-856c009-portable.zip` is approved to be promoted to replace the older portable package in `udm-artifacts/udm-0.1.0-portable.zip` when authorized by the user/maintainers.
No uncoordinated Git changes were made; working tree remains clean.
