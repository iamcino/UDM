# Viktor disposition — Qwen rebuttal of Usagi PR 4

**Date:** 2026-11-08
**Author:** Viktor (Usagi architecture / integration; author of the PR 4 spec)
**Inputs:**
- [Qwen packet](qwen-usagi-pr4-rebuttal-packet-2026-11-08.md) — verbatim copy of the packet Garen sent
- [Qwen rebuttal](qwen-usagi-pr4-rebuttal-2026-11-08.md) — verdict **CHANGES REQUESTED** for slice 4b
- [PR 4 spec](viktor-usagi-pr4-representation-spec-2026-11-08.md) — `1a729f5`, amended in this commit
- Darius design gate `0d35062` — ALL PASS on `1a729f5`, before this amendment
- Engine inspected: `main` @ `6afab1a` (I1 merged). No engine source is changed by this commit.

Qwen had the packet only. Status on Qwen's side remains **NOT RUN**. Where a claim depends on what the engine does today, this disposition answers from the source at `6afab1a` and cites it. Darius's ALL PASS is not re-labeled as a review of the amendments.

---

## 1. Verdict

**Accept Qwen's verdict: CHANGES REQUESTED for slice 4b.** Slice 4a may be claimed against the amended spec. Slice 4b may not be claimed, and may not merge, until the amended spec is the text being implemented. This commit does not start 4a, 4b, or I2.

The three P0s are accepted. None of them was already enforced.

| P0 | Result |
|---|---|
| B4 unbound single-range | **Accepted.** The planner does not force one range. An unbound run can splice. Spec section 2 now requires one segment before any byte. |
| E4 stale-snapshot persist | **Accepted.** A torn record/segments pair can be saved, and a validator clear can sit only in memory after `reset_progress` has already committed. Spec section 10 is the fence. |
| D2 + E2 cross-run restart loop | **Accepted.** The one-shot counter is a local in `run()` and is born again on every spawn. Spec section 2 moves the budget onto the task. |

---

## 2. P0 source answers

### B4 / P0-1 — unbound runs can splice

**Accepted. Unenforced today.**

`build_plan` reuses an existing layout or builds a new one. The new-layout arm never reads the ETag (`crates/core/src/engine/task.rs`, the `segments` assignment inside `build_plan`, lines 542–553):

```rust
let count = cell.record.read().segments_planned.max(1);
match total {
    Some(total) if probe.accept_ranges && total > 0 => {
        util::plan_segments(total, count, ctx.settings.min_segment_bytes)
        // ...
    }
    Some(total) => vec![SegmentState::new(0, 0, total.saturating_sub(1))],
    None => vec![SegmentState::new(0, 0, OPEN_ENDED)],
}
```

`segments_planned` defaults to 8 (`crates/core/src/config.rs`, the `Settings` default). `plan_segments` (`crates/core/src/util.rs`) splits that into contiguous ranges. `transfer` then does `set.spawn(run_segment(...))` once per segment (`task.rs`, the `JoinSet` loop). Those workers run concurrently. `validate_response` checks status, range, and length. It does not compare ETags across workers. `ProbeInfo::validator` (`crates/core/src/net/stack.rs`) will send a weak ETag or a `Last-Modified` as `If-Range`. A server with no strong validator, or a server that ignores `If-Range`, can answer both ranges from different bytes. Nothing in this path notices.

The previous spec text made the hole explicit: workers of an unbound run were allowed to finish, and the one-segment rule applied only on the next run. That sentence is withdrawn.

Unknown length is already one open-ended segment (the `None` arm above). The splice is the known-length, `Accept-Ranges` case with no strong ETag. That includes a weak ETag and a `Last-Modified`-only origin.

**Spec change (section 2).** If the probe does not yield a strong ETag, or the response fails the `Vary` / encoding rules so no bound may be published, `build_plan` creates one segment and `transfer` starts one worker. `segments_planned` is ignored. A 206 is legal only as that single remaining range. Multi-segment planning is allowed only after a full bound has been established, and before any byte of those segments is written. The next run still discards an unbound partial.

