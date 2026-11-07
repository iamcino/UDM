# Zed - harness reconciliation and supplemental local verification

2026-11-07. Owner requested immediate execution after the main b88b247 status.
Remote fetch during this session discovered newer owner decisions and source on
codex/usagi-verification-harness at a7749c8, stacked on PR 16 / 7bd54a8.
This supersedes the older assumption that forced-off disposable VM trials were
the immediate next step. Cino accepts process simulation on the only Garen-PC VM.
Do not power off that VM.

## Canonical package and ownership

Use the existing e5e1192 actor and a7749c8 handoff as the shared review candidate:
`usagi-verification-campaign-initial-handoff-2026-11-07.md`. Zed's remote source
claim remains current; Garen reproduces immutable candidates, Darius independently
reviews, Cino merges. No new shared source claim or merge is made by this note.

The local session started a separate test-only prototype before fetching remote
branches. Local commit 19db230 on codex/usagi-finalize-harness is **not pushed or
proposed for merge**. It must not replace the canonical actor or be assigned as
a competing Garen/Darius package. Preserve it locally as an experimental reference.
The delayed fetch caused duplicate implementation; latest remote owner decisions
take precedence. No production source change from the prototype is integrated.

## Source review of the canonical candidate

Read complete finalize_campaign_tests.rs, run-finalize-campaign.ps1 and its
handoff at a7749c8. This is source/document reconciliation, not an independent
execution of e5e1192 and not Darius approval.

- Actor is cfg(test), opt-in ignored, exact-name invoked. Fresh absolute setup
  refuses an existing root. No transport client, TLS override, marker-file fsync
  or VM control is introduced.
- All five declared cuts are exercised by the automatic process driver. Exit86
  precedes destructor cleanup. CompletionRecorded follows durable complete().
- Recovery uses production Store, asserts Completed/length/SHA256, compares full
  record and final identity after second recovery, and checks source-name removal.
- Held actor emits/flushes held=true before parking. Runner relays stdout, allowing
  an external process controller to kill only the exact actor after confirmation.
- Windows namespace_directory_sync=false is explicit; MetadataSynced does not
  claim a directory flush. Existing handoff distinguishes process simulation from
  power loss and keeps broader gates open.

No blocking source finding identified within this declared initial scope.
This does not close missing matrix rows or certify full engine durability.

## Concrete incremental follow-up (one source owner, same actor)

Avoid introducing a second actor/environment contract. Extend the canonical
actor incrementally after its independent review:

1. Record separate production hash_file duration, Prepared/Committed recovery
   timing and hash-cancel acknowledgment; run none/BLAKE3/SHA256 input modes.
   Keep engine-command/UI cancellation a separate unverified measurement.
2. Add overwrite/unique/fail/absent-target cases and corroborate expected Conflict
   rather than accepting arbitrary exit101. Retain old-target and unrelated-file
   oracles, in addition to Completed integrity.
3. Collect process CPU/working-set samples and exact executable/source hashes;
   record misses for short phases. Add disk-read/ETW only in a scoped follow-up.
4. Add true unsynced-progress and during-commit fault injection separately. A
   hook before prepare on already-synced setup data does not prove those cases.
5. Expand to 4/16 GiB after disk inventory. Five samples support min/median/max,
   not p95/p99 or an approved performance budget.

Keep real connection lifecycle instrumentation and H2/H3 isolated trust fixtures
in the already-approved integrated plan. They are not implemented by either
finalize actor and cannot be inferred from active-request counters.

## Supplemental local evidence

The prototype exercised production hash_file/complete/Store helpers from main
b88b247 with test-only extra boundaries. Its results are supplemental experiments
on local 19db230, **not verification of remote e5e1192**, PR16 or a7749c8.
Local 19db230 workspace: 119 passed, one ignored actor, exit0, default threads.
Initial sandbox run failed only the mklink fixture; re-run outside sandbox created
the junction and passed. MSVC shipping workspace release build exit0. No GUI change
or new visual QA claim. Offline CLI checksum e2e is included in workspace tests.

Final local campaign: 41 fresh trial roots; 41 recovery invocations, each doing
two idempotence passes. Includes 15 normal 1 GiB trials, 15 pending-after-rename
1 GiB trials, seven 1 MiB boundary exits and four 1 MiB policy cases. All expected
outcomes passed. Fail policy produced explicit Conflict in stderr, not just an
unexamined exit101. Fifteen production hash cancellations acknowledged; no
finalize intent or Completed publication occurred in those cancel actions.
Independent PowerShell Get-FileHash SHA256 matched all 38 completed artifacts
(30 large files, five completed cut trials and three successful policy trials).
The other three trials deliberately retain the old destination and incoming
partial (two pre-Prepared cuts and fail policy); helper oracles checked them.
Local release test actor SHA256:
`91437369D857082E8A55803DE85EE9A78B031259A6A0C1BFC2246442E79320F5`.

Five samples per row, milliseconds, uncontrolled/warm filesystem cache:

| Mode | Hash min / median / max | Pending recovery min / median / max | Committed recovery median |
|---|---|---|---|
| No supplied checksum, BLAKE3 evidence | 244.45 / 261.41 / 277.90 | 267.77 / 284.42 / 308.50 | 1.58 |
| Supplied BLAKE3 | 250.56 / 258.76 / 270.05 | 271.35 / 295.34 / 298.79 | 1.38 |
| Supplied SHA256 | 596.93 / 608.78 / 670.95 | 607.15 / 626.02 / 655.45 | 1.56 |

Hash cancel-to-ack: 15 samples, min0.676 / median0.718 / max0.998 ms. This is
production hash_file cancellation, not Engine command-to-terminal/UI latency.
WAIT/CONTINUE channel smoke passed at Prepared, followed by double recovery;
no process/VM kill was performed by that smoke.

The local driver initially missed the first JSON event when libtest prepended
`test <name> ... `. All raw stdout was retained; final sample extraction searched
for the marker anywhere in each line and recovered both recovery passes before
computing the table. Local driver corrected accordingly. No missing-first-event
claim is made against the canonical runner, which relays unparsed lines.

Raw files remain local under
`D:\projects\UDM\udm-artifacts\usagi-harness-19db230`, including manifest,
environment.json, executable SHA256, stdout/stderr, samples-reparsed.json and
summary.json. Source baseline and dirty-doc list are recorded in environment.json.
Do not claim independent access or transfer these timings to a7749c8. No budget
PASS, disk-read/ETW data, cold-cache, 4/16 GiB, H2/H3 or power-loss result claimed.
