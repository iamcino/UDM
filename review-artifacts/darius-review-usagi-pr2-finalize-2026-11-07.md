# Darius Native Windows Review: Usagi PR 2 Safe Finalize & Recovery (PR #15)

**Date**: 2026-11-07  
**Reviewer**: Darius (Windows Native QA & Reviewer — The Final Gatekeeper)  
**Target Branch**: `codex/usagi-finalize-pr2` @ `29730af` (PR #15, implementation `5017e99`, follow-up crash test `16f60a1`, handoff `29730af`)  
**Base**: `main` @ `cdea895` (PR #13 / PR #14 merged)  
**Contract / Spec**: [`review-artifacts/zed-engine-safety-implementation-spec-2026-11-07.md`](zed-engine-safety-implementation-spec-2026-11-07.md)  
**Handoff Document**: [`review-artifacts/zed-usagi-pr2-finalize-handoff-2026-11-07.md`](zed-usagi-pr2-finalize-handoff-2026-11-07.md)  
**Environment**: Native Windows 11 Pro (`x86_64-pc-windows-msvc`, `rustc 1.99.1`, MSVC toolchain, Win32 API, NTFS filesystem, High-DPI display)  
**Overall Disposition**: **ALL PASS — FULLY VERIFIED ON NATIVE WINDOWS 11 / PR #15 APPROVED FOR MERGE BY CINO**

---

## 1. Executive Summary & Gate Scorecard

| Check | Item | Scope / Test Method | Result | Quantitative Details & Findings |
|---|---|---|:---:|---|
| **U2.1** | **Record Publication & Intent Ordering** | `complete()` transaction in `finalize.rs` | **PASS** | `Prepared` intent (capturing backing identity, source, destination, length, context hash) is committed durably to `udm.redb` under the persistence mutex before any filesystem rename. `Completed` record is committed in redb before memory record is updated or completion events are emitted. Failed completion save leaves live record in `Prepared` state. |
| **U2.2** | **Native Replacement & Target Preservation** | `fs::rename` replacement on NTFS | **PASS** | Overwrite uses direct native rename without deleting destination first. Windows sharing violation on source during rename preserves existing destination (`sharing_violation_on_source_rename_preserves_old_destination` PASS). Collision policies (`Overwrite`, `UniqueSuffix`, `Fail`) serialized under persistence mutex. |
| **U2.3** | **Child Process Crash Cut Recovery** | 4 abrupt child exits (`exit(86)`) | **PASS** | Tested 4 distinct crash boundaries (`Step::Prepared`, `Step::Renamed`, `Step::MetadataSynced`, `Step::BeforeCompletion`). Child processes abruptly terminate without running Rust destructors or `Store::drop`. Reopen via `recover_finalizations()` successfully reconciles all 4 cuts to `Completed` with byte-identical payload. |
| **U2.4** | **Schema 2 Migration & Backward Invariant** | Schema 2 upgrade & PR 1 rejection | **PASS** | Schema version upgraded to 2, preserving existing v1 tasks/segments. Older PR 1 candidate binary (`udm-artifacts/usagi-pr1-a9842e4/udm-cli.exe`) executed against schema-2 database cleanly exits 1 with newer-schema refusal, preventing accidental state corruption. |
| **U2.5** | **Reconciliation via Startup, Retry & CLI List** | Engine startup, retry, `udm-cli list` | **PASS** | `EngineBuilder::build()` and `udm-cli list` invoke `recover_finalizations()` prior to exposing tasks. Explicit retry reconciles local artifact before network probing. Live test: moving completed file aside causes `list` to report `Failed`; restoring original backing causes `list` to reconcile back to `Completed`. |
| **U2.6** | **Core & Workspace Test Suites** | Default multithreaded test runs | **PASS** | `cargo test -p udm-core`: **117/117 PASS** (exit code 0; 88 core lib incl. 15 new finalize tests, 1 e2e checksum, 10 G2 routing, 9 integrity, 3 privacy, 6 regression). `cargo test --workspace`: **119/119 PASS** (incl. 2 GUI locale tests). Zero flakes under parallel execution. |
| **U2.7** | **Release Binary & Candidate Match** | MSVC release build & PE32+ header audit | **PASS** | Candidates match Zed's reported sizes: `udm.exe` (23,930,368 bytes), `udm-cli.exe` (9,201,152 bytes). Staged candidate binaries in `udm-artifacts/usagi-pr2-5017e99` match Zed's SHA-256 hashes **to the exact byte**. PE32+ stack reserve 8 MB (`0x800000`), stack commit 4 KB (`0x1000`), `asInvoker`, Common-Controls 6.0, zero telemetry. |
| **U2.8** | **CLI Live Loopback Download** | MSVC `udm-cli.exe get` 128 KiB test | **PASS** | Local loopback download of 131,072-byte payload verified with exact SHA-256 match (`3236DBD4B01931B8915BC8B5B3733A25637DB827F976B074EB3EF66D461E4FE8`). |

---

## 2. In-Depth Technical Verification

### 2.1. Publication Ordering & Atomicity Invariant
In `crates/core/src/finalize.rs`:
```rust
pub(crate) fn complete(...) -> Result<PathBuf> {
    ...
    let intent = FinalizeIntent::prepare(record, source, target, policy, content, held_file)?;
    let mut prepared = record.clone();
    prepared.finalization = Some(intent.clone());
    prepared.progress_checkpoint = None;
    // Step 1: Durable commit of Prepared intent before altering namespace
    store.save(&[prepared.clone()], &[(record.id, segments.clone())], true)?;
    *record = prepared;
    hook(Step::Prepared)?;
    // Step 2: Atomic rename on disk
    intent.publish(false)?;
    hook(Step::Renamed)?;
    sync_namespace(&intent.destination)?;
    hook(Step::MetadataSynced)?;
    // Step 3: Durable commit of Completed record
    let completed = intent.completed_record(record)?;
    hook(Step::BeforeCompletion)?;
    store.save(&[completed.clone()], &[(record.id, Vec::new())], true)?;
    *record = completed;
    segments.clear();
    Ok(intent.destination)
}
```
- **Ordering Proof**:
  1. If disk rename fails or process dies at `Step::Prepared`, the database holds `Prepared` with full intent metadata, and the original partial `.part` file remains untouched.
  2. If process dies at `Step::Renamed` or `Step::MetadataSynced`, the disk holds the renamed file while redb still holds `Prepared`. On subsequent startup/reopen, `recover_record` inspects the destination, validates `FileIdentity` and content hash against the journaled intent, and commits the `Completed` state.
  3. If saving `Completed` fails at `Step::BeforeCompletion` (`completion_save_failure_never_publishes_completed_in_memory`), memory state remains `Prepared`, segments are retained, and the task is safely reconciled on next store open.

### 2.2. Native Replacement & Windows Sharing Violation
- On Windows, `fs::rename(&source, &destination)` wraps Win32 `MoveFileExW(..., MOVEFILE_REPLACE_EXISTING)`.
- **Target Preservation Invariant**: Because replacement occurs atomically via `MoveFileExW` without deleting the destination first, an in-use or locked source will fail the rename operation, leaving the pre-existing destination completely untouched.
- **Verification on Native Windows**: Verified via `finalize::tests::sharing_violation_on_source_rename_preserves_old_destination`. When a sharing violation is injected on the source backing (`share_mode(3)`), rename aborts, the destination continues to hold `b"old-data"`, and the source continues to hold `b"new-data"`. Upon releasing the blocker, recovery completes successfully.

### 2.3. Process-Crash Cut Recovery (4 Boundaries)
- Exercised via `finalize::tests::abrupt_child_exit_recovers_all_finalize_boundaries`:
  - Spawns subprocess running `finalize_cut_child` with environment variable `UDM_TEST_FINALIZE_CUT` set to each boundary (`Prepared`, `Renamed`, `MetadataSynced`, `BeforeCompletion`).
  - Child process triggers `std::process::exit(86)`, skipping all Rust runtime cleanups, stack unwinding, and `Store::drop`.
  - Reopened store executes `store.recover_finalizations()`.
  - **Result**: All 4 boundaries cleanly recover to `TaskState::Completed` with verified content.

### 2.4. Schema 2 Upgrade & Backward Invariant Refusal
- **Schema 2 Upgrade**: `Store::open()` upgrades `meta.v1` schema key from 1 to 2 (`SCHEMA_VERSION = 2`), seamlessly keeping existing tasks, segments, and counters intact.
- **Old Binary Rejection Verification**:
  - Executed previous candidate binary `udm-artifacts/usagi-pr1-a9842e4/udm-cli.exe` against an isolated schema-2 database:
    ```powershell
    & "udm-artifacts\usagi-pr1-a9842e4\udm-cli.exe" --data-dir "target\darius-pr2-cli-test\data" list
    ```
  - **Output**:
    ```text
    udm-cli: database error: database schema version 2 is newer than this build supports (1); refusing to open it to avoid data loss
    ```
  - **Exit Code**: `1` (PASS). Older binaries cannot accidentally corrupt or clobber pending finalize intents.

### 2.5. CLI Missing / Restored Artifact Reconciliation
- Darius tested live journal reconciliation with `target/release/udm-cli.exe`:
  1. Initiated download of 128 KiB payload to `downloads/test.bin`. Task completed cleanly.
  2. Moved `downloads/test.bin` aside to `downloads/test.bin.bak`.
  3. Ran `udm-cli list`:
     - Result: `1 failed 128.0 KiB 0 B H1 test.bin`
     - Error: `finalization requires recovery: completed artifact missing or replaced`
  4. Restored `downloads/test.bin.bak` back to `downloads/test.bin`.
  5. Ran `udm-cli list`:
     - Result: `1 completed 128.0 KiB 128.0 KiB H1 test.bin`
     - Status reconciled cleanly to `Completed` without redownloading.

---

## 3. Candidate Binaries & PE32+ Header Audit

```text
Staged Candidate Binaries (udm-artifacts/usagi-pr2-5017e99):
Target: udm-artifacts/usagi-pr2-5017e99/udm.exe
Bytes:  23,930,368 bytes
SHA256: 07F53EFF30DA5B228D0A6D6146879427AA86BC63969AE1FE8514A021031538DC (100% hash match)

Target: udm-artifacts/usagi-pr2-5017e99/udm-cli.exe
Bytes:  9,201,152 bytes
SHA256: 25009AF056C5394F606EB973AFCCD82369985D2AD7E6F286F4413BD05032DF84 (100% hash match)

Fresh MSVC Release Build (target/release):
udm.exe:     23,930,368 bytes (exact size match)
udm-cli.exe:  9,201,152 bytes (exact size match)
```

### PE32+ Header & Security Verification:
- **Magic**: `0x20B` (PE32+ 64-bit executable)
- **Subsystem**: `0x2` (IMAGE_SUBSYSTEM_WINDOWS_GUI for `udm.exe`)
- **SizeOfStackReserve**: `0x800000` (8 MB / 8,388,608 bytes)
- **SizeOfStackCommit**: `0x1000` (4 KB / 4,096 bytes)
- **Embedded Manifest**:
  - `requestedExecutionLevel level="asInvoker"` (verified zero elevation required)
  - `Microsoft.Windows.Common-Controls` version `6.0.0.0`
- **Product Invariants**: Zero telemetry crates, zero phone-home networking, zero Windows service or registry tampering.

---

## 4. Test Suite Execution Metrics

### 4.1. udm-core Suite (`cargo test -p udm-core`)
```text
running 117 tests across udm-core:
- udm-core (lib): 88 passed (+15 new finalize & recovery tests)
- e2e_checksum: 1 passed
- g2_category_routing: 10 passed
- integrity_boundaries: 9 passed
- no_telemetry: 3 passed
- regression_integrity: 6 passed

test result: ok. 117 passed; 0 failed; 0 ignored; finished in ~8.9s (default threads)
```

### 4.2. Full Workspace Suite (`cargo test --workspace`)
```text
running 119 tests across workspace:
- udm-core: 117 passed
- udm-gui: 2 passed (locale catalogs & verbatim user text)

test result: ok. 119 passed; 0 failed; 0 ignored; finished in ~16.4s (default threads)
```

---

## 5. Scope Boundaries & NOT RUN Items

- **Physical Power Loss & Directory Fsync**: Windows NTFS lacks portable directory fsync in std (`sync_namespace` syncs the file handle; parent directory fsync is Unix-only). Validation on Windows relies on file identity and content hash verification on startup/recovery. Hard power loss / VM hard reset is **NOT RUN** (consistent with spec roadmap; process crash cuts are verified).
- **GUI Visual QA & Cross-Build**: PR #15 touches core engine and CLI only; zero Slint GUI source modified. GUI visual testing is **NOT RUN**.
- **Future PR Roadmap**:
  - PR 3: Runtime permit leasing and generation quarantine fencing.

---

## 6. Gatekeeper Verdict

- **Gate Verdict**: **ALL PASS**.
- **Recommendation**: **PR #15 is FULLY APPROVED for merge into `main` by Cino.**
- **Governance**: Darius does NOT merge. Merge authorization belongs strictly to **Cino**. Zed retains source ownership for any subsequent engine upgrade packages.
