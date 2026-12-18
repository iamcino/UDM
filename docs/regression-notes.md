# Regression notes

Hard-won failure modes behind existing tests. Each section records why a
check exists, so a future refactor does not quietly remove the protection
while keeping the test green.

## Browser-handoff geometry (Add Download and Detail windows)

Slint can expand an icon button beyond its preferred width when a row has
spare space. Hidden text can still occupy layout space and displace the
glyph. Constrain compact actions to their slot and collapse the hidden
label. Sweep real clicks across Copy URL and check its callback, including
both edges (UX-TARGET-01).

A shared label floor plus the row gap can push values too far right. Long
translations can also exceed that floor. Keep intrinsic text fitting, use
concise localized labels and measure the rendered distance to the value in
each row (UX-TEXT-01).

Run `cargo test --locked -p udm-gui --bin UDM handoff_geometry -- --nocapture`.
Inspect both themes and languages at minimum and default sizes. Native
verification uses the browser handoff and its separate Detail window.

## Windows installer process discovery and residual locks

WOW64 can leave Process.Path empty for native images, causing false
clearance. Use Sysnative from x86 NSIS with a fallback when absent. Run the
shared macro from both x86 installer and uninstaller against disposable
native copies of all three binaries and an outside decoy. Verify GUI
relaunch state and timeout. A same-version check misses skipped writes.
Probe each file for exclusive access before mutation, including the
no-process path. Hold a host file open and require silent exit 3. Preflight
both scopes before migration.

A single PID snapshot misses browser respawns. Re-enumerate each pass under
one monotonic deadline and hold all image probes together. On Windows
PowerShell 5.1 repeated sharing violations can hit a missing-path typed
catch. Inspect GetBaseException and hold the lock for the entire cap in
tests. Recreate locks during grace and after unregister. Verify all
original names are gone, retry deletion of unique renamed images, and
require exit 5 when both deletion and rename are denied.

A successful close probe does not reserve the destination. A browser can
respawn before copy, and a transient exclusive lock makes NSIS
GetFileVersion return an empty string after a correct write. Stage the
payload, repeat path-scoped close on copy failure, and bound unreadable
version retries. Never accept a mismatch. Run
tools/test-installer-replace.py on Windows with staged dist inputs. Check
all three hashes and removal, then require distinct exit 4 diagnostics for
persistent read denial and failed registration. Capture
%TEMP%\UDM-setup-failure.log from the setup account in a fresh temp
directory for each run to avoid stale evidence. Clear the NSIS error flag
before logging or a prior read failure skips FileWrite.

## Download list actions (selection totals and Recycle Bin)

A destructive routing defect occurs when Delete File uses the engine
permanent-delete flag. Route both the menu and row through the shell
recycle operation. Reject directories and missing files. Check aborted and
skipped results before requesting list-only removal. Test cancellation and
failure with a disposable fixture and confirm the record remains. Show one
delete per row, the trash icon with a "Move to Recycle Bin" tooltip;
list-only removal stays a labelled menu item. Check UX-NUM-01 after pruning
filtered selections, including unknown sizes. Keep Clear selected beside
Filter at minimum width.

Flat secondary controls can appear inert when their default fill is
transparent. Use outlined Settings actions and verify UX-STATE-01 in light
and dark frames. Only bind UX-ICON-01 assets with an exact pack match
approved for the action.

## Bounded HTTP range continuation after a capped 206 response

A server can return a correct prefix of a requested interval. Treating
every shorter end as invalid rejects usable coverage. Treating response
EOF as segment EOF can instead publish missing bytes.

For bounded GETs, require the same strong validator, URL, scope and total,
the exact next offset, and an end within the allocation. Verify body
framing and flush before reopening the suffix with If-Range. Keep probes
and open-ended transfers exact. Never advance on an invalid header or
complete on a truncated body.

Run the range250 tests against a real loopback origin on the base and
candidate. Check the second Range and If-Range, file bytes and finished
state. Distinguish a fixture match from field attribution. Record actual
concurrent sockets separately from configured segments.

Windows text edits can encode UTF-8 comments as CP1252 and break rustc.
Preserve unchanged bytes and decode every changed source blob as strict
UTF-8 before pushing.

An allocation check before the initial request bypasses the stale-worker
write test. Keep initial write fences intact and check again before
reopening the suffix. Include
s1_stale_allocation_refuses_file_and_both_coverage_writes in the
regression run.
