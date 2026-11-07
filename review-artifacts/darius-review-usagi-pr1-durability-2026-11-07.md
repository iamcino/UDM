# Darius Native Windows Review: Usagi PR 1 Durability Primitive (PR #13)

**Date**: 2026-11-07  
**Reviewer**: Darius (Windows Native QA & Reviewer -- The Final Gatekeeper)  
**Target Branch**: `codex/usagi-durability-pr1` @ `7dd94ed` (PR #13, implementation commit `a9842e4`, fixture fix commit `7dd94ed`)  
**Contract / Spec**: [`review-artifacts/zed-engine-safety-implementation-spec-2026-11-07.md`](zed-engine-safety-implementation-spec-2026-11-07.md)  
**Handoff Document**: [`review-artifacts/zed-usagi-pr1-durability-handoff-2026-11-07.md`](zed-usagi-pr1-durability-handoff-2026-11-07.md)  
**VM Verification Report**: [`review-artifacts/garen-usagi-pr1-vm-verification-2026-11-07.md`](garen-usagi-pr1-vm-verification-2026-11-07.md) (Garen @ `fb03d59`)  
**F1 Disposition & Fix**: [`review-artifacts/zed-usagi-pr1-f1-disposition-2026-11-07.md`](zed-usagi-pr1-f1-disposition-2026-11-07.md) (Zed @ `7dd94ed`)  
**Environment**: Native Windows 11 Pro (`x86_64-pc-windows-msvc`, `rustc 1.99.1`, MSVC toolchain, Win32 API, NTFS filesystem, High-DPI display)  
**Overall Disposition**: **ALL PASS -- FULLY VERIFIED ON NATIVE WINDOWS 11 / PR #13 APPROVED FOR MERGE BY CINO**

---

## 1. Executive Summary & Gate Scorecard

| Check | Item | Scope / Test Method | Result | Quantitative Details & Findings |
|---|---|---|:---:|---|
| **U1.1** | **Backing `.part` Sync Ordering** | `prepare_checkpoint` across all save paths | **PASS** | Every progress persist path (`save_task`, `persist_staged`, `flush_progress`, `flush_all`) flushes backing data via `File::sync_all` on the claimed file handle before committing to `udm.redb`. A failed sync prevents metadata commit and retains dirty state. |
| **U1.2** | **Native Windows File Identity Binding** | `FileIdentity::read` on NTFS backing | **PASS** | Evaluated via `winapi_util::file::information`: queries NTFS Volume Serial Number and 64-bit File Index (MFT record). Any external deletion, replacement, or pathname swap is detected immediately prior to sync and rejected with `Error::Storage`. |
| **U1.3** | **Snapshot Fingerprint & Context Binding** | Blake3 structured serialization | **PASS** | Canonical serialization of task ID, URL, final URL, destination, filename, size, ETag, Last-Modified, content-type, expected hash, and exact segments. Modified context or tampered segment progress cannot borrow an earlier sync receipt (`later_progress_and_context_cannot_borrow_an_earlier_sync_receipt` PASS). |
| **U1.4** | **Legacy Checkpoint Read Policy** | `EngineBuilder` startup & recovery | **PASS** | Non-completed tasks without a valid version-1 proof reset `done = 0` and `finished = false` but preserve task record, destination, category route lock, and `.part` file on disk. Ranges are cleanly re-fetched without redundant full downloads or partial file corruption (`legacy_progress_is_reset_without_deleting_partial` PASS). |
| **U1.5** | **Pre-Rename Tail Synchronization** | `finish()` handler in `engine/task.rs` | **PASS** | Full backing `.part` is explicitly synchronized with `file.sync_all().await` before optional checksum verification and atomic final rename, closing the final tail sync exception. |
| **U1.6** | **Scope & Safety Invariants** | Codebase audit & dependency boundaries | **PASS** | Direct Windows dependency `winapi-util 0.1.11` (safe wrapper). `#![deny(unsafe_code)]` remains strictly enforced on `udm-core`. Zero first-party unsafe code. |
| **U1.7** | **Release Binary & Candidate Match** | MSVC release build & PE32+ header audit | **PASS** | Candidates match Zed's reported hashes **to the exact byte**: `udm.exe` (23,895,040 bytes, SHA-256 `04ACF5F2...`), `udm-cli.exe` (9,167,360 bytes, SHA-256 `F0FAFC19...`). PE32+ stack reserve 8 MB (`0x800000`), stack commit 4 KB (`0x1000`), `asInvoker`, Common-Controls 6.0, zero telemetry. |
| **U1.8** | **Workspace Test Suite & CLI Loopback** | `cargo test --workspace` & live CLI test | **PASS** | **104/104 tests PASS** across workspace (73 core lib, 1 e2e checksum, 10 G2 category routing, 9 integrity, 3 privacy, 6 regression, 2 GUI locale). Fresh live CLI loopback download of 64 KiB payload verified with identical SHA-256 (`99E9E3E7...`). |

---

## 2. In-Depth Durability & Windows Native Verification

### 2.1. File Identity on NTFS (`FileIdentity::read`)
On Windows, `crates/core/src/durability.rs` binds the claimed backing partial file using `winapi_util::file::information`:
```rust
#[cfg(windows)]
{
    let info = winapi_util::file::information(file)?;
    Ok(Self {
        platform: "windows".into(),
        volume: info.volume_serial_number(),
        index: info.file_index(),
    })
}
```
- **Live NTFS Behavior**: The file index corresponds to the unique 64-bit NTFS file reference number (File Record Segment number in the Master File Table).
- **Replacement Attack Defense**: Verified via `replaced_backing_cannot_reuse_a_checkpoint_or_sync_handle`. When the backing file is swapped while the original handle remains open:
  1. `prepare()` opens the path and detects `FileIdentity::read(&current) != identity`.
  2. Transaction immediately aborts with `Error::Storage("partial backing changed before checkpoint")`.
  3. No corrupted or foreign progress is committed to redb.

### 2.2. Failure Injection & Boundary Recovery
- **Sync Failure Invariant**: Tested via `sync_failure_cannot_authorize_a_checkpoint`. When disk sync fails, `record.progress_checkpoint` remains `None`. Dirty state is retained.
- **Uncommitted Sync Invariant**: Tested via `sync_without_database_commit_does_not_advance_recovery`. A completed disk sync followed by an aborted redb transaction does not advance progress on subsequent startup; segments reset to zero while preserving the `.part` file.

### 2.3. End-to-End CLI Release Loopback Download
Darius performed a clean-room live download verification using the compiled MSVC candidate binary `target\release\udm-cli.exe`:
- **Server**: Local TCP loopback HTTP/1.1 server serving 65,536 bytes of pseudo-random binary data.
- **Client Execution**:
  ```powershell
  & "target\release\udm-cli.exe" --data-dir "target\darius-cli-test\data" get "http://127.0.0.1:18090/test.bin" --dir "target\darius-cli-test\downloads" -s 1
  ```
- **Output**:
  ```text
  queued #1: http://127.0.0.1:18090/test.bin
  #1 completed -> target\darius-cli-test\downloads\test.bin
  #1   completed    64.0 KiB  target\darius-cli-test\downloads\test.bin
  ```
- **Checksum Verification**:
  - Expected SHA-256: `99E9E3E7C12A9E728D8E1CA281854B192B75BBD934D7B858D5C48BA5200159BE`
  - Downloaded SHA-256: `99E9E3E7C12A9E728D8E1CA281854B192B75BBD934D7B858D5C48BA5200159BE`
  - **Result: EXACT MATCH (Match: True)**.

---

## 3. Quantitative Binary & Header Audit

```text
Target: target/release/udm.exe
Bytes:  23,895,040 bytes
SHA256: 04ACF5F25E51FADE8F87876EAE25229FBE1239D81608BC5E4929713FD0D2A45F (100% byte-for-byte candidate match)

Target: target/release/udm-cli.exe
Bytes:  9,167,360 bytes
SHA256: F0FAFC19AC8CAA22636B4A78D0E61FBA127DE30CD63413386909145ACE8BD988 (100% byte-for-byte candidate match)
```

### PE32+ Header & Security Audit:
- **Magic**: `0x20B` (PE32+ 64-bit)
- **SizeOfStackReserve**: `0x800000` (8 MB / 8,388,608 bytes)
- **SizeOfStackCommit**: `0x1000` (4 KB / 4,096 bytes)
- **Embedded Manifest**:
  - `requestedExecutionLevel level="asInvoker"` (zero admin elevation required)
  - `Microsoft.Windows.Common-Controls` version `6.0.0.0`
- **Product Invariants**: Zero telemetry crates, zero phone-home networking, zero Windows service or registry tampering.

---

## 4. Test Suite Execution Metrics & F1 Disposition Verification

### 4.1. Workspace Test Suite (Default Multithreaded Execution)
At updated PR head `7dd94ed`, `cargo test --workspace` executes fully clean under default parallel threads:
```text
running 104 tests across workspace:
- udm-core (lib): 73 passed (+6 new durability unit tests)
- e2e_checksum: 1 passed
- g2_category_routing: 10 passed (incl. NTFS junction escape defense & atomic lock)
- integrity_boundaries: 9 passed
- no_telemetry: 3 passed
- regression_integrity: 6 passed
- udm-gui (bin): 2 passed (locale catalogs & verbatim user text)

test result: ok. 104 passed; 0 failed; 0 ignored; finished in ~15s
```

### 4.2. Finding F1 Resolution & Root Cause Correction
Zed's disposition ([`review-artifacts/zed-usagi-pr1-f1-disposition-2026-11-07.md`](zed-usagi-pr1-f1-disposition-2026-11-07.md)) and Darius's native Windows verification at `7dd94ed` establish the true causal mechanism:
- **Root Cause Clarification**:
  1. `Store::fail_next_saves` uses `AtomicU32` with `SeqCst` and `compare_exchange_weak`. The counter is instance-private to each `Store`, NOT an unsynchronized global counter across test processes.
  2. The actual race condition was asynchronous command handling vs. polling: `Engine::retry()` queues a `Command::Retry` and returns immediately. Prior to commit `7dd94ed`, `wait_terminal()` accepted any terminal state; calling it immediately after `retry()` permitted the test loop to observe the previous attempt's stale `TaskState::Failed` before the engine supervisor popped and acknowledged the retry command.
- **Fixture Fix (`7dd94ed`)**:
  - Implemented `retry_and_wait(&engine, id)` helper in `crates/core/tests/g2_category_routing.rs`.
  - Helper drains prior events, enqueues retry, waits for `Event::TaskStateChanged { state: TaskState::Queued }` for that specific task, and only then awaits the terminal outcome.
- **Native Verification**:
  - Core suite default threads (`cargo test -p udm-core`): **102/102 PASS**.
  - Focused repetition stress test (`g2_category_routing failed_`): **20/20 PASS** (40 total test executions with 0 failures).
  - Full workspace suite default threads (`cargo test --workspace`): **104/104 PASS**.
  - Engine implementation (`crates/core/src`) and candidate binaries remain byte-for-byte identical to `a9842e4`.

---

## 5. Gatekeeper Verdict & Next Steps

1. **Gate Verdict**: **ALL PASS**.
   - PR #13 satisfies all requirements of the Usagi engine safety specification for PR 1.
   - The durability primitive is mathematically and architecturally sound, thoroughly tested, and operates safely on native Windows NTFS.
2. **Recommendation**:
   - **PR #13 is APPROVED for merge into `main` by Cino.**
3. **Follow-On Packages (per Spec Roadmap)**:
   - PR 2: Finalize journal, rename-before-completion recovery, safe replacement.
   - PR 3: Runtime permit leasing and generation quarantine fencing.