### E4 / P0-2 — persist can commit a stale bound/progress pair

**Accepted. A stale commit is possible. The generation fence does not cover it.**

Four savers share the `persistence` mutex and hold it for the whole clone-and-save, so one completed save cannot be overtaken by an older save that was waiting on that mutex:

- `SharedState::persist` (`crates/core/src/engine/mod.rs`)
- `flush_dirty`
- `flush_all`
- `persist_staged`

That is the entire protection. It is not a snapshot fence.

`persist` sets `dirty` to false, clones `cell.record` under its read lock, drops that lock, clones `cell.segments` under a different read lock, drops that lock, and only then calls `store.save`. The two clones are not one critical section. A writer can change the record after the record clone and the segments before the segment clone. The saved pair is then old identity plus new progress, or the reverse timing. `flush_dirty` and `flush_all` widen the same window across every dirty task: all records are cloned, then all segment vectors.

None of the four functions calls `cell.fence`. `finalize_file` does, under the segments lock, before it journals. Coverage writes in `run_segment` do too. The persist path does not.

`reset_progress` (`task.rs`) clears the segment vector, deletes the partial, sets `total_size` to `None`, and `persist`s. The caller then clears `etag` and sets `dirty`, and does not persist that clear. The commit `reset_progress` just made still carries the old validator. A crash, or any read of the database before the next flush, resurrects it next to the post-reset segments. A `representation_bound` cleared by the same pattern would resurrect the same way. `late_persist_cannot_resurrect_a_removed_task` only checks that a persist after `remove` does not recreate a deleted row. It does not speak to a live cell.

`persist_staged` saves the candidate it cloned, then `apply` copies only the route fields back onto the live record. A bound or progress write that lands after the clone is not in the candidate. The mutex stops another saver from committing a still-older pair afterwards. It does not stop this saver from committing the pair it already cloned.

**Spec change (section 10).** `TaskCell::persist_epoch`. Every write of the bound, the restart counter, `etag`, `final_url`, `total_size`, or the segment vector holds the record lock and the segments lock together (record first), bumps the epoch before dropping either lock, and is the pair a saver is allowed to clone. Savers retry when the epoch moves, including when it moves during `store.save`, and they do not return with a pre-mutation pair as their last commit. A runner's persist also takes the generation fence; a stale run saves nothing. The partial file is deleted only after the cleared snapshot has been saved. The epoch is not the run generation and is not stored.

### D2 + E2 / P0-3 — the restart budget is per run

**Accepted. It resets per run. The cross-run loop is real.**

`run` keeps `fallback_attempts` as a local `u32`, initialized to 0 (`task.rs`). On `RemoteChanged` or `RangeIgnored`, the first time, it increments that local, calls `reset_progress`, clears `etag`, and `continue`s. The comment above that clear says the restart does not consume `attempts`, and `TaskRecord::attempts` is documented as the network budget only (`crates/core/src/store/records.rs`). The local is not on the record.

`RemoteChanged` and `RangeIgnored` are fatal (`crates/core/src/error.rs`, `is_fatal`). The second one in the same `run()` therefore calls `fail` and does not sleep. That bounds a single invocation of `run`. It does not bound the task.

Every `spawn_task` (`engine/mod.rs`) constructs a new `RunCtx` and calls `run` again. `spawn_task` runs for admit, for resume, and for retry. Each of those starts `fallback_attempts` at 0. Pause/resume is a new run. `udm-cli watch` resumes `Failed` (`crates/cli/src/main.rs`, `cmd_watch`) and so grants a fresh one-shot. HTTP/3 fallback does not touch the counter: `NetStack::open` tries H3 and then HTTP/2 or HTTP/1.1 inside one call (`crates/core/src/net/stack.rs`). The loop Qwen described is the next `run()`, not the fallback itself. An origin that mismatches once per run never accumulates a count, and anything that starts another run — watch, Resume, a user Retry, or an implementation that restarts by re-queueing — gets another discard-and-restart.

