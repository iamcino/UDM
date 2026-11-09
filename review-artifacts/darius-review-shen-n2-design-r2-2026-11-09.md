# Independent QA Re-Review (R2): Shen N2 Dual-Stack & Multi-Path Design Deliverable

| | |
|---|---|
| **Date** | 2026-11-09 |
| **Reviewer** | Darius, Independent QA and Reviewer |
| **Product** | Universal Download Manager (UDM); core engine Usagi |
| **Document Under Review** | `review-artifacts/shen-n2-design-2026-11-09.md` (Revision 1) |
| **Ref / Commit** | `refs/tmp/n2r` (`3554bd3`, 19,431 bytes) |
| **Prior Review** | `review-artifacts/darius-review-shen-n2-design-2026-11-09.md` (`cea6e14`, FAIL) |
| **Author / Seat** | Shen, Architecture / Integration Seat |
| **Scribe** | Garen |
| **Review Type** | Design Re-Review Only (No application code exists or was modified) |
| **Overall Verdict** | **PASS** (4/4 PASS; 0 Code Blockers; All Prior Findings Addressed) |

---

## 1. Executive Summary & Overall Verdict

**OVERALL VERDICT: PASS**

This report delivers the independent QA re-review of Shen's revised N2 dual-stack selection and multi-path range assignment design deliverable (`review-artifacts/shen-n2-design-2026-11-09.md`, Revision 1), submitted at git ref `refs/tmp/n2r` (commit `3554bd3`, 19,431 bytes). This re-review assesses the revision against all findings from the original QA review (`cea6e14`, 2026-11-09), which returned an overall verdict of FAIL due to deficiencies in scope fidelity (Gate a), standing gates measurement plan and representation handling (Gate b), and internal consistency (Gate d).

In Revision 1, Shen has systematically and comprehensively addressed every single finding and remediation requirement identified in the initial review:
1. **Scope Fidelity (Gate a — PASS):** Happy Eyeballs connection racing (RFC 8305) is explicitly selected and specified (§2.1); a complete set of 8 normative timer constants with explicit units and values is established (§2.1); a comprehensive 12-class error taxonomy mapping every network/transport/TLS/HTTP/stall event to a single deterministic outcome is defined (§2.1); representation binding rules for single-path fallback are formulated (§2.1); instrumentation is bounded to a 64-origin LRU in-memory table (§2.4); and an executable verification plan is provided (§4).
2. **Standing Gates (Gate b — PASS):** An executable measurement plan satisfying both standing gates is specified in §4 (a 6-case loopback fixture matrix for the same-representation proof and a dual-CDN, multi-file-size goodput benchmark with statistical testing for the proof-of-benefit); Cino's 2026-11-06 rationale is retained verbatim (§1.2); and single-path family fallback is strictly forbidden from mixing representations (§2.1, §4).
3. **Boundaries (Gate c — PASS):** Strictly maintains all project boundaries: I5 remains closed (`EngineConnections = Unavailable` for v0.1.0 preserved; no connection counts exposed); `SCHEMA_VERSION` remains pinned at 2; zero telemetry is added; no admin rights, system services, or OS network configurations are modified; and zero implementation code is introduced (docs-only package).
4. **Internal Consistency (Gate d — PASS):** Timers and units are used consistently; a formal 5-state per-origin family health model (`Untested`, `Healthy`, `Degraded`, `Demoted`, `Dead`) with deterministic transitions is specified (§2.1); all placeholder sections and implementation deferrals have been eliminated; scheduler and speed-limiter interactions are explicitly resolved (§2.4); and open questions for Cino are clearly isolated (§5).

All four gates evaluate to **PASS**. Branch `shen/n2-design` at commit `3554bd3` is recommended for merge into `main` pending Cino's owner approval.

---

## 2. Per-Finding Dispositions & Evidence

Below is the item-by-item disposition of every finding from the original review (`review-artifacts/darius-review-shen-n2-design-2026-11-09.md`), evaluated against the revised text (`refs/tmp/n2r:review-artifacts/shen-n2-design-2026-11-09.md`).

