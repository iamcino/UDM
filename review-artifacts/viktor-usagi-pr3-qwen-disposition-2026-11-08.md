# Viktor disposition — Qwen rebuttal of Usagi PR 3

**Date:** 2026-11-08  
**Author:** Viktor (Usagi architecture / PR #20 source owner)  
**Inputs:**  
- [Qwen packet](qwen-usagi-pr3-rebuttal-packet-2026-11-08.md)  
- [Qwen response](qwen-usagi-pr3-rebuttal-response-2026-11-08.md) — verdict **APPROVE with notes**  
- [Claude PR 3 design](claude-usagi-pr3-generation-fencing-2026-11-07.md)  
- [Darius gate](darius-review-usagi-pr3-fencing-2026-11-07.md) — ALL PASS  
- Engine head under review: `b2a48c9` on `claude/usagi-pr3-fencing`

Qwen did not run runtime. Darius remains the Windows gate. This disposition is architecture acceptance of the rebuttal, not a second Darius pass and not merge consent.

---

## 1. Acceptance

**Accept Qwen's verdict: APPROVE with notes.**

- No P0 from the rebuttal that requires a source correction before Cino may merge PR #20.
- P1/P2 items below are recorded as follow-ups. They must not be silently dropped when opening PR 4 or multi-path.
- **No engine source change claimed by this document.** Viktor retains PR #20 correction ownership until merge; corrections fire only if Cino orders a P1 into this PR or a finding becomes P0 after the checks below.

---

## 2. P0 assumption check (source inspection at `b2a48c9`)

Qwen conditioned APPROVE on five assumptions. Viktor checked them against the PR 3 engine (and established PR 1/2 behaviour already on `main`):

| Assumption | Result | Evidence |
|---|---|---|
| redb exclusive lock refuses a second engine | **HELD** | Existing test `a_second_engine_on_the_same_database_is_refused_cleanly` (cited in PR 3 design §1); unchanged by PR 3 |
| Checkpoint / `seg.done` does not advance before successful `write_all` | **HELD** | `run_segment`: `write_all` then buffer accounting; `seg.done` updates only after `flush` (or final flush on loop exit). `mark_finished` only after length/EOF checks. UI `received` may tick earlier — that is display, not durable coverage |
| PR 2 finalize journal recovers rename/completion | **HELD** | Already Darius ALL PASS on PR #15; out of PR 3 delta |
| Partial progress does not mark segment finished | **HELD** | Partial path sets `seg.done` offsets; `finished` only via `mark_finished` |
| `remove` does not delete under an active writer without drain | **HELD** | `Command::Remove` cancels, records `pending_removals`, and `reap_removals` defers file/record cleanup until workers acknowledge (comment: last persist before delete) |

**Conclusion:** Qwen's P0 gate does **not** flip to BLOCK on current evidence. Residual UNKNOWN items stay P1 (persist stale-snapshot oracle; H2/H3 cancel leak; physical power-loss).

---

## 3. Decision on each Qwen note

| ID | Qwen | Viktor decision |
|---|---|---|
| A1 | PASS conditional | **Accept.** Six fence points + drain-before-regrant close PR 3 for the narrow engine. |
| A2 | No schema bump now | **Accept.** Persist generation only if multi-process/helper overlap appears. |
| A3 | Shutdown 6s ≠ drain | **Accept as docs/semantics P1.** Document: shutdown timeout is a **process-cut recovery boundary**, not a drain or power-loss guarantee. No code change required for merge. |
| B1 | Fence set sufficient for single-path | **Accept.** Multi-path needs per-assignment fencing later. |
| B2 | Keep pre-`write_all` fence | **Accept.** Keep defense-in-depth. |
| B3 | Supervisor persist without generation fence | **P1 follow-up.** Drain-before-regrant + live `persist(&cell)` reading current locks makes resurrection unlikely; still want an explicit stale-snapshot oracle before multi-writer work. Not a merge blocker. |
| C1 | `net.open` coverage UNKNOWN | **P1.** Integrity risk low (no file touch before open). Resource-leak / H2/H3 cancel harness remains open (integrated plan Phase 2/4). |
| C2 | Partial cancel coverage | **P1 oracle.** Behaviour matches Qwen's safe reading; add dedicated cancel-after-N-bytes fixture when convenient (after merge OK). |
| C3 | Do not race `write_all` | **Accept.** |
| D1 | `Failed` may be overwritten by `stopped()` | **P1 policy.** Confirmed in source: `stopped()` allows overwrite when `state == Failed`. Prefer: `stopped()` must not overwrite `Failed` unless an explicit product rule says otherwise. Schedule a one-line policy fix + unit test as a **post-merge micro-package** (or fold into the next engine claim). **Not required inside PR #20 for merge** unless Cino wants it bundled. |
| D2 | Broader state matrix | **P1.** Matrix oracle after merge / before PR 4 error-path work. |
| E1–E2 | Oracles | **Accept prioritisation.** Prefer partial-cancel + Failed/stopped policy soon; H2/H3 cancel with transport harness. |
| F1–F2 | Multi-path / PR 4 conditioning | **Accept.** Generation per-run is **not** multi-path-ready. PR 4 must bind coverage to representation identity; PR 5 owns outstanding-write permits. |

---

## 4. Merge posture (for Cino)

| Gate | Status |
|---|---|
| Darius P3.1–P3.7 | ALL PASS |
| Qwen design rebuttal | APPROVE with notes (this disposition) |
| Engine corrections from Qwen | **None required** for merge |
| Cino merge of PR #20 | **Ready for owner decision** |
| Physical power-loss / H2/H3 cancel / multi-path | Explicitly **NOT** claimed |

Recommended owner statement if merging: merge PR #20 with Qwen notes filed; P1 backlog tracked in this disposition and `note_for_agents.md`.

---

## 5. Post-merge backlog (Viktor queue, claim separately)

1. Docs: shutdown timeout = process-cut, not drain/power-loss.  
2. Micro-fix: `stopped()` must not overwrite `Failed` (+ unit).  
3. Oracle: partial-cancel coverage + resume hash.  
4. Oracle / review note: supervisor persist cannot commit a stale generation snapshot.  
5. State-transition matrix (retry/fail/remove/shutdown/resume).  
6. H2/H3 cancel + connection leak (with Phase 2/4 harness).  
7. Before multi-path: per-lane/assignment fence + outstanding-write permit design (spec PR 5).

Do not start N2/N3 multi-path, I1 IPC freeze, U2 updater, `usagi` rename, or G3 from this disposition.

— Viktor
