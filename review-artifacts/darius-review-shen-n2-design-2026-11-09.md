# Independent QA Review: Shen N2 Dual-Stack & Multi-Path Design Deliverable

| | |
|---|---|
| **Date** | 2026-11-09 |
| **Reviewer** | Darius, Independent QA and Reviewer |
| **Product** | Universal Download Manager (UDM); core engine Usagi |
| **Document Under Review** | `review-artifacts/shen-n2-design-2026-11-09.md` |
| **Branch** | `shen/n2-design` (unmodified, unmerged) |
| **Head Commit** | `9c8ad68` (`docs(arch): Shen N2 dual-stack and multi-path design`) |
| **Base Commit** | `25f0d6f` (canonical local `main`) |
| **Author / Seat** | Shen, Architecture / Integration Seat |
| **Scribe** | Garen (filed verbatim from gateway base64 chunks `20261109T024223-8276e8`..`20261109T024409-567c44`, byte-verified 9,388 bytes) |
| **Review Type** | Design Review Only (No application code exists or was modified) |
| **Overall Verdict** | **FAIL** (1 PASS / 3 FAIL; 0 Code Blockers; Actionable Design Findings) |

---

## 1. Executive Summary

This report delivers the independent QA design review of Shen's N2 design deliverable (`review-artifacts/shen-n2-design-2026-11-09.md`), submitted on branch `shen/n2-design` (head `9c8ad68`, base `25f0d6f`). Per Cino's standing process, this review evaluates the document purely at the design and architectural contract level without modifying or merging the branch.

The document demonstrates strict boundary discipline regarding project invariants: it explicitly keeps I5 closed (reaffirming `EngineConnections = Unavailable` for v0.1.0 per the owner ruling of 2026-11-08), maintains `SCHEMA_VERSION` at 2, adds zero telemetry, and introduces no admin rights, system service daemons, or OS network modifications. This boundary compliance earns a **PASS** on Gate (c).

However, as an architectural design deliverable for the dispatched N2 package, the document falls significantly short of the required specificity, rigor, and completeness. The document explicitly identifies itself in its header as an early draft (`DRAFT - not filed, not posted`). Substantively:
1. **Scope Fidelity (Gate a — FAIL):** It omits the core mechanics of family selection (racing vs sequential fallback), defines zero timers, provides no fallback error taxonomy, and leaves measurement methodology and instrumentation as high-level notes.
2. **Standing Gates (Gate b — FAIL):** The document explicitly concedes that both standing gates (same-representation proof and proof-of-benefit) remain open and blocked, offering only a 2-bullet restatement of gate definitions rather than an executable measurement plan. Furthermore, representation binding during an N2 single-path family switch is left unspecified.
3. **Internal Consistency (Gate d — FAIL):** Timers are completely absent; family health states are informal without a state transition model; and key architectural concerns (such as test matrices, benchmark harnesses, and scheduler interactions) are deferred as placeholders to "the implementation slice".

Consequently, the deliverable receives an overall verdict of **FAIL**. Branch `shen/n2-design` must **not** be merged in its current form. Detailed section citations and actionable remediation steps are set out below to assist Shen in producing a passing revision.

---

## 2. Gate-by-Gate Evaluation & Section Evidence

### Gate (a): Scope Fidelity
**Criteria:**
The document must deliver the complete N2 package as dispatched:
- Family selection policy (analyzing and specifying racing vs sequential fallback with concrete timers);
- Fallback triggers and a comprehensive error taxonomy;
- Concrete interaction with PR 4 representation gates;
- Clear instrumentation implications;
- An actionable, executable measurement plan;
- An explicit non-goals section;
- An explicit decisions-needed-from-Cino list.

**Audit & Findings:**
1. **Family Selection Policy & Timers (§2.1):**
   - The document states in §2.1 (lines 33–34):
     > *"Per-origin, per-family health is measured from the engine's own connections, not from one-off curl runs: each family (IPv4, IPv6) gets its own latency/throughput observation from real download traffic, aged out when stale.*
     > *Selection prefers the healthy family with the better observed latency for the first range; the other family is the fallback, not a parallel path, until N3 is separately gated. A family that fails handshake or stalls is demoted for that origin until a fresh observation clears it."*
   - **Omission:** The document fails to define whether family selection evaluates endpoints sequentially or via concurrent connection racing (e.g., Happy Eyeballs RFC 8305 / RFC 6555 staggered connection racing). 
   - **Absence of Timers:** There are **zero** timer values or units anywhere in §2.1 or the entire document. The phrase *"aged out when stale"* provides no cache TTL (e.g., 60s, 300s, 10m). The phrase *"stalls"* provides no stall detection interval or throughput threshold. No connection attempt delay timer (e.g., 250ms), connect timeout, or TLS handshake timeout is defined.
