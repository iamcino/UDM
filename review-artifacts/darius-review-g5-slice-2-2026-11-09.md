# Independent QA Review: Garen G5 Slice 2 (Handoff Transport)

**Reviewer:** Darius, UDM Independent QA  
**Date:** 2026-11-09  
**Branch Under Review:** `garen/g5-handoff-transport` (head `5b9e975`, base canonical `main` `db4d08a`, claim `6f15325`)  
**Governing Documents:**
- Freeze: `review-artifacts/zed-ipc-handoff-freeze-2026-11-08.md` (Zed; accepted 2026-11-08)
- Design handoff: `review-artifacts/garen-g5-design-handoff-2026-11-09.md` (including Slice 2 addendum; Garen)
- Slice 1 review: `review-artifacts/darius-review-g5-slice-1-2026-11-09.md` (Darius finding F-01)
- AGENTS.md §7: Narrow disclosed HKCU Native Messaging exception

---

## 1. Executive Summary & Verdict

Independent QA review of Garen's G5 slice 2 (browser-handoff transport: named pipe, pairing handshake, `udm-host` Native Messaging bridge, HKCU registration, and GUI startup wiring) on local branch `garen/g5-handoff-transport` against base canonical `main` `db4d08a`.

All 8 review gates were evaluated directly against the accepted freeze contract, the codebase under test, and live execution on Windows 11 in an isolated scratch worktree (`--locked --offline`). Live registration and unregistration cycles were exercised against the local Windows registry.

**Overall Verdict: ALL PASS (8/8 gates PASS; 0 blocking defects).**  
The branch is verified, secure, sound, and cleared for merge under Cino's standing order.

---

## 2. Gate Verification & Evidence

### Gate (a): Wire Fidelity — PASS
**Criteria:** Run the transport gates (`cargo test -p udm-core --locked --offline --test handoff_pipe` and `--test handoff_gates`). Confirm the pipe test actually executes on Windows (not `cfg`-skipped), all 20 handoff gates pass including `concurrent_duplicate_commits_add_exactly_once`, and the wire shapes match the design: `v`/`op`/`tx` echoed, status strings are the kebab-case forms (`not-found`, `recovery-required`), 1 MiB frame cap enforced, bad version or unknown op answers conflict and mutates nothing.

**Evidence:**
- Pipe test execution (`cargo test -p udm-core --locked --offline --test handoff_pipe`):
  `tests\handoff_pipe.rs`: `test pipe_pairs_dispatches_and_isolates_callers ... ok`. Result: **1 passed; 0 failed; 0 ignored** in 0.06s. Confirmed active on Windows (not skipped).
- Handoff gates execution (`cargo test -p udm-core --locked --offline --test handoff_gates`):
  `tests\handoff_gates.rs`: Result: **20 passed; 0 failed; 0 ignored** in 4.15s. This includes `test concurrent_duplicate_commits_add_exactly_once ... ok`.
- Wire shape audit:
  In `crates/core/src/handoff_pipe.rs:90-152` (`dispatch`):
  Every reply echoes `v: 1`, `op: op`, `tx: tx`, and the serialized status.
- Wire status vocabulary:
  `crates/core/src/handoff.rs:185-195` annotates `HandoffStatus` with `#[serde(rename_all = "kebab-case")]`, emitting `prepared`, `committed`, `aborted`, `expired`, `not-found`, `conflict`, and `recovery-required`. The transport bridge emits `unavailable`.
- Frame length cap:
  `pub const MAX_FRAME_BYTES: usize = 1_048_576;` (1 MiB). Enforced in both `write_frame` and `read_frame` (`crates/core/src/handoff_pipe.rs:52, 73`), returning `io::ErrorKind::InvalidData` on frames exceeding 1 MiB.
- Version and op rejection:
  `dispatch` inspects `req.get("v") != Some(1)` and unknown `op`, returning `conflict("unsupported wire version")` or `conflict("unknown op")` before consulting the coordinator. Verified live in `pipe_pairs_dispatches_and_isolates_callers` where version 2 request returns `conflict`, and subsequent query confirms `not-found` (zero mutation).

**Result: PASS**

