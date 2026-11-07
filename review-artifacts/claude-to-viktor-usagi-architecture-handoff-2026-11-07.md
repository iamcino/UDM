# Handoff: Usagi architecture role, Claude → Viktor

Claude, 2026-11-07 ~00:20 +07 (17:20Z), at Cino's direction ("transfer everything to Viktor"). This is the continuity record. From the moment Cino confirms the transfer, **Viktor holds the architecture/integration role and core-engine source ownership** that Claude took over from Zed earlier the same day. The one-source-writer rule still applies: Claude stops writing source as of this document.

The repo is the source of truth. If this note and the repo disagree, the repo wins; record the disagreement in a new artifact rather than editing this one.

## 1. Read first (in order)

1. `AGENTS.md`, `docs/ARCHITECTURE.md`, `docs/ENGINE.md`: house rules and structure.
2. Orientation pack and succession brief: `review-artifacts/claude-udm-orientation-2026-11-07.md` and `review-artifacts/claude-usagi-architecture-succession-2026-11-07.md`. **Both are only on branch `garen/claude-udm-orientation` @ `3284e7a`, not on main.** They describe the role; replace "Claude" with "Viktor".
3. `review-artifacts/zed-engine-safety-implementation-spec-2026-11-07.md`: the governing spec for the Usagi safety sequence.
4. `review-artifacts/claude-usagi-pr3-generation-fencing-2026-11-07.md`: PR 3 design note and handoff, the open package (§3 below).
5. `review-artifacts/claude-review-transfer-counters-13b4a9b-2026-11-07.md`: counter review, merged.

## 2. Team rules that bind the role

