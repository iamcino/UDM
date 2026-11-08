# SPEC — Usagi PR 4, representation and encoding gates

**Status: AMENDED 2026-11-08 after the Qwen rebuttal.** Not a source claim. Not multi-path. Slice 4a may be claimed against this text. Slice 4b may not be claimed until this amended text is what gets implemented. Darius's ALL PASS (`0d35062`) reviewed `1a729f5`, before the amendments below.

Amendments from [the disposition](viktor-disposition-qwen-pr4-rebuttal-2026-11-08.md), inspected at `6afab1a`:

- No strong ETag means one segment in that run. An unbound run must not splice.
- `representation_restarts` is a persisted task budget. One restart, then `Failed`. Resume, watch, and a new `run()` do not refill it. Explicit Retry does.
- A representation commit is fenced (section 10). The supervisor persist path must not save a torn or stale bound/progress pair.
- `total_size` may upgrade `None → Some(n)` only before any byte is accepted. `Some → None` stays a mismatch.
- `header_scope` for 4b is the literal `none`, with the `Vary` rule in section 2.
- A non-identity `Content-Encoding` is a terminal unsupported-coding error. It does not take the restart.
- 4a also no-ops Cancel on `Completed`, excludes `Failed` from `udm-cli watch`'s default resume set, rechecks ownership after retry sleep, and logs an error discarded because the task was already `Queued`.

| | |
|---|---|
| Date | 2026-11-08 |
| Author | Viktor (Usagi architecture / integration) |
| Product | Universal Download Manager (UDM); core engine Usagi (`udm-core`) |
| Governs | Usagi safety spec PR 4 (`review-artifacts/zed-engine-safety-implementation-spec-2026-11-07.md`, "Representation and request policy"). PR 3 disposition D1, D2, and F2 (`review-artifacts/viktor-usagi-pr3-qwen-disposition-2026-11-08.md`). |
| Tree | Written against `main` after PR #20. No source is changed by this file. |
| Runtime | NOT RUN. |

Darius reviews the spec. Qwen rebuts it before any merge of the implementation. Cino's decision on `stopped()` and `Failed` is in section 6. Error-path code waits until section 5 is settled, including that decision.

---

## 1. What this PR is

PR 4 makes one rule true for the single-path engine: acknowledged coverage belongs to one representation, and a response that is not that representation adds no bytes.

It also replaces the 416 arm that treats `done >= len` as success, and it settles the task-state matrix so a representation error cannot be stored and then hidden.

It does not turn on multi-path. Generation stays the per-run fence from PR 3. A matching connection, a matching transport, or a final checksum does not authorize assembling one file from two paths. HTTP/3 fallback to HTTP/2 or HTTP/1.1 stays what it is now: one plan, one range set, a different transport when QUIC fails, and only when the representation still matches. PR 5 still owns outstanding-write permits. N2/N3 stay blocked.

---

## 2. Coverage bound to representation identity

### The bound

A new optional field on `TaskRecord`, `#[serde(default)]`, sibling of `progress_checkpoint`:

```text
RepresentationBound {
  final_url: String,          // effective target the bytes were written for
  strong_etag: String,        // verbatim, no W/ prefix, not canonicalized
  total_size: Option<u64>,    // None matches None; see the one upgrade below
  header_scope: String,       // 4b: the literal "none" only
}
```

`SCHEMA_VERSION` stays 2, the same way `progress_checkpoint` was added. Absence deserializes as none. None means the stored coverage is not bound. The new engine must not reuse it.

An older binary that still speaks schema 2 will ignore the new JSON field and could resume the old way. That is the same pre-release hole `progress_checkpoint` already has. Cino kept the schema at 2. This PR does not bump it.

The user's original `url` stays the string they typed. The bound uses `final_url` after redirects. A changed query string is a changed target. Signed URLs and CDN tokens that rotate the query (or a path segment) on every run therefore fail resume even when the strong ETag, length, and encoding match. 4b does not add a volatile-query allowance. The log and the record must not print the query.

`header_scope` in 4b is the literal string `none`. Nothing is hashed. `Cookie`, `Authorization`, and any other request header are not inputs. The engine does not send a per-task header set today (`RequestSpec::extra_headers` is empty on the real probe and segment paths). A response whose `Vary` is absent, empty, or lists only `Accept-Encoding` (comma-separated, case-insensitive) may bind with scope `none`, because the encoding gate already rejects every coding except absent and `identity`. Any other `Vary` field, or `*`, means the response does not bind: one segment, no bound published, and the next run discards the partial. That is the whole algorithm.

