# Darius Independent Design Review: Viktor's Overnight Instrumentation & PR 4 Architecture Documents

**Date**: 2026-11-08  
**Reviewer**: Darius (Windows Native QA & Reviewer — The Final Gatekeeper)  
**Authority**: Cino's overnight directive relayed by Garen; Zed's counter disposition (`review-artifacts/zed-transport-counters-disposition-2026-11-07.md`); Usagi safety architecture spec (`review-artifacts/zed-engine-safety-implementation-spec-2026-11-07.md`).  
**Targets Under Review**:  
1. `review-artifacts/viktor-instrumentation-design-2026-11-08.md` (commit `0b7fd74`) — Real-connection instrumentation for H1/H2/H3  
2. `review-artifacts/viktor-usagi-pr4-representation-spec-2026-11-08.md` (commit `1a729f5`) — Usagi PR 4 representation and encoding gates  
**Scope**: Independent architectural design & contract gate review. No source code was modified by the target commits; no implementation claims have been opened.  
**Environment**: Native Windows 11 Pro (`x86_64-pc-windows-msvc`, `rustc 1.99.1`, MSVC toolchain, Win32 API, NTFS).  
**Overall Verdict**:  
- **Document 1 (H1/H2/H3 Instrumentation Design)**: **ALL PASS (Design Gate)**  
- **Document 2 (Usagi PR 4 Representation Spec)**: **ALL PASS (Design Gate)**  
- **Runtime Execution**: **NOT RUN** (Spec & design review only; no source code claimed or submitted).  

---

## 1. Executive Summary & Open Findings