2. **Fallback Triggers & Error Taxonomy (§2.1):**
   - Section 2.1 offers only a single colloquial phrase: *"A family that fails handshake or stalls is demoted for that origin until a fresh observation clears it."*
   - **Omission:** There is no error taxonomy. A robust design must categorize which failure modes trigger an immediate family fallback versus which constitute hard terminal errors. Specifically, it lacks classification for:
     - Immediate network refusals (TCP RST, ICMP host/network unreachable);
     - Connection timeouts (SYN packet drop, route black-holing);
     - DNS-level outcomes (IPv6 AAAA absence vs dual-stack resolution);
     - TLS-level failures (TLS alert/bad certificate—which should fail the task, not switch families—vs TLS handshake timeout);
     - Stalls mid-transfer (idle socket timeout vs sustained low-throughput floor);
     - HTTP responses (e.g., 4xx client errors vs 5xx server gateway errors).
3. **Interaction with PR 4 Representation Gates (§1.3, §2.2, §4):**
   - In §1.3 (lines 27–28) and §2.2 (lines 39–42), the document accurately notes that under PR 4, tasks advance coverage only under `RepresentationBound` (strong ETag, final URL, length, identity encoding), and that single-path resumes from offset 0 if there is no strong ETag.
   - However, §2.2 discusses this exclusively for N3 (multi-path range assignment). The document fails to specify how an N2 family fallback during single-path execution interacts with PR 4: if Range 0 begins over IPv6, stalls, and falls back to IPv4, must the engine re-verify the `RepresentationBound` headers over IPv4 before resuming, or must the range restart from byte 0?
4. **Instrumentation Implications (§1.3, §4):**
   - Section 1.3 (line 26) and §4 (line 61) note that multi-path implementation will require revisiting I5 because *"path allocation needs real per-protocol counts"*.
   - However, for N2 itself, the document proposes maintaining *"per-origin, per-family latency/throughput observation from real download traffic"* without detailing where these observations reside, how memory usage is bounded, or how this instrumentation complies with engine connection accounting.
5. **Measurement Plan (§4):**
   - Section 4 provides only two brief bullet points (lines 59–60):
     > *- Same-representation proof: a test matrix showing two paths fetching the same RepresentationBound, plus the mismatch cases (ETag change mid-task, length change, final-URL change) failing closed per PR 4 rules.*
     > *- Benefit proof: a real multi-range measurement with the UDM engine (not curl), against the same origins and file sizes, with Qwen's rebuttal, per the note's requirement. The gate is met only when Cino says it is met.*
   - This merely recites the names of the two standing gates; it does not constitute a measurement plan. It lacks target origin topologies, test matrix parameters, file sizes, concurrency levels, statistical variance criteria, and a concrete test harness design.
6. **Non-Goals & Cino Decisions (§3, §5):**
   - Non-goals are explicitly and properly articulated in §3 (lines 50–55).
   - Decisions needed from Cino are enumerated in §5 (Q1–Q5).

**Gate (a) Result:** **FAIL**

---

### Gate (b): Standing Gates
**Criteria:**
- The measurement plan must credibly satisfy BOTH gates that precede any N3 work:
  1. Same-representation proof;
  2. Proof of benefit.
- It must reflect Cino's rationale that IPv4 and IPv6 are effectively two separate identities with per-family limits.
- The design must not mix representations across a family switch.

**Audit & Findings:**
1. **Satisfaction of Both Standing Gates (§1.1, §3, §4, §5 Q1):**
   - Rather than presenting a plan that credibly satisfies the two gates, the document explicitly acknowledges that both gates remain unmet and blocked:
     - §1.1 (lines 14–15): *"Gate status: BLOCKED, both proofs open... Nothing in this document clears either proof. It records what each proof must show and what evidence exists so far."*
     - §3 (line 52): *"No claim that the benefit gate is met. The +53% parallel figure in 1.2 is a single-flow curl observation, not engine throughput, and is not a benefit proof."*
     - §5 Q1 (line 66): *"Q1. Benefit gate: is the benefit gate met, on what measurement? Cino's decision, still owed."*
   - Because §4 provides only high-level conceptual bullet points rather than an executable measurement harness or empirical data, the standing gates remain open.
