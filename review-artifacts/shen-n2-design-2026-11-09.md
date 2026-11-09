# N2 multi-path design (REVISION 1 - 2026-11-09)

- File (when filed): `review-artifacts/shen-n2-design-2026-11-09.md`
- Package: N2 dual-stack selection and multi-path range assignment (design only, no code)
- Base: canonical local main `25f0d6f` (docs package merged; parents `b4546ad` + `debc495`)
- Author/seat: Shen, UDM architecture/integration seat
- Gateway tickets: design ticket `20261108T192915-030d80` (claimed); claim entry `shen/n2-design 800932c` filed by Garen as scribe; revision ticket `20261109T034125-4e1695` (claimed by Shen, charter clause (b))
- Status: REVISION 1 prepared 2026-11-09, delivered via gateway for filing as a revision commit on branch `shen/n2-design` (Garen scribe). Answers Darius review cea6e14 (2026-11-09, verdict FAIL: gates (a), (b), (d) FAIL; gate (c) PASS). House process still applies: Darius independent re-review, merge only after Darius PASS, Cino decides merge per package. `review-artifacts/` is private-only and must never reach GitLab.
- REVISION NOTE: this revision adds the mechanics the first draft omitted (selection policy and timers, error taxonomy, representation invariance on single-path fallback, executable measurement plan, formal health state model, scheduler interaction). It changes no boundary: I5 stays Unavailable for v0.1.0, SCHEMA_VERSION stays 2, zero telemetry, no admin/service/OS-network change. It decides no owner policy: the benefit gate is met only when Cino says so on the measurement in section 4, and the N1 connection budget stays undecided (see section 5).

## 1. Recorded state (not decided by this document)

### 1.1 Gate status: BLOCKED, both proofs open

- "N2/N3 dual-stack selection and multi-path range assignment. Owner: Viktor. Gate: blocked; same-representation proof plus a benefit proof are still open; Garen's 2026-11-06 measurement is input only. Cino: explicit start, and whether the benefit gate is met." (Source: `note_for_agents.md`, post-PR-20 open-items list, item 4, at base.)
- Nothing in this document clears either proof. It records what each proof must show and what evidence exists so far, and section 4 now defines the executable plan that can clear them.

### 1.2 Evidence so far: Garen dual-stack measurement, 2026-11-06 (input only)

- Filed as `review-artifacts/garen-dual-stack-measurement-2026-11-06.md` (registered in the cleanup manifest; owner-approved 2026-11-06). Measurements on garen-pc at the owner's request: curl to the Cloudflare international edge, one flow per family (50 MB x3, averaged): IPv4 ~334 Mbps down / ~42 up, ping ~30 ms; IPv6 ~323 / ~48, ping ~28 ms; both families in parallel ~506 Mbps total (+~53% over a single family). Ookla CLI (2 runs, HCMC servers, both via IPv6): ~1,146 Mbps down, ~1,125-1,138 Mbps up, ping 1.6-1.7 ms. The physical line is ~1.15 Gbps symmetric VNPT, so the ~330 Mbps per-family ceiling sits on the international leg.
- Caveats recorded with the measurement: single-flow curl, not UDM engine throughput; Ookla cannot force IPv4/IPv6; no further measurement and no temporary IPv6 disable without owner permission.
- The note's own conclusion, which this document repeats without softening: this is the first empirical support for the dual-stack rationale behind Zed's N2/N3 and does NOT by itself clear the N3 proof-of-benefit gate. That still needs a real multi-range measurement with the UDM engine and Qwen's rebuttal.
- Verbatim "N2 gates and rationale" record, as supplied in Garen gateway ticket `20261108T200000-6b0b64` (provenance section, retrieved via `gw show` 2026-11-09): "N2 gates and rationale: Cino, 2026-11-06 - a device IPv4 and IPv6 are effectively two separate identities (separate routing and ISP/hosting policy), so per-IP limits are enforced per family and dual-family ranges can double the effective cap; limits bound to account/token are unaffected - hence the proof-of-benefit gate before N3, and the same-representation proof before any multi-path work. The gates are carried in the team work list since the instrumentation programme and were restated in the post-PR5 queue Cino reviewed on 2026-11-08."

### 1.3 Dependencies already accepted elsewhere