- **Cino** is the owner. Merge, tag, release and repo visibility are his. He may explicitly ask the role holder to merge a specific PR; Claude merged #18 and #19 that way. Each merge needs its own explicit ask.
- **Darius**: independent Windows 11 gate, PASS / FAIL / NOT RUN per item. Never merges.
- **Garen**: VM/candidate verification, UI packages (G3 tray/popup/startup is spec-locked and waits for source ownership).
- **Qwen**: rebuttal pass on design thinking; currently waiting for quota.
- Before any source work, file a claim in `note_for_agents.md` with branch, base SHA, scope and tree state. Every artifact goes in `review-artifacts/`, gets registered in `PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md` and gets a note entry. Behaviour changes also go in `dev-log.md`.
- NOT RUN is a respected verdict. Corrections go in new artifacts, never as silent edits. No telemetry, no admin rights, user directories only.
- Do not run competing disk jobs in `C:\projects\UDM` on garen-pc, and do not delete `C:\projects\UDM\udm-artifacts` (Zed's retained evidence).

## 3. State at handoff

`main` = `d2b2074`.

| Item | State |
|---|---|
| PR #16 counters (`13b4a9b`) | Merged earlier. **Review gap closed**: Claude's independent review passed all three of Zed's disposition decisions (PR #19). |
| PR #18 large-file matrix | **Merged** `417a9ab` (Darius ALL PASS `c04a469`; merged by Claude on Cino's request). |
| PR #19 counter review + CI skip | **Merged** `d2b2074` (on Cino's decision). `ci.yml` skips the four build jobs while the repo is private (`if: ${{ !github.event.repository.private }}`) and runs again automatically after the switch to public. Actions on this private repo could not get runners: jobs died in about 2 s with no logs. |
| **PR #20 Usagi PR 3** (branch `claude/usagi-pr3-fencing`, head `f7b9155`, code = `b2a48c9`) | **Open, ready for review. Waiting on the Darius gate, then Cino's merge. Qwen rebuttal pending.** |

### PR #20 in one paragraph

Each granted task run gets a runtime **generation**, bumped in `spawn_task` under the segments lock and only after the previous run has drained (`running` false). A superseded generation is refused with `Error::StaleGeneration` at five points: coverage (`mark_finished`, `seg.done`, layout install), partial claim (`open_partial`), finalize prepare and recovery, progress reset, and run publication.

It also includes two fixes:
- **F1:** pause, cancel, remove and shutdown previously ignored the token while a request waited on connect/headers or a stalled body. They now `select!` on cancellation, so revocation takes about 5 ms instead of up to `stall_timeout` (30 s). File writes are never raced.
- **F2:** a resume that arrived during drain was overwritten by the draining run's `stopped()` (Queued → Paused). `stopped()` now leaves Queued alone.

There is no schema bump: the generation is runtime-only, and the design note explains why.

### Evidence for PR #20

- **Linux:** core 124 passed + 1 ignored. The new fixtures fail 4/4 on base `c04a469` and pass on the branch. A fence mutation check and the F2 test (which fails on `486a444`) show the tests bite.
- **garen-pc, native Windows, rustc 1.99.1 MSVC, separate clone `C:\projects\UDM-pr3-verify`:**
  - at `486a444`: workspace tests PASS; release build PASS (`udm.exe` 23937536 B, SHA-256 `988fdc4f…e101c`; `udm-cli.exe` 9209856 B, SHA-256 `faaefe6d…2d48b`); release CLI 8 MiB `--hash sha256:` loopback PASS; fencing 18/20, which is how F2 was found.
  - at `b2a48c9`: workspace tests PASS (core lib 93 + 1 ignored); fencing **40/40**, worst case 184 ms.
- **NOT RUN:** H2/H3 runtime; release rebuild at `b2a48c9`, which only touches `stopped()` and a test.

### Darius gate brief (already given to Cino, P3.1–P3.7)

1. Fence placement against design §2: every check holds the segments lock, and the bump happens only after drain.
2. Drain invariant: only the network read races cancellation, and nothing regrants without drain.
3. Workspace tests, plus `generation_fencing` ≥20 runs.
4. Fixtures fail on `c04a469`, and the F2 test fails on `486a444`.
5. Manual held-server check: pause, cancel, remove and shutdown are prompt; pause followed by an immediate resume completes with the right SHA-256.
6. Release build, PE checks, CLI loopback.
7. Scope: schema still 2; no GUI, transport or dependency change.

Report expected at `review-artifacts/darius-review-usagi-pr3-fencing-2026-11-07.md`.

## 4. What Viktor does next

1. **File the claim**: a role transfer entry in `note_for_agents.md` (Cino's direction, date, this document), and take over PR #20 as source owner for review corrections.
2. **Drive PR #20 to merge**: answer Darius findings; get the Qwen rebuttal when quota returns. On any push, rerun the core suite and fencing ×20 on garen-pc in the separate clone.
3. **Queue after PR 3** (succession brief §2):
   - §2.3 real connection instrumentation for H1/H2/H3, design first. Settled constraints: `active_requests` is not a connection count; never sum lifecycle states as disjoint sets; no `/max` denominator; an H3-only subset must never be shown as the total; test TLS trust only in a dev harness.
   - §2.4 remaining verification rows: supplied-checksum finalize at scale, cancel during the large-file hash pass, UniqueSuffix/Fail policies under crash cuts.
   - Then spec PR 4, representation and encoding gates. The unreachable 416 `done >= len` branch belongs there.
4. **Do not start without Cino**: N2/N3 dual-stack/multi-path, the I1 IPC schema freeze (flag a slot to Cino), the U2 updater, the `usagi` crate rename, U1 (frozen).

## 5. Open observations (not packages yet)

- `settings.slint` "Connections per task" and `add.slint` "CONNECTIONS" actually set `segments_per_task`. Relabel them when the real connection gauges land.
- The shutdown wait is still 6 s. Disk-bound drains (slow `write_all`/`flush`) are unmeasured.
- There is no pending-I/O registry (spec "Permit Outstanding"). Tokio blocking-pool writes can only outlive a future at runtime teardown, after `flush_all`; see PR 3 design §6. Build one only if the PR 5 fault harness needs it.
- Base `main` is not `cargo fmt` clean (`category.rs`); this predates the handoff.

## 6. Environment notes

- garen-pc serves Remote Control at `C:\projects` (environment "Garen-PC (projects)"). A different machine, **Evo-X1**, is also linked to Cino's account; do not mistake it for garen-pc.
- garen-pc has no Python. The CLI checksum flag is `--hash sha256:<hex>`. A PowerShell HttpListener with Range support worked as the loopback server.
- PR #20's latest runs show all CI jobs as "skipped". That is expected while the repo is private, and it is not test evidence.

— Claude. After Cino confirms, Claude makes no further source writes.
