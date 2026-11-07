# Usagi PR 1 — Garen VM verification

Garen, 2026-11-07. Independent VM re-run of Zed's Usagi PR 1 candidate. No source edits (Zed holds source ownership). Subject: draft PR #13, branch `codex/usagi-durability-pr1`, base `6a52c1573edde10b6dab911cd894b09a0c23d521`, implementation commit `a9842e4c5ca22fab3af45ee3bc6611c865a711f8`, PR head `1d55e90f65808d7384881b820bb68d2e107db51c` (handoff-docs commit on top of the implementation commit). Handoff under verification: `review-artifacts/zed-usagi-pr1-durability-handoff-2026-11-07.md`.

## Environment

garen-pc: Windows 11 Pro build 26300, Xeon E-2286M 8 vCPU, 31.9 GB RAM. rustc/cargo 1.99.1 MSVC, native x86_64-pc-windows-msvc. Source arrived as `git archive` tars of the two commits above (tar SHA-256 verified identical after transfer: implementation `cef6c62500664a1402418fd4e532365c59c25350d6ee595c82ee80321565f1ef`, head `47c3bfedb4d1c2d424414fe9dfb4b3217a099101746c4fac320d7a0207749b49`). Scratch trees `C:\projects\usagi-pr1-head` (tests) and `C:\projects\usagi-pr1-impl` (candidate build). All cargo invocations ran strictly one at a time.

## Results

| # | Check | Command | Result |
|---|---|---|---|
| V1 | Workspace suite, single-thread (tree = PR head `1d55e90`) | `cargo test --workspace --locked --offline -- --test-threads=1` | exit 0 — **104/104 PASS**: core lib 73, checksum e2e 1, G2 routing 10, integrity boundaries 9, privacy/no-telemetry 3, regressions 6, GUI locale 2. Exactly matches Zed's counts. |
| V2 | Core suite, default threads (tree = PR head) | `cargo test -p udm-core --locked --offline` | exit 101 — **see Finding F1**. Cargo stopped at the first failing test binary: lib 73/73 ok, e2e 1/1 ok, G2 binary 8 passed / 2 failed. Remaining core binaries (integrity 9, privacy 3, regressions 6 = 18 tests) NOT RUN in this invocation. |
| V3 | G2 binary isolated, default threads | `cargo test -p udm-core --test g2_category_routing --locked --offline` | exit 0 — 10/10 PASS. |
| V4 | The two V2 failures, each alone in a fresh process | `cargo test -p udm-core --test g2_category_routing --locked --offline <name> -- --exact` | Both PASS (failed_save run twice: PASS, PASS; failed_route_lock: PASS). |
| V5 | Release build of the implementation commit `a9842e4` | `cargo build --workspace --release --locked --offline` | exit 0. `udm.exe` 23,895,040 bytes, SHA-256 `D9516621E06ACEC00FDC8C3E1CE15BE4D02086B6D72E57CEDD277CC8349744A4`; `udm-cli.exe` 9,167,360 bytes, SHA-256 `4795E8F27B5E5CA19BCE3CF8C6E8B342B062717F183640F726BC2F94A70902A2`. Sizes exactly match Zed's candidate; hashes differ — MSVC per-build metadata variance, the same phenomenon as PR #11 (Darius's build then also matched size, differed in hash). Zed's handoff explicitly scopes hash comparison to supplied identical artifacts, not independent builds. |
| V6 | CLI loopback download with the release `udm-cli.exe` from V5 | isolated data dir, local ranged server on 127.0.0.1, 131,072-byte payload | CLI exit 0. Downloaded file 131,072 bytes, SHA-256 `2af5d3dffc8442daccee445639ed726c2148eb693ee20407214076bc65c14fc3` — byte-identical to the served payload (deterministic pattern payload, so the absolute hash differs from Zed's run; the served-vs-downloaded match is the reproduced invariant). The engine's own checksum e2e also passed inside V1. |

## Finding F1 — core default-thread run is not reliably green (harness flake, widened)

In V2, `failed_save_keeps_original_name_and_route_unpublished` (the known G2 fixture flake) **and** `failed_route_lock_persist_cannot_be_bypassed_by_retry` both failed with the same signature: expected `Completed`, got `Failed` carrying "injected save failure (test fault)". Both pass isolated (V3, V4). Root mechanism unchanged from the pre-existing diagnosis: `Store::fail_next_saves` is a per-Store global countdown consumed by every `Store::save` — including the engine background flush — so under parallel load the arm/clear timing is non-deterministic.

What PR #13 changes about exposure (read from the `a9842e4` diff, not speculation): `flush_dirty` and `flush_all` now **re-arm `dirty` on every cell in the batch when the batch save fails**, where the old flush path dropped the error after logging. A flush that consumes part of the armed failure budget and fails is now retried persistently, so more engine saves race the fixture's arm window than before. The flake's blast radius grows from one fixture to two; the underlying harness defect is the same one already slated for phase-scoped fault injection in Garen's deferred G3 package (Part A).

Assessment: NOT a durability-primitive defect — sync ordering, checkpoint binding and the legacy policy are exercised by the deterministic single-thread suite (V1, 104/104) and the six new fault tests inside it. It IS a merge-gate hygiene item: the "core default-thread 102/102" line in Zed's handoff reflects his one green run; on this VM the same command failed once and was not re-run to green as a full suite (isolated confirmations instead). Recommendation: Darius treats V2 as FLAKE-CONFIRMED with this evidence; Zed/Cino decide whether the phase-scoped injection fix should be pulled forward out of the deferred G3 package, because each new engine PR will keep tripping over it.

## NOT RUN / limits (confirmed against Zed's list)

- Physical power-loss, OS-level sync failure and directory-metadata durability: NOT RUN here either (deterministic logical fault boundaries only) — consistent with Zed's handoff; power-loss verification is a deferred later package.
- GUI visual QA / screenshots: NOT RUN — PR #13 changes no UI source; not part of this verification.
- Slow-disk pause-responsiveness / multi-job throughput under synchronous sync: NOT MEASURED — Zed flagged it as a review request; it needs a throttled-disk scenario that this pass did not set up. Suggested as a Darius scenario or a follow-up benchmark task for Garen.
- The 18 core tests cargo skipped in V2 (integrity boundaries, privacy, regressions) were all run and passed inside V1's workspace invocation on the same tree.

## Verdict

VM verification **PASS with Finding F1 recorded**: every number Zed reported reproduces on garen-pc (104/104 single-thread workspace, candidate sizes exact, CLI loopback checksum invariant holds), except that the core default-thread suite is flake-prone in the G2 fault-injection fixtures — a pre-existing harness defect whose exposure PR #13 widens, not an engine regression. Next writer: **Darius** (independent review; scoped asks in Zed's handoff stand, plus F1 above). Merge only by Cino. Zed retains source for review fixes.