- Connection accounting (I5): Shen's proposal was ACCEPTED by Cino - formally accept EngineConnections=Unavailable for v0.1.0 instead of owning/replacing the H1/H2 pool; totals are never derived from per-protocol counts. Reopen triggers include "N2/N3 multi-path starts". So an N2 implementation slice must revisit I5: path allocation needs real per-protocol counts, and the Unavailable acceptance cannot be carried into multi-path silently. This document records the dependency; it does not redesign I5.
- Representation bound (PR 4, merged): coverage advances only for a response matching RepresentationBound (strong ETag, final URL, length, identity encoding, header scope). No strong ETag means the next run discards the partial and starts at offset 0; Last-Modified does not bind. Multi-path range assignment is only meaningful under that bound.

## 2. Proposed design

### 2.1 Dual-stack selection (N2)

Selection policy (decided here, Darius review item 1): Happy Eyeballs connection racing, RFC 8305 style, not sequential fallback.

- When an origin resolves to both families, the engine attempts IPv6 first and staggers the IPv4 attempt by RACE_STAGGER_MS (250 ms). The first attempt to complete TCP connect + TLS handshake wins; the losing attempt is cancelled immediately. If only one family resolves, that family is attempted alone with no racing. If DNS returns no AAAA record, IPv6 is not attempted at all; that is not an error and not a demotion.
- The other family is the fallback, not a parallel path, until N3 is separately gated: only one family carries a range at a time. A family that fails or stalls during a range is replaced by the other family for the remainder of that range (see fallback and representation rules below), never run in parallel with it.

Timer constants (design constants for the implementation slice; all values in the table are normative for this design):

- RACE_STAGGER_MS = 250: delay before starting the IPv4 attempt when IPv6 was attempted first.
- CONNECT_TIMEOUT_S = 10: a single connection attempt that has not completed TCP connect within 10 s is abandoned (and counts as a connect-timeout failure for that family).
- TLS_HANDSHAKE_TIMEOUT_S = 10: a TLS handshake not completed within 10 s of TCP connect is abandoned (counts as a handshake-timeout failure).
- STALL_ZERO_BYTES_S = 5: a transfer with 0 bytes received for 5 consecutive seconds is a stall.
- LOW_THROUGHPUT_FLOOR_KIB_S = 16, LOW_THROUGHPUT_WINDOW_S = 30: sustained throughput below 16 KiB/s averaged over a 30 s window marks the family Degraded (see state model).
- HEALTH_TTL_S = 300: a per-family observation older than 300 s is stale and the family returns to Untested.
- DEMOTION_REPROBE_MIN_S = 60: a Demoted family is not re-probed sooner than 60 s after demotion.
- DEAD_REPROBE_S = 600: a Dead family is not re-probed sooner than 600 s after entering Dead.

Per-origin family health state model (formal; Darius review items 1 and 5). States, one per (origin, family):

- Untested: no observation within HEALTH_TTL_S, or never observed. Eligible as a first pick only if the other family is not Healthy.
- Healthy: last observation within HEALTH_TTL_S, handshake succeeded, throughput at or above the low-throughput floor. Preferred first pick; ties broken by better observed latency.
- Degraded: last observation within HEALTH_TTL_S but throughput below the floor, or handshake slow (over 5 s but under the timeout). Usable as a first pick only if no Healthy family exists; a Degraded family carrying a range is replaced at the next range boundary, not aborted mid-range.
- Demoted: handshake failure, connect timeout, or stall on the last attempt. Excluded from first pick until a re-probe succeeds; re-probe no sooner than DEMOTION_REPROBE_MIN_S after demotion. A successful re-probe (handshake + first bytes within the timers) returns the family to Healthy.
- Dead: 3 consecutive failed observations (any mix of handshake failure, connect timeout, stall) with no success between them. Excluded from first pick and from re-probe until DEAD_REPROBE_S has passed; a successful re-probe returns the family to Healthy, a failed re-probe keeps it Dead and restarts the 600 s backoff.

Transitions are driven only by the engine's own connection outcomes (section 2.4); there is no manual state override and no OS network query. No temporary IPv6 disable, no OS network change, no change to the user's system settings. Selection happens inside the engine only.

Error taxonomy (Darius review item 2). Each failure class maps to exactly one action:

- Immediate network refusal (TCP RST, ECONNREFUSED, ICMP host/network unreachable EHOSTUNREACH/ENETUNREACH): immediate family fallback for the current range.
- Connect timeout (SYN drop, route black-holing, CONNECT_TIMEOUT_S exceeded): immediate family fallback; family becomes Demoted.
- DNS-level outcome, no AAAA record: family not attempted; not an error, not a demotion.
- DNS failure for both families (resolver error, no addresses at all): fail the task; not a family fallback.
- TLS alert / bad certificate: fail the task immediately. A certificate failure is origin-wide, not family-specific; it must never trigger a family switch.
- TLS handshake timeout (TLS_HANDSHAKE_TIMEOUT_S exceeded): immediate family fallback; family becomes Demoted.
- Stall mid-transfer (STALL_ZERO_BYTES_S with 0 bytes): abort the stalled connection, fall back to the other family for the remainder (representation rules below apply); family becomes Demoted.
- Sustained low throughput (below LOW_THROUGHPUT_FLOOR_KIB_S over LOW_THROUGHPUT_WINDOW_S): family becomes Degraded; the current range finishes on it, the next range prefers the other family.
- HTTP 4xx (401/403/404 and other client errors): fail the task immediately. A 4xx is origin-level, not family-specific.
- HTTP 5xx (server/gateway errors): retry the same family once; if still 5xx, try the fallback family once; if still failing, the task fails (explicit Retry is the only zero).
- HTTP 416 / range unsatisfiable: PR 4 rules apply (restart from byte 0 once with a re-verified bound; second failure fails the task closed).
- Fallback family also fails on the same range (any fallback-class error): the task fails; explicit Retry is the only zero. The engine never cycles families more than once per range.

Representation invariance for single-path fallback (Darius review item 3). This is the rule the first draft left unspecified, and it is mandatory:

- If family fallback occurs during single-path downloading, the new connection MUST re-validate against the existing RepresentationBound (strong ETag, final URL, length, identity encoding) before writing any byte to disk. The fallback request carries the same Range and the same conditional headers; the response must match the bound exactly.
- If any bound attribute mismatches on the fallback family, the range restarts from byte 0 over the fallback family with a freshly verified bound, once, per the PR 4 restart rules. A second mismatch fails the task closed. No byte from a mismatched representation is ever appended.
- If no strong ETag was ever bound for the task, fallback restarts the range from byte 0 and discards the partial; Last-Modified never binds a fallback resume.
- A family switch never mixes representations: bytes from IPv6 and bytes from IPv4 for the same range are appended only under one identical RepresentationBound, verified on each family.

### 2.2 Multi-path range assignment (N3 shape, gated)

