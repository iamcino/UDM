---
name: range-continuation
description: Check bounded HTTP segment continuation after a capped 206 response.
---

A server can return a correct prefix of a requested interval. Treating every shorter end as invalid rejects usable coverage. Treating response EOF as segment EOF can instead publish missing bytes.

For bounded GETs, require the same strong validator, URL, scope and total, the exact next offset, and an end within the allocation. Verify body framing and flush before reopening the suffix with If-Range. Keep probes and open-ended transfers exact. Never advance on an invalid header or complete on a truncated body.

Run the range250 tests against a real loopback origin on the base and candidate. Check the second Range and If-Range, file bytes and finished state. Distinguish a fixture match from field attribution. Record actual concurrent sockets separately from configured segments.

Windows text edits can encode UTF-8 comments as CP1252 and break rustc. Preserve unchanged bytes and decode every changed source blob as strict UTF-8 before pushing.

An allocation check before the initial request bypasses the stale-worker write test. Keep initial write fences intact and check again before reopening the suffix. Include s1_stale_allocation_refuses_file_and_both_coverage_writes in the regression run.
