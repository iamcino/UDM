# Codex implementation handoff: R5-R8

Status: implementation complete; independent Antigravity review pending. Local only.

## Changes to review

- R5: transfer errors prevent finalization even when byte counters reach the planned size. Finite segment checkpoints retain one byte until validated EOF; exact flush-boundary success has a positive test.
- R6: validate 200/206 headers before writing. A 206 requires a satisfied, correctly bounded Content-Range; response length and Content-Length must agree. Reject extra body bytes and incomplete responses.
- R7: retain legacy partial filenames with exclusive task ownership. Resume only unambiguous persisted owners; preserve stray files and ambiguous legacy claims. A different task cannot open or delete another task's partial. Removal waits for the worker's final persistence, and a persistence gate prevents stale snapshots from resurrecting deleted records.
- R8: one protocol restart is independent of ordinary network retry budget. Repeated protocol failure is fatal; max_retries=0 still permits one restart, and max_retries=1 still permits a subsequent transient retry.

## Verification

`cargo test -p udm-core --locked --offline`: PASS, 72 tests (53 unit, 1 checksum e2e, 9 integrity boundaries, 3 privacy, 6 earlier integrity regressions). Full output: `r5-r8-tests.log`.

The nine new loopback cases cover malformed range headers, extra bytes after a 1 MiB flush, fallback followed by 503, repeated fallback failure, duplicate removal and owner resume, ambiguous legacy ownership, stray partial preservation, stalled-worker removal, and valid EOF at an exact flush boundary. Unit tests also cover legacy removal, exclusive creation, and stale persistence after removal.

Commit: `856c009f54a2db0fccb00e37418401f1f7e45c36`. Working tree clean; main ahead origin/main by five commits; no push.

Windows native MSVC release build PASS (exit 0), final source, `--release --target x86_64-pc-windows-msvc --no-default-features -p udm-gui -p udm-cli --locked --offline`. Log: `r5-r8-windows-build.log`.

Native release CLI PASS: 2,097,169-byte loopback payload, four requested segments (effective count subject to minimum segment size), expected SHA256 and independent digest both `b057f26faa652e9916aa08eed7e50906151f83de0e878173e9d06e359c0dd75e`. Log: `r5-r8-cli.log`; reproducible script: `verify-cli-r5-r8.ps1`.

Final GUI release opened using isolated copied fixture DB `gui-r5-r8`, screenshot visually inspected through computer-use: completed/paused/failed rows, storage and DB status rendered. Alt-F4 exited cleanly; log contains engine stopped and udm stopped. At roughly 960px width, filenames truncate and row actions have low contrast: retain as GUI follow-up, not an engine acceptance claim. Native screenshot inspection replaces unavailable Linux Xvfb for this session; no screenshot file was exported.

Candidate: `udm-artifacts/review-candidate/udm-0.1.0-review-856c009-portable.zip`, outside Git. Existing stable-named portable ZIP preserved. Contains GUI, CLI, portable marker, license, privacy notice and BUILD.txt with binary SHA256. ZIP SHA256: `e8ee58c1c1232b10ec8859b394409a0c38a2a404ff8fc95f3111fbf0c6770a1e`. PE signature and x64 machine verified for both binaries; GUI stack reserve 8 MiB and embedded Common-Controls/asInvoker strings verified. This is marker inspection, not full resource-tree validation. Package log: `r5-r8-package.log`.

## Requested independent review

1. Inspect response validation against actual HTTP range semantics, including unknown totals and intentionally unsupported shortened partial ranges.
2. Check segment done/finished/received consistency through cancellation, failed flush, retry and restart. Reproduce R5/R6 using independent server responses.
3. Check ownership lifecycle across load, new task, duplicate destination, reset, completion, removal and ambiguous legacy data. Verify no unrelated file is deleted.
4. Inspect lock ordering for persistence, cells, records, segments and ownership; reproduce delayed removal and shutdown races.
5. Confirm retry accounting with 0/1 budgets and repeated protocol failures.
6. Review native release smoke results and run the available Windows scenarios before acceptance. Record findings in a separate Markdown file; coordinate ownership before changing source.

## Explicit limits

Flush means OS-accepted bytes; this is not power-loss durability proof. Ownership is local to one engine/data directory, not a cross-process filesystem lock for separate databases. Ambiguous legacy files are preserved and require explicit resolution. Pending removal intent is in memory: killing the process mid-removal can retain a paused task on restart. No H3 matrix, full DPI matrix, Linux/Xvfb or GNU Windows cross-toolchain validation is claimed. No stable release or push is authorized by this handoff.