- Ranges are assigned only when the task holds a RepresentationBound (strong ETag, final URL, length, identity encoding). Two paths must be fetching the SAME representation; a representation mismatch on any path fails that path's ranges closed (PR 4 restart rules apply: one restart, then Failed; explicit Retry is the only zero).
- No strong ETag means no multi-path for that task: single-path, resume from offset 0 on mismatch. Last-Modified never binds ranges.
- Generation fencing stays per-run (PR 3): a stale generation's ranges are never applied, and partial-cancel coverage follows the PR 5 fault-chain rules. Multi-path adds no new permit model: PR 3 has no write-permit registry by design (Darius gate (f), verdict cd4427d), and this design adds none.
- Range completion is committed durably (single redb transaction per the PR 4 representation_bound precedent) before the live record is updated, so crash recovery cannot publish a range twice or lose one silently.
- Path-count policy (design default; the N1 budget itself stays Cino's decision, see section 5): at most 2 paths per task, one per family. No per-origin path cap is set here; the cap is the N1 connection budget question in section 5.

### 2.3 What stays untouched

- Schema stays 2 unless Cino orders a bump. No schema migration is part of this design.
- Single-path behaviour for tasks that do not qualify for multi-path is unchanged.
- No change to IPC, updater, GUI, or the download trust model (rustls + OS trust store).

### 2.4 Instrumentation (where observations live, bounded, I5-safe)

- Per-origin, per-family observations live in one in-memory table in the engine, keyed by origin (scheme + host + port). The table holds at most 64 origins; when full, the least-recently-used origin is evicted. Each entry holds, per family: state (section 2.1), last observed connect latency in ms, last observed goodput, and the observation timestamp. No per-connection records are retained after a connection closes.
- Observations are latency/throughput samples from real download traffic, never per-protocol connection counts. They do not feed EngineConnections and do not change the I5 acceptance: EngineConnections stays Unavailable for v0.1.0, totals are never derived from per-protocol counts, and no new counter is exposed as a connection total. The table is memory-only: nothing is written to disk and nothing survives a restart (all families start Untested).
- Scheduler interaction (Darius review item 5, previously deferred as Q5 - answered here): multi-path changes neither scheduler queueing nor the speed limiter. One task occupies one scheduler queue slot regardless of path count; the speed limiter applies to the task's aggregate throughput across all its paths (the sum of path throughputs is capped at the task limit), never per path, so N3 cannot evade the limiter; per-origin concurrency counts the task once, not once per path.

## 3. Non-goals (explicitly out of this design)

- No claim that the benefit gate is met. The +53% parallel figure in 1.2 is a single-flow curl observation, not engine throughput, and is not a benefit proof.
- No N3 implementation, no range-assignment code.
- No I5 redesign (see 1.3: dependency recorded, redesign owed to the implementation slice).
- No decision on the N2 gates 2026-11-06 beyond what section 1 records; the verbatim gate text is in section 1.2.
- No scheduler queueing or speed-limiter redesign: section 2.4 states the interaction (aggregate cap, one slot), and no change to either mechanism is part of this design.

## 4. Verification gates and executable measurement plan (Darius review item 4)

Same-representation proof (test matrix; harness: local dual-stack fixture server plus the UDM engine):

- Fixture: a local dual-stack test server (IPv4 + IPv6 loopback) serving a fixed file with a strong ETag. Cases: (a) two paths fetch the same RepresentationBound - pass; (b) ETag changes mid-task - fail closed; (c) length changes mid-task - fail closed; (d) final URL changes mid-task (redirect to a different URL) - fail closed; (e) N2 single-path fallback IPv6 to IPv4 mid-task re-validates the bound before appending - pass; (f) fallback with a changed ETag on IPv4 - restart from byte 0 once, then fail closed. All mismatch cases must fail closed per PR 4 rules, with no mixed-representation bytes on disk.
- The same matrix runs for the N3 shape (two paths, one per family) once N3 is gated; the N2 revision proves the single-path fallback cases (e) and (f) first.

Benefit proof (benchmark methodology; harness: the UDM engine binary, never curl):

- Target test endpoints: the dual-stack CDN used in the 2026-11-06 measurement (Cloudflare international edge) and one additional dual-stack CDN, both named in the harness configuration at run time. No other origin is used for the benefit numbers.
- File sizes: 10 MB, 50 MB, 500 MB. Concurrency: one task at a time; each cell measures single-family IPv4, single-family IPv6, and dual-family fallback shape in turn (the dual-family cell uses N2 single-path with fallback enabled, not N3 parallel paths).
- Metric definitions: goodput (payload bytes per second, excluding handshake time), connect RTT per family (TCP connect + TLS handshake, ms), retransmission rate (from OS TCP info where available, otherwise not reported). Each cell runs n=5; the reported value is the median.
- Statistical threshold criteria (design threshold; the gate itself is met only when Cino says so on this evidence): dual-family median goodput at least 20% above the best single-family median goodput, Mann-Whitney U p < 0.05, on the same origin and file size, with Qwen's rebuttal recorded per the note's requirement.
- I5 revisit: the implementation slice must state what per-protocol counts multi-path needs and how they are obtained honestly, or state that it cannot proceed without that work.
- Windows run of the full workspace, as for other slices.

## 5. Open questions (for Cino - this document does not answer them)

- Q1. Benefit gate: is the benefit gate met, on what measurement? Cino's decision, still owed. The executable plan in section 4 defines what evidence counts; it does not claim the gate is met.
- Q2. Explicit start: Cino's explicit start for N2/N3 implementation is still owed. This design is not that start.
- Q3. Path-count policy and N1 connection budget: the design default is at most 2 paths per task (one per family, section 2.2). The per-origin cap and the N1 connection budget that would bound it are Cino decisions, still owed; this design does not set them.
- Closed in this revision (no longer open): N2 gates 2026-11-06 provenance (verbatim text in section 1.2); scheduler interaction (answered in section 2.4).

## 6. Provenance and status notes

- Gate status and measurement: `note_for_agents.md` at base (items cited in 1.1 and 1.2); measurement file `review-artifacts/garen-dual-stack-measurement-2026-11-06.md`.
- Representation bound: PR 4 spec `review-artifacts/viktor-usagi-pr4-representation-spec-2026-11-08.md` and Darius review; PR 5 verdicts for fault chains.
- I5 acceptance: Cino owner decision 2026-11-08 (Shen's proposal, accepted; recorded in docs/ARCHITECTURE.md in the merged docs package).
- Revision: Darius review cea6e14 (2026-11-09) on head `9c8ad68`; full review text received from Garen via gateway tickets `20261109T053539-76aeab` (cover) and N2REV chunks `20261109T053542-8c1270`..`20261109T053601-da1cd3`, reassembled 18,036 bytes, sha256 `4fe9b91bec5911eef376e65792f86a21182df058cd46dac13ca62afe1a75211e`, verified byte-identical.
- GitHub sync is PAUSED (account iamcino flagged, appeal open); no push to GitHub until lifted. When restored, pushes go only via the Addax IP. Nothing in this package touches GitHub or GitLab.