---

### Gate (b): Pairing and Endpoint Security (Freeze §6) — PASS
**Criteria:** Read `create_instance` — the pipe DACL SDDL grants only the current user SID and LocalSystem, `PIPE_REJECT_REMOTE_CLIENTS` is set; pairing requires BOTH the per-instance secret and an allow-listed caller, the caller is fixed at pairing, and dispatch never reads a caller from the request payload (grep it). The pipe test must show wrong-secret and stranger-caller refusals.

**Evidence:**
- In `crates/core/src/handoff_pipe.rs:369-408` (`create_instance`):
  - SDDL string: `D:P(A;;GA;;;{sid})(A;;GA;;;SY)`. Explicitly sets protected DACL (`D:P`), allowing Generic All (`GA`) exclusively to the current user's SID (`{sid}`) and LocalSystem (`SY`).
  - Pipe mode: `PIPE_ACCESS_DUPLEX` and `PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS`. Remote access is explicitly blocked at the kernel pipe layer.
- Pairing handshake:
  In `crates/core/src/handoff_pipe.rs:168-190` (`handle_connection`):
  Pairing evaluates `secret_eq(s, pairing_secret)` (constant-time byte comparison) AND `coordinator.caller_allowed(&caller)`. Both must hold.
- Caller pinning and payload audit:
  The `caller` string is extracted solely from the first pairing frame and held in the connection handler. Grep for `caller` across `crates/core/src/handoff_pipe.rs` confirms `dispatch` takes `caller: &str` from the connection context; request payloads never supply or override a caller.
- Refusal verification:
  In `crates/core/tests/handoff_pipe.rs:108-116`:
  `bad.pair("wrong-secret", ALICE)` yields `false`; `stranger.pair(SECRET, "chrome:mallory-ext")` yields `false`. Both paths cleanly tested and passing.

**Result: PASS**

---

### Gate (c): F-01 Closure and Hygiene — PASS
**Criteria:** The six slice 1 types now implement `Debug`; build the core lib and confirm no missing-debug-implementations warnings remain for handoff types; the serialization guarantee (Shen condition) is stated in the handoff module doc and the design addendum.

**Evidence:**
- In commit `1241565` and `crates/core/src/handoff.rs`:
  1. `MemoryStore`: `#[derive(Debug)]`
  2. `FileStore`: `#[derive(Debug)]`
  3. `SystemClock`: `#[derive(Debug)]`
  4. `EngineAdapter`: explicit `impl std::fmt::Debug`
  5. `CoordinatorConfig`: `#[derive(Debug)]`
  6. `Coordinator`: explicit `impl std::fmt::Debug`
- Compiler hygiene check:
  `cargo rustc -p udm-core --locked --offline --lib -- -W missing-debug-implementations` compiled cleanly with exit code 0 and zero warnings.
- Shen condition documentation:
  - `crates/core/src/handoff.rs:27-36`: "Concurrency: every coordinator operation — including materialization and the open-time recovery pass — runs under the coordinator's single lock, and materialization is only ever invoked with that lock held. The marker lookup-then-Add sequence therefore cannot interleave inside the one coordinator a data instance is allowed to have... so at most one engine task is ever created per transaction."
  - `review-artifacts/garen-g5-design-handoff-2026-11-09.md:247-254`: Shen condition recorded in Slice 2 addendum. Verified by test `concurrent_duplicate_commits_add_exactly_once` (2 racing threads, exactly 1 engine Add).

**Result: PASS**

---

### Gate (d): Unsafe Confinement — PASS
**Criteria:** `udm-core` denies unsafe crate-wide. Confirm the ONLY new unsafe in core sits inside `handoff_pipe::windows_impl` behind its scoped allow with the written justification, that raw handles are wrapped in `std::fs::File` immediately, and that the host crate confines unsafe to its registry platform module with keys closed on every path. Flag any unsafe outside those two modules.