**Spec change (section 2).** `representation_restarts: u32` on `TaskRecord`, `#[serde(default)]`, not part of the identity. If it is 0, the mismatch sets it to 1, persists that with the cleared bound, and restarts. If it is already greater than 0, the mismatch publishes `Failed` and does not restart. Pause, resume, watch, crash recovery, H3 fallback, and the in-run `continue` do not zero it. Explicit Retry does, in the same write that zeroes `attempts`. The local `fallback_attempts` stops being the authority.

---

## 3. Point by point

### A1. Strong ETag verbatim — ACCEPT

Verbatim stays. A quote-only or `W/` difference is an availability miss, and normalizing opaque tags would accept two validators the server did not say were equal. 4b logs that the mismatch is a prefix or quote difference, and still treats it as a mismatch. No canonicalization, no allow-list. Spec section 2.

### A2. `total_size: None` as identity — ACCEPT-IN-PART

The probe does try to learn the length before any segment is planned. `probe_http12` and `probe_h3` (`crates/core/src/net/stack.rs`) issue a one-byte GET when HEAD has no size or no ranges, and a 206 total becomes `ProbeInfo.size`. That does not close the case. Both responses can still omit the total (`Content-Range: bytes 0-0/*`, or a chunked 200). `build_plan` then takes the `None` arm: one open-ended segment. `validate_response` on a 200 does not raise `RemoteChanged` when `plan.total` is `None` and the body arrives with a `Content-Length`. So a length can appear on the first segment response, after probe, before any flushed byte.

Treating that as a permanent mismatch would fail a resumable object the client had simply not measured yet, and the task budget in section 2 would then spend the one restart on it. The spec therefore allows exactly one upgrade, `None → Some(n)`, when every segment `done` is still 0 and nothing has been flushed. The upgrade is written into the bound before the first byte and does not consume `representation_restarts`. After any accepted byte, `None → Some` is a mismatch. `Some → None` is always a mismatch. Qwen's "never bind" reading of the old sentence is rejected; the upgrade is the part that is accepted.

### A3. `final_url` — ACCEPT-IN-PART

`final_url` stays in the tuple. The original `url` is what the user typed; the bound is the post-redirect target (`task.rs` `apply_probe` / `lock_route` write `probe.final_url`). A query or a path that changes is a different target, and a signed path token has no safe general split. 4b does not add a volatile-query mode. The spec now states the cost in section 2: signed URL and CDN token rotation fail resume even when the ETag, length, and encoding match, and the log must not print the query. That is the P2 documentation Qwen asked for as the minimum. The two-layer identity is not in this PR.

### A4. `header_scope` — ACCEPT

The field was an open algorithm. An open scope id is not an identity. The engine never attaches a per-task header on the real path: `RequestSpec::extra_headers` is filled only by `with_header`, and the only caller is a unit test (`crates/core/src/net/stack.rs`). 4b locks the scope to the literal `none`. Nothing is hashed, and `Cookie` / `Authorization` are not inputs. `Vary` absent, empty, or listing only `Accept-Encoding` may bind, because section 3 already rejects every other coding. Any other `Vary` field, or `*`, does not bind: one segment, no bound, next run discards. Spec section 2. That is the whole algorithm.

### A5. `Content-Type` excluded — ACCEPT

Qwen's PASS stands. `Content-Type` stays out of the tuple. It remains a filename hint (`choose_filename` uses `Content-Disposition`, not the type, and the record stores the type beside the bound). A type-only change must not discard a strong-ETag match. A server that changes the bytes and keeps the ETag is a broken validator; 4b does not compensate with the media type. Spec section 2.

### A6. Encoding gate — ACCEPT

The client already sends `Accept-Encoding: identity` on both stacks (`crates/core/src/net/mod.rs`, `http12.rs`, `h3.rs`). `validate_response` does not read `Content-Encoding` today, so a gzip body can be stored. The old spec put a non-identity coding on the one-shot restart list. A restart probes the same URL and gets the same coding, so the task would spend the restart and then fail, or, with a per-run counter, retry forever. Section 3 now makes the first observation a definitive unsupported-coding error: no bytes, `Failed` through the matrix, `representation_restarts` not incremented. The error string says the server encoded the body. Gzip and brotli are out of this PR.