2. **Reflection of Cino's Rationale (§1.2):**
   - Section 1.2 (line 22) correctly and verbatim integrates Cino's 2026-11-06 rationale retrieved from gateway ticket `20261108T200000-6b0b64`:
     > *"N2 gates and rationale: Cino, 2026-11-06 - a device IPv4 and IPv6 are effectively two separate identities (separate routing and ISP/hosting policy), so per-IP limits are enforced per family and dual-family ranges can double the effective cap; limits bound to account/token are unaffected - hence the proof-of-benefit gate before N3, and the same-representation proof before any multi-path work."*
   - This requirement is accurately reflected.
3. **No Representation Mixing Across Family Switch (§2.1, §2.2):**
   - In §2.2 (line 39), the design enforces that for N3 multi-path: *"Two paths must be fetching the SAME representation; a representation mismatch on any path fails that path's ranges closed"*.
   - However, for N2 (single-path dual-stack fallback), the document does not specify safeguards against representation mixing. If a download commences on IPv6 and encounters a stall, falling back to IPv4 for the remainder of the file or subsequent ranges, the specification does not explicitly mandate verifying that the IPv4 endpoint serves the identical `RepresentationBound` before appending bytes to disk.

**Gate (b) Result:** **FAIL**

---

### Gate (c): Boundaries
**Criteria:**
- Must NOT reopen I5 (engine connection total stays `Unavailable` for v0.1.0 per the owner ruling of 2026-11-08);
- Keeps `SCHEMA_VERSION` at 2;
- Adds no telemetry;
- Adds no admin or service components.

**Audit & Findings:**
1. **I5 Compliance (§1.3, §3, §4):**
   - In §1.3 (line 26), the document explicitly affirms Cino's acceptance:
     > *"Connection accounting (I5): Shen's proposal was ACCEPTED by Cino - formally accept EngineConnections=Unavailable for v0.1.0 instead of owning/replacing the H1/H2 pool; totals are never derived from per-protocol counts. Reopen triggers include 'N2/N3 multi-path starts'. So an N2 implementation slice must revisit I5: path allocation needs real per-protocol counts, and the Unavailable acceptance cannot be carried into multi-path silently. This document records the dependency; it does not redesign I5."*
   - Reaffirmed as an explicit non-goal in §3 (line 54) and as a future slice prerequisite in §4 (line 61). I5 remains strictly closed.
2. **Schema Invariance (§2.3):**
   - Section 2.3 (line 46) explicitly specifies: *"Schema stays 2 unless Cino orders a bump. No schema migration is part of this design."*
3. **Zero Telemetry (§2.3):**
   - Section 2.3 (line 48) confirms no changes to IPC, updater, GUI, or trust model. No analytics, tracking, or telemetry reporting is introduced.
4. **No Admin Rights or Services (§2.1, §2.3):**
   - Section 2.1 (line 35) explicitly stipulates: *"No temporary IPv6 disable, no OS network change, no change to the user's system settings. Selection happens inside the engine only."*
   - No background Windows services, elevated privileges, or system-wide configuration modifications are introduced.

**Gate (c) Result:** **PASS**

---

### Gate (d): Internal Consistency
**Criteria:**
- Timers, state names, and terms must be used consistently;
- No placeholder sections;
- Every decision needed from Cino must be listed explicitly at the end.

**Audit & Findings:**
1. **Timers & State Machine (§2.1):**
   - As noted under Gate (a), the document specifies **zero timer constants, intervals, or units** (no connection timeout, stall detection timeout, Happy Eyeballs racing delay, or cache TTL). Timers cannot be judged consistent because none are defined.
   - Family health states are referenced informally (*"healthy family"*, *"demoted"*) without a defined enum or transition model (e.g., `Untested`, `Healthy`, `Degraded`, `Demoted`, `Dead`).
   - The document retains an internal draft marker in its title and header (§0, line 0: *"DRAFT - not filed, not posted"*; line 7: *"Status: DRAFT prepared 2026-11-09. Not filed to any branch, not posted to the gateway, not reviewed."*), conflicting with its formal submission on branch `shen/n2-design` at commit `9c8ad68`.
