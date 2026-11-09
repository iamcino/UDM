# N2 multi-path design (DRAFT - not filed, not posted)

- File (when filed): `review-artifacts/shen-n2-design-2026-11-09.md`
- Package: N2 dual-stack selection and multi-path range assignment (design only, no code)
- Base: canonical local main `25f0d6f` (docs package merged; parents `b4546ad` + `debc495`)
- Author/seat: Shen, UDM architecture/integration seat
- Gateway tickets: design ticket `20261108T192915-030d80` (claimed); claim entry `shen/n2-design 800932c` filed by Garen as scribe
- Status: DRAFT prepared 2026-11-09. Not filed to any branch, not posted to the gateway, not reviewed. House process still applies: deliverable filed verbatim from gateway parts, Darius independent review, merge only after Darius PASS, Cino decides merge per package. `review-artifacts/` is private-only and must never reach GitLab.
- GAP FILLED 2026-11-09: the verbatim text of the "N2 gates 2026-11-06" coordinator-channel record was retrieved by Shen via `gw show` on Garen gateway ticket `20261108T200000-6b0b64` and is pasted verbatim in section 1.2 below. It was not reconstructed from memory.

## 1. Recorded state (not decided by this document)

### 1.1 Gate status: BLOCKED, both proofs open

- "N2/N3 dual-stack selection and multi-path range assignment. Owner: Viktor. Gate: blocked; same-representation proof plus a benefit proof are still open; Garen's 2026-11-06 measurement is input only. Cino: explicit start, and whether the benefit gate is met." (Source: `note_for_agents.md`, post-PR-20 open-items list, item 4, at base.)
- Nothing in this document clears either proof. It records what each proof must show and what evidence exists so far.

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

- Per-origin, per-family health is measured from the engine's own connections, not from one-off curl runs: each family (IPv4, IPv6) gets its own latency/throughput observation from real download traffic, aged out when stale.
- Selection prefers the healthy family with the better observed latency for the first range; the other family is the fallback, not a parallel path, until N3 is separately gated. A family that fails handshake or stalls is demoted for that origin until a fresh observation clears it.
- No temporary IPv6 disable, no OS network change, no change to the user's system settings. Selection happens inside the engine only.

### 2.2 Multi-path range assignment (N3 shape, gated)

- Ranges are assigned only when the task holds a RepresentationBound (strong ETag, final URL, length, identity encoding). Two paths must be fetching the SAME representation; a representation mismatch on any path fails that path's ranges closed (PR 4 restart rules apply: one restart, then Failed; explicit Retry is the only zero).
- No strong ETag means no multi-path for that task: single-path, resume from offset 0 on mismatch. Last-Modified never binds ranges.
- Generation fencing stays per-run (PR 3): a stale generation's ranges are never applied, and partial-cancel coverage follows the PR 5 fault-chain rules. Multi-path adds no new permit model: PR 3 has no write-permit registry by design (Darius gate (f), verdict cd4427d), and this design adds none.
- Range completion is committed durably (single redb transaction per the PR 4 representation_bound precedent) before the live record is updated, so crash recovery cannot publish a range twice or lose one silently.

### 2.3 What stays untouched

- Schema stays 2 unless Cino orders a bump. No schema migration is part of this design.
- Single-path behaviour for tasks that do not qualify for multi-path is unchanged.
- No change to IPC, updater, GUI, or the download trust model (rustls + OS trust store).

## 3. Non-goals (explicitly out of this design)

- No claim that the benefit gate is met. The +53% parallel figure in 1.2 is a single-flow curl observation, not engine throughput, and is not a benefit proof.
- No N3 implementation, no range-assignment code, no scheduler change.
- No I5 redesign (see 1.3: dependency recorded, redesign owed to the implementation slice).
- No decision on the N2 gates 2026-11-06 beyond what section 1 records; the verbatim gate text is now in section 1.2 (gap filled, see header note).

## 4. Verification gates (for Darius review and the implementation slice)

- Same-representation proof: a test matrix showing two paths fetching the same RepresentationBound, plus the mismatch cases (ETag change mid-task, length change, final-URL change) failing closed per PR 4 rules.
- Benefit proof: a real multi-range measurement with the UDM engine (not curl), against the same origins and file sizes, with Qwen's rebuttal, per the note's requirement. The gate is met only when Cino says it is met.
- I5 revisit: the implementation slice must state what per-protocol counts multi-path needs and how they are obtained honestly, or state that it cannot proceed without that work.
- Windows run of the full workspace, as for other slices.

## 5. Open questions (for Cino / Darius - this document does not answer them)

- Q1. Benefit gate: is the benefit gate met, on what measurement? Cino's decision, still owed.
- Q2. Explicit start: Cino's explicit start for N2/N3 implementation is still owed. This design is not that start.
- Q3. N2 gates 2026-11-06: verbatim text pasted from gateway ticket `20261108T200000-6b0b64` into section 1.2 on 2026-11-09 (gap filled). No open question remains on provenance; the gates themselves remain open per Q1/Q2.
- Q4. Path-count policy: how many parallel paths per task, and is there a per-origin cap? Undecided; the design proposes "fallback first, parallel only under N3", but the cap is a Cino decision, tied to the N1 connection budget which is itself undecided.
- Q5. Scheduler interaction: does multi-path change the scheduler's queueing or the speed limiter? Out of scope here; the implementation slice must answer it.

## 6. Provenance and status notes

- Gate status and measurement: `note_for_agents.md` at base (items cited in 1.1 and 1.2); measurement file `review-artifacts/garen-dual-stack-measurement-2026-11-06.md`.
- Representation bound: PR 4 spec `review-artifacts/viktor-usagi-pr4-representation-spec-2026-11-08.md` and Darius review; PR 5 verdicts for fault chains.
- I5 acceptance: Cino owner decision 2026-11-08 (Shen's proposal, accepted; recorded in docs/ARCHITECTURE.md in the merged docs package).
- GitHub sync is PAUSED (account iamcino flagged, appeal open); no push to GitHub until lifted. When restored, pushes go only via the Addax IP. Nothing in this package touches GitHub or GitLab.
