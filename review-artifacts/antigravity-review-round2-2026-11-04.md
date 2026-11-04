# Independent review round 2 — c3176e8 and b7fff2e

Reviewer: Codex. Date 2026-11-04. Head b7fff2e, main ahead origin/main 4.
Disposition: **Changes requested for remaining core edge cases.**

## What is now verified

- Ran full core suite independently: 60 tests passed (50 unit + 1 checksum e2e
  + 3 privacy + 6 integrity regressions).
- Both GUI compilation paths pass: generated bindings and default .slint build.
- Original R1 small oversized 200/206 cases now fail rather than silently truncate.
- Original R2 never-started task no longer deletes an unowned *final* file.
  New UI also hides Delete File for incomplete tasks.
- Original R3 max_retries=0 Range fallback works and is bounded.
- Supplied preview PNG was inspected directly: Open, Folder and multiplication
  sign Remove control are visible, confirming original R4 in that captured layout.
  This is review of supplied screenshot, not a new live/DPI matrix test.

These are real improvements. The remaining cases below are incompletely addressed
invariants and preexisting gaps revealed by extended tests, not a claim every
defect was introduced by the latest commits.

## Remaining findings (experimentally reproduced)

### R5 — P1: response error after full flush is ignored

Location: `udm/crates/core/src/engine/task.rs:487-489`.

Server HEAD advertises 1 MiB. GET returns 206 with matching Content-Range and
chunked encoding. It sends exactly 1 MiB, waits 400 ms, then sends an extra byte.
The 1 MiB checkpoint advances seg.done to the planned length. The new segment
worker detects the extra body as an error, but transfer checks all_done first
and returns success even though its collected errors are nonempty. Task reports
Completed and discards the trailing byte.

Required: completion cannot override a protocol/IO/worker error based on byte
counters alone. Ensure every worker ended successfully with a valid response
before finalization. Add coverage at and around the flush threshold; the current
8-byte regression only tests pre-checkpoint behavior.

### R6 — P1: malformed 206 without Content-Range can corrupt resumed file

Location: `udm/crates/core/src/engine/task.rs:575-576`.

Seed valid prefix ABCD, done=4/8. Request is bytes=4-7. Server returns 206 with
Content-Length 4 but omits Content-Range and sends ABCD. The optional if-let
skips all range validation; engine writes at offset 4 and reports Completed
with ABCDABCD. No trusted expected checksum was supplied.

Required: for the supported single byte-range response, require a valid
Content-Range with checked unit/start/end/total before any file write. Missing
or malformed metadata must not silently bypass the validation. Use a typed
validation result so all completion/error paths share the same requirements.

### R7 — P1: .part ownership still depends only on filename

Location: `udm/crates/core/src/engine/mod.rs:1051-1052`, with
`udm/crates/core/src/store/records.rs` part_path naming.

Create paused task A targeting shared.bin and its partial bytes at
shared.bin.udm.part. Create paused task B targeting the same filename. Remove B
with delete_files=false (Remove from List). Default delete_part_on_remove=true
deletes the shared .part, although A still exists and B never wrote the file.

The new is_completed guard correctly protects final files for unstarted tasks,
but does not establish ownership of partial files. Required: unique task-owned
temp identity and collision handling before file operations, or enforce exclusive
destination ownership. Plan migration for legacy .part filenames, preserve
upgrading users' resume data, and test duplicate task removal and concurrent writes.

### R8 — P2: protocol recovery still consumes ordinary retry allowance

Location: `udm/crates/core/src/engine/task.rs:87` and `:123`.

With max_retries=1: first GET ignores resumed Range; protocol fallback proceeds.
Fallback GET then returns the first transient HTTP 503. Task immediately Failed
with attempts=2; the configured one network retry never occurs. fallback_attempts
limits protocol recovery, but the same attempt variable is incremented for both
categories. This does not implement the claimed independent retry budgets.

Required: distinguish ordinary network retry count from protocol recovery in
both enforcement and logging/persisted state; test recovery -> 503 -> success,
max_retries=0, and repeated protocol failures with a strict bound.

## Reproduction harness

Retained outside Git: `review-artifacts/review_round2.rs`.
It includes helpers from `review-artifacts/review_followup.rs`.

```powershell
Copy-Item ..\review-artifacts\review_round2.rs crates\core\tests\review_round2.rs
cargo test -p udm-core --test review_round2 --locked --offline round2_ -- --nocapture
Remove-Item -LiteralPath crates\core\tests\review_round2.rs
```

Observed output: 4 cases passed, 5 older included cases filtered out, 1.78 s.
The 4 audit assertions EXPECT THE OBSERVED DEFECTS; their passing confirms the
findings and is not a correctness gate. All files/DBs are disposable temp data,
HTTP connects only to 127.0.0.1. The copied integration test was removed afterward.

## Boundaries and handoff

No application edits in this review, no new commit or push. Working tree clean.
No new live GUI session, release/cross-build, manifest extraction, power-loss
test, H3/proxy endpoint matrix or full DPI validation performed. build.rs resource
discovery is compilation-tested here; its claim of always embedding a correct
manifest is not certified (failure still warns and continues).

Original findings now have targeted passing tests, but full ownership/response
invariants remain open. Codex should own R5/R6/R7 core design and fixes, with
Antigravity reviewing Codex-authored changes. R8 is smaller but requires an
explicit persisted retry semantics decision. One source writer at a time.