### Finding 1: Family Selection Policy & Connection Racing vs Sequential Fallback
- **Original Finding (Finding a.1, Remediation 1):** The initial draft omitted whether endpoints are evaluated sequentially or concurrently via connection racing (e.g., Happy Eyeballs RFC 8305).
- **Revised Text Evidence (§2.1):**
  > *"Selection policy (decided here, Darius review item 1): Happy Eyeballs connection racing, RFC 8305 style, not sequential fallback.*  
  > *When an origin resolves to both families, the engine attempts IPv6 first and staggers the IPv4 attempt by RACE_STAGGER_MS (250 ms). The first attempt to complete TCP connect + TLS handshake wins; the losing attempt is cancelled immediately. If only one family resolves, that family is attempted alone with no racing. If DNS returns no AAAA record, IPv6 is not attempted at all; that is not an error and not a demotion.*  
  > *The other family is the fallback, not a parallel path, until N3 is separately gated: only one family carries a range at a time. A family that fails or stalls during a range is replaced by the other family for the remainder of that range... never run in parallel with it."*
- **Disposition:** **ADDRESSED**. RFC 8305 staggered connection racing is explicitly adopted with precise cancellation and single-path fallback rules.

---

### Finding 2: Timers & Operational Intervals
- **Original Finding (Finding a.1, Finding d.1, Remediation 1):** The initial draft defined zero timer constants, intervals, or units anywhere in the text (cache staleness, stall detection, connect/handshake timeouts, and racing delays were completely unspecified).
- **Revised Text Evidence (§2.1):**
  Section 2.1 establishes a normative timer table with explicit numeric values, units, and operational semantics:
  - `RACE_STAGGER_MS = 250`: delay before initiating the staggered IPv4 attempt when IPv6 was attempted first.
  - `CONNECT_TIMEOUT_S = 10`: single TCP connection attempt timeout.
  - `TLS_HANDSHAKE_TIMEOUT_S = 10`: TLS handshake completion timeout following TCP connect.
  - `STALL_ZERO_BYTES_S = 5`: stall detection threshold (0 bytes received for 5 consecutive seconds).
  - `LOW_THROUGHPUT_FLOOR_KIB_S = 16`, `LOW_THROUGHPUT_WINDOW_S = 30`: sustained low-throughput threshold (average < 16 KiB/s over a 30s window triggers `Degraded`).
  - `HEALTH_TTL_S = 300`: observation cache TTL (entries older than 300s revert to `Untested`).
  - `DEMOTION_REPROBE_MIN_S = 60`: minimum backoff before re-probing a `Demoted` family.
  - `DEAD_REPROBE_S = 600`: minimum backoff (10 minutes) before re-probing a `Dead` family.
- **Disposition:** **ADDRESSED**. Normative constants with exact units, durations, and state effects are fully defined.

---

### Finding 3: Fallback Triggers & Error Taxonomy
- **Original Finding (Finding a.2, Remediation 2):** The draft relied on a vague colloquial phrase (*"fails handshake or stalls"*) with no classification separating family-switchable network errors from origin-wide fatal errors.
- **Revised Text Evidence (§2.1):**
  Section 2.1 provides an explicit error taxonomy mapping every failure category to exactly one deterministic action:
  - *Immediate network refusal (`TCP RST`, `ECONNREFUSED`, `EHOSTUNREACH`, `ENETUNREACH`):* Immediate family fallback for current range.
  - *Connect timeout (`CONNECT_TIMEOUT_S` exceeded, SYN drop, route black-hole):* Immediate family fallback; family transitions to `Demoted`.
  - *DNS-level outcome (no AAAA record):* Family not attempted; not an error, no demotion.
  - *DNS failure for both families (resolver error, zero records):* Fail task immediately; no fallback.
  - *TLS alert / bad certificate:* Fail task immediately (origin-wide failure; must never trigger a family switch).
  - *TLS handshake timeout (`TLS_HANDSHAKE_TIMEOUT_S` exceeded):* Immediate family fallback; family transitions to `Demoted`.
  - *Stall mid-transfer (`STALL_ZERO_BYTES_S` exceeded):* Abort stalled connection, fallback to alternate family for range remainder; family transitions to `Demoted`.
  - *Sustained low throughput (< 16 KiB/s over 30s window):* Family transitions to `Degraded`; current range completes on it, next range prefers alternate family.
  - *HTTP 4xx client errors (`401`, `403`, `404`, etc.):* Fail task immediately (origin-level failure).
  - *HTTP 5xx server/gateway errors:* Retry same family once; if still 5xx, try fallback family once; if still failing, fail task closed.
  - *HTTP 416 (Range Unsatisfiable):* PR 4 restart rules apply (restart from byte 0 once under re-verified bound; second failure fails closed).
  - *Fallback family also fails on same range:* Task fails immediately; explicit Retry is the only zero; no cyclical ping-ponging across families.