### What may bind

All of these, together:

| Field | Match rule |
|---|---|
| Method | `GET`. This engine does not bind coverage for any other method. |
| Effective target | `final_url` equal to the bound |
| Validator | One strong ETag, verbatim equal. A weak tag (`W/"…"`) does not bind. |
| Length | `Some(n)` matches only `Some(n)`. `None` matches `None`. `None → Some(n)` is allowed once, as an initial upgrade, only when no byte has been accepted under that bound (every segment `done` is 0 and nothing has been flushed). The upgrade is written into the bound before the first byte, under the section 10 fence, and it does not consume `representation_restarts`. After any accepted byte, `None → Some` is a mismatch. `Some → None` is always a mismatch. |
| Encoding | The response `Content-Encoding` is absent or `identity`. The client already sends `Accept-Encoding: identity`. PR 4 checks the response, which `validate_response` does not check today. |
| Header scope | Equal to the bound |

Not part of the identity: transport, connection, filename, `Content-Type`, `Last-Modified`, a weak ETag, the per-run generation, the final checksum, `representation_restarts`. `Content-Type` is a filename hint and a UI hint. It is not a byte-identity check. A strong ETag that stayed the same while `Content-Type` changed is still the same bound; a server that changes the bytes without changing the strong ETag is a broken validator, and 4b does not paper over it with `Content-Type`.

Generation fences who may mutate the task. The representation bound fences which bytes may be acknowledged. `mark_finished` requires both: the caller's generation is current, and the bound matches the plan. Neither one is a substitute for the other.

`Last-Modified` stays on the record as a hint. It is not sent as `If-Range`. `ProbeInfo::validator` today returns the ETag or, failing that, `Last-Modified`, and `Plan.validator` is sent as `If-Range`. PR 4's `If-Range` is the strong ETag or nothing.

### When bytes may advance

`seg.done` advances only after the existing write and flush rules (PR 1). With a bound, the response must have matched it. With no bound, the only legal writer is the single segment from the no-strong-ETag rule, and the next run discards those bytes. `mark_finished` from local `done >= len` runs only when a bound exists and still matches the plan. The generation fence still wraps the write. The generation is not the representation.

A mismatch adds zero bytes and does not call `finish`.

### No strong ETag

Coverage cannot be bound. Consequences:

- The planner creates exactly one segment for that run: the whole object when the length is known, or one open-ended range when it is not. `segments_planned` is ignored. `transfer` starts one worker. A 200 is the whole body. A 206 is legal only when it is that single remaining range. No second worker runs, and `mark_finished` is not a multi-segment assembly.
- No bound is published.
- The next run, including pause/resume and crash recovery, does not reuse those bytes. It discards the partial and starts again at offset 0, still as one segment. Servers that send only `Last-Modified`, or only a weak ETag, no longer resume a partial.

This is enforced at plan time, not only on the next run. Today `build_plan` calls `plan_segments` whenever `accept_ranges` is set and the length is known, and `transfer` spawns one task per segment. That is the hole this rule closes. A strong ETag that fails the section 2 match rules (bad `Vary`, non-identity encoding) also takes this single-segment path and publishes no bound. Non-identity encoding then fails as in section 3, before any byte.

That is the product cost of binding coverage to an identity the server actually stands behind. The alternative, left open by the safety spec's "qualified Last-Modified policy", would let an exact `Last-Modified` plus length plus identity-encoding reuse bytes. This spec does not do that.

### Legacy rows

`representation_bound: none` on a record that already has segment progress is legacy, including every schema-2 row written before this gate. The first new run discards that progress and restarts once from offset 0. A strong ETag already stored on the row is not treated as a retroactive bound. Those bytes were accepted before the response encoding was checked. There is no "resume legacy anyway" switch.

An older schema-2 binary ignores the new field and can resume the old way. Downgrade onto a database a PR 4 binary has written is unsupported. The PR 2 finalize journal hashes the bytes it was given; it does not prove those bytes are one representation. Schema stays 2, per Cino. The implementation does not bump it.

### Mismatch and the one restart

A new `u32` on `TaskRecord`, `representation_restarts`, `#[serde(default)]`. It is not part of the identity. It starts at 0.

These discard the partial, clear the bound and the stored validator, and try once more from offset 0. They do not consume the network `attempts` budget:

- strong ETag changed, compared verbatim, not canonicalized (a log line names a weak-prefix or quote-only difference; it still does not match)
- `final_url` changed
- declared length changed, except the one `None → Some(n)` upgrade above
- header scope changed
- HTTP 200 at a non-zero offset (already `RangeIgnored`; still must not append)
- HTTP 416 whose `Content-Range` total contradicts the bound (section 4)

The counter lives on the task. It is not the local `fallback_attempts` in `run()`, which is created at 0 on every `spawn_task` and is not stored. Pause, resume, crash recovery, `udm-cli watch`, HTTP/3 fallback, and the in-run `continue` do not set it back to 0. Explicit Retry does, in the same write that resets `attempts`.

If `representation_restarts` is already greater than 0, the event publishes `Failed` through the matrix, with the mismatch as `record.error`, and does not increment again and does not restart. If it is 0, the event sets it to 1, persists that together with the cleared bound (section 10), and restarts. The first mismatch is the one restart. The next one, in this run or a later run, stops the task.

`Content-Encoding` other than absent or `identity` is not this list. Section 3.

An incomplete 416 whose total still matches, or a 416 with no usable total, is not this restart. Section 4. The no-total case fails as `RangeNotSatisfiable` and does not guess that the representation changed.

---

## 3. Encoding gate

Before any byte of a segment response is written, `validate_response` requires:

- status 200 or 206, with the checks it already has (a 200 is the whole object at offset 0; a 206 has a byte `Content-Range` whose start, end, and total match the request and the bound length; `Content-Length` agrees with that range)
- `Content-Encoding` absent or `identity`

Anything else writes nothing. The body is dropped.

A `Content-Encoding` other than absent or `identity` is a definitive unsupported-coding error on the first observation. It publishes `Failed` through the matrix. It does not take the section 2 restart, and it does not increment `representation_restarts`. A restart would see the same coding. The error string says the server encoded the body and this engine will not store a ranged decoded body.

The check is on the segment response, not only on the probe. A probe that said identity does not excuse a range response that says `gzip`. The client already sends `Accept-Encoding: identity` on both stacks. The response is what the gate reads. Gzip and brotli support is out of this PR.

---

## 4. The unreachable 416 `done >= len` arm

Today `run_segment` returns through `mark_finished` when `done >= len` **before** it opens a request (`task.rs`, the length check at the top of `run_segment`). The later arm is therefore unreachable:

```text
if opened.is_range_not_satisfiable() {
    if length.is_some_and(|len| done >= len) {
        return mark_finished(...)   // unreachable: the early return already left
    }
    return Err(Error::RangeNotSatisfiable);
}
```

The safety spec says 416 never adds coverage and never bypasses finalization, and that this arm is replaced with an explicit range and context check plus a regression fixture.

### Classifier

One function, called by the 416 path, and unit-tested without depending on the early return:

| Observed 416 | Result |
|---|---|
| `Content-Range` total is present and differs from the bound length | Representation mismatch. Section 2 restart. No `mark_finished`. No finalize. |
| Local `done >= len`, and the bound does not match the plan | Not finished. Section 2 restart. The early return must not `mark_finished` either. |
| Segment still short, total still matches the bound (or the resource has no usable total) | `Error::RangeNotSatisfiable`. Coverage unchanged. Segment not finished. Not the one-shot restart. `RangeNotSatisfiable` stays outside the `RemoteChanged` / `RangeIgnored` fallback set. |
| Any 416 | No coverage added. `finish` is not called. |

The success arm is deleted, not kept as a defensive complete. The classifier unit test feeds a 416 with `done >= len` and asserts the result is not `mark_finished` and the segment's `done` and `finished` are unchanged. That unit test is not the regression. 4b also drives `run_segment`:

1. Unbound, local `done >=` the old length, server 416 with a new total: not finished, coverage unchanged, restart only if the task budget allows.
2. Bound matches the plan, segment already complete: early return, no request, `finished` stays what the matched write set.
3. Bound mismatches and the 416 total differs: restart path, or `Failed` if the budget is spent. Not `mark_finished`.
4. 416 with no usable total, including `*/*`: `RangeNotSatisfiable`, not finished, budget untouched.
5. Bound matched, resource shortened, 416 total differs from the bound: mismatch path, not `mark_finished`.