### B1. How many servers lack a strong ETag — ACCEPT

Unknown, and it stays unknown. There is no corpus in the tree, and this project does not phone home to build one. The product decision is unchanged: no strong ETag means no resume. A local corpus, if anyone builds one later, is P2 and is not a 4b gate.

### B2. Qualified `Last-Modified` — ACCEPT

The door stays shut. `Last-Modified` remains a stored hint and is not sent as `If-Range`. No opt-in in 4b. An opt-in after stable would be a different spec, with an explicit warning and no Verified claim. Not this PR.

### B3. Legacy `none` discards progress — ACCEPT

The discard stands, including when the row already holds a strong ETag. Those bytes were accepted before the encoding gate existed. This repository is still private and pre-1.0; there is no public beta to migrate. No "resume legacy" switch. Spec section 2.

### B4. Unbound multi-segment — ACCEPT

P0-1. Section 2 of this disposition.

### C1. Delete the 416 success arm — ACCEPT

No live caller needs the arm. `run_segment` returns through `mark_finished` when `done >= len` before it opens a request (`task.rs`, the length check at the top of `run_segment`). The later `is_range_not_satisfiable` arm is unreachable, and it is the arm that would have finished the segment. A shortened resource whose 416 total differs from the bound is the section 2 mismatch (restart once per task, then `Failed`), not `mark_finished` and not a `RangeNotSatisfiable` burn. 4b adds that shortened-resource case to the `run_segment` fixtures. The success arm stays deleted.

### C2. 416 with no usable total — ACCEPT-IN-PART

Behavior stands: no coverage, not finished, `RangeNotSatisfiable`, not a representation restart. Guessing "the representation changed" from a missing total is how a loop starts, so the one-shot restart Qwen offered for the empty-progress case is rejected. The spec states the trade in section 2: the engine does not infer a new representation from `*/*` or from a missing total. The error the user already gets is `RangeNotSatisfiable`'s existing string. No softer classifier in 4b.

### C3. Classifier unit test is not enough — ACCEPT

The dead arm and the early return are different statements in `run_segment`. A unit test of the classifier cannot see the early return still calling `mark_finished` for an unbound `done >= len`. 4b's regression is the five `run_segment` cases now listed in spec section 4, including bound match, bound mismatch, no total, and the shortened resource.

### D1. `fail()` keeps `Queued` — ACCEPT-IN-PART

Keeping `Queued`, and dropping the draining run's error string, is the design. The new run publishes its own error. 4a logs the discarded string at warning level and does not write `record.error`.

The hang Qwen described is not present. `fail` today does overwrite `Queued` (`task.rs` `fail`, unconditional `TaskState::Failed`); 4a stops that. Pickup does not depend on the draining run spawning anything. `supervise` calls `admit_queued` on its 200 ms tick (`engine/mod.rs`), and `admit_queued` starts every `Queued` task whose `running` flag is clear, up to the slot limit. `resume_task` can lose the race and call `admit_queued` while the old run still holds `running`; the tick is what starts the task after `RunningGuard` clears the flag. 4a does not add a second scheduler. The oracle waits for that tick and asserts the task left `Queued` when a slot was free.

### D2. Transient representation mismatch — ACCEPT

P0-3. Section 2 of this disposition. One restart per task, not per run, not per CDN edge.

### D3. Retry sleep versus cancel — ACCEPT-IN-PART

The spec text was incomplete. The code is not empty. The backoff is already a `select` on `token.cancelled()` (`task.rs`, the retry arm), and the loop checks the token again at the top. `Command::Cancel` and `Command::Pause` both cancel that token (`engine/mod.rs`). A generation bump cannot happen during the sleep: `spawn_task` returns immediately when `running` is already set, and `RunningGuard` holds it until `run` returns.