- **Disposition:** **ADDRESSED**. Every network, transport, TLS, and HTTP failure mode is cleanly classified with deterministic state and execution outcomes.

---

### Finding 4: Interaction with PR 4 & Representation Invariance across Family Switch
- **Original Finding (Finding a.3, Finding b.3, Remediation 3):** The draft discussed `RepresentationBound` only in the context of N3 multi-path, failing to specify whether single-path fallback mid-download (e.g., IPv6 stalling and falling back to IPv4) re-validates the representation before appending bytes.
- **Revised Text Evidence (§2.1, §2.2, §4):**
  - Section 2.1 explicitly mandates:
    > *"If family fallback occurs during single-path downloading, the new connection MUST re-validate against the existing RepresentationBound (strong ETag, final URL, length, identity encoding) before writing any byte to disk. The fallback request carries the same Range and the same conditional headers; the response must match the bound exactly.*  
    > *If any bound attribute mismatches on the fallback family, the range restarts from byte 0 over the fallback family with a freshly verified bound, once, per the PR 4 restart rules. A second mismatch fails the task closed. No byte from a mismatched representation is ever appended.*  
    > *If no strong ETag was ever bound for the task, fallback restarts the range from byte 0 and discards the partial; Last-Modified never binds a fallback resume.*  
    > *A family switch never mixes representations: bytes from IPv6 and bytes from IPv4 for the same range are appended only under one identical RepresentationBound, verified on each family."*
  - Section 4 incorporates this directly into the test matrix (cases e and f).
- **Disposition:** **ADDRESSED**. Representation integrity across family fallback is rigorously closed with PR 4 parity; representation mixing is strictly prevented.

---

### Finding 5: Instrumentation Implications & Memory Bounds
- **Original Finding (Finding a.4):** The draft proposed maintaining per-origin, per-family latency and throughput observations without specifying where they live, how memory consumption is bounded, or how this relates to I5 connection accounting.
- **Revised Text Evidence (§2.4):**
  - Section 2.4 specifies:
    > *"Per-origin, per-family observations live in one in-memory table in the engine, keyed by origin (scheme + host + port). The table holds at most 64 origins; when full, the least-recently-used origin is evicted. Each entry holds, per family: state (section 2.1), last observed connect latency in ms, last observed goodput, and the observation timestamp. No per-connection records are retained after a connection closes.*  
    > *Observations are latency/throughput samples from real download traffic, never per-protocol connection counts. They do not feed EngineConnections and do not change the I5 acceptance: EngineConnections stays Unavailable for v0.1.0, totals are never derived from per-protocol counts, and no new counter is exposed as a connection total. The table is memory-only: nothing is written to disk and nothing survives a restart (all families start Untested)."*
- **Disposition:** **ADDRESSED**. Explicit memory footprint cap (64 origins, LRU eviction, zero post-close per-connection records), non-persistent in memory, strictly separated from connection counts to preserve I5.

---