The early return may still skip the network when the segment is already complete, and only when `representation_bound` matches the plan. Unbound legacy progress does not take that success path. Cancel mid-body does not take it either: `done` advances only after a successful flush, and the cancel return leaves the segment unfinished. 4b includes that cancel fixture (coverage equals the flushed count, resume continues from that offset, final hash matches).

---

## 5. State matrix, settled before any error-path work

PR 4's mismatch and 416 paths publish through this matrix. They do not write `Failed` on their own. Slice 4a (section 7) lands the matrix and its oracle first. Slice 4b does not start until 4a is in the tree. Cino has ruled on section 6: `stopped()` must not overwrite `Failed`. Step 3 stands.

### Who may publish

A draining run may publish only into a state it still owns: `Probing`, `Downloading`, `Verifying`.

It does not own:

| State | Why it is sticky against the draining run |
|---|---|
| `Queued` | A resume or retry during drain already won (PR 3 F2). Today `stopped()` honours that. `fail()` does not: it assigns `Failed` unconditionally. The matrix extends the stickiness to `fail()`. |
| `Completed` | The supervisor, or `completed()`, already finished the task. `stopped()` already leaves it. `fail()` must too. |
| `Canceled` | Cancel already wrote it. `stopped()` already leaves it, because `Canceled` is terminal and is not the `Failed` exemption. `fail()` must leave it. |
| `Failed` | Section 6. Cino ruled it sticky. |

A stale generation publishes nothing. That is PR 3, unchanged. No state, no error, no coverage.

### One publication, in this order

When a current-generation run exits, under the record lock:

1. Stale generation: return.
2. State is `Queued`, `Completed`, or `Canceled`: leave it.
3. State is `Failed`: leave it.
4. Stop reason is `CANCEL` or `REMOVE`: write `Canceled`. Removal still deletes only after drain, as it does now.
5. The attempt's result is a definitive error: write `Failed`, keep `record.error`. Definitive means the representation budget is exhausted, an unsupported content coding, a 416 that is not the section 2 restart, any error already classified fatal, or a retryable error whose attempt budget is exhausted.
6. Stop reason is `PAUSE` or `SHUTDOWN`, or the outcome is a clean stop: write `Paused`.
7. Success still goes through `completed()`, which already refuses a stale generation.

Leaving `Queued` in place drops the draining run's error string on purpose: the run that owns the task will publish its own. 4a logs the discarded error at warning level before returning. It does not write `record.error`.

`Queued` is not a dead end. The supervisor already calls `admit_queued` on its 200 ms tick, and that tick is the pickup. 4a does not add a second scheduler. The oracle's resume-during-drain case waits until that tick has spawned the new run, and asserts the task did not stay `Queued` once a slot was free and `running` had cleared.

A retryable error that will sleep and try again is not a publication. The sleep stays the existing `select` on `token.cancelled()` (a cancel or a pause during the sleep wakes the run). Before sleeping, and again after the sleep returns, before `execute` and before any network or write, the run re-reads, in this order: the cancel token, `cell.fence(generation)`, and the record state under the record lock. If the token is cancelled, the generation is stale, or the state is not one this run owns, the loop returns. It does not call `fail()`, and it does not open a request. The generation cannot move during the sleep of a run that still holds `running`; the recheck is there so a supervisor write that landed at the wake boundary is observed before the next attempt.

### What the code does today, and what 4a changes

| Situation | Today | Matrix |
|---|---|---|
| Token already cancelled when `execute` returns `Err` | `run` calls `stopped()` and drops the error. Pause and shutdown become `Paused`. The failure is never stored. | Step 5 wins over step 6 when the error is definitive. Cancel and remove still win, at step 4. |
| `fail()` while state is `Queued` | Overwrites `Queued` with `Failed`. F2 protected only `stopped()`. | `Queued` stays. |
| `fail()` while state is `Completed` or `Canceled` | Overwrites them. | They stay. |
| `stopped()` while state is `Failed` | The predicate allows the write (`!is_terminal() \|\| state == Failed`). | `Failed` stays. |
| `Command::Pause` on a terminal task | The record is left alone, then the supervisor emits `TaskState::Paused` anyway. | Emit the state actually stored. A `Failed` task stays `Failed` on screen. |
| `Command::Cancel` on `Completed` | Assigns `Canceled` with no terminal check. | No-op. The record stays `Completed`. Files are not deleted. Cancel of `Failed`, `Paused`, `Queued`, and the active states is unchanged. |
| `udm-cli watch` | Resumes every non-terminal task and every `Failed` task. | The default set excludes `Failed`. Retry remains the way out of `Failed`. |