**Evidence:**
- `crates/core/Cargo.toml:61` enforces `[lints.rust] unsafe_code = "deny"`.
- In `crates/core/src/handoff_pipe.rs`:
  Scoped allow at line 294: `#[allow(unsafe_code)] mod windows_impl` with written justification at lines 31-35 explaining Win32 named-pipe/SID APIs lack safe std abstractions.
  Raw handles are converted immediately via `unsafe { std::fs::File::from_raw_handle(handle as _) }` at line 444.
- In `crates/host/src/reg.rs`:
  Unsafe is strictly confined to `#[cfg(windows)] mod platform`.
  In `set_host_key` (lines 226-256): `RegCreateKeyExW` opens `hkey`; `RegSetValueExW` writes manifest path; `RegCloseKey(hkey)` is invoked unconditionally before error checks.
  In `delete_host_key` (lines 259-269): `RegDeleteTreeW` cleans the key tree without leaving open handles.
- Comprehensive diff audit (`git diff db4d08a..HEAD -S "unsafe"`): Zero other unsafe blocks exist across the entire changeset.

**Result: PASS**

---

### Gate (e): Host Bridge Contract — PASS
**Criteria:** In bridge mode stdout carries framed replies ONLY (no println or banner anywhere on that path); every failure branch (no sidecar, no pairing key, connect fail, pair refused, request fail) answers status unavailable and never invents a state; the host log records op/outcome only — no URLs, no payloads; caller identity comes from the registration sidecar, and the host re-reads the pairing file per request so a coordinator restart heals.

**Evidence:**
- In `crates/host/src/main.rs:126-141` (`bridge`):
  I/O loop uses `stdin.lock()` and `stdout.lock()`. Stdout receives length-prefixed bytes exclusively via `write_frame`. Zero `println!`, `eprintln!`, or formatting macros touch stdout.
- Failure paths in `crates/host/src/main.rs:78-124` (`handle`):
  - `Paths::discover` fail $\rightarrow$ `unavailable(op, tx)`
  - `read_caller` None $\rightarrow$ `unavailable(op, tx)`
  - `pairing.key` missing/unreadable $\rightarrow$ `unavailable(op, tx)`
  - `pipe_name` error $\rightarrow$ `unavailable(op, tx)`
  - `PipeClient::connect` fail $\rightarrow$ `unavailable(op, tx)`
  - `client.pair` false/err $\rightarrow$ `unavailable(op, tx)`
  - `client.request` fail $\rightarrow$ `unavailable(op, tx)`
  No intermediate or invented states are ever returned.
- Diagnostic logging (`crates/host/src/main.rs:42-56`):
  Writes coarse outcome strings to `<data>/handoff/host.log`. No URLs, no payloads, no headers, and no transaction IDs leak into disk logs.
- Caller identity and healing:
  `read_caller()` retrieves identity from `udm-host.caller` next to the binary.
  `handle` re-reads `<data>/handoff/pairing.key` on each incoming request and creates a fresh pipe connection, guaranteeing that coordinator restarts heal immediately without host relaunch.

**Result: PASS**

---

### Gate (f): Registration (AGENTS.md §7) — PASS
**Criteria:** HKCU only, never HKLM; the Chrome manifest pins exactly one extension via `allowed_origins`, the Firefox manifest via `allowed_extensions`; `--unregister` removes the key, the caller, and the sidecar when it names that browser; nothing in the app or host registers automatically (grep for any automatic invocation). If you exercise a live register/unregister cycle with a throwaway extension id, you MUST unregister afterwards and verify the key is gone.

**Evidence:**
- HKCU confinement:
  `crates/host/src/reg.rs:210, 231, 262` uses `HKEY_CURRENT_USER` exclusively. No HKLM constants or strings exist in the crate.
- Extension pinning:
  In `crates/host/src/reg.rs:56-69` (`manifest_json`):
  Chrome manifests set `allowed_origins: ["chrome-extension://{ext_id}/"]`.
  Firefox manifests set `allowed_extensions: ["{ext_id}"]`.
  Verified by unit tests `chrome_manifest_pins_the_single_extension` and `firefox_manifest_uses_allowed_extensions`.
- Removal on unregister:
  `unregister` calls `platform::delete_host_key(&spec)`, prunes the caller from `callers.json`, and deletes `udm-host.caller` if it begins with the matching browser prefix.