### Finding 6: Executable Measurement Plan for Both Standing Gates
- **Original Finding (Finding a.5, Finding b.1, Remediation 4):** The initial draft provided only a 2-bullet restatement of the gate definitions, leaving both gates conceded open with zero executable testing or benchmark specifications.
- **Revised Text Evidence (§4):**
  Section 4 provides an executable, testable specification for both gates:
  1. **Same-Representation Proof:**
     - Fixture: Local dual-stack test server (IPv4 + IPv6 loopback) serving a fixed file with a strong ETag.
     - Formal test matrix covering 6 explicit scenarios:
       - (a) Two paths fetch same `RepresentationBound` -> PASS.
       - (b) ETag changes mid-task -> fail closed.
       - (c) Content-Length changes mid-task -> fail closed.
       - (d) Final URL changes mid-task (redirect) -> fail closed.
       - (e) N2 single-path fallback IPv6 -> IPv4 re-validates bound before appending -> PASS.
       - (f) Fallback with changed ETag on IPv4 -> restart from byte 0 once, then fail closed.
  2. **Proof-of-Benefit Benchmark Plan:**
     - Target test endpoints: Cloudflare international edge (origin from 2026-11-06 measurement) plus one additional dual-stack CDN, named in harness configuration at run time.
     - File sizes: 10 MB, 50 MB, 500 MB.
     - Concurrency: 1 task at a time; each test cell measures single-family IPv4, single-family IPv6, and dual-family fallback in turn.
     - Metrics: Goodput (payload bytes/sec excluding handshake), connect RTT (TCP connect + TLS handshake, ms), retransmission rate (from OS TCP info where available).
     - Sampling: $n = 5$ runs per cell; median reported.
     - Statistical criteria: Dual-family median goodput $\ge 20\%$ above best single-family median goodput, with Mann-Whitney U test $p < 0.05$ on identical origin and file size, with Qwen's rebuttal recorded.
  - Section 1.1 and §4 properly separate the *plan* (which the design delivers) from the *ruling* (which Cino retains based on the test data).
- **Disposition:** **ADDRESSED**. A fully actionable, statistically defined benchmark methodology and test matrix replace the former placeholder bullets.

---

### Finding 7: Formal Family Health State Model
- **Original Finding (Finding d.1, Remediation 5):** The draft referenced states informally (*"healthy"*, *"demoted"*) without an explicit enum, defined semantics, or state transition model.
- **Revised Text Evidence (§2.1):**
  Section 2.1 formalizes a 5-state enum per (origin, family):
  - `Untested`: No observation within `HEALTH_TTL_S` (300s) or never observed. Eligible as first pick only if the other family is not `Healthy`.
  - `Healthy`: Observation within `HEALTH_TTL_S`, handshake successful, goodput $\ge$ floor (16 KiB/s). Preferred first pick; latency breaks ties.
  - `Degraded`: Observation within `HEALTH_TTL_S` but goodput < 16 KiB/s or handshake > 5s (but $\le 10\text{s}$). Usable as first pick only if no `Healthy` family exists. Active ranges complete; replaced at next range boundary.
  - `Demoted`: Handshake failure, connect timeout, or stall on last attempt. Excluded from first pick; re-probe locked out for `DEMOTION_REPROBE_MIN_S` (60s). Successful re-probe restores `Healthy`.
  - `Dead`: 3 consecutive failures without intervening success. Excluded from first pick and re-probe for `DEAD_REPROBE_S` (600s). Re-probe failure restarts 600s backoff; success restores `Healthy`.
  - Transitions are driven strictly by engine connection outcomes; zero manual overrides or OS network queries.
- **Disposition:** **ADDRESSED**. Comprehensive 5-state state machine with exact transition and recovery rules is established.

---