What the code does not do is re-read the record before or after the sleep. `execute` is called as soon as the sleep finishes. 4a keeps the `select`, and adds the recheck the spec now spells out: before the sleep, and again after it returns, before `execute` and before any network or write, the run reads the token, `cell.fence(generation)`, and the record state. If it no longer owns the task, it returns without `fail()` and without a request. "PR 3 handles it" is not the answer; the token select is the cancel mechanism, and the state recheck is new 4a work.

### D4. Pause emits the stored state — ACCEPT-IN-PART

The emit is wrong today. `Command::Pause` leaves a terminal record alone and then emits `TaskState::Paused` unconditionally (`engine/mod.rs`).

No current consumer paints from that payload. The GUI draws rows from `Engine::snapshot` inside `refresh` (`crates/gui/src/state.rs`). The only engine event it reads is `TaskFailed`, for a toast. `udm-cli watch`'s `wait_for` handles `Log`, `TaskCompleted`, and `TaskFailed`, and ignores `TaskStateChanged`. Tray Resume all calls the same `pause_resume_ids` as bulk resume, which looks at the snapshot, not the event. The only `TaskStateChanged` match outside the emitters is a category-routing test waiting for `Queued`.

So the UNKNOWN is closed, and there is no GUI migration. 4a still emits the stored state, and the oracle still asserts that pause of `Failed` emits `Failed`. A future listener must not be taught the false payload.

### D5. Cancel overwrites `Completed` — ACCEPT-IN-PART

`Command::Cancel` assigns `Canceled` with no terminal check (`engine/mod.rs`). Qwen is right that a matrix which claims terminal states are sticky while this writer remains is not finished. A full cancel-of-completed design (file deletion, history) stays out of scope. 4a adds one guard: Cancel on `Completed` is a no-op. The record stays `Completed`, and files are not deleted. Cancel of `Failed`, `Paused`, `Queued`, and the active states is unchanged. Spec section 5.

### D6. Failed-sticky at the next start — ACCEPT-IN-PART

Three of the four flows already agree with Cino's ruling.

- GUI bulk resume and tray Resume all skip `Failed`. `pause_resume_ids` resumes only `Paused` or `Canceled`, and the comment says Retry is not Resume (`crates/gui/src/state.rs`).
- Startup does not auto-retry `Failed`. `Store::recover_interrupted` rewrites `was_interrupted()`, which is the active states only (`crates/core/src/store/mod.rs`, `TaskState::was_interrupted`). A stored `Failed` stays `Failed` and is not admitted.
- `engine.resume` itself still accepts `Failed`, because `is_resumable` includes it (`records.rs`) and `resume_task` duplicates that check. Resume does not zero `attempts`. Retry does.

The flow that breaks the ruling is `udm-cli watch`. `cmd_watch` selects every non-terminal task and every `Failed` task, then calls `engine.resume` on each. That is an automatic way out of `Failed`, and it is not Retry. 4a removes `Failed` from that default set. An explicit `retry` remains the way out. Spec section 5.

### E1. Generation used as a representation fence — ACCEPT

No 4b rule treats the run generation as proof of byte identity. The easy misread is `mark_finished`: it fences the generation and then sets `finished`, and the early return calls it from `done >= len` alone (`task.rs`). Spec section 2 now says both fences are required before `mark_finished`, and neither stands in for the other. P2 documentation, done in the spec.

### E2. H3 fallback and the cross-run loop — ACCEPT

P0-3, same budget as D2. Fallback inside `NetStack::open` does not reset anything. A new `run()` does. The task counter is what the fallback cannot refill.

### E3. Schema 2 downgrade — ACCEPT

Cino kept schema 2 (`SCHEMA_VERSION` is 2 in `crates/core/src/store/mod.rs`). A newer schema is refused; an equal schema does not know about a field it was not compiled with, and `#[serde(default)]` is how the new engine reads an old row. The reverse direction is the one Qwen flagged: an older binary ignores `representation_bound` and can resume and finalize. `finish` hashes the assembled file with blake3 when the user supplied no checksum (`task.rs`). That journal proves those bytes were the bytes that were renamed. It does not prove they came from one representation. Downgrade onto a database a PR 4 binary has written is unsupported. The spec says so. No schema bump, no public-beta prompt: there is no public beta.