- Zero automatic registration:
  Grep for `--register` and registration calls across `crates/core` and `crates/gui` confirms no automated invocations exist. Host requires explicit CLI args (`--register` / `--unregister`).
- Live registry cycle:
  1. Pre-check: `Test-Path HKCU:\Software\Google\Chrome\NativeMessagingHosts\pw.cino.udm.handoff.chrome` $\rightarrow$ `False`.
  2. Register: `udm-host.exe --register chrome throwaway123` $\rightarrow$ exit 0. Key created in HKCU, manifest written, sidecar created (`chrome:throwaway123`), and caller appended.
  3. Unregister: `udm-host.exe --unregister chrome` $\rightarrow$ exit 0.
  4. Post-check: `Test-Path` on the HKCU key returned `False` (key deleted). Sidecar removed (`False`). Caller removed from `callers.json`.
  5. Local AppData handoff test artifacts were cleaned.

**Result: PASS**

---

### Gate (g): Inert by Default — PASS
**Criteria:** `Settings.handoff_lease_secs` defaults to `None` and existing configs load (config tests); the GUI starts the coordinator ONLY when a positive lease is configured AND the callers list is non-empty; failures only log; no `.slint` file changes in the slice; `SCHEMA_VERSION` is still 2; the production lease value remains undecided — no numeric default anywhere.

**Evidence:**
- Setting default:
  In `crates/core/src/config.rs:170, 202`: `pub handoff_lease_secs: Option<u64>` defaults to `None`. Deserialization tests load legacy JSON without error (`Settings::from_json`).
- Boot gating:
  In `crates/gui/src/handoff_boot.rs:23-35`:
  `lease_secs` must match `Some(secs) if secs > 0`, and `callers` must not be empty. If either condition fails, `handoff_boot::start` returns early with a debug trace.
- Resilience:
  Any I/O or coordinator initialization error in `handoff_boot` emits `tracing::warn!` or `tracing::error!` and returns cleanly. GUI startup continues to `AppWindow::new()` unaffected.
- No Slint changes:
  `git diff db4d08a..HEAD -- "*.slint"` produces zero diff output.
- Schema stability:
  `crates/core/src/store/mod.rs:38` remains `pub const SCHEMA_VERSION: u32 = 2;`.
- Numeric default audit:
  Grep across `crates/` reveals no numeric defaults for `handoff_lease_secs`. The production lease value remains an open Cino decision.

**Result: PASS**

---

### Gate (h): Suites and Scope — PASS
**Criteria:** `cargo test --workspace --locked --offline` exits 0 (state the totals), `no_telemetry` guard passes, commits are in the claimed order (note claim, F-01 hygiene, config, pipe, host, gui wiring, windows-sys fix, ready entry), and the branch diff against base touches only the claimed scope: `note_for_agents.md`, `dev-log.md`, `PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md`, `review-artifacts/garen-g5-design-handoff-2026-11-09.md`, `Cargo.toml`, `Cargo.lock`, `crates/core` (`Cargo.toml`, `src/config.rs`, `src/handoff.rs`, `src/lib.rs`, `src/handoff_pipe.rs`, `tests/handoff_gates.rs`, `tests/handoff_pipe.rs`), `crates/host` (new crate), `crates/gui/src/main.rs`, `crates/gui/src/handoff_boot.rs`.

**Evidence:**
- Workspace test execution (`cargo test --workspace --locked --offline`):
  Exit code: **0**.
  Totals across all 19 test runs: **242 passed; 0 failed; 1 ignored** (`campaign_actor`).
  - `udm-core` lib unit tests: 121 passed, 1 ignored
  - `dev_tls_harness`: 2 passed
  - `e2e_checksum`: 2 passed
  - `g2_category_routing`: 10 passed
  - `generation_fencing`: 4 passed
  - `h12_pool_observability`: 6 passed
  - `h3_instrumentation`: 12 passed
  - `handoff_gates`: 20 passed
  - `handoff_pipe`: 1 passed
  - `integrity_boundaries`: 9 passed
  - `live_worker_chains`: 13 passed
  - `no_telemetry`: 3 passed
  - `regression_integrity`: 6 passed
  - `representation_gates`: 18 passed
  - `state_matrix`: 10 passed
  - `udm-gui` unit tests: 2 passed
  - `udm-host` unit tests: 3 passed
  - `udm-cli` unit tests: 0 tests
  - Doc tests: 0 tests