### Finding 8: Elimination of Draft Markers & Placeholder Sections
- **Original Finding (Finding d.1, Finding d.2, Remediation 5):** The document contained draft markers (*"DRAFT - not filed, not posted"*) and deferred core questions (verification harness and scheduler interaction) to the implementation slice.
- **Revised Text Evidence (§0, §2.4, §4, §5):**
  - Header (§0) updated to: `# N2 multi-path design (REVISION 1 - 2026-11-09)` with full ticket provenance, answering Darius review `cea6e14`.
  - Section 2.4 directly resolves scheduler and speed-limiter interactions:
    > *"multi-path changes neither scheduler queueing nor the speed limiter. One task occupies one scheduler queue slot regardless of path count; the speed limiter applies to the task's aggregate throughput across all its paths (the sum of path throughputs is capped at the task limit), never per path, so N3 cannot evade the limiter; per-origin concurrency counts the task once, not once per path."*
  - Section 5 explicitly records Q5 (scheduler interaction) as **closed**, and isolates only the legitimate owner-level policy questions for Cino (Q1: benefit gate ruling, Q2: explicit start, Q3: N1 connection budget).
- **Disposition:** **ADDRESSED**. All placeholders, deferrals, and draft markers are eliminated.

---

## 3. Gate-by-Gate Evaluation Summary

| Gate | Description | R1 Verdict | R2 Verdict | Key Revision Evidence |
|:---:|---|:---:|:---:|:---|
| **(a)** | Scope Fidelity | **FAIL** | **PASS** | §2.1 (RFC 8305 racing, 8 normative timers, 12-case error taxonomy, single-path fallback PR 4 rules); §2.4 (bounded 64-origin LRU); §4 (executable measurement plan) |
| **(b)** | Standing Gates | **FAIL** | **PASS** | §1.2 (Cino rationale preserved); §2.1 & §4 (no representation mixing, single-path fallback verified against `RepresentationBound`); §4 (executable same-rep matrix & benefit benchmark) |
| **(c)** | Boundaries | **PASS** | **PASS** | §0, §1.3, §2.3, §2.4, §3 (I5 closed, `SCHEMA_VERSION=2`, zero telemetry, zero admin/services/OS network changes, zero implementation code) |
| **(d)** | Internal Consistency | **FAIL** | **PASS** | §2.1 (consistent timers, formal 5-state model `Untested`/`Healthy`/`Degraded`/`Demoted`/`Dead`); §2.4 & §5 (scheduler interaction resolved, Q5 closed, zero placeholders) |

---

## 4. Architectural Boundaries Audit

Per the standing project charter and QA review protocols, the non-negotiable product invariants were re-verified:

1. **I5 Connection Accounting:** **PASS.**
   Section 0, §1.3, §2.4, and §3 explicitly maintain Cino's acceptance: `EngineConnections = Unavailable` for v0.1.0. Observations stored in the 64-origin table consist strictly of latency and throughput measurements, never raw connection counts, and are never exposed as aggregate connection totals.
2. **Schema Invariance:** **PASS.**
   Section 2.3 confirms `SCHEMA_VERSION` remains strictly pinned at 2. Zero database migrations or table modifications are proposed.
3. **Zero Telemetry:** **PASS.**
   Section 2.3 re-affirms no external analytics, diagnostics, crash reporting, or telemetry mechanisms exist or will be added.
4. **No Admin Privileges or OS Network Modifications:** **PASS.**
   Section 2.1 explicitly confirms: *"No temporary IPv6 disable, no OS network change, no change to the user's system settings. Selection happens inside the engine only."* No background Windows services or elevated privileges are introduced.
5. **Zero Implementation Code:** **PASS.**
   Git inspection of `refs/tmp/n2r` (commit `3554bd3`) confirms the commit modifies exactly one documentation file (`review-artifacts/shen-n2-design-2026-11-09.md`, +79/-18 lines). Zero lines of application or crate code exist in this package.

---

## 5. Review Conclusion & Merge Readiness

The revised deliverable `review-artifacts/shen-n2-design-2026-11-09.md` (Revision 1, commit `3554bd3`) completely satisfies all four evaluation gates. It delivers a rigorous, technically complete, and boundary-disciplined architectural design for N2 dual-stack selection, establishes clear safeguards against representation mixing, provides an executable measurement plan for the standing gates, and formalizes engine health state transitions.

**Overall Verdict: PASS.**  
Branch `shen/n2-design` at commit `3554bd3` is cleared from a QA perspective for merge into `main`, subject to final merge authorization by Cino.
