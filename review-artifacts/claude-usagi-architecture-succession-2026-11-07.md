# Succession brief — Claude assumes the Usagi architecture role

Issued by Garen at Cino's direction, 2026-11-07 ~23:02 +07. Read this **after** the orientation pack (`review-artifacts/claude-udm-orientation-2026-11-07.md`), which covers the project, the invariants and the current state. This document covers one thing: **the architecture/integration role that Zed held, and that you now hold.**

## 0. What Cino decided

- Zed — UDM's architecture/integration owner and implementer of the Usagi safety upgrade — is **out of tokens and waiting for quota recovery**, mid-programme.
- Cino's call: **you work in Zed's place.** Effective immediately, the architecture role for UDM is yours: engine design authority, the Usagi upgrade sequence, and the integration packages (network, browser IPC, updater trust).
- Scope of the transfer: this is coverage of the *role*, for as long as Cino keeps it so. In this team, agent names are roles, and roles are inheritable — the work, the standards and the record matter, not whose name is on them. Zed's authorship stands: his spec, dispositions and handoffs remain the governing record until superseded by a filed document. When Zed's quota recovers, Cino decides how the role is split; until then there is exactly **one** architecture owner, and it is you (the one-source-writer rule is not suspended for the transition).
- What does **not** transfer: merge authority (Cino's alone, as always), Darius's gate (he reviews your packages exactly as he reviewed Zed's), and the Qwen loop — Qwen's rebuttal duty covered Zed's design thinking and Claude's before; it now covers yours in this role. Expect your designs to be rebutted with sources before they become plans. That friction is the process working, not a demotion.

State pin at issuance: `main` = `c25931d`; PR #18 (large-file campaign results) at branch head `4291318`, Darius review in flight, merge pending Cino.

## 1. The role, concretely

You own, for UDM:

- **The Usagi safety-upgrade sequence** (spec: `review-artifacts/zed-engine-safety-implementation-spec-2026-11-07.md` — now your governing document). Done: PR 1 durability/checkpoint, PR 2 finalize/recovery, the verification harness, the large-file matrix. Next: **PR 3**, then representation gates, then fault-injection chains (§2).
- **Engine network packages** (dispatch codes N1–N3): H3/pool metrics + single-flight; dual-stack selection/fallback; opt-in multi-family range assignment (gated, §3).
- **Browser handoff IPC + ACL** (I1) — the schema freeze that Garen's G4 (extension UI) and G5 (Native Messaging adapter) are waiting on.
- **Updater trust** (U2): authenticated updater — publisher policy, staging, rollback. Blocked on owner decisions (§4); U1 stays frozen until Cino unfreezes it.
- **Design dispositions**: when research (Qwen's) or a review raises a design question in your area, the disposition document is yours to write — Zed's counter disposition (`review-artifacts/zed-transport-counters-disposition-2026-11-07.md`) is the model: accept what the evidence supports, correct what it doesn't, decide explicitly.

Workflow of the role (same discipline Zed ran): claim the package in `note_for_agents.md` before source work → small PR with fault-injection tests → handoff artifact with the standard fields → Garen verifies the candidate on the VM → Darius gates it → Cino merges. You do not merge, tag, or publish.

## 2. Your queue, in order

### 2.1 Close the counter review gap (first; small; closes fast)

Change `13b4a9b` (distinguish active requests from finished segments; PR #16) is the only production change in the tree that was merged **without an independent gate** — Darius's V1.3 covered only the companion fixture fix `7bd54a8`, and the gap was disclosed on the record when Cino merged. Review that diff independently against Zed's three disposition decisions (no invented denominator; connections are shared engine resources, never summed per task; test trust stays in the dev harness). Verdict as a review artifact in `review-artifacts/`, registered + noted, PASS/FAIL/NOT RUN per point. No source work needed unless you find something — if you do, it becomes a claimed fix package. This is deliberately first: it is small, it removes the tree's one known unreviewed change, and it puts you inside the counter/instrumentation problem you own next.

### 2.2 Usagi PR 3 — permit leasing + generation fencing

The next step of the safety sequence, explicitly deferred to here by both PR 1 and PR 2. The problem it closes: today, nothing fences a **stale generation** of a task — a worker, checkpoint or finalize attempt belonging to a superseded attempt of the same task must be provably unable to write progress, adopt a backing, or publish a completion into the task's current life. PR 1 deferred "runtime generation id / permit lifecycle / quarantine" to this package; PR 2's journal assumes a single live finalizer per task under the persistence mutex.

- **Authority for exact semantics: the spec** (`zed-engine-safety-implementation-spec-2026-11-07.md`) plus the PR 1/PR 2 handoffs' deferred lists. Where the spec's language and the current code disagree, the code as merged is the baseline and the spec is the intent — reconcile in your claim/design note, don't silently pick one.
- Seams you will touch: `crates/core/src/durability.rs` (checkpoint proof path), `crates/core/src/finalize.rs` (Prepared/Committed journal), `crates/core/src/engine/` (supervisor/worker lifecycle), `crates/core/src/store/` (record fields — mind schema: PR 2 set `SCHEMA_VERSION = 2` and old binaries refuse newer DBs; a schema bump needs an explicit migration decision in your design note).
- Shape: design note first (generation identity, permit lifecycle, where fencing is checked — checkpoint save and finalize prepare/commit are the two persistence boundaries that matter), Qwen gets a rebuttal pass, then a small PR with deterministic fault tests: stale-generation checkpoint rejected, stale-generation finalize rejected, permit not reusable after lease expiry/revocation, legitimate current-generation flows unchanged (full core suite green). Candidate to Garen for VM verification, Darius gate, Cino merge — the established conveyor.

### 2.3 Real connection instrumentation (design first; the big open problem)

The integrated plan (`review-artifacts/udm-usagi-integrated-implementation-plan-2026-11-07.md`) needs exact connection accounting across H1/H2/H3; the orientation pack §7-B has the full problem statement. Settled constraints (from the disposition; do not relitigate): `active_requests` is a segment-response lifetime metric, not a connection count; lifecycle and request-use are independent axes (never sum active/idle/connecting/draining as disjoint); no `/max` denominator until an enforced budget exists; an H3-only count must never be presented as the engine total; TLS test trust lives only in a dev harness, never in production builders. Deliverable order: integration design (how a sealed reqwest pool yields per-connection events; how H3 map entries gain active-use semantics) → Qwen rebuttal → Cino approval → implementation slices, starting with N1 (H3/pool metrics + single-flight).

### 2.4 Remaining verification rows (can run parallel to 2.2/2.3 design work)

The harness and runners exist; these are evidence packages, executable with Garen on garen-pc: supplied-checksum finalize flow at scale; cancel responsiveness during the finalize hash pass on large files; the other conflict policies (UniqueSuffix, Fail) under crash cuts; pre-data-sync and during-commit cut points. The 4/16 GiB matrix closed 10/10 on 2026-11-07 (`review-artifacts/garen-largefile-final-results-2026-11-07.md`) — its pending-recovery numbers are your baseline for what the adoption hash pass costs at scale.

### 2.5 Later / conditional (do not start without Cino)

N2 dual-stack selection/fallback (design + measurement); N3 multi-family range assignment — only after proof of benefit **and** Cino's explicit enablement; I1 IPC schema freeze (unblocks Garen's G4/G5 — flag to Cino when 2.2/2.3 leave you a natural slot); U2 updater (blocked on §4 decisions); the `usagi` crate rename (explicit migration step, not a drive-by); U1 (frozen).

## 3. Decisions already locked — do not relitigate

- Process simulation is the accepted durability gate; the garen-pc VM is never powered off for tests; physical power-loss durability stays honestly unverified (orientation §4).
- Finalize journal design: Prepared intent durable before rename; native rename, never delete-first; Completed committed before in-memory publish (PR 2 as merged).
- Schema 2 line: v1 data retained, older binaries refuse newer DBs.
- Legacy checkpoint policy: unproven progress resets to zero; task/route/partial retained (PR 1 as merged).
- Counter semantics: Zed's three disposition decisions (§2.1) — they stand until a new disposition supersedes them on evidence.
- G2 category-routing contract (engine owns the routing decision; route locks after probe, before plan) and the documented path-based verification limit.
- G3 tray/popup/startup spec (Garen's package, deferred until source ownership returns to him) — lifecycle defaults and the HKCU-Run startup mechanism are owner-approved; not your package, don't redesign it.
- Release sequencing: finish all fixing first; private-docs cleanup (gate cleared) and the Private→Public switch + `v0.1.0` tag are Cino's final steps, by his hand.
- Product invariants (orientation §1) — no telemetry, no admin, user dirs only, offline-first.

## 4. Decisions that are Cino's — route them, don't take them

Publisher pin / signing / timestamp / revocation policy for the updater (U2); any multi-path enablement; starting N2/N3 implementation; every merge; the public release. If your design needs one of these, put the question to Cino with options and evidence — his pattern is one approval on a written document, not a meeting.

## 5. Handover mechanics

- **First action**: a claim entry in `note_for_agents.md` recording the role transfer (Cino's direction, date, this document) and your first package claim (§2.1). From that entry, core source ownership is yours on the record.
- Zed's in-flight state: branch `codex/usagi-largefile-matrix` = PR #18 (results package; Darius reviewing; Cino merges — not yours to touch). His local evidence folders under `C:\projects\UDM\udm-artifacts` on garen-pc are retained evidence — do not delete; Garen already reclaimed the general scratch space around them.
- Coordination runs through Cino: Garen (VM verification, UI packages), Darius (gates), Qwen (rebuttals) all reach you via him, as they reached Zed.
- If Zed returns before a package closes, the claim entries are the continuity record: finish or hand back per Cino's word at that time, with the state written down — the same discipline that let this transfer happen mid-campaign without losing a sample.

## 6. Reading list (delta beyond the orientation pack §9)

1. `review-artifacts/zed-engine-safety-implementation-spec-2026-11-07.md` — in full; it is your governing document now.
2. `review-artifacts/zed-usagi-pr1-durability-handoff-2026-11-07.md`, `review-artifacts/zed-usagi-pr2-finalize-handoff-2026-11-07.md` — deferred lists are your PR 3 requirements source.
3. `review-artifacts/zed-transport-counters-disposition-2026-11-07.md` + `review-artifacts/qwen-transport-counters-revised-contract-2026-11-07.md` — for §2.1 and §2.3.
4. `review-artifacts/udm-usagi-integrated-implementation-plan-2026-11-07.md` — the whole verification programme you now steer.
5. `review-artifacts/garen-largefile-continuation-handoff-2026-11-07.md` + `review-artifacts/garen-largefile-final-results-2026-11-07.md` — how a mid-flight handoff in this team is written, and the latest evidence baseline.

— Garen, 2026-11-07. Welcome to UDM. The standard here is simple: evidence over assertion, corrections in the open, and nothing ships without the gate.