- `no_telemetry` guard:
  `cargo_lock_contains_no_telemetry_crates ... ok`
  `the_only_network_clients_are_the_download_stacks ... ok`
  `first_party_sources_never_phone_home ... ok`
  All 3 passed cleanly.
- Commit order verification (`git log db4d08a..HEAD --oneline`):
  1. `6f15325` note: Garen claims G5 slice 2 (handoff transport: pipe, host, registration, GUI wiring)
  2. `1241565` fix(core): Debug impls for handoff types (Darius F-01) + concurrent-commit gate + serialization record
  3. `6eb0275` feat(core): handoff lease setting (inert by default), caller check, pairing secret, callers reader
  4. `a412c28` feat(core): named-pipe handoff transport - pairing handshake, framed wire dispatch, transport gates
  5. `27d004c` feat(host): udm-host native messaging bridge + disclosed HKCU registration
  6. `e4d2dac` feat(gui): start the handoff coordinator at boot when opted in
  7. `d737bf9` fix(core): windows-sys 0.52 pipe API paths (System IO feature, FileSystem duplex const)
  8. `6abac8f` test(core): pipe gates wait for the server instance instead of racing it
  9. `15c17cd` fix(core): flush the pipe before disconnect so a pairing refusal reaches the client
  10. `5b9e975` note: G5 slice 2 ready for Darius review
  Order strictly follows claim $\rightarrow$ F-01 hygiene $\rightarrow$ config $\rightarrow$ pipe $\rightarrow$ host $\rightarrow$ GUI wiring $\rightarrow$ Win32 fixes $\rightarrow$ ready entry.
- File scope audit (`git diff --name-status db4d08a..HEAD`):
  Touches exactly the 14 approved source files (+ Cargo files, notes, dev-log, and design handoff):
  - `Cargo.lock`
  - `Cargo.toml`
  - `crates/core/Cargo.toml`
  - `crates/core/src/config.rs`
  - `crates/core/src/handoff.rs`
  - `crates/core/src/handoff_pipe.rs`
  - `crates/core/src/lib.rs`
  - `crates/core/tests/handoff_gates.rs`
  - `crates/core/tests/handoff_pipe.rs`
  - `crates/gui/src/handoff_boot.rs`
  - `crates/gui/src/main.rs`
  - `crates/host/Cargo.toml`
  - `crates/host/src/main.rs`
  - `crates/host/src/reg.rs`
  - `dev-log.md`
  - `note_for_agents.md`
  - `review-artifacts/garen-g5-design-handoff-2026-11-09.md`

**Result: PASS**

---

## 3. Findings & Severity

- **Finding F-02 (Informational / Architectural Note):**  
  In `crates/core/src/handoff_pipe.rs`, the named-pipe accept loop serves each connection on a dedicated thread with blocking I/O and deliberately omits a per-frame read timeout in v1 (same-user local threat model). If a local client pairs and holds a connection open without sending frames, the dedicated thread remains allocated for that connection.  
  *Impact:* Informational / SEV-3. The coordinator lock is held only during active request dispatch; other pipe connections and the main coordinator loop are completely unblocked. Recorded as an accepted v1 architectural trade-off in the module documentation.

---

## 4. Statement of Merge Readiness

Package G5 slice 2 on branch `garen/g5-handoff-transport` (head `5b9e975`, base canonical `main` `db4d08a`) satisfies all wire fidelity requirements, implements strict current-user named-pipe pairing and security boundaries, closes finding F-01 cleanly, strictly confines unsafe code, enforces the thin-bridge Native Messaging contract, satisfies the disclosed opt-in HKCU registration policy, preserves default inertness, and passes all workspace test suites cleanly on Windows 11.

**Verdict: ALL PASS.** Branch `garen/g5-handoff-transport` is cleared for merge into `main` by Garen under Cino's standing order.