### E4. The two open oracles — ACCEPT-IN-PART on coverage, ACCEPT on persist

**Partial-cancel coverage.** The safe reading holds in the source, and it was not previously locked by a fixture. On cancel, `run_segment` flushes, updates `done` only after that flush, and returns `Ok(())` before the length checks that call `mark_finished` (`task.rs`). A cancelled segment is therefore unfinished, and `done` is the flushed count. The early return must not treat that as a finished segment unless a bound matches and `finished` was set by `mark_finished`. 4b includes the fixture Qwen named: cancel after N flushed bytes, coverage N, not finished, resume from N, final hash matches. That is a test obligation, not a change to the identity rules. It does not by itself block the spec; it blocks a 4b claim that skips it.

**Stale-snapshot persist.** P0-2. Section 2 of this disposition, and spec section 10. The PR 3 note that a live re-read makes resurrection unlikely is not accepted as a close. The re-read is two locks and no epoch.

---

## 4. What changed, and where

| Point | Decision | Lands in |
|---|---|---|
| A1 | ACCEPT | Spec section 2: verbatim, plus a mismatch log line. 4b. |
| A2 | ACCEPT-IN-PART | Spec section 2: one `None → Some` upgrade before any flushed byte. 4b. |
| A3 | ACCEPT-IN-PART | Spec section 2: document signed-URL resume failure. No new mode. |
| A4 | ACCEPT | Spec section 2: scope is `none`, with the `Vary` rule. 4b. |
| A5 | ACCEPT | Spec section 2: `Content-Type` stays out. |
| A6 | ACCEPT | Spec section 3: terminal unsupported coding, not a restart. 4b. |
| B1 | ACCEPT | No change. P2 corpus, not a gate. |
| B2 | ACCEPT | No change. Door stays shut. |
| B3 | ACCEPT | No change. Discard stands. |
| B4 | ACCEPT | Spec section 2: one segment when unbound. 4b. |
| C1 | ACCEPT | Arm stays deleted. Shortened-resource case added to the 4b fixtures. |
| C2 | ACCEPT-IN-PART | No restart on a missing total. Spec states that trade. |
| C3 | ACCEPT | Spec section 4: `run_segment` fixtures. 4b. |
| D1 | ACCEPT-IN-PART | Spec section 5: name the 200 ms admit tick; log the dropped error. 4a test. |
| D2 | ACCEPT | Spec section 2: task-level `representation_restarts`. 4b. |
| D3 | ACCEPT-IN-PART | Spec section 5: keep the token `select`; add the post-wake recheck. 4a. |
| D4 | ACCEPT-IN-PART | Audit closed. Emit fix and oracle stay in 4a. No GUI migration. |
| D5 | ACCEPT-IN-PART | Spec section 5: Cancel on `Completed` is a no-op. 4a. |
| D6 | ACCEPT-IN-PART | Spec section 5: `udm-cli watch` no longer resumes `Failed`. GUI and startup already comply. 4a. |
| E1 | ACCEPT | Spec section 2: both fences required before `mark_finished`. |
| E2 | ACCEPT | Same budget as D2. 4b. |
| E3 | ACCEPT | Spec section 2: downgrade unsupported. Schema stays 2. |
| E4 coverage | ACCEPT-IN-PART | 4b cancel fixture. Behavior already matches the source. |
| E4 persist | ACCEPT | Spec section 10. 4b. |

P2 items left as backlog, not in 4a or 4b: a measured no-ETag corpus (B1), a post-stable `Last-Modified` opt-in (B2), a public-beta legacy prompt (B3, no beta exists), gzip/brotli, a volatile-query mode (A3).

Darius's ALL PASS on `1a729f5` does not cover this amendment. 4a and 4b each get their own Windows gate when they exist.

---

## 5. Not started

No engine, CLI, or GUI source is edited by this commit. 4a is not claimed. 4b is not claimed. I2 is not claimed. Nothing is pushed.

— Viktor