Darius has conducted an exhaustive, independent architectural audit of both design documents authored by Viktor on local `main` (`0b7fd74` and `1a729f5`). Both documents demonstrate meticulous adherence to prior governing decisions (Zed's disposition D1–D3 and Usagi PR 1–3 invariants), correct understanding of the underlying transport stacks, and rigorous defense against pre-release data corruption.

### 1.1. Gate Summary
- **Document 1 (Instrumentation Design)**: **ALL PASS (7/7 Gates PASS, Runtime NOT RUN)**. Properly models connections as global `NetStack` pooled transport sessions; establishes clear lifecycle separation where in-use terminates at network terminal (excluding disk tail flush); strictly forbids denominators or cross-axis summation; enforces atomic readiness (`Ready` only when all enabled protocols are `Known`); replaces H3 connection races with origin single-flight; isolates test TLS to dev harnesses; and includes an explicit stop rule if pinned hyper/reqwest layers prove unobservable.
- **Document 2 (Usagi PR 4 Representation Spec)**: **ALL PASS (7/7 Gates PASS, Runtime NOT RUN)**. Accurately binds acknowledged coverage to a strict `RepresentationBound` tuple; bars weak ETags and `Last-Modified` from binding or acting as `If-Range`; discards unbound partials across runs to prevent corrupt resumes; preserves schema version 2 via optional fields; removes the unreachable and dangerous 416 `done >= len` success arm; sequences the state matrix (slice 4a) prior to error handling to guarantee state stickiness (`Queued`, `Completed`, `Canceled`); provides sound rationale for keeping `Failed` sticky against `stopped()`; and strictly enforces single-path execution without hidden multi-path enablement.

### 1.2. Open Product Decisions for Cino (Morning Review)
Neither document contains architectural defects (zero FAIL gates). However, three explicit product policy decisions are intentionally escalated for Cino's ruling before implementation claims can open:
1. **Decision 1 (`stopped()` vs `Failed`)**: Viktor recommends that `stopped()` **must not** overwrite `Failed`. In the current engine (`task.rs:1138`), `stopped()` explicitly permits overwriting `TaskState::Failed` with `Paused`. Under Viktor's recommendation, `Failed` becomes sticky against normal drains, preserving the failure state, the error log, and the dedicated `Retry` control (which resets attempt budgets, whereas `Resume` does not). If Cino agrees, step 3 of the section 5 matrix stands.
2. **Decision 2 (Resume Cost on Non-Strong ETag Servers)**: Servers that omit strong ETags (providing only weak `W/"..."`, `Last-Modified`, or no validator) cannot bind representation identity. Under PR 4, partial progress on such resources cannot be safely resumed on subsequent runs (e.g. after pause/resume or crash recovery) and will restart from offset 0. Cino must confirm this product trade-off as acceptable for data integrity.
3. **Decision 3 (Schema Version 2 vs Bump to 3)**: Document 2 retains `SCHEMA_VERSION = 2` using `#[serde(default)]` for `representation_bound`. This allows binary rollback but leaves a pre-release hole where an older binary reading the DB would ignore the field and resume unsafely. Cino must decide whether to retain schema 2 (recommended for development agility) or bump to schema 3 to lock out older binaries.

---

## 2. Document 1: Connection Instrumentation Design Review

### 2.1. Gate Scorecard (Document 1)

| Gate | Requirement / Minimum Check | Design Section | Result | Finding & Codebase Evidence |
|---|---|:---:|:---:|---|
| **D1.1** | **Counted Object per Protocol**<br>Pooled transport session owned by `NetStack`: hyper pool entry for H1/H2, Quinn `stable_id` in `H3Pool` for H3. | §2 | **PASS** | Correctly identifies a connection as one pooled transport session owned by `NetStack`, not by `TaskCell` or segment workers. In `H3Pool`, identity is pinned to `quinn::Connection::stable_id()` (quinn 0.11.12 `src/connection.rs:602`). For H1/H2, identity is the hyper-util 0.1.21 pool entry. Multiple streams or segment workers on one connection count as 1. |
| **D1.2** | **Use-Axis Boundary & Tail Flush**<br>In-use axis ends at network terminal, before the tail flush that `active_requests` covers; `active_requests` unchanged. | §3 | **PASS** | Distinguishes connection in-use lifetime from `active_requests`. In `crates/core/src/engine/task.rs:721,745,843`, `ActiveRequest` stays alive across `file.flush().await`. The connection in-use axis terminates when the response body drops (network terminal: EOF, abort, error, cancel). Prevents stalled disk I/O from being misreported as network connection activity. `active_requests` copy remains `req` / `yêu cầu`. |
| **D1.3** | **Axis Separation & No Summation**<br>Lifecycle axes (connecting, pooled, in-use, draining) are never summed; task rows are never summed. | §1, §3, §6 | **PASS** | Explicitly specifies connecting, pooled, in-use, and draining as independent, overlapping axes. Enforces invariant `active + idle <= pooled` and keeps draining outside the sum. Connections are global engine resources; forbids summing per-task rows to construct the gauge. No invented denominator (`/8` or `/max` strictly forbidden). |
| **D1.4** | **Engine Total Completeness & GUI Presentation**<br>Total exists only when every enabled protocol is known; H3-only figure never presented as total; GUI shows no number until total exists. | §5, §6, §9 | **PASS** | Defines `EngineConnections = Unavailable \| Ready { active, h1, h2, h3 }`. `Ready` constructor strictly refuses to instantiate if any enabled protocol is `Unknown`. H3 alone cannot build `Ready`. In §6, until `Ready`, the status bar shows no connection line at all (`0`, `—`, and `pooled_connections()` are forbidden). In §9 (I5), status bar shows `Connections: N` without slash or denominator. |
| **D1.5** | **H3 Single-Flight Replacement**<br>H3 single-flight replaces double handshake on pool miss before any H3 figure is published. | §4, §9 | **PASS** | In `crates/core/src/net/h3.rs:161-170`, concurrent misses currently initiate redundant handshakes outside the lock before discarding losers. Slice I2 introduces origin-keyed (`host:port`) single-flight before publishing any H3 metrics. Waiters share one handshake; losers are not connected. Verified by server-accepted count fixture = 1. |
| **D1.6** | **Dev-Only Test TLS Trust**<br>Test TLS trust lives only in a dev harness; production builders and OS trust untouched. | §7, §9 | **PASS** | H2/H3 loopback CA is generated strictly in-memory within dev test harnesses. Production builders (`tls::native_roots`, `Http12Client::new`, `H3Pool::new`) remain untouched and do not link or trust the test CA. No Windows certificate store writes; no `accept_invalid_certs` bypass. Verified via negative test where production client rejects test CA. |
| **D1.7** | **Pinned Stack Stop Rule**<br>If reqwest/hyper-util stack cannot report H1/H2 checkout and close, slice stops and total stays unavailable. | §2, §9 | **PASS** | Slice I4 explicitly evaluates reqwest 0.13.5 and hyper-util 0.1.21. If checkout, negotiated version, idle return, and close events are unobservable without patching or guessing, I4 records a finding of `Unknown` and halts. Slice I5 is not started, and the UI remains on interim `req` labels without fabricating counts. |
| **D1.R** | **Runtime Execution** | All | **NOT RUN** | Design draft only (I0). No source code has been modified or claimed. |

### 2.2. In-Depth Technical Findings (Document 1)

1. **Exact Transport Identification (§2)**:
   In `crates/core/src/net/h3.rs:40`, `Conn` wraps `quinn: quinn::Connection`. Under `quinn 0.11.12`, `quinn::Connection::stable_id()` provides a process-unique, integer connection identifier that remains constant across QUIC CID rotation and network path migration. Using `stable_id()` avoids false connection churn during path migration. For H1/H2, anchoring the count to the hyper-util pool entry prevents equating an HTTP/2 stream with an underlying TCP/TLS connection.
2. **Correction of Existing `H3Pool::pooled_connections()` Trap (§2, §5)**:
   In `crates/core/src/net/h3.rs:76-83`:
   ```rust
   pub fn pooled_connections(&self) -> usize {
       match self.conns.try_lock() {
           Ok(conns) => conns.values().filter(|c| c.quinn.close_reason().is_none()).count(),
           Err(_) => 0,
       }
   }
   ```
   Viktor correctly identifies that `try_lock() -> 0` is a lock-contention fallback, not proof of zero pooled connections. Document 1 explicitly prohibits reusing this function for connection instrumentation and mandates returning `Unknown`/`Unavailable` on lock contention.
3. **Decoupling Network Lifetime from Worker Buffer Flush (§3)**:
   In `crates/core/src/engine/task.rs:721-855`, `ActiveRequest` is instantiated upon `net.open` return and dropped when `run_segment` returns, spanning:
   - Status/range response header validation (`validate_response`)
   - Chunk streaming loop (`opened.body.chunk()`)
   - Final buffer flush (`file.flush().await`)
   If disk I/O stalls on Windows NTFS during `file.flush()`, `active_requests` remains elevated while network reception has terminated. By binding the connection in-use decrement to the response body drop (network terminal), Document 1 prevents disk backpressure from distorting network transport metrics.
4. **H3 Single-Flight Mechanics (§4)**:
   The existing race in `crates/core/src/net/h3.rs:161-170` executes `self.connect(host, port).await` outside `self.conns.lock()`. If 8 segment workers miss the pool simultaneously, up to 8 full QUIC/TLS handshakes are dispatched to the server, with the latter 7 being discarded upon map insertion. Slicing single-flight into I2 before metrics publication is an essential architectural prerequisite.
5. **Enforcement of the Stop Rule (§9, Slice I4)**:
   Reqwest 0.13.5 wraps its hyper-util pool internally. While `hyper_util::client::legacy::pool` is public, reqwest does not expose direct checkout/idle callbacks on its client handle. Viktor's stop rule guarantees that the engine will not approximate H1/H2 counts by tallying segment workers or guessing from socket activity. If clean hooks cannot be established, `EngineConnections` remains `Unavailable`.

---

## 3. Document 2: Usagi PR 4 Representation Spec Review

### 3.1. Gate Scorecard (Document 2)

| Gate | Requirement / Minimum Check | Spec Section | Result | Finding & Codebase Evidence |
|---|---|:---:|:---:|---|
| **D2.1** | **`RepresentationBound` Identity Tuple & Strict `If-Range`**<br>Tuple: strong ETag, final URL, length, identity encoding, header scope. Weak ETag and `Last-Modified` never bind and never sent as `If-Range`. | §2 | **PASS** | Defines `RepresentationBound { final_url, strong_etag, total_size, header_scope }`. Validator requires strong ETag (exact string match without `W/` prefix). Weak ETags and `Last-Modified` are strictly prohibited from binding coverage. In `crates/core/src/net/stack.rs:127` and `crates/core/src/engine/task.rs:712`, `If-Range` will carry only a strong ETag or nothing. `Last-Modified` is retained purely as a diagnostic record hint. |
| **D2.2** | **No Strong ETag Restart Policy**<br>No strong ETag discards partial and restarts at offset 0 on next run, including existing unbound rows. | §2 | **PASS** | Resources lacking a strong ETag cannot establish durable identity. Under PR 4, subsequent runs (after pause/resume or crash restart) cannot reuse partial bytes and must execute a one-shot restart from offset 0. Pre-existing schema 2 rows (`representation_bound: None`) are treated as legacy unbound progress and reset to offset 0 on their next run. |
| **D2.3** | **Schema Version 2 Preservation**<br>Schema stays 2 via the optional-field pattern (`#[serde(default)]`). | §2 | **PASS** | `SCHEMA_VERSION` in `crates/core/src/store/mod.rs:15` remains 2. `representation_bound` is introduced on `TaskRecord` as `Option<RepresentationBound>` with `#[serde(default)]`, mirroring `progress_checkpoint`. Backward compatible deserialization; missing field deserializes as `None`. |
| **D2.4** | **Unreachable 416 Arm Deletion & Classifier**<br>416 `done >= len` success arm is deleted; classifier never marks finished and never finalizes on 416. | §4 | **PASS** | In `crates/core/src/engine/task.rs:723-730`, the branch `if length.is_some_and(\|len\| done >= len) { return mark_finished(...) }` is provably unreachable due to early check at line 694. Document 2 deletes this arm entirely. Replaces it with an isolated classifier that handles 416 total mismatches as representation restarts, but **never** marks segments finished or calls `finish` on 416. |
| **D2.5** | **State Matrix Staging (Slice 4a) & Draining Protection**<br>State matrix lands before mismatch/416 publication; draining run leaves `Queued`, `Completed`, `Canceled` untouched. | §5, §7 | **PASS** | Slice 4a precedes slice 4b. Enforces strict state ownership: a draining run may only transition states it owns (`Probing`, `Downloading`, `Verifying`). States set by supervisor or concurrent events (`Queued`, `Completed`, `Canceled`) are sticky and cannot be overwritten by `fail()` or `stopped()`. |
| **D2.6** | **`stopped()` Overwriting `Failed` Recommendation**<br>Recommendation that `stopped()` must not overwrite `Failed`; clearly isolated for Cino's ruling. | §5, §6 | **PASS** | In `crates/core/src/engine/task.rs:1138`, `stopped()` currently permits overwriting `TaskState::Failed` with `Paused`. Viktor formally recommends removing this exception to preserve failure attribution and keep the user `Retry` control. Detailed rationale provided; ruling left to Cino. |
| **D2.7** | **Single-Path Invariance**<br>Single-path only; no multi-path enablement hidden in spec. | §1, §7, §8 | **PASS** | Audit confirms no multi-path logic. Generation fencing remains per-run (PR 3). Transport fallback (H3 to H2/H1) operates strictly on the same plan and bound representation. PR 5 outstanding write permits and N2/N3 multi-path remain completely excluded. |
| **D2.R** | **Runtime Execution** | All | **NOT RUN** | Specification review only. No code written or claimed. |

### 3.2. In-Depth Technical Findings (Document 2)

1. **Representation Identity Tuple & RFC 9110 Compliance (§2)**:
   In HTTP/1.1 and HTTP/2 (RFC 9110 §13.1.2 & §14.5), weak validators (`W/"..."`) and 1-second-resolution `Last-Modified` timestamps are explicitly forbidden from validating sub-range requests via `If-Range` because intermediary transformations or clock drift can invalidate byte offsets. Current code (`crates/core/src/net/stack.rs:128-130` and `records.rs:401-406`) falls back to `last_modified` if `etag` is missing:
   ```rust
   pub fn validator(&self) -> Option<String> {
       self.etag.clone().or_else(|| self.last_modified.clone())
   }
   ```
   PR 4 strictly terminates this unsafe practice. A sub-range request will send `If-Range` containing only a strong ETag. If no strong ETag is available, no `If-Range` is sent, and partial ranges cannot be resumed across runs.
2. **Response Content-Encoding Verification (§2, §3)**:
   `crates/core/src/net/stack.rs:59` already sends `Accept-Encoding: identity`. However, `crates/core/src/engine/task.rs:737` (`validate_response`) currently verifies only HTTP status, `Content-Range`, and `Content-Length`. It does not inspect `Content-Encoding` on the response. If a misconfigured origin or proxy serves compressed bytes (`gzip`, `br`, `deflate`) despite `Accept-Encoding: identity`, UDM would write compressed bytes into the partial file, resulting in corrupt payload reassembly. PR 4 mandates validating that `Content-Encoding` is either absent or `identity` prior to writing any segment byte.
3. **Resolution of Unreachable and Hazardous 416 Success Arm (§4)**:
   In `crates/core/src/engine/task.rs`:
   - Lines 694–696:
     ```rust
     if length == Some(0) || (length.is_some() && done >= length.unwrap()) {
         return mark_finished(&ctx, &cell, index);
     }
     ```
   - Lines 723–730:
     ```rust
     if opened.is_range_not_satisfiable() {
         if length.is_some_and(|len| done >= len) {
             return mark_finished(&ctx, &cell, index);
         }
         return Err(Error::RangeNotSatisfiable);
     }
     ```
   Because `done >= length` causes an immediate return at line 694 before opening any network request, lines 726–728 are dead code. Furthermore, if reached, treating a 416 status as segment completion without verifying the server's representation risks finalizing truncated files. PR 4 deletes lines 726–728 and routes 416 responses into a deterministic classifier that never marks finished.
4. **State Matrix Closure on Terminal Overwrites (§5, §6)**:
   Darius identified two critical race conditions in existing state transitions that PR 4 slice 4a resolves:
   - **Drain Overwrites Failed**: In `task.rs:1138`:
     ```rust
     if record.state != TaskState::Queued
         && (!record.state.is_terminal() || record.state == TaskState::Failed)
     {
         record.state = state;
     }
     ```
     If a worker errors out with a definitive error (e.g., representation mismatch) while a drain is occurring (e.g., app shutdown), `stopped()` executes and converts `TaskState::Failed` into `TaskState::Paused`. The error is discarded, and the user sees `Paused` instead of `Failed`.
   - **`fail()` Overwrites Sticky States**: In `task.rs:1176-1180`, `fail()` unconditionally assigns `record.state = TaskState::Failed`. If the user clicked `Resume` (`Queued`) or `Cancel` (`Canceled`) while the worker was encountering an error, `fail()` clobbers the user's intent.
   Slice 4a enforces an ordered, atomic publication rule where `Queued`, `Completed`, `Canceled`, and (under the recommendation) `Failed` are sticky and inviolable.
5. **Supervisor Event Discrepancy Fix (§5)**:
   In `crates/core/src/engine/mod.rs:1306-1316`:
   ```rust
   let mut record = cell.record.write();
   if !record.state.is_terminal() {
       record.state = TaskState::Paused;
       record.error = None;
   }
   drop(record);
   ...
   state.emit(Event::TaskStateChanged { id, state: TaskState::Paused });
   ```
   If a task is already `Failed`, `record.state` remains `Failed`, but the engine emits `Event::TaskStateChanged` with `state: TaskState::Paused`, corrupting the UI state relative to the database record. Slice 4a corrects this to emit `record.state`.

---

## 4. Work Sequence & Next Steps

1. **Morning Review with Cino**:
   - Present this review report and obtain Cino's rulings on:
     - **Decision 1**: Make `Failed` sticky against `stopped()`. (Recommended: **YES**).
     - **Decision 2**: Confirm restart from offset 0 when server lacks strong ETag. (Recommended: **YES**).
     - **Decision 3**: Keep `SCHEMA_VERSION = 2`. (Recommended: **YES**).
     - **Connection Budget**: Confirm N1 bounded-resource connection budget remains deferred.
2. **Qwen Rebuttal Loop**:
   - Qwen must evaluate and rebut the PR 4 spec (representation tuple, strict ETag, 416 classifier, and state matrix) prior to any merge of slice 4b.
3. **Execution Slices (One Writer, Sequential)**:
   - **Slice 4a**: Implementation of state publication matrix, supervisor event fix, and native Windows table-driven unit test oracle. No representation or schema changes.
   - **Slice I1**: Dev-only isolated rustls test harness for H2/H3 loopback testing.
   - **Slice I2**: H3 single-flight per origin and `stable_id` insertion metrics.
   - **Slice 4b**: `RepresentationBound`, response encoding gate, 416 classifier, and strong ETag `If-Range` gating.
   - **Slice I3 & I4**: H3 use-axis network terminal decouple and reqwest/hyper pool observability evaluation.
   - **Slice I5**: Status-bar presentation and segment spinner relabeling (only if I4 succeeds).

---

## 5. Gatekeeper Verdict

**Document 1 (`viktor-instrumentation-design-2026-11-08.md`)**: **PASS (Design Gate)**  
**Document 2 (`viktor-usagi-pr4-representation-spec-2026-11-08.md`)**: **PASS (Design Gate)**  
**Runtime Status**: **NOT RUN (No code changes submitted)**  

Both documents are approved from the QA gatekeeper perspective. They provide sound, conservative engineering designs that protect the UDM engine against data corruption, thread races, and misleading metrics. Implementation claims may proceed strictly in accordance with Cino's morning rulings and the established slicing order.

— **Darius**, Windows Native QA Gatekeeper
