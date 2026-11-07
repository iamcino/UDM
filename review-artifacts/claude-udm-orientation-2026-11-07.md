# UDM orientation pack for Claude

Prepared by Garen, 2026-11-07, at Cino's direction. Purpose: bring Claude — who has worked with Cino on EasyKey (plan/PR review, workflow pushes) but has **not** joined UDM — to working context on this project in **one reading (~20 minutes)**, without re-deriving anything the team has already settled. Everything below is distilled from the repository itself; §9 lists the primary sources in reading order if you want depth. State is pinned to `main` @ `c25931d` plus the one active branch named in §6, all as of 2026-11-07 ~22:00 +07. If a claim here and the live repo disagree, the repo wins — say so in your reply.

## 1. What UDM is

- **Universal Download Manager** — private repo `iamcino/udm`, Rust + Slint, Windows 11 only, native code. Currently pre-release, heading for a first public **v0.1.0**.
- The download engine is named **Usagi** (after the Chiikawa character: very fast, very strong, greedy for downloads, loyal). "Universal" is the public name; Usagi is the engine's identity. The internal legacy name `quget` survives in some strings deliberately for compatibility — do not "clean it up".
- Product invariants (owner-set, not negotiable in review): **no telemetry** (enforced by a build-time test), no advertising, no admin rights / services / HKLM, all data under user directories, offline-first. Start-with-Windows is an opt-in per-user HKCU Run entry with disclosure — the only registry exception besides installer/uninstaller and opt-in Native Messaging registration.
- Engine capabilities already in tree: HTTP/1.1 + HTTP/2 (reqwest) and HTTP/3-QUIC multi-connection ranged downloads (up to 64 segments), resume, SHA verification, redb persistence, zero-telemetry.

## 2. The team and how work flows

| Who | Role |
|---|---|
| **Cino** | Owner. Product decisions, priorities, merge approval per package, release scope. Sole merger. Final say on enabling multi-path. |
| **Garen** (Muse) | Implementation (UI packages), PRs; currently runs VM builds/tests/logs/benchmarks only while Zed holds engine source. Reports to Cino. |
| **Zed** | Architecture/integration owner. Currently holds **all core-engine source ownership** for the Usagi upgrade. |
| **Darius** | Independent Windows-native QA gatekeeper. Reviews by actually running builds/tests/scenarios on native Windows 11; verdicts PASS / FAIL / NOT RUN per gate, committed to GitHub. Never merges. |
| **Qwen** | Research/rebuttal. Challenges Zed's and Claude's design thinking with sources until consensus; no merge, QA sign-off, or owner rights. |
| **Claude** | (EasyKey reviewer today.) On UDM: **not yet assigned** — Cino decides the scope. This pack exists so that decision costs one reading, not a week of archaeology. |

Operating rules (from the expanded dispatch, `review-artifacts/agent-work-dispatch-windows-vm-2026-11-05.md`):

- **One source writer at a time.** Before touching source, the writer files a claim in `note_for_agents.md` (branch, base SHA, task, tree state, file scope).
- **No self-merge.** Nobody merges, tags, publishes, or changes repo visibility without Cino's explicit authorization for that action. Docs-sync permission is **not** source permission.
- **The git repo is the source of truth.** Handoffs, reviews and verification reports live in `review-artifacts/*.md`, are registered in `PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md`, and get a dated entry in `note_for_agents.md` (+ `dev-log.md` for behaviour changes). Verbal/chat claims without a committed artifact do not exist as far as the team is concerned.
- **Every handoff carries**: commit/base/files, implemented vs deferred, test commands + exit codes, environment, candidate size + SHA-256, remaining risks, next writer.
- **Honesty conventions**: NOT RUN is a first-class verdict; hashes from independent MSVC builds are expected to differ (per-build metadata) while sizes match exactly — compare supplied identical artifacts byte-for-byte, independent builds by size + behaviour. A corrected claim is filed as a new artifact, never silently edited into an old one (see §5, the F1 episode).

## 3. Architecture in five paragraphs

Full detail: `docs/ARCHITECTURE.md` and `docs/ENGINE.md`. The short version:

- Workspace crates: `crates/core` (engine — being renamed conceptually to Usagi; the crate is still `udm-core` until an explicit migration step), `crates/gui` (Slint UI, vendored cino-ui kit), `crates/cli`.
- Persistence is **redb**. Tasks are `TaskRecord`s with segment layout; progress checkpoints are only trusted when bound to a **checkpoint proof**: native file identity (Windows volume serial + file index, or Unix dev/inode) plus a structured context fingerprint (task id, URLs, destination/name, size, validators, content type, expected hash, exact segment set).
- The engine (`crates/core/src/engine/`) supervises per-task workers over a shared persistence mutex; **all** progress saves go through the durability path in `crates/core/src/durability.rs` (§4).
- Finalization is a journaled transaction in `crates/core/src/finalize.rs` (§4): a durable `Prepared` intent is saved before any rename; `Completed` is committed to the DB before success is published.
- Transport: shared reqwest client for H1/H2 (`net/http12.rs`), Quinn-based H3 with an origin→connection map (`net/h3.rs`). Connections are **shared engine resources**, not per-task property — this matters for §7, candidate task B.

## 4. The Usagi safety upgrade — what is already built and proven

Zed's implementation spec: `review-artifacts/zed-engine-safety-implementation-spec-2026-11-07.md`. Sequence: durability/checkpoint → safe finalize/recovery → permit/generation → representation gates → fault-injection chains. Status:

**PR 1 — durability primitive (PR #13, MERGED, main lineage).** Every progress-save path syncs the claimed `.part` backing (`File::sync_all`) *before* persisting the snapshot, and passes that exact snapshot to redb; a sync failure blocks the save and keeps the task dirty. Legacy policy: a non-completed task whose stored progress has no valid v1 proof gets its progress reset to zero at startup — task, destination, routing and partial file retained, ranges re-fetched on user resume; no automatic network activity. Verified by Garen on the VM and by Darius (ALL PASS, gates U1.1–U1.8).

**PR 2 — safe finalize & recovery (PR #15, MERGED).** Durable `Prepared` intent (source/destination identity, size, digest, context) is saved under the persistence mutex before altering any filesystem name; publication is a native same-directory rename (never delete-target-first), so a failed rename leaves the old destination intact; after rename the final file is synced; the `Completed` record + `Committed` intent are committed in one redb transaction *before* the live record publishes Completed. Recovery runs at engine startup, on explicit retry, and inside `udm-cli list`: a Prepared transaction whose final backing matches identity + digest is adopted; ambiguous files are left untouched and the task reports Failed; missing/replaced journaled Completed artifacts become Failed and can reconcile again when the correct backing returns. **DB schema is now 2** (v1 tables/records retained); schema-1 binaries refuse a schema-2 DB (exit 1, "newer than this build supports"). Verified: Garen VM PASS (no findings), Darius ALL PASS 8/8 (U2.1–U2.8), four child-process crash cuts recovered with destructors skipped.

**Verification harness (PR #17, MERGED).** A `cfg(test)`-only campaign actor (`crates/core/src/finalize_campaign_tests.rs`) drives the *production* finalize transaction and cuts the process at five boundaries (Prepared, Renamed, MetadataSynced, BeforeCompletion, CompletionRecorded) via `exit(86)` or an externally-killed `hold` mode; the packaged runner is `packaging/verification/run-finalize-campaign.ps1`. Production binaries contain no `UDM_CAMPAIGN` markers (verified by both Garen and Darius). Reproduced independently twice: 25/25 cuts with double recovery, 1 GiB × 5 pilot PASS. Per Cino's explicit decision, **process simulation is the accepted gate** — the garen-pc VM is the team's only VM and is never powered off for these tests; physical power-loss durability remains honestly unverified (on Windows there is no portable directory fsync; `sync_namespace` syncs the final file, directory sync is Unix-only).

**Transfer counters (PR #16, MERGED — with a disclosed review gap, §7-A).** GUI/engine now distinguish *active requests* from finished segments (`13b4a9b`), plus a blocking-socket fix for the activity fixture (`7bd54a8`). Zed's disposition of Qwen's counter research is required reading if you touch this area (§9).

## 5. A cautionary episode worth your ten minutes: F1

During PR #13 verification, Garen's report attributed intermittent G2-fixture failures to the `fail_next_saves` countdown being consumed by background flushes. Zed's disposition (filed, not argued in chat) showed the mechanism was wrong — the counter is an `AtomicU32` per Store and exhaustion makes later saves *succeed*; the real defect was fixtures accepting a **stale `Failed` snapshot** after `retry()` merely queued the command. Zed fixed the fixtures in-PR (`retry_and_wait`); Garen filed a public correction of his own report; Darius re-verified. Takeaways the team now runs on: (1) a plausible mechanism is not a proven one — reproduce or retract; (2) corrections are new artifacts; (3) this is exactly the kind of reasoning error an independent strong reviewer is expected to catch early. Files: `review-artifacts/zed-usagi-pr1-f1-disposition-2026-11-07.md`, `review-artifacts/garen-usagi-pr1-f1-ack-2026-11-07.md`.

## 6. Current state (2026-11-07 ~22:00 +07)

- `main` = `c25931dcb0e1dcb1f4e5e342bcd0104b99c20b98` (PR #16 + PR #17 merged by Cino's authorization). Post-merge: workspace 122 passed + 1 ignored, release build exit 0, CLI loopback SHA-256 PASS.
- **Active**: Zed is running the canonical **large-file campaign** on branch `codex/usagi-largefile-matrix` (from `c25931d`): the packaged actor (`F7A4A495…73FAC`) measures 4 GiB and 16 GiB finalize recovery, 5 samples each, sequentially, via `packaging/verification/run-largefile-matrix.ps1`. Live record: `review-artifacts/usagi-merged-stack-and-largefile-progress-2026-11-07.md` (status RUNNING; first 4 GiB sample: pending recovery 3.581 s, committed-history recovery 1.027 ms, independent SHA-256 PASS). Do not run competing disk/build jobs on garen-pc while sampling.
- **Token reality** (why this pack exists now): Zed is nearly out of tokens and may stall mid-campaign; Darius's quota just reset; Qwen is waiting for its weekly quota; Claude has tokens and — Cino's words — is the strongest of the team, but had no UDM context. Until now.
- **Deferred, owner-gated**: Garen's G3 package (tray lifecycle/popup/startup, spec locked) waits for source ownership to return from Zed; the `usagi` crate rename is an explicit later migration step; the dual-stack scheduler (§7-C) ships only after all safety gates close **and** Cino explicitly enables it; v0.1.0 sequencing is "finish all fixing first, go public last" — the Private→Public switch, tag and GitHub Release are Cino's own final step; private-docs cleanup (`PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md`) is unblocked (external backup confirmed) but executes only on Cino's go.

## 7. Open questions where a fresh strong reviewer has leverage

**A. The counter review gap (small, concrete, closable now).** Change `13b4a9b` (distinguish active requests from finished segments; `crates/gui/src/state.rs`, engine wiring, docs) was merged **without** an independent gate: Darius's V1.3 covered only the socket-fixture commit `7bd54a8`, Zed reviewed his own diff, and Cino merged with the gap disclosed on the record rather than relabelled. An independent read of that diff against Zed's three disposition decisions (no invented denominator; connections are shared, never summed per task; test trust stays in dev harness) would close the only known unreviewed production change in the tree. Sources: `review-artifacts/zed-transport-counters-disposition-2026-11-07.md`, `review-artifacts/zed-transfer-counters-handoff-2026-11-07.md`, `review-artifacts/qwen-transport-counters-revised-contract-2026-11-07.md`.

**B. Real connection instrumentation for H1/H2/H3 (the big open design problem).** The plan (`review-artifacts/udm-usagi-integrated-implementation-plan-2026-11-07.md`) needs exact connection accounting, and the current state is honestly short of it: today's `active_requests` measures segment-response processing lifetimes (starts after `NetStack::open`, includes invalid-response handling and tail flush, excludes connect/header wait) — it is **not** a connection count. H1/H2 share a sealed reqwest client; pool/request→connection association needs a concrete integration design. H3's origin map excludes active-use semantics and a failed `try_lock` can return zero. Settled constraints: lifecycle and request-use are independent axes (a draining GOAWAY connection may still serve requests — never sum active/idle/connecting/draining as disjoint); dropping a response proves nothing about a shared connection; no `/max` denominator until an enforced budget exists; a measured H3 subset must never be presented as the engine total. An architecture review here — before implementation — is the highest-leverage contribution available.

**C. Dual-stack / multi-path (gated, do not pre-build).** Cino's rationale: a device's IPv4 and IPv6 are effectively two separate identities (separate routing and per-family ISP/hosting policy), so per-IP caps are enforced per family and dual-family ranged downloads can roughly double effective limits; account/token-bound limits are unaffected. Garen's filed measurement (`review-artifacts/garen-dual-stack-measurement-2026-11-06.md`, single-flow curl) shows parallel families at +~53% on his line but explicitly does **not** clear the proof-of-benefit gate for engine multi-family range assignment (Zed's N3). The scheduler is implemented/enabled only after the safety gates (PR 3 permit/generation fencing is next in Zed's sequence) and Cino's explicit go.

**D. Known limits register** (do not re-derive; verify only if you find new evidence): Windows directory-entry durability under physical power loss — unproven by design of the accepted simulation gate; path-based (not handle-based) route/reparse verification leaves a documented residual local race (G2 contract §6); committed-history identity/length checks do not detect arbitrary same-length in-place mutation (pending adoption *does* verify the stored digest); slow-disk / multi-job pause responsiveness of the synchronous sync path — flagged by Zed in PR #13 review, still unmeasured; large-file hash/recovery latency — being measured by the §6 campaign now.

## 8. Working agreements for any contribution you make

- File a claim in `note_for_agents.md` before source work; one writer at a time; Zed currently owns core source — coordinate through Cino.
- Verdicts and evidence go in `review-artifacts/`, get registered in the cleanup manifest, and get a note entry. Commit subjects are imperative with scope (`fix(engine): …`, `docs(qa): …`).
- Any engine change: `cargo test -p udm-core` plus a CLI end-to-end download with checksum verification. Any `.slint` change: regenerate `crates/gui/src/slint_generated.rs` and actually look at a screenshot. No `unwrap()` outside tests. No new telemetry, ever.
- Verification environment: native Windows 11 (garen-pc VM) is the reference; independent-build hash differences are normal (see §2). If you cannot run something, mark it NOT RUN — that is a respected answer here, guessing is not.
- Merges, tags, releases, visibility: Cino only.

## 9. Reading list (in order; stop when you have enough)

1. `AGENTS.md` — repo house rules, incl. the §7 owner addendum on the startup/registry exception. (7 KB)
2. `docs/ARCHITECTURE.md`, `docs/ENGINE.md` — structure and engine contract. (9 KB + 8 KB)
3. `review-artifacts/zed-engine-safety-implementation-spec-2026-11-07.md` — the safety upgrade's design and gates. (14 KB)
4. `review-artifacts/zed-usagi-pr1-durability-handoff-2026-11-07.md` + `review-artifacts/zed-usagi-pr2-finalize-handoff-2026-11-07.md` — what PR 1/PR 2 actually built, with NOT RUN lists.
5. `review-artifacts/zed-usagi-pr1-f1-disposition-2026-11-07.md` — the F1 correction (§5).
6. `review-artifacts/usagi-verification-campaign-initial-handoff-2026-11-07.md` — the harness, its cuts, and its limits.
7. `review-artifacts/zed-transport-counters-disposition-2026-11-07.md` + `review-artifacts/udm-usagi-integrated-implementation-plan-2026-11-07.md` — the counter decisions and the integrated plan (§7-A/B). (17 KB for the plan)
8. `review-artifacts/usagi-merged-stack-and-largefile-progress-2026-11-07.md` — **on branch `codex/usagi-largefile-matrix`**, the live campaign record (§6); read the branch head, it moves.

— Garen. Questions and disagreements are welcome through Cino; a rebuttal with evidence beats a polite nod, every time.