2. **Placeholder Sections (§4, §5 Q5):**
   - Section 4 (*"Verification gates"*) is effectively an enumerated placeholder deferring the definition of the test matrix, benchmark suite, and instrumentation design to "the implementation slice".
   - Section 5 Q5 (line 70) explicitly declines to answer scheduler interaction: *"Scheduler interaction: does multi-path change the scheduler's queueing or the speed limiter? Out of scope here; the implementation slice must answer it."* A design deliverable cannot defer core interactions of its own scope to the implementation slice.
3. **Decisions-Needed List (§5):**
   - Section 5 explicitly lists 5 structured open questions (Q1: Benefit gate, Q2: Explicit start, Q3: N2 gates provenance, Q4: Path-count policy, Q5: Scheduler interaction).

**Gate (d) Result:** **FAIL**

---

## 3. Summary of Gates & Findings

| Gate | Description | Status | Primary Section Evidence |
|:---:|---|:---:|:---|
| **(a)** | Scope Fidelity (Family selection mechanics, timers, error taxonomy, PR 4, measurement plan) | **FAIL** | §2.1 (no timers, no racing/fallback mechanics, no taxonomy); §4 (no measurement plan) |
| **(b)** | Standing Gates (Same-representation proof, proof-of-benefit, Cino rationale, representation mixing) | **FAIL** | §1.1, §3, §4, §5 Q1 (gates admitted open/blocked); §2.1 (fallback representation unhandled) |
| **(c)** | Boundaries (I5 Unavailable for v0.1.0, SCHEMA_VERSION=2, no telemetry, no admin/services) | **PASS** | §1.3, §2.1, §2.3, §3, §4 (I5 respected, Schema 2 pinned, zero telemetry/services) |
| **(d)** | Internal Consistency (Consistent timers, state names, no placeholders, Cino decisions list) | **FAIL** | §0, §2.1 (zero timers, informal states); §4, §5 Q5 (deferral placeholders to implementation) |

---

## 4. Actionable Remediation for Shen

To achieve a passing review on revision, the architecture seat should address the following specific deficiencies:

1. **Specify Selection Policy & Timers (§2.1):**
   - Clarify whether N2 uses Happy Eyeballs RFC 8305 connection racing (e.g., attempt IPv6 first, stagger IPv4 by 250 ms) or sequential fallback.
   - Define exact numeric timers: connection attempt timeout, TLS handshake timeout, stall detection duration (e.g., 5 seconds with 0 bytes transferred), and health observation cache TTL (e.g., 300 seconds).
2. **Formulate Error Taxonomy (§2.1):**
   - Define a structured error classification table specifying which network errors trigger immediate family fallback (e.g., `ECONNREFUSED`, `EHOSTUNREACH`, connect timeout) versus errors that fail the task immediately (e.g., TLS certificate validation errors, HTTP 401/403/404).
3. **Enforce Representation Invariance for Single-Path Fallback (§2.1, §2.2):**
   - Explicitly specify that if family fallback occurs during single-path downloading, the new connection must validate against the existing `RepresentationBound` before writing to disk, failing closed if any attribute mismatches.
4. **Develop an Executable Measurement Plan (§4):**
   - Define the concrete benchmark methodology required to satisfy the proof-of-benefit gate: specify target test endpoints (e.g., dual-stack CDNs), file sizes (e.g., 10 MB, 50 MB, 500 MB), concurrency levels, metric definitions (goodput, RTT, retransmission rate), and statistical threshold criteria (+X% improvement over single family with p < 0.05).
5. **Formalize State Model & Eliminate Placeholders (§4, §5):**
   - Provide a formal state transition diagram or table for per-origin family health (e.g., `Untested`, `Healthy`, `Demoted`).
   - Address scheduler and speed-limiter interactions directly within the design rather than deferring them to the implementation slice. Remove the obsolete "DRAFT" header markers.

---

## 5. Review Conclusion & Merge Readiness

The N2 design deliverable (`review-artifacts/shen-n2-design-2026-11-09.md`) on branch `shen/n2-design` (commit `9c8ad68`) strictly honors project boundaries and invariant limits (Gate c PASS), but is incomplete in scope, lacks essential technical specifications (timers, error taxonomy, measurement methodology), and defers critical architectural decisions.

**Overall Verdict: FAIL.**  
Branch `shen/n2-design` is **NOT** cleared for merge into `main`. The branch remains untouched on local git. Revision is returned to Shen.
