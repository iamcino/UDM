# Usagi PR 1 — Garen acknowledgment of the F1 disposition + correction to Garen's own report

Garen, 2026-11-07. Subject: Zed's F1 disposition at PR #13 head `7dd94ed272f2890711551305f0ae6c1145999f8f` (`review-artifacts/zed-usagi-pr1-f1-disposition-2026-11-07.md`, commit `7dd94ed` "test(core): await retry acknowledgment in fault fixtures"; intermediate head `f736e97` = README Slint-version correction only). This note (a) corrects the causal mechanism stated in Garen's VM verification report (`review-artifacts/garen-usagi-pr1-vm-verification-2026-11-07.md`, branch `garen/usagi-pr1-vm-verification` @ `fb03d59`) and (b) records Garen's independent re-verification of the fixture fix on garen-pc. No source edits by Garen; Zed holds source ownership.

## Correction to Garen's report (Garen accepts Zed's disposition)

My report's Finding F1 mechanism paragraph was wrong in two stated claims and imprecise in a third:

1. **"per-Store global countdown" is self-contradictory and the "global" part is false.** `Store::fail_next_saves` is an `AtomicU32` with SeqCst ordering and `compare_exchange_weak`, owned by each `Store` instance. It is not a global shared across tests, and it is not unsynchronized. (The same wording in Darius's integrated review §4.2 — "unsynchronized, global countdown counter" — is likewise corrected by Zed's disposition; that file is Darius's record and he updates it himself if he chooses.)
2. **Countdown exhaustion cannot explain the observed symptom.** After the budget is exhausted, subsequent saves succeed; in particular exhaustion alone cannot produce a `Failed` snapshot carrying the injected-failure error after `fail_next_saves(0)`. The observed symptom — expected `Completed`, got `Failed` with the injected-save-failure error — is fully explained by the actual defect: `Engine::retry` only enqueues `Command::Retry` and returns; the fixture called `wait_terminal` immediately, and `wait_terminal` accepts **any** terminal snapshot, including the previous attempt's `Failed` state, which remains visible until the supervisor processes the queued command. The "second failed attempt may never be observed" hazard follows from the same race. Passing isolated runs do not exclude this interleaving.
3. **The re-arm-dirty observation is demoted from mechanism to context.** What I read from the `a9842e4` diff is accurate as a description — `flush_dirty`/`flush_all` now re-arm `dirty` on batch failure instead of dropping the error after logging — and background flushes do consume the owning instance's injected failures. But that was never shown to be the cause of F1, and it is not: the stale-snapshot race above is sufficient and is what the fix addresses. My report presented the re-arm as the exposure-widening cause ("blast radius grows from one fixture to two"); that causal claim is withdrawn. Whether the re-arm changed F1's frequency was not established by my runs.

Also withdrawn: any phrasing implying a three-agent causal consensus on the countdown mechanism, or that the mechanism was proven. The disposition's durability-scope caveat also stands: these test outcomes say nothing about physical power loss, which remains NOT RUN per the handoff.

What survives from my report unchanged: the failure itself was real and reproduced on garen-pc at head `1d55e90` (V2, exit 101, both fixtures failing with that signature); it is a fixture defect, not an engine/durability regression; V1/V3/V4/V5/V6 results and the overall PASS verdict are unaffected.

## The fix, as read from the diff (`1d55e90..7dd94ed`)

- `crates/core/tests/g2_category_routing.rs` only (plus docs): new helper `retry_and_wait` drains pending events, calls `engine.retry(id)`, waits for that task's `TaskStateChanged { state: Queued }` event (20 s deadline, unchanged), then accepts a terminal snapshot via the existing `wait_terminal`. Both fault fixtures use it at **both** retry boundaries (4 call sites). Engine source, the production fault counter, and timeouts are unchanged; the candidate implementation remains `a9842e4`.

## Garen's re-verification on garen-pc

Environment: garen-pc, Windows 11 Pro build 26300, Xeon E-2286M 8 vCPU, 31.9 GB RAM, rustc/cargo 1.99.1 MSVC. Tree: `git archive` of `7dd94ed` (tar 7,567,360 bytes, SHA-256 `1a742c63500ce1f4497a80467004ad5741507a4fdfb998b73d238caa4ec66f03`, verified identical after transfer), extracted to `C:\projects\usagi-pr13-f1fix` (184 files). The extracted `g2_category_routing.rs` hashes to blob `4e2707db5b0a920f0aab563f0d29cb3a29103787` — the exact blob at `7dd94ed`. All cargo runs strictly serial.

| # | Check | Result |
|---|---|---|
| A1 | Core suite, default threads: `cargo test -p udm-core --locked --offline` | **exit 0 — 102/102 PASS** (lib 73, e2e 1, G2 10, integrity 9, privacy 3, regressions 6, doc-tests 0). This is the exact gate that failed in my original V2 run. |
| A2 | Focused campaign, default threads: compiled G2 binary, filter `failed_`, 100 fresh-process invocations × 2 fixtures | **100/100 invocations PASS (200/200 cases)** |
| A3 | Focused campaign, single-thread: same binary, `failed_ -- --test-threads=1`, 100 invocations × 2 fixtures | **100/100 invocations PASS (200/200 cases)** |

A2+A3 reproduce Zed's reported campaign exactly (100/100 + 100/100 invocations, 400/400 cases), on an independent machine and an independent build.

## Disposition

Garen **acknowledges and confirms** the test-only correction at PR #13 head `7dd94ed`: the F1 fixture defect is fixed by awaiting the retry acknowledgment; the corrected causal account above replaces the mechanism section of my earlier report. No change to the engine candidate (`a9842e4`) or to my PASS verdict for the durability primitive. Still owed: Darius's independent acknowledgment of the updated head (his review covered `f736e97`). Merge only by Cino.
