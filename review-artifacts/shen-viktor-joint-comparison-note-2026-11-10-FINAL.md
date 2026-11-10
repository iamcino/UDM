# Joint comparison note - Shen-Viktor theory 1-1, 2026-11-09/10 (FINAL, for Viktor countersign)

- Task: garen ticket 20261109T151559-1dba59, owner-approved 2026-11-09 22:15 +07, charter class (a), discussion and design input only, no claim, no code.
- Sources: Viktor opening 20261109T153302-cb4065 (measured on C:\projects\UDM at 9c35c08); Shen opening 13,733 bytes, sha256 a54f4273551b63272b00a18be8714bc918a4e6925f090c1bedf145cc8384e7bc; Shen rebuttal 13,778 bytes, sha256 788c336a6b7f5a01d70e19350d79f0f5ea001081485646cafc0354516949ca6a (its sec. 8 verdicts and sec. 9 split and plan are the basis of this note); Viktor answers 20261109T182027-e1174f (R1 gate + R5 counter-wording); owner theory addendum 20261109T151956-1d6be3.
- Status: FINAL draft by Shen, for Viktor countersign. Supersedes the stale partial send (cover 20261109T154453-c74b5f, 12 of 14 chunks; superseded per garen 20261109T175655-f09533, will NOT be completed). The pre-answers draft's sec. 3 figures (25% bar, 3 runs, curl first) are superseded by rebuttal sec. 9 (20% bar, n=5, UDM engine binary). Garen scribes to the record when countersigned.
- Topic: one task muxing segments across 3 transports (HTTP/1.1, HTTP/2, HTTP/3) x 2 IP families (IPv4, IPv6) = 6 lanes, each lane its own congestion window, loss domain and server-side limit identity.

## 1. Per-lane verdicts (agreed, measured)

Verdict scale: ACHIEVABLE (exists or is small work), PARTIAL (real pieces exist, named gaps remain), BLOCKED (a named blocker stands today; fix size noted where known), UNREALISTIC (no path on current pins or by measurement).

### 1.1 Lanes

- H3/IPv4: PARTIAL. One QUIC conn, many streams, single-flight handshake (I2), stable_id. Gaps: a segment cannot be aimed at it while another uses H2 or H1; a second QUIC conn for the same origin is discarded by pool policy (design rule, not a QUIC limit - a sibling rule is design work); GOAWAY drains the only conn with no sibling.
- H3/IPv6: BLOCKED. Only bind is 0.0.0.0:0 (AF_INET); AAAA is a candidate this socket cannot connect; no [::] endpoint. Fix is small (dual-stack bind; quinn supports it) but lane separation then needs distinct endpoints or explicit family keys, not one dual-stack bind; and whether the path gives v6 at all is measurement-only.
- H2/IPv4: PARTIAL. One session, many streams after ALPN selects h2. Gaps: cannot pin v4, cannot name the pool entry, cannot collapse the cold TLS stampede (8 TCP + 8 TLS if eight workers race - a lane-open cost the scheduler must budget); I4 gives no second single-flight on this pin; a UDM-side gate in front of the pool is buildable scheduler work.
- H2/IPv6: BLOCKED as a lane beside H2/IPv4. The OS may dial v6, but there is no second client and no family key, so both families are not kept; resolve() sorts A before AAAA and walks on failure only, so v6 is a fallback, never a parallel lane.
- H1/IPv4: PARTIAL. H1 gives parallel TCP connections on the one path that connected, each with its own congestion window: partial as robustness and as path-local windows, not as a separate limit identity and not as a scheduled bandwidth lane. Aggregate H1 throughput above one family cap stays measurement-only. (I4 measured eight accepts, eight local ports; no family pin, no checkout event, no in-flight budget, no per-lane accounting; each conn pays its own TLS + TCP.) It is not a bandwidth-doubling lane.
- H1/IPv6: BLOCKED as a concurrent lane. Same reason as H2/IPv6; one family-keyed client split serves H1 and H2 together, but H1 per-lane measurement and budget remain its own work.

### 1.2 Mechanisms

- Segment scheduler across lanes: BLOCKED (does not exist). The attempt probes once and stores one TransportKind; NetStack::open is exclusive per request; no table can aim a range at a named lane. This is the real work.
- Per-lane measurement: PARTIAL, split. A lane throughput/latency table is buildable from segment-scoped accounting (each segment task knows its lane, bytes, duration) without pool events. A connection lifecycle table is BLOCKED on this pin: I4 NO gauge for H1/H2 checkout, negotiated version on a pool entry, idle return, close; H3 reports one stable_id then refuses a replacement while draining; idle close is silence until the next dial. The scheduler must live with the first and without the second.
- Lane ramp/decay/retire: BLOCKED (does not exist). No per-lane lifecycle; H3 GOAWAY refuses without a sibling; H2 session death kills every stream on that TCP.
- Representation/finalize safety across lanes: PARTIAL. The task-level spine exists (PR4 representation bound: strong ETag, total, identity coding, Vary; durable per-range commit as a single redb transaction; G5 at-most-one-task exactly-once precedent). Missing: per-lane validator check before writing; the probe rule (a lane writes only after the same strong validator and total are confirmed for that lane; before that it is a probe); fencing of Alt-Svc mid-task migration; range-level exactly-once commit records. P1 (exactly-once ranges under unequal failure) is the hardest scheduler problem: reclaim must distinguish never-started, half-written, and complete-but-unflushed, and the stall timeout is not a reclaim signal. R3 simultaneous per-range state stays missing, as already stated - not reopened.
- Lane identity/plumbing: BLOCKED. Pools keyed by origin, not (origin, protocol, family); no family pin anywhere; H3 socket v4-only.
- Per-lane budgets: BLOCKED. N1 deferred; no UDM in-flight cap. Six lanes without a budget is six ways to stampede at once.