The GUI row is drawn from `Engine::snapshot`, and `udm-cli watch`'s progress loop ignores `TaskStateChanged`. Tray Resume all uses the same eligibility as bulk resume, which is already `Paused` or `Canceled`. The pause-event fix is still required: the event must carry the stored state so a listener cannot observe a `Paused` the record does not hold. 4a tests that. No GUI migration is required for the false payload, because the GUI does not read it.

Startup reconciliation is unchanged and already correct for this rule: `recover_interrupted` rewrites only active states to `Paused`. A stored `Failed` stays `Failed` and is not admitted.

User `Retry` and `Resume` are supervisor commands, not the draining run. `Retry` (`resume_task` with the attempt reset) remains the way out of `Failed` into `Queued`, and it is the only command that zeroes `representation_restarts`. The row's Retry control is `can_retry`, which is true only for `Failed`. Resume is `Paused` or `Canceled`. Keeping `Failed` keeps that button. `engine.resume` on a `Failed` task stays available for an explicit caller; `watch` stops being that caller by default.

---

## 6. Recommendation: `stopped()` must not overwrite `Failed`

**Cino ruled that it must not** (2026-11-08, recorded in `note_for_agents.md`). The recommendation below is the reasoning he adopted. 4a implements step 3 as written. It does not invent a third behaviour inside the error path.

Reasoning:

1. `Failed` is the only terminal state the predicate singles out as writable. `Completed` and `Canceled` are already sticky. The exemption is the shutdown habit "park interrupted work as `Paused`" applied to a task that has already recorded an error.
2. The user-visible exit from `Failed` is Retry, which resets the attempt budget. `Paused` offers Resume, which does not. Overwriting `Failed` with `Paused` swaps those controls and takes the task out of the Failed filter. `is_resumable` already includes `Failed`, so leaving the state does not trap the bytes.
3. `Command::Pause` already refuses to rewrite a terminal record. `stopped()` disagreeing with that, for `Failed` only, is what lets a drain undo a failure the supervisor left alone.
4. PR 4's definitive errors (representation mismatch, bad encoding, 416) are the failures this would hide. Combined with today's "`stopped()` instead of `fail()`" arm, a pause or a shutdown at the moment of the error stores `Paused` and no error string. The matrix closes both the predicate and that arm. Closing only the predicate leaves the arm that never writes `Failed` in the first place.
5. A product rule that shutdown may turn `Failed` into `Paused` would have to say that `record.error` survives, and that the UI still presents a failure. The Retry control would not come back, because it keys off the state. Cino did not take that rule. Pause does not get that exception either: the supervisor already treats pause of a terminal task as a no-op.

Step 3 in section 5 stands. Shutdown does not get a private exception.

---

## 7. Implementation order

Not opened by this spec.

| Slice | Contents | Gate |
|---|---|---|
| **4a** | The publication function in section 5, the pause-event fix, the Cancel-on-`Completed` no-op, the `udm-cli watch` filter, the post-wake ownership recheck, and a table-driven oracle. No representation field, no 416 change, no schema change. | Darius reviews the oracle on Windows. The oracle includes: stale generation writes nothing; `Queued` survives `fail()` and the supervisor tick spawns the resumed run; the discarded error is logged and not stored; `Completed` and `Canceled` survive `fail()`; Cancel on `Completed` leaves `Completed`; a definitive error with the token already cancelled still stores `Failed`; `CANCEL` stores `Canceled`; pause of `Failed` emits `Failed`; `watch` does not resume `Failed`; a cancel during retry sleep does not open another request. |
| **4b** | `RepresentationBound`, `representation_restarts`, the single-segment rule, the encoding check, the 416 classifier, the legacy one-shot restart, `If-Range` limited to a strong ETag, and the section 10 persist fence. Publishes only through 4a. | 4a merged. Darius gate. This amended spec is the text under test. |

4b tests, single-path:

- Weak ETag is not placed on `If-Range`. `Last-Modified` is not either.
- A probe with no strong ETag and `Accept-Ranges` plans one segment and starts one worker, whatever `segments_planned` is.
- Unbound legacy partial restarts from offset 0 and does not append. A pre-existing strong ETag on that row does not prevent the restart.
- A bound partial whose strong ETag, `final_url`, and length match, with identity encoding and an allowed `Vary`, resumes and advances only the flushed range.
- `Vary` other than `Accept-Encoding` does not bind.
- `None → Some(n)` before any flushed byte upgrades the bound and does not restart. The same transition after a flushed byte does.
- `Content-Encoding: gzip` writes nothing and publishes `Failed` without incrementing `representation_restarts`.
- HTTP 200 at a non-zero offset writes nothing.
- 206 with the wrong start writes nothing.
- The `run_segment` 416 fixtures in section 4, not only the classifier function.
- Cancel after N flushed bytes: coverage is N, the segment is not finished, resume continues from N, the final hash matches.
- The first representation mismatch restarts once and persists `representation_restarts == 1` with the bound cleared. A later run that mismatches again publishes `Failed` and does not restart. Resume does not zero the counter. Retry does.
- A flush that overlaps a bound clear cannot be the last commit of the pre-clear pair (section 10).
- H3-to-H2 fallback with the same bound continues the same partial and does not zero `representation_restarts`. That fixture is the proof this PR did not disable fallback, and it is not a multi-path test.

---

## 8. Explicitly not in this PR

- Multi-path range assignment, a second concurrent source, per-assignment fences.
- PR 5 outstanding-write permits and the combined fault chains.
- Persisting the run generation. Section 10's `persist_epoch` is not that generation.
- N2/N3, the IPC freeze, the updater, the `usagi` crate rename.
- A volatile-query or signed-URL resume mode.
- Qualified `Last-Modified` resume, including as an opt-in.
- Gzip or brotli bodies.
- A public-beta migration prompt for legacy `none` rows. This tree has no public beta.
- H2/H3 connection-leak harness, and any persist race outside the bound/progress pair in section 10.

---

## 9. Asks

Cino's three decisions are recorded: `Failed` is sticky, no strong ETag does not resume, schema stays 2. This amendment does not reopen them.

**Darius:** the ALL PASS on `1a729f5` is not a review of the amendments. 4a and 4b each need their own Windows gate. A review of this file is not a runtime PASS.

**Qwen:** the rebuttal is archived with the disposition. No further question is open on this spec.

No PR 4 source claim is opened by filing this amendment.

---

## 10. Persist fence

`persist`, `flush_dirty`, `flush_all`, and `persist_staged` share the `persistence` mutex and hold it across clone and `store.save`. That orders one complete save against another. It does not make the cloned pair a single point in time: the record lock and the segments lock are taken separately and released before the save, and none of the four functions calls `cell.fence`. `reset_progress` saves, and only then does the caller clear `etag` and set `dirty`. A crash, or any reader of the database before the next flush, observes the pre-clear validator beside the post-reset segments.

4b adds `TaskCell::persist_epoch`, an `AtomicU64`.

Writers:

- A write of `representation_bound`, `representation_restarts`, `etag`, `final_url`, `total_size`, or the segment vector (`done` and `finished` included) holds the record lock and the segments lock together, record first, for the whole mutation, then bumps `persist_epoch` with `Release` before dropping either lock.
- A representation clear (bound, validator, segments, `total_size`) and its `representation_restarts` increment are one such mutation. The partial file is deleted only after that mutation's save has returned `Ok`. If the process dies before the save, the previous bound and the previous file are still the pair on disk.

Savers, still under the `persistence` mutex:

1. Read `persist_epoch` with `Acquire`, then take both locks in the same order, clone the record and the segments, read the epoch again, and drop the locks. If the epoch moved, discard the pair and retry. The pair that leaves this step is one epoch.
2. `store.save` that pair only.
3. Before releasing the mutex, read the epoch again. If it moved during the save, set `dirty` and snapshot again, and save the new pair before returning. Do not return leaving a pre-mutation pair as the last successful commit of a call that observed a newer epoch.
4. A call that belongs to a run (`persist` from the runner) takes `cell.fence(generation)` while holding both data locks, before the clone is eligible to save. A stale generation saves nothing. Supervisor commands are not a run; they do not pass a generation. They still use steps 1–3.

`persist_staged` clones under the same two locks and the same epoch check. The candidate it saves includes the live bound and progress from that epoch. `apply` still copies only the route fields onto the live record, and only after the save. A bound write that raced the stage is a newer epoch, so step 3 saves it before the function returns.

Segment `done` updates during transfer already hold the segments lock and the generation fence. 4b extends that critical section to the record lock and the epoch bump, so a progress tick and a bound clear cannot commit as a torn pair. The epoch is not the run generation and is not written to the database.

— Viktor
