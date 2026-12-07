# SUP0243 round 3: S2 cumulative wall guard (T4)

Base: eea14be0777fd50122537aa39c4bec1c3fd4c622. Rebased candidate:
1b13a2801002631a149d24405a417567c298f441. Diagnostic tree:
d3744643da5c1b1b0b8e480f30d02000756b4e5a.
Pinned build_reliability v3 SHA256:
31cae364b8d509a4ec3f3db63d5fb4aea5c6a681e78cecdbd63425f8027e7e06.
CP1 posted and read back BEFORE guard edit: 20261207T201204-7fb14c.

## Cause and evidence

Mechanism (b), T4: a fixed 90-second total guard couples metadata,
family admission, payload establishment and byte completion. Each of
three blackholed H3 opens has its own 20-second establishment allowance.
Scheduling and fixture work consume the same total guard even while the
engine advances. T3 describes the consequent rendezvous expiry.

At diagnostic tip d374464, original guard and all assertions unchanged:

| rep0 fallback stage | elapsed seconds | evidence |
| --- | ---: | --- |
| metadata returned / Downloading observed | 26.571 | first QUIC timeout, H2 metadata |
| v4 admission done | 44.815 | second QUIC timeout, probe_bytes=1 |
| both probes done, workers granted | 44.840 | probe_bytes=2, pending=2 |
| v6 finishes segments 1/2/3 | 44.892 | received=196711, done=3, pending=1, active=0 |
| segment 0 H2 headers and all bytes | 64.857 | third timeout; open_to_headers=20.0209972s |
| terminal Completed | 64.958 | received=262281, done=4 |

Rep1 follows the same sequence: admission 40.174s, segment0
open_to_headers=20.1196713s, bytes advancing 60.297s, terminal 60.484s.
The diagnostic exact test passes all nine rep/mode cases. Bounded CPU
contention was added during rep1 and retained through rep2 (16 workers on
8 logical CPUs for 240s); before that the machine was already contended
by compilation. These are diagnosis results, not fix acceptance.

The old isolated gate expired at 92.509s with a granted segment0 and
pending=1. The old parallel gate expired at 90.884s with active H2 and
only 34 bytes remaining. The trace reproduces and resolves the important
pending-open signature: active_requests=0 does not mean no worker.
Original failing processes ended at the guard; their later completion time
cannot be reconstructed. Attribution of their additional scheduling delay
is an inference from the trace and original snapshots, not a measured
post-expiry completion. No lost/re-drive worker mechanism was observed.

Code chain: engine/task.rs transfer admits family probes sequentially,
then transfer_families grants segment0 to v4 and segments1-3 to available
v6 slots. run_segment awaits open_observed BEFORE constructing
ActiveRequest. net/lane.rs records the pending count and open duration.
net/h3.rs connect bounds each resolved IPv4 attempt; net/stack.rs falls
back to H2 after failure. No unbounded fixture establishment loop was
found. max_retries=0, attempts=0 throughout: no task retry/backoff entered.

## Fix

S2 terminal uses the former 90s budget as INACTIVITY allowance. Only
increasing received bytes, completed segments, successful open observations,
or admission-probe bytes renew it. High-water marks reject counter rollback,
pending existence and poll/checkpoint churn as progress. A separate 540s
absolute cap (six old budgets) bounds the loaded proof even if progress
continues. This leaves room for sequential establishment and scheduler
contention while retaining the original 90s no-progress failure signal.

State, active-request, persistent-state, final-byte/hash, range, family and
transport assertions are unchanged. No product code changes. Existing
S1 66/18, S2 nine rep/mode cases and S3 six structural plus one budget case
are unchanged. Three separate transport_wait_guard tests exercise the
clock policy deterministically: advancing beyond old total deadline,
no-progress/rollback expiry, and absolute expiry despite advancing work.

## Evidence routing and limits

Raw evidence is in C:/projects/udm-050/zed-transport-flake/:
round3-preflight.json, round3-build.json/log, round3-diagnostic.json/log,
round3-cp1.md and its gateway receipt/readback. S2_TIMING=1 enables the
retained test-side tracing subscriber and progress snapshots; normal
acceptance runs leave it unset. No changes to network scheduling/timers.

Final isolated, parallel-load, repeat-leg, counts and both-host SHA receipts
are recorded by round3 acceptance artifacts and deliverable3.md in that
task directory. This source document does not self-declare an independent
gate pass. Darius re-gates only on coordinator dispatch; no merge here.