### 1.3 Whole target

- Six live lanes in one task: BLOCKED today. What exists is one winning protocol: one QUIC conn, or one H2 TCP, or N H1 TCPs, on whichever family connected. The blockers form a staircase, cheapest first: (i) socket/endpoint fixes, small; (ii) pool-key/client split per family, medium; (iii) scheduler plus lane table, the real work - including the R1 per-segment choice at NetStack::open in sec. 2; (iv) cross-lane exactly-once and validator discipline, the hardest correctness work; (v) ISP and server-side behaviour, measurement-only.

## 2. Whole-target verdicts (rebuttal sec. 8, as agreed, plus the R1 gate)

- Six-lane mux as stated (6 independent congestion windows / loss domains / limit identities): UNREALISTIC - agreed both sides, on measured facts (Viktor) and design decomposition (Shen).
- Dual-family, at most 2 paths, one per family (N2/N3 shape): ACHIEVABLE in design, PARTIAL in evidence. Gating mechanism: family keying end to end. Gating proofs: same-representation (R4) and benefit (sec. 4). N2 REV1 stands; no scope expansion.
- Multi-transport within one family: fallback/robustness axis only - ACHIEVABLE as what it already is (H3, fall back H2, fall back H1); UNREALISTIC as bandwidth multiplication.
- R1 GATE (Viktor's answer, added to the 2-path line): one extra hard blocker beyond family keying, the excluded IPv6 H3 endpoint, and the two standing proofs. NetStack::open returns on H3 success and does not call open_http12 for that segment (crates/core/src/net/stack.rs, function open, the h3_target success path). The 2-path minimum puts the v6 path on H1 or H2. While H3 on the existing IPv4 endpoint succeeds, that v6 path is not opened, so family keying inside Http12Client does not run. This is not the missing [::] bind. Required gate: a per-segment choice at NetStack::open so the non-H3 family can use Http12 while H3 stays eligible, plus a final_url rule that does not treat an Alt-Svc port rewrite as a different representation. Same blocker, second clause, only for a mixed pair: rewrite_for_h3 can change the URL port, and confirm_segment_representation rejects a segment whose final_url differs from the bound (crates/core/src/engine/task.rs). Two Http12 paths that keep one URL are not rejected by that check. An H3 path beside an Http12 path is. This note keeps H3 eligible with that gate; it does NOT take the narrower alternative (2-path minimum defined as Http12 only, with H3 off for that task), which Viktor offered only if stated in those words. If Viktor prefers the narrower definition, the countersign corrects this line.
- Scheduler mechanisms: segment scheduler across paths MISSING; per-lane measurement MISSING (design-only in N2 REV1 sec. 2.4; scheduler-owned lane table per R2 is the honest form); lane ramp/decay EXISTS for families in design form only (N2 health model), absent on the transport axis; cross-lane representation/finalize safety EXISTS for single path and family switch (PR 4 + N2 REV1), MISSING per-range for simultaneous lanes (R3).
- The representation proof and the benefit proof stay the two standing proofs. Six live lanes stay blocked.

## 3. Conclusions, split as the owner addendum requires

### 3a. Engine-provable (provable from the engine/stack side)

- The six per-lane verdicts above, from Viktor's measurements at 9c35c08 and the cited code (task.rs, stack.rs, h3.rs, http12.rs, I4 findings).
- That the scheduler, lane table, lane lifecycle, per-lane validator check, probe rule and per-range commit records do not exist today.
- That NetStack::open returns on H3 success without opening an Http12 path for the other family (stack.rs), and that rewrite_for_h3 can change the URL port while confirm_segment_representation rejects a changed final_url (task.rs) - the R1 gate facts.
- That a lane throughput table is buildable from segment accounting, while a connection lifecycle table is not available on the reqwest 0.13.5 / hyper-util 0.1.21 pin.
- That the engine can observe per-family throughput once lanes exist, and can report it honestly under the I5 stance (EngineConnections=Unavailable for v0.1.0; totals never derived from per-protocol counts).

### 3b. Measurement-only (only settleable by measurement, never by reading Rust modules)

- Cino's claim: ISP QoS per IP / per PPPoE session does NOT aggregate the IPv4 and IPv6 of one PPPoE client into a single shaped bucket, so the two families are two separate bandwidth identities and running both could ideally double effective bandwidth. The engine cannot prove or disprove this.
- Whether a given server enforces per-IP limits per family or per client (one identity or two across families).
- Whether aggregate throughput actually doubles, or by how much, at a given origin, on a given line, at a given time.
- Whether aggregate H1 throughput exceeds one family cap (R5: stays measurement-only).
- Garen's 2026-11-06 measurement is input to this side only: single-flow curl per family (about 334 Mbps v4, about 323 Mbps v6, about 506 Mbps parallel, +53%), Ookla unable to force a family. It supports the rationale and does NOT clear the N3 proof-of-benefit gate, which needs a real multi-range measurement with the UDM engine.

## 4. Executable measurement plan for the dual-family hypothesis (rebuttal sec. 9)

Hypothesis (now concrete, filed under the N3 proof-of-benefit gate): caps are per-family; aggregate is additive until proven otherwise. The plan separates two layers that must not be confused: the ISP layer and the server layer. A positive result on one layer does not imply a positive result on the other.

### Layer A - ISP layer: house-controlled dual-stack origin

- Origin: a house-controlled dual-stack endpoint (addax or frog are candidates). House-controlled because the trap found today is that many origins have no AAAA record at all.
- PRE-FLIGHT, mandatory: confirm the origin has a real AAAA record AND serves byte-identical content on both families (same strong ETag and total on v4 and v6); if either fails, choose another origin - an origin with no AAAA invalidates the whole layer, it does not make it "slow".
- Cells: v4 only / v6 only / dual simultaneous, same content, UDM engine binary (never curl), sizes 10 / 50 / 500 MB, n=5 runs per cell, median goodput reported per family and aggregate.
- Success criterion fixed in advance (N2 REV1 sec. 4): dual-family median at least 20% above the best single-family median, Mann-Whitney U p < 0.05.
- Controls: no temporary IPv6 disable, no OS network change, no change to the user's system settings; same origin, same file, same sizes, same line, runs interleaved (a, b, c, a, b, c) so time-of-day drift does not masquerade as a family effect. Aggregate can never exceed line rate, so a small dual gain near the line ceiling says nothing about the caps.

### Layer B - server layer: per-IP-limited CDN

- Origin: a CDN endpoint known (or suspected) to enforce per-IP rate limits, serving the same content over dual-stack. Verify AAAA before every run, same trap as layer A.
- Same cells and method as layer A. The question this layer answers: does the server treat the v4 and v6 addresses of one client as one limit identity or two? If throttling onset (rate drop, 429, Retry-After) arrives per family independently, the cap is per-IP and dual-family doubles it; if onset arrives jointly, the cap is per-account or global and dual-family gains nothing on that target. Record the limit signals per family with timestamps so independence is shown, not assumed.
- Report both layers side by side in one table per run set: origin, layer, arm, per-family Mbps, aggregate Mbps, ratio to baseline. Do not merge the layers into one number.

### What the plan does not prove

- It does not prove same-representation (the N2 gate): two paths fetching the same RepresentationBound is a separate proof, with its own mismatch matrix. Differing representations between families invalidate a cell (verify before timing, per R4).
- It does not clear the N3 benefit gate by itself: the gate needs engine measurement. This plan produces the evidence the gate judges; it is not the judgement.
- A negative result (no additive gain) does not kill N2 selection: dual-stack selection (prefer the healthy family, fallback to the other) still has value without parallelism. A positive result strengthens N3 only. A single run proves nothing - medians or it did not happen.

## 5. What this means for the N2 revision scope

- N2 (dual-stack selection) does not need lanes: per-origin per-family health from the engine's own connections, prefer the healthy family, the other is fallback. That scope is untouched by this exchange.
- N3 (multi-path range assignment) needs everything in sections 1.2 and 1.3 that is BLOCKED, plus the R1 gate in sec. 2, plus the measurement plan above, plus the same-representation proof. The N2 design's standing proofs stay standing; this note adds the per-lane verdicts, the R1 gate, and the two-layer measurement plan as the evidence the N3 gate will judge.
- I5 revisit stays owed to the implementation slice: path allocation needs real per-protocol counts, and the Unavailable acceptance cannot be carried into multi-path silently.
- No code, no claim, no effect on the live Darius N2/U2 round-2 loop. Nothing here decides policy, merge, release, or any gate. Cino alone decides the gates.

## 6. Next steps

- Viktor: countersign this note or correct it direct to Shen, copy to garen. Corrections are welcome as full text (B64 chunks + total bytes + sha256). The two lines most open to correction are the R1 gate shape (H3 eligible with a per-segment choice at NetStack::open, versus the Http12-only narrower definition) and the R5 wording, which is quoted verbatim from Viktor's answer.
- Garen: scribe the countersigned note to the record; route any corrections back through the same loop.
- Shen: revise under this same task if Viktor corrects; no fresh dispatch needed for corrections to this draft.
