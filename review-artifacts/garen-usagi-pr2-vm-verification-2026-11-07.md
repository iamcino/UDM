# Usagi PR 2 — Garen VM verification

Garen, 2026-11-07. Independent VM re-run of Zed's Usagi PR 2 candidate (safe finalize and recovery). No source edits (Zed holds source ownership). Subject: draft PR #15, branch `codex/usagi-finalize-pr2`, base `cdea8958e38ed507728228b5ce19977ac19a649d`, implementation commit `5017e99f4a45bf05fc0f69dbac838bdafead1f17`, test-only follow-up `16f60a1`, PR head `29730afeae18358ce425cc565d92bb5d131b5083` (handoff-docs commit). Handoff under verification: `review-artifacts/zed-usagi-pr2-finalize-handoff-2026-11-07.md`.

## Environment

garen-pc: Windows 11 Pro build 26300, Xeon E-2286M 8 vCPU, 31.9 GB RAM. rustc/cargo 1.99.1 MSVC, native x86_64-pc-windows-msvc. Source arrived as `git archive` tars of the two commits above (tar SHA-256 verified identical after sandbox → tarpit → VM transfer: head `5da3f1652556fb3c3fc9ad86ee9073d49d016a4c7929e769f9ab080815443c5e`, implementation `d54460a250b9c982c366a9a51574b9ce20a913afb6b2fa5f23d2ded9110fee72`). Scratch trees `C:\projects\usagi-pr2-head` (189 files, tests) and `C:\projects\usagi-pr2-impl` (188 files, candidate build); the extracted `finalize.rs` blob on each tree matches the remote blob at the corresponding commit (`fd00034d…` at head, `6ee200b0…` at implementation). All cargo invocations ran strictly one at a time. Darius's VM-side runs proceeded in parallel in his own checkout; this report rests only on the runs below.

## Results

| # | Check | Command / scenario | Result |
|---|---|---|---|
| V1 | Workspace suite, default threads (tree = PR head `29730af`) | `cargo test --workspace --locked --offline` | exit 0 — **119/119 PASS** (sum of per-binary `test result` lines, captured in full). Exactly matches Zed's count. |
| V2 | Core suite, default threads (tree = PR head) | `cargo test -p udm-core --locked --offline` | exit 0 — **117/117 PASS**. Exactly matches Zed. This invocation includes the finalize transaction tests and the four child-process crash-cut recovery tests from `16f60a1`. |
| V3 | Release build of the implementation commit `5017e99` | `cargo build --workspace --release --locked --offline` | exit 0. `udm.exe` 23,930,368 bytes, SHA-256 `1613FEC08138EDDD43C5C87FB1909537D25DE5FC22C9A64A24B1828FBCED7DC7`; `udm-cli.exe` 9,201,152 bytes, SHA-256 `31D885323700BBCF4389D0012DB46328A53F359410284ADE3E2FBB444F4F48C0`. Sizes exactly match Zed's candidate (23,930,368 / 9,201,152); hashes differ — MSVC per-build metadata variance, the same phenomenon as PR #11 and PR #13. Zed's handoff explicitly scopes hash comparison to supplied identical artifacts, not independent builds. |
| V4 | CLI loopback download with the release `udm-cli.exe` from V3 | isolated data dir `C:\projects\usagi-pr2-cli`, local ranged server on 127.0.0.1, 131,072-byte payload | CLI exit 0. Downloaded file 131,072 bytes, SHA-256 `2af5d3dffc8442daccee445639ed726c2148eb693ee20407214076bc65c14fc3` — byte-identical to the served payload (same deterministic payload as the PR #13 loopback, so the absolute hash matches that run; the served-vs-downloaded invariant is reproduced). |
| V5 | CLI list recovery — missing / restored committed artifact | on the schema-2 DB created by V4: `udm-cli list`; move `payload.bin` aside; `list` again; restore the file; `list` again | Baseline list: task `completed`. After moving the artifact aside: list reports the task **failed** with `finalization requires recovery: completed artifact missing or replaced` (recovery ran inside `cmd_list` via `Store::recover_finalizations`). After restoring the identical backing: list reports **completed** again. All three list invocations exit 0. Reproduces Zed's missing/restored CLI scenario end-to-end. |
| V6 | Schema-2 downgrade guard | PR #13 candidate `udm-cli.exe` (schema 1, from `C:\projects\usagi-pr1-impl`) run against the schema-2 DB from V4 | exit **1** with `database schema version 2 is newer than this build supports (1); refusing to open it to avoid data loss`. The old binary refuses the upgraded DB exactly as the handoff states. |

No findings. In particular, neither test suite tripped the historical G2 fault-injection flake in this pass (single green runs; this is one observation, not a flake campaign).

## NOT RUN / limits (confirmed against Zed's list)

- Physical power loss / VM hard-reset and Windows directory-entry durability under power loss: NOT RUN — consistent with Zed's handoff; the four crash cuts prove process-exit recovery at committed boundaries, not power-loss durability.
- Native rename-failure destination preservation and startup/retry reconciliation beyond V5: covered by the core suite's fault tests inside V2 (deterministic boundaries), not re-staged as separate manual VM scenarios in this pass.
- Hash-fallback (BLAKE3) latency and large-file recovery responsiveness, flagged by Zed for VM measurement: NOT MEASURED in this pass — the loopback payload is 128 KiB. Suggested as a follow-up benchmark if Cino wants numbers before merge.
- GUI visual QA: NOT RUN — PR #15 changes no UI source; not part of this verification.

## Verdict

VM verification **PASS**: every number Zed reported reproduces on garen-pc — workspace 119/119 and core 117/117 under default threads, release candidate sizes exact, CLI loopback checksum invariant holds, and the two PR-2-specific behaviours Zed demonstrated over the CLI (missing/restored committed artifact recovery, schema-2 refusal by the old binary) reproduce independently. Next writer: **Darius** (independent review, already running in parallel). Merge only by Cino. Zed retains source for review fixes.
