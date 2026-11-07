# SPEC — Usagi PR 4, representation and encoding gates

**Status: SPEC FOR DARIUS REVIEW AND THE QWEN REBUTTAL LOOP.** Not accepted. Not a source claim. Not multi-path.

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
  strong_etag: String,        // verbatim, no W/ prefix
  total_size: Option<u64>,    // None is an identity, not a wildcard
  header_scope: String,       // "none", or a non-secret scope id
}
```

`SCHEMA_VERSION` stays 2, the same way `progress_checkpoint` was added. Absence deserializes as none. None means the stored coverage is not bound. The new engine must not reuse it.

An older binary that still speaks schema 2 will ignore the new JSON field and could resume the old way. That is the same pre-release hole `progress_checkpoint` already has. Default: do not bump. If Cino wants those binaries locked out, the implementation claim bumps the schema to 3 and refuses the newer file. That bump is not the default.

The user's original `url` stays the string they typed. The bound uses `final_url` after redirects. A changed query string is a changed target. The record does not store header secrets, and the log does not print them. Empty extra headers are the scope `none`.

### What may bind

All of these, together:

| Field | Match rule |
|---|---|
| Method | `GET`. This engine does not bind coverage for any other method. |
| Effective target | `final_url` equal to the bound |
| Validator | One strong ETag, verbatim equal. A weak tag (`W/"…"`) does not bind. |
| Length | `Some(n)` matches only `Some(n)`. `None` matches only `None`. A length that appears later is a different representation. |
| Encoding | The response `Content-Encoding` is absent or `identity`. The client already sends `Accept-Encoding: identity`. PR 4 checks the response, which `validate_response` does not check today. |
| Header scope | Equal to the bound |

Not part of the identity: transport, connection, filename, `Content-Type`, `Last-Modified`, a weak ETag, the per-run generation, the final checksum. `Content-Type` is a filename hint. Qwen may argue it belongs in the tuple; the spec leaves it out so a type-only change does not discard a strong-etag match.

`Last-Modified` stays on the record as a hint. It is not sent as `If-Range`. `ProbeInfo::validator` today returns the ETag or, failing that, `Last-Modified`, and `Plan.validator` is sent as `If-Range`. PR 4's `If-Range` is the strong ETag or nothing.

### When bytes may advance

`seg.done` advances only for bytes from a response that matched the bound, and only after the existing write and flush rules (PR 1). `mark_finished` from local `done >= len` runs only when that bound still matches the plan. The generation fence still wraps the write. The generation is not the representation.

A mismatch adds zero bytes and does not call `finish`.

### No strong ETag

Coverage cannot be bound. Consequences, which Cino can amend:

- A run with no partial yet downloads normally and publishes no bound.
- The next run, including pause/resume and crash recovery, does not reuse those bytes. It takes the existing one-shot full-body restart: discard the partial, one segment, offset 0. Servers that send only `Last-Modified`, or only a weak ETag, no longer resume a partial.
- Inside the run that is already transferring, workers finish. The restart rule applies when a new run starts.

That is the product cost of binding coverage to an identity the server actually stands behind. The alternative, left open by the safety spec's "qualified Last-Modified policy", would let an exact `Last-Modified` plus length plus identity-encoding reuse bytes. This spec does not do that.

### Legacy rows

`representation_bound: none` on a record that already has segment progress is legacy, including every schema-2 row written before this gate. The first new run discards that progress and restarts once from offset 0. A strong ETag already stored on the row is not treated as a retroactive bound. Those bytes were accepted before the response encoding was checked.

### Mismatch and the one restart

These take the existing `RemoteChanged` / `RangeIgnored` restart (once per run, does not consume the network retry budget, clears the old validator, no append):

- strong ETag changed
- `final_url` changed
- declared length changed, including unknown becoming known
- `Content-Encoding` other than absent or `identity`
- header scope changed
- HTTP 200 at a non-zero offset (already `RangeIgnored`; still must not append)
- HTTP 416 whose `Content-Range` total contradicts the bound (section 4)

A second mismatch in the same run publishes through the matrix. It does not loop the restart.

An incomplete 416 whose total still matches is not this restart. Section 4.

---

## 3. Encoding gate

Before any byte of a segment response is written, `validate_response` requires:

- status 200 or 206, with the checks it already has (a 200 is the whole object at offset 0; a 206 has a byte `Content-Range` whose start, end, and total match the request and the bound length; `Content-Length` agrees with that range)
- `Content-Encoding` absent or `identity`

Anything else writes nothing. The body is dropped. Publication follows section 5.

The check is on the segment response, not only on the probe. A probe that said identity does not excuse a range response that says `gzip`.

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

The success arm is deleted, not kept as a defensive complete. The regression fixture feeds a 416 into the classifier with `done >= len` and asserts the result is not `mark_finished` and the segment's `done` and `finished` are unchanged.

The early return may still skip the network when the segment is already complete, and only when `representation_bound` matches the plan. Unbound legacy progress does not take that success path.

---

## 5. State matrix, settled before any error-path work

PR 4's mismatch and 416 paths publish through this matrix. They do not write `Failed` on their own. Slice 4a (section 7) lands the matrix and its oracle first. Slice 4b, the representation work, does not start until 4a is in the tree and Cino has ruled on section 6.

### Who may publish

A draining run may publish only into a state it still owns: `Probing`, `Downloading`, `Verifying`.

It does not own:

| State | Why it is sticky against the draining run |
|---|---|
| `Queued` | A resume or retry during drain already won (PR 3 F2). Today `stopped()` honours that. `fail()` does not: it assigns `Failed` unconditionally. The matrix extends the stickiness to `fail()`. |
| `Completed` | The supervisor, or `completed()`, already finished the task. `stopped()` already leaves it. `fail()` must too. |
| `Canceled` | Cancel already wrote it. `stopped()` already leaves it, because `Canceled` is terminal and is not the `Failed` exemption. `fail()` must leave it. |
| `Failed` | Section 6. Recommended: sticky. This is the cell Cino decides. |

A stale generation publishes nothing. That is PR 3, unchanged. No state, no error, no coverage.

### One publication, in this order

When a current-generation run exits, under the record lock:

1. Stale generation: return.
2. State is `Queued`, `Completed`, or `Canceled`: leave it.
3. State is `Failed`: leave it, if Cino accepts section 6. If Cino rejects section 6, this step is the exception he writes down, and it is implemented in that form rather than as a special case inside the 416 path.
4. Stop reason is `CANCEL` or `REMOVE`: write `Canceled`. Removal still deletes only after drain, as it does now.
5. The attempt's result is a definitive error: write `Failed`, keep `record.error`. Definitive means a representation or encoding mismatch, 416, or any error already classified fatal, or a retryable error whose attempt budget is exhausted.
6. Stop reason is `PAUSE` or `SHUTDOWN`, or the outcome is a clean stop: write `Paused`.
7. Success still goes through `completed()`, which already refuses a stale generation.

A retryable error that will sleep and try again is not a publication. Before it sleeps it re-reads the state. If the state is no longer one the run owns, the loop stops and does not call `fail()`.

### What the code does today, and what 4a changes

| Situation | Today | Matrix |
|---|---|---|
| Token already cancelled when `execute` returns `Err` | `run` calls `stopped()` and drops the error. Pause and shutdown become `Paused`. The failure is never stored. | Step 5 wins over step 6 when the error is definitive. Cancel and remove still win, at step 4. |
| `fail()` while state is `Queued` | Overwrites `Queued` with `Failed`. F2 protected only `stopped()`. | `Queued` stays. |
| `fail()` while state is `Completed` or `Canceled` | Overwrites them. | They stay. |
| `stopped()` while state is `Failed` | The predicate allows the write (`!is_terminal() \|\| state == Failed`). | Recommended: `Failed` stays. |
| `Command::Pause` on a terminal task | The record is left alone, then the supervisor emits `TaskState::Paused` anyway. | Emit the state actually stored. A `Failed` task stays `Failed` on screen. |

`Command::Cancel` today assigns `Canceled` with no terminal check, including over `Completed`. That behaviour is out of this PR. The matrix above binds the draining run and the error publication. It does not reopen cancel-of-completed.

User `Retry` and `Resume` are supervisor commands, not the draining run. `Retry` (`resume_task` with the attempt reset) remains the way out of `Failed` into `Queued`. The row's Retry control is `can_retry`, which is true only for `Failed`. Resume is `Paused` or `Canceled`. Keeping `Failed` keeps that button.

---

## 6. Recommendation: `stopped()` must not overwrite `Failed`

**Viktor's recommendation: it must not.** Cino decides at the morning review. The implementation uses his ruling and does not invent a third behaviour inside the error path.

Reasoning:

1. `Failed` is the only terminal state the predicate singles out as writable. `Completed` and `Canceled` are already sticky. The exemption is the shutdown habit "park interrupted work as `Paused`" applied to a task that has already recorded an error.
2. The user-visible exit from `Failed` is Retry, which resets the attempt budget. `Paused` offers Resume, which does not. Overwriting `Failed` with `Paused` swaps those controls and takes the task out of the Failed filter. `is_resumable` already includes `Failed`, so leaving the state does not trap the bytes.
3. `Command::Pause` already refuses to rewrite a terminal record. `stopped()` disagreeing with that, for `Failed` only, is what lets a drain undo a failure the supervisor left alone.
4. PR 4's definitive errors (representation mismatch, bad encoding, 416) are the failures this would hide. Combined with today's "`stopped()` instead of `fail()`" arm, a pause or a shutdown at the moment of the error stores `Paused` and no error string. The matrix closes both the predicate and that arm. Closing only the predicate leaves the arm that never writes `Failed` in the first place.
5. A product rule that shutdown may turn `Failed` into `Paused` would have to say that `record.error` survives, and that the UI still presents a failure. The Retry control would not come back, because it keys off the state. That rule is available to Cino. It is not the recommendation. Pause does not get that exception either way: the supervisor already treats pause of a terminal task as a no-op.

If Cino's ruling is "it must not", step 3 in section 5 stands. If his ruling is that shutdown may overwrite, he names that stop reason and what the UI shows, and 4a implements that sentence. Representation code still waits for the ruling.

---

## 7. Implementation order

Not opened by this spec.

| Slice | Contents | Gate |
|---|---|---|
| **4a** | The publication function in section 5, the pause-event fix, and a table-driven oracle. No representation change, no 416 change, no schema change. | Cino's section 6 ruling. Darius reviews the oracle on Windows. The oracle includes: stale generation writes nothing; `Queued` survives `fail()`; `Completed` and `Canceled` survive `fail()`; a definitive error with the token already cancelled still stores `Failed` under the recommendation; `CANCEL` stores `Canceled`; pause of `Failed` emits `Failed`. |
| **4b** | `RepresentationBound`, the encoding check, the 416 classifier, the legacy one-shot restart, `If-Range` limited to a strong ETag. Publishes only through 4a. | 4a merged. Darius gate. Qwen rebuttal of this spec completed before merge of 4b. |

4b tests, single-path, one run:

- Weak ETag is not placed on `If-Range`. `Last-Modified` is not either.
- Unbound legacy partial restarts from offset 0 and does not append. A pre-existing strong ETag on that row does not prevent the restart.
- A bound partial whose strong ETag, `final_url`, and length match, with identity encoding, resumes and advances only the flushed range.
- `Content-Encoding: gzip` writes nothing.
- HTTP 200 at a non-zero offset writes nothing.
- 206 with the wrong start writes nothing.
- The 416 classifier fixture in section 4: no coverage, no `finished`, no finalize.
- A second mismatch in the same run does not restart again; it publishes `Failed` (under the recommendation) and the error string is the mismatch.
- H3-to-H2 fallback with the same bound continues the same partial. That fixture is the proof this PR did not disable fallback, and it is not a multi-path test.

---

## 8. Explicitly not in this PR

- Multi-path range assignment, a second concurrent source, per-assignment fences.
- PR 5 outstanding-write permits and the combined fault chains.
- Persisting the run generation.
- N2/N3, the IPC freeze, the updater, the `usagi` crate rename.
- The partial-cancel coverage oracle and the stale-snapshot persist oracle from the PR 3 backlog. They stay open. 4a does not claim to close them.
- Cancel of an already `Completed` task.

---

## 9. Asks

**Cino**, at the morning review:

1. May `stopped()` overwrite `Failed`? Recommendation: no. Section 6.
2. Confirm the resume cost in section 2: without a strong ETag, the next run discards the partial and starts at offset 0. Last-Modified does not bind.
3. Confirm schema stays at 2, accepting the old-binary hole, or order a bump to 3.

**Darius:** review this spec before any PR 4 source claim. When 4a exists, the oracle is the Windows gate for the matrix. A review of this file is not a runtime PASS.

**Qwen:** rebut the identity tuple, the decision that `Last-Modified` and weak ETags do not bind, the legacy `none` rule, the 416 classifier, and the matrix including the Failed recommendation. Generation-per-run is not offered as a multi-path fence.

No PR 4 source claim is opened by filing this spec.

— Viktor
