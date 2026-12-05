# dev-log.md â€” UDM (Usagi Download Manager) development journal

Engineering diary of this project, newest entries last-ish (sections are
dated). Companion files: `agents.md` (collaboration rules),
`note_for_agents.md` (private handoff notes). The repo itself is
`quget/` â†’ `udm/`; releases are packaged into `udm-artifacts/`.

---

## 2026-10 â€” v1 core: engine, CLI, GUI skeleton

- Workspace laid out: `crates/core` (engine + netstack + redb store + hashes),
  `crates/cli` (clap), `crates/gui` (Slint 1.6, software renderer, winit).
- Engine design: segmented multi-connection download over `Range: bytes=`,
  positional writes into `<name>.part`, resume via Range + ETag validation,
  pause/cancel/retry, queue with concurrency limit, per-task checksums
  (SHA-256/512/SHA-1/MD5/BLAKE3), redb persistence (tasks, segments,
  counters, alt-svc cache, settings), Alt-Svc learning for HTTP/3 reuse.
- Transport ladder: quinn + h3 for HTTP/3, reqwest for HTTP/2â†’1.1 fallback.
  h3 0.0.8 client wiring and quinn 0.11 endpoint config took several
  iterations against real servers.
- CLI first (`quget-cli get/probe/import/list/watch/pause/resume/cancel/
  retry/remove/settings/doctor`) â€” it became the test harness for everything.
- Test suite grew to 50 unit/integration tests + 3 no-telemetry guards
  (scan the binary for analytics endpoints; assert none).
- E2E on a local python http.server: 24 MB file, sha256 verified on disk,
  including SIGKILL/SIGTERM mid-download â†’ resume continues the `.part`.

## 2026-10 â€” Windows packaging without admin rights

- `asInvoker` manifest, per-user NSIS installer + portable zip with a
  `*.portable` marker; data under `%LOCALAPPDATA%\<name>` or `data\` beside
  the exe. No registry, no services, no elevation â€” verified by policy review
  and by running from a plain user account.
- **Bug #1 (user-reported, screenshot):** `TaskDialogIndirect` entry point
  not found on launch. Cause: rfd's folder dialog needs comctl32 v6, which
  only loads when the exe manifest declares Common-Controls 6.0.0.0. Fixed by
  embedding `app.manifest` (+ icon) through `embed-resource` in
  `crates/gui/build.rs` for every Windows target, cross-compilation included
  (windres include-dir dance). Commit `da93c30`/`2950fbc`.

## 2026-10..11 â€” Apple-HIG UI pass

- Design tokens adopted (sidebar #18181B, main #1E1E22, elevated #27272C,
  hairline #ffffff14, accent #0A84FF, ok/warn/err #30D158/#FF9F0A/#FF453A,
  52 px unified toolbar, 32 px status bar, 4 px linear disk bar, rounded
  divider-less rows, popover menus radius 10). Removed the old double header,
  gradients and disk/ad popups.
- Docs set delivered: DESIGN, ARCHITECTURE (design-architecture), ENGINE,
  OPERATIONS, BUILD, REFERENCES + PRIVACY (zero telemetry, offline-first).

## Roadmap parking lot (explicitly NOT v1)

Browser extension / native messaging, clipboard watcher, speed limiter,
scheduler, mirror failover. v2 candidates only â€” v1 ships the core manager.

## 2026-11-03 (afternoon) â€” table layout bugs found by reading screenshots

Pixel-review of headless screenshots exposed Slint 1.6 layout traps:

- `visible: false` children **keep their layout slot** â†’ the invisible empty
  state pushed rows to mid-canvas; hidden toolbar buttons reserved width.
  Fix: `if` conditional elements (and they cannot be named, and they ignore
  `horizontal-stretch` â€” stretch lives on wrapper rectangles now).
- Row NAME was blank for paused/failed tasks: the engine only resolves a
  filename after first headers. GUI now falls back to the percent-decoded
  URL basename (`display_name` in `state.rs`); filter matches URLs too.
- Row actions were scattered/clipped (seven hidden buttons ate the 150 px
  column). `ActionButton` gained a `shown` property that collapses width;
  Retry/Resume/Open+folder+remove now pack at the right edge per state.
- Completed rows showed 0% + empty bar (received counter resets after the
  final move) â†’ GUI forces fraction 1.0 for Completed; verified rows show
  `sha256 âœ“` (prefix match against the snapshot's 12-hex display digest).
- Commit `d3b064b` (engine runtime order, panic hook, HIG table polish).

## 2026-11-03 (evening) â€” the real silent death: stack overflow

User's fresh log stopped exactly after `engine ready`, twice, **without any
PANIC line** â€” a hard abort, not a panic. The Windows-side reviewer agent
(darius) reproduced on real hardware and proved it: the Slint-generated
`AppWindow` struct is huge; initialising it overflows Windows' 1â€“2 MB main
thread stack; the abort also left `quget.redb` half-written, which produced
the follow-up `magic number mismatch` errors on every later start (their
PE-header patch to 8 MB stack + deleting the DB made the GUI run).

Fixes this session:

- `crates/gui/build.rs`: `-Wl,--stack,8388608` (mingw) / `/STACK:8388608`
  (MSVC) for Windows targets â€” 8 MB reserve, matching the verified patch.
- `crates/core/src/store/mod.rs`: unreadable DB header (magic mismatch) is
  quarantined to `<name>.corrupt-<unixtime>` and recreated, with a WARN â€”
  the app self-heals instead of refusing to start.
- **Rename:** project is now **UDM â€” Usagi Download Manager** (crates
  `udm-*`, bins `udm`/`udm-cli`, title/brand "usagi", rabbit icon generated
  and cut to ico/png set, `udm.redb`, `logs/udm.log`, `UDM_*` envs,
  `udm.portable`), with legacy `quget*` fallbacks so existing portable
  folders keep mode + history (db file renamed in place on first start).
- Collaboration files added at workspace root: `agents.md`,
  `note_for_agents.md`, `dev-log.md` (this file).
- Outstanding: real-Windows verification of the shipped stack flag + upgrade
  path (checklist in `note_for_agents.md` Â§3); NSIS installer smoke build.

## 2026-11-03 (evening, cont.): UDM rename lands, Windows post-mortem integrated

- darius's real-Windows diagnosis confirmed and integrated: the silent
  death after "engine ready" was main-thread stack overflow (huge Slint
  AppWindow init vs 1-2 MB default stack; panic hook never runs, hence no
  PANIC line). build.rs now reserves 8 MB via /STACK (msvc) or
  -Wl,--stack (gnu); the shipped 10f18aa udm.exe carries it.
- Corrupt redb ("magic number mismatch") no longer crash-loops: store
  quarantines the file as `<name>.corrupt-<unixts>` and starts fresh (WARN).
- Project renamed to UDM / Usagi Download Manager everywhere (crates, bins,
  db/log/marker/env names, rc file, docs) with a legacy-compat map in
  paths.rs so old portable folders keep working; usagi branding (rabbit
  icon set, sidebar, empty state, About tagline).
- Downloads table: replaced stretch-based columns with absolute column maths
  + a hard content-pane width after discovering Slint's implicit min-width
  propagation lets a single long error string inflate the whole table past
  the window; WM-less X11 now gets an explicit 1280x760 from the event loop.
  Headless screenshot shows the complete table (filter, ADDED, actions).
- Scoreboard after rename: core tests 50/50 + integration 3/3; windows-gnu
  release cross EXIT=0 (link replayed standalone on the 1 GB box);
  udm-artifacts/udm-0.1.0-portable.zip rebuilt (12,873,041 B).
- Commit 10f18aa on main contains all of the above.

## 2026-11-03 (late night) - UDM rename lands, Windows silence explained, table finally fits

- darius's real-Windows review integrated: the silent death after
  "engine ready" was a MAIN-THREAD STACK OVERFLOW (huge Slint AppWindow struct
  vs 1-2 MB default stack; hard abort, so the panic hook never logs).
  build.rs now passes /STACK:8388608 (msvc) / -Wl,--stack,8388608 (gnu);
  verified by darius's PE-patch experiment and shipped in the new zip.
- Corrupt-redb chain handled: store quarantines an unreadable database to
  `<name>.corrupt-<unixts>` and starts fresh with a WARN breadcrumb.
- Project renamed to UDM / Usagi Download Manager (usagi branding: rabbit
  icon set, sidebar brand, empty state, About tagline); legacy quget paths,
  envs and db file still honoured (compat map in core/src/paths.rs).
- Downloads table: after ~8 layout rounds the culprit was implicit min-width
  propagation from row content up to the content pane; fixed with a hard pane
  width + absolute column geometry + row-width property, and an explicit
  window size on WM-less X11. Screenshot in udm-artifacts.
- Scoreboard: core tests 50/50 + integration 3/3; windows-gnu release cross
  EXIT=0 (link replayed standalone on the 1 GB box); commit 10f18aa.
- Artifacts: udm-artifacts/udm-0.1.0-portable.zip replaces the quget zip.

## 2026-11-03 (morning) â€” "app khÃ´ng cháº¡y": the silent GUI death

User log showed engine boot + DB init + an H3-disabled WARN, then nothing;
no window, no error (GUI is `windows_subsystem = "windows"`, no console).

- **Bug #2:** `NetStack::new()` ran before the tokio runtime existed; in GUI
  sessions quinn found no ambient runtime â†’ HTTP/3 silently dropped to
  HTTP/1.1 (the WARN). Fix: build the runtime first, `enter()` it while the
  endpoint is created. (CLI never showed it because it builds inside async.)
- **Bug #3 (diagnostics):** a panic in the GUI vanished without trace. Added
  `std::panic::set_hook` writing panic + full backtrace via `tracing` into
  the log, plus breadcrumbs `engine ready` / `window created` /
  `entering event loop`.
- Headless reproduction rig built in the 1 GB sandbox: Xvfb :99 + scrot +
  seeded DB (completed/paused/failed tasks via CLI). Stale `/tmp/.X99-lock`
  taught us to always remove lock+socket before starting Xvfb.
- Sandbox OOM ladder documented: jobs=1 + `CARGO_INCREMENTAL=0` + jemalloc
  preload + `MALLOC_CONF`; cranelift-linked GUI binaries abort at runtime
  (`llvm.x86.sse.cvtss2si` unsupported) â€” GUI must link with stock LLVM.

## 2026-11-04 - Darius review of Garen Commit 1 (selection/bulk) ACCEPTED
- Evaluated branch `garen/selection-bulk` (commits `ab828ff`..`d14fadc`).
- Regenerated `crates/gui/src/slint_generated.rs` with strict UTF-8 and crate-relative includes.
- Both Slint compilation paths pass: `--features slint-compile` (18.09s) and `--no-default-features` (13.26s).
- 74 core tests pass; 2 GUI locale tests pass.
- Release MSVC build successful; `udm.exe` has 8 MB stack reserve and Common-Controls 6.0 manifest.
- Verified ID decimal accuracy, filter pruning, borrow safety, bulk eligibility, and armed two-click remove.
- Report: `review-artifacts/darius-review-garen-commit1-2026-11-04.md`.
- Disposition: ACCEPTED. Garen cleared for Commit 2 (Task Detail).

## 2026-11-04 - Darius review of Garen Commit 2 (Task Detail panel) ACCEPTED
- Evaluated branch `garen/selection-bulk` (commits `d844334`..`a5f679d`).
- Regenerated `crates/gui/src/slint_generated.rs` via `packaging/regenerate-slint.ps1` with strict UTF-8, no BOM, and crate-relative includes.
- Both Slint compilation modes pass cleanly: `--features slint-compile` (0.53s) and `--no-default-features` (0.51s).
- Test suites pass 100%: 74 core tests (`cargo test -p udm-core`) and 2 GUI locale tests (`cargo test -p udm-gui`).
- MSVC native release build verified: `udm.exe` has 8 MB stack reserve (`0x800000`), Common-Controls 6.0 manifest, and `asInvoker`.
- Live Windows GUI verification:
  1. Plain click opens detail panel; multi-select (Ctrl/Shift/checkbox/Ctrl+A/Esc) leaves focus unchanged.
  2. Snapshot-driven detail maintains visibility across library tab and text filter changes.
  3. Close button (`Ã—`) collapses panel to 0px, restoring full vertical height to the table.
  4. Checksum logic adheres to engine verification semantics; previews are explicitly labeled.
  5. Missing files on disk trigger informative error toasts.
  6. Vietnamese translations and Be Vietnam Pro typography confirmed visually without mojibake.
- Report: `review-artifacts/darius-review-garen-commit2-2026-11-04.md`.
- Disposition: ACCEPTED. Ready for merge into `main`.

## 2026-11-04 - Authorized GitHub sync and agent dispatch
- User explicitly authorized push. Fetched and checked clean tree, fast-forward
  ancestry and private handoff patterns. Pushed13 local commits to origin/main.
- Remote main verified at74b4ebdc9718977a1355db24de5ff1d8a969740a, identical to
  local HEAD; tree clean. No release/tag/artifact publication.
- Prepared external Markdown packets: Garen selection/bulk/detail implementation,
  Darius native QA and independent review, Qwen popup/tray/extension research.
- Source ownership released; Garen must claim before writing. Codex retains
  architecture/integration; no source changes or new tests needed this session.

## 2026-11-04 - Close Qwen evidence review for planning
Archived latest feedback, recorded conditional migration planning disposition and evidence-label/A-B corrections. Checked upstream slint-build manifest. Documentation only; migration and runtime QA remain unapproved/unrun in this session.


## 2026-11-04 - Cloud coordination policy
Verified local Markdown mirrors match repo files. Recorded that assignments and actionable handoffs must reach GitHub for Garen; local-only notes are not delivered. Docs-only; no build required.

## 2026-11-04 - Codex cino-ui/theme/EN-VI implementation (5c89844)
- User redirected appearance work to shared slint-ui; read source conventions.
  Integrated actual Theme/Lang/AppearanceGroup/TextField and Be Vietnam Pro via
  licensed vendored snapshot + Slint1.6 compatibility entry. Original source untouched.
- Persist manual theme, five curated accents and language; old settings migrate
  through defaults, invalid values sanitized.74 core tests pass incl2 new cases.
- Rust translation catalog behind cino Lang; native colour scheme tracks theme.
  Full shell repaint fixes theme bands; TextFields constrain long placeholders;
  Save reads current appearance to avoid queued stale preference overwrite.
- Font/image generated includes normalized to crate-relative paths; font/library
  notices added to packaging recipes. Both GUI compile paths pass.
- Native debug runtime theme/language/accent and cold restart checked. New CLI
  release loopback checksum passes. Final GUI release build/smoke/package pending.
- Qwen popup/tray/extension brief prepared outside Git, updated for cino-ui reuse.
- Local commit, no push. Independent Darius review required before acceptance.

## 2026-11-04 - Codex fixes GUI G1-G5 (9aff078)
- Stable native window maxima prevent view-specific layout hints from clamping
  the window during software-renderer redraw. Keep toolbar instance alive across
  navigation, collapse its slot explicitly, and reserve shell footer/toast bounds.
- Two toolbar rows fit URL/Add and Filter/Clear at the supported narrow size.
- ADDED begins at row width630 rather than580, preserving name/size separation.
- Settings transport options stack vertically; explanatory footer text elides.
- New packaging/windows/package-review.ps1 requires a clean commit, rebuilds exact
  Windows release binaries, writes commit+hash metadata, verifies archived bytes,
  and refuses to overwrite an existing candidate.
- PASS72 core tests, Slint source check and regenerated-source check; debug native
  screenshots reviewed, Settings/About/Add/Downloads and maximize/restore passed.
- Windows release build and final release smoke/package still in progress.
- Local commit only; independent Darius review pending, no push.

G1-G5 completion: Windows release passed, final release Settings/maximize/About/
Add/Downloads and toast/footer visually checked, clean shutdown/no panic.
Immutable candidate9aff078eda0c packaged with correct full commit+binary hashes,
archived bytes verified, refusal to overwrite checked. Old candidate preserved.
PE x64/8MiB stack/Common-Controls/asInvoker markers checked. Full handoff records
limits (DPI/resize/minimize sweep and Escape popup dismissal remain for review).
Source ownership released to Darius. Clean9aff078, no push.

## 2026-11-04 - Codex input alignment and resizable columns (bce2f14)
- Fill four LineEdit frames (Destination/User-Agent/Save to/checksum), preserving bindings.
- Add prominent five data headers with shared row widths, draggable dividers,
  double-click fit via on-demand Slint font metrics across the filtered model.
- Shared horizontal scrolling; retain virtualized vertical ListView. Widths are
  GUI session state; Actions remains reserved. No engine behaviour changes.
- Native debug input alignment/Name drag/auto-fit visually verified.72 core tests
  and both Slint compile paths pass. Release/package verification in progress.
- Local commit, no push; Darius review checklist prepared outside repo.

Follow-up21de40f: release smoke found a stale horizontal scroll offset after
maximize removed overflow. Fixed with an invalid-offset predicate and clamping
from the existing refresh, no new timer. Native debug reproduced scroll-right,
then maximize: first column fully visible again. Regenerated Slint and compiled
both paths. Final Windows release rebuild in progress. Earlier bce2f14 candidate
is superseded; do not use it as final acceptance artifact.

Input/column session complete at21de40f. Final native MSVC release passed10m21s;
final release screenshots checked for Name fit, scroll-right/maximize clamp and
all four aligned inputs. Clean shutdown/no panic; PE markers verified. Immutable
21de40f767d0 candidate packaged with exact source/hash metadata and archive checks.
Full handoff/limitations outside repo. Source ownership released to Darius;
clean main ahead11, no push. Intermediate bce2f14 candidate marked superseded.

## 2026-11-04 - Codex R5-R8 implementation (856c009)
- Reject malformed partial responses before writing; worker errors block completion;
  withhold finite segment completion checkpoints until validated EOF.
- Preserve exclusive partial ownership including conservative legacy reservations;
  defer removal until worker persistence ends; serialize DB flush/delete and ignore
  stale-cell persistence so removed tasks cannot be resurrected by late saves.
- Separate one bounded protocol restart from ordinary network retry accounting.
- PASS 72 core tests (53 unit + 1 e2e + 9 boundary + 3 privacy + 6 regressions).
- Native release CLI downloaded a 2,097,169-byte loopback payload, with expected
  SHA256 and an independent digest match. Logs retained in review-artifacts/.
- Local focused commit only; no push. Darius cross-review pending. Windows
  GUI final release build/smoke and candidate packaging in progress.

Completion of 856c009 session: final native MSVC release build passed (8m40s).
Final GUI screenshot inspected on Windows using isolated fixture; startup and
shutdown clean. Candidate portable ZIP refreshed under udm-artifacts/review-candidate
with SHA256 metadata, license/privacy/portable marker; contents verified. Existing
portable ZIP retained until independent review completes.

## 2026-11-04 - Core integrity hardening (commit c3176e8)

- **R1 (P1) Oversized response rejection**: added `Opened::content_length(&self) -> Option<u64>` to `net/stack.rs`. When receiving HTTP 200, compare `content_length` against planned total and abort with `Error::RemoteChanged` if larger. In chunk loop, strictly reject chunks exceeding remaining boundary (`RemoteChanged` on 200, `Other` on 206) rather than silently clamping. Cleared `record.total_size = None` on progress resets.
- **R2 (P1) Protect unowned destination files**: guarded `Command::Remove` file deletion in `engine/mod.rs` with `delete_files && is_completed`, ensuring never-started, failed-before-probe, or in-flight tasks never remove preexisting files at the destination path.
- **R3 (P2) Bounded recovery fallback**: tracked `fallback_attempts` in `task.rs` to allow exactly one single-connection recovery attempt when `max_retries == 0`.
- **Regression test coverage**: updated `crates/core/tests/regression_integrity.rs` with tests for oversized body rejection, unowned preexisting file protection, and zero-retry budget recovery fallback (total 6 regression tests, 60 tests overall passing).

## 2026-11-04 - Darius independent review & real-world verification (commit 856c009 accepted)

- **Independent code inspection & verification**: reviewed R5â€“R8 changes in `engine/mod.rs` and `engine/task.rs`. All 72 core tests pass cleanly (`cargo test -p udm-core`). GUI builds pass on `--no-default-features` and `--features slint-compile`.
- **Candidate package verification**: inspected `udm-artifacts/review-candidate/udm-0.1.0-review-856c009-portable.zip` (SHA-256 `e8ee58c1c1232b10ec8859b394409a0c38a2a404ff8fc95f3111fbf0c6770a1e`). Verified PE headers (x64, 8 MiB stack reserve, Common-Controls 6.0 manifest, asInvoker).
- **Live Windows download stress verification**: tested downloading real-world 1.59 GiB Proxmox VE 9.2-1 ISO installer (`proxmox-ve_9.2-1 (2).iso`, 1,706,178,560 bytes) across 8 segments. At 1.39 GiB, an HTTP 503 was intercepted, retried with exponential backoff, resumed across all 8 segments from 1.39 GiB, and completed. Downloaded file SHA-256 (`4e88fe416df9b527624a175f24c9aa07c714d3332afb1ee3dbf3879573ef2c6c`) matches the official vendor checksum bit-for-bit.
- **UI status review**: verified user screenshot issues (empty file icon, misaligned storage bar, flickering DB status, missing actions, missing context menu) are fully resolved in the candidate build.
- **Disposition**: Commit `856c009` is ACCEPTED for R5-R8. Formal review report written to `review-artifacts/darius-review-round3-2026-11-04.md`.

## 2026-11-04 - Darius independent review: commits 5c89844 & 74b4ebd ACCEPTED
- Independent review completed for Codex commits `5c89844` and `74b4ebd`.
- Test verification:
  1. 74 core tests (`udm-core`) all PASS (55 unit, 1 checksum e2e, 9 integrity, 3 privacy, 6 regressions).
  2. 2 GUI locale tests (`udm-gui`) all PASS (engine states translated, unknown text preserved).
  3. Dual GUI compilation passes: `--no-default-features` (13.91s) and `--features slint-compile` (12.62s).
- Code & asset audit:
  1. `vendor/cino-ui/` snapshot verified against `D:\projects\slint-ui\ui` SHA-256 manifest across all 13 files. Sibling repo untouched.
  2. No secondary runtimes, custom window chrome, tray, or Windows/registry helpers linked.
  3. `slint_generated.rs` verified strict UTF-8 with 0 BOM, 0 mojibake, and 4 crate-relative embedded resources.
  4. Redb settings persistence and sanitization verified via live `udm-cli` test runs.
- Deliverables audit:
  1. Archive `udm-0.1.0-review-74b4ebdc9718-portable.zip` matches SHA-256 `32bc1c40c6fbbb1ff71af0588d653076db61d8fc6ac45a6096af10e9fdce039c`.
  2. Includes `CINO-UI-LICENSE.txt` and `BE-VIETNAM-PRO-OFL.txt`.
  3. `udm.exe` has 8 MB stack reserve (`/STACK:8388608`), Common-Controls 6.0 manifest, and `asInvoker`.
- Report archived at `review-artifacts/darius-review-round5-2026-11-04.md`.
- Disposition: ACCEPTED. Working tree clean at `74b4ebd`, no push.


## 2026-11-04 - Darius independent review: commits bce2f14 & 21de40f accepted
- Verified 72 core tests pass (`cargo test -p udm-core`).
- Verified Slint dual compilation (`--features slint-compile` and `--no-default-features`).
- Verified UTF-8 strictness (No BOM, 0 CP1252 mojibake) in `slint_generated.rs`.
- Candidate archive `udm-0.1.0-review-21de40f767d0-portable.zip` matches SHA256 `7897372454301c75cb03c678452cd867539f24c80bd325953c9a34e18159fc8f`.
- PE markers of `udm.exe` confirm 8 MB stack reserve (`/STACK:8388608`), Common-Controls 6.0 manifest, and `asInvoker`.
- Code and architectural audit confirms:
  1. Four form controls fill their frames with explicit geometry `x: 0px; y: 0px; width: 100%; height: 100%`.
  2. Five data headers share unified widths and offsets with row cards.
  3. 7px dividers allow smooth width dragging with minimum limits.
  4. Double-click auto-fit accurately measures actual font metrics across the entire filtered model on demand (0 per-tick overhead).
  5. Horizontal scroll synchronization works cleanly; headers remain pinned vertically.
  6. Maximize scroll clamping in `21de40f` cleanly resets stale negative offsets.
- Full formal report archived at `review-artifacts/darius-review-round4-2026-11-04.md`.
- Commits `bce2f14` and `21de40f` ACCEPTED. Working tree clean at `21de40f`, no push.


## 2026-11-04 - Engine integrity and regression suite (commit cf281bc)

- **Buffer safety**: decoupled `cell.received` (real-time speed meter updates) from disk write sync milestone. Progress milestones committed to storage only after successful buffer flush (1MB chunks and loop exit). Prevents prefix zero-fill corruption on retry.
- **Part file validation**: pre-checks existence and length before creating or expanding `.part` file. Resets `segment.done` to 0 if `.part` file is missing or truncated.
- **Bound clamping**: strict segment boundaries enforced on incoming chunks, requiring exact length completion (`synced == len`).
- **Range fallback restart**: transparent retry with single-connection fallback on `RangeIgnored` or `RemoteChanged`.
- **Tests**: added `regression_integrity.rs` (3 tests) and `e2e_checksum.rs` (SHA-256 end-to-end verification). Full suite 57/57 passed.

## 2026-11-04 - Follow-up local engine review
- Adopted local-first workflow and Markdown handoff; no push without user request.
- Reproduced four engine bugs using isolated loopback HTTP scenarios: buffered
  bytes skipped on retry, missing partial file accepted with stale progress,
  oversized response accepted as Completed, and RangeIgnored fallback failing.
- Retained report and harness under review-artifacts/ outside repository;
  removed temporary integration-test copy. Application source unchanged.
- Git remains clean at 2b4f9f0. No new commit or push. No GUI/build artifact
  refresh needed for this review-only session.

## 2026-11-04 - Follow-up review of Darius c3176e8 and b7fff2e
- Independently passed 60 core tests and both GUI check paths; inspected supplied
  updated preview with visible row actions. Original narrow fixes verified.
- Four extra cases exposed remaining core issues: worker errors overridden after
  flush completion, missing Content-Range accepted on resume, shared partial
  deleted by duplicate task removal, and fallback consuming network retry budget.
- Report and reusable isolated harness retained outside Git. Test copy removed.
  No application edits, no new commit, no push; tree clean at b7fff2e (ahead 4).

## 2026-11-04 - Garen: bottom Task Detail panel (Commit 2, branch only)
- Added `TaskDetail` data built in state.rs from the existing TaskSnapshot only (name, state, progress, speed/ETA, URL, final path, dest_dir, created/started/finished, attempts, error, transport, segments done/total). No priority/referer/segment-speed/history was invented.
- Focus (`Gui.focused`, u64 session state) is separate from the bulk selection set and the Shift anchor: only a plain row click moves it; bulk selection gestures and the 150 ms refresh do not. Detail is built from the full snapshot list, so filtering does not close the panel; removing the focused task does. Closing the panel clears the focus and returns its height to the table.
- Checksum UI shows digest previews only, labelled as previews. "Verified by engine" appears only for a Completed task with both expected and computed hashes, reflecting the engine finish() full-match verification path; it is never inferred from a prefix comparison, and Completed alone is never labelled Verified.
- Open File/Folder for a missing file/folder now reports a clear error toast instead of silently opening the parent folder.
- Validation: NOT RUN by Garen (GitHub-only, no Windows). Slint regeneration, both compile modes, tests, native build and GUI manual checks are left for Darius; see review-artifacts/garen-task-detail-handoff-2026-11-04.md. Not merged to main.

## 2026-11-04 - GUI layout, Windows manifest, and action button fixes (commit b7fff2e)

- **R4 (P2) Row action visibility & glyph compatibility**: widened action button area to 160px (`x: root.width - 165px; width: 160px;`). Switched button labels to standard text (`Pause`, `Resume`, `Retry`, `Cancel`) and universal multiplication sign `Ã—` (U+00D7) which renders reliably across all Windows fonts without glyph absence in `Segoe UI Variable Text`.
- **Delete File UI guard**: restricted "Delete File" context menu item to completed downloads (`can-open-file`).
- **Common Controls 6.0 manifest embedding**: updated `crates/gui/build.rs` to probe for `windres.exe` / `rc.exe` in `C:\Soft\w64devkit\bin`, MSYS2, and Windows SDK when not in PATH so Common-Controls 6.0 manifest embeds cleanly under Windows gnu/msvc targets, preventing `TaskDialogIndirect` entry point missing errors.
- **Paths download dir fallback**: updated `system_download_dir()` in `crates/core/src/paths.rs` to honor `UDM_DOWNLOAD_DIR` / `QUGET_DOWNLOAD_DIR` environment variables.
- **Verification**: regenerated `crates/gui/src/slint_generated.rs`, verified compilation exit 0 with `--no-default-features` and `--features slint-compile`, took real Windows 11 screenshots (`screenshot-hover-verified.png`), and confirmed 60/60 tests pass. Local commit created; no push.

## 2026-11-04 - GUI Pass 1: Encoding and Layout Hotfix (commit ee55ae2)

- **UTF-8 mojibake fix**: regenerated `slint_generated.rs` with strict UTF-8 (No BOM), resolving Windows PowerShell 5.1 CP1252 decoding that had corrupted sidebar and action glyphs (`â‰¡`, `â–¶`, `âœ“`, `âš™`, `â„¹`, `â†“`, `Ã—`, `Â·`).
- **Table layout collapse fix**: set explicit `width: 100%` on `DownloadsView`, header `hdr`, and `list` ListView. Replaced collapsed right-hand offsets with an adaptive `show-added` threshold (580px) and fixed spacing margins. Columns never overlap.
- **Min dimensions**: set `min-width: 840px; min-height: 480px;`, allowing proper window resize and OS maximize on 1024-wide displays.
- **Verification**: 72 core tests pass. Release build verified (`udm.exe` SHA-256 `ccb6236db61d7a1880636c2dd7dd5f1c4fc53d6a9f4bbb46b3b80dcb2882cac1`). Refreshed candidate zip in `udm-artifacts/review-candidate/`.

## 2026-11-04 - GUI Pass 1: Layout, Form, Contrast, and Status Hardening (commit f2fb346)

- **Window resizing & maximize**: reduced `min-width: 760px; min-height: 460px;` and `preferred-width: 1040px; preferred-height: 640px;`. Resolved horizontal lock on 1024x576 / high-DPI displays. Table column offsets re-proportioned to scale smoothly from 760px up to 4K.
- **View-scoped toolbar**: wrapped URL input and Add button toolbar in `if root.view == 0:`. Non-downloads views (Settings, About & Privacy) now present a clean dedicated canvas with a separate toast notification banner.
- **Settings form constraint**: wrapped `ScrollView` content in `width: min(root.width - 48px, 580px);` with start alignment. DESTINATION path and User-Agent fields stay bounded and readable instead of stretching 100% full-bleed.
- **Row action contrast**: bumped default button opacity to 70% (100% on hover). Set high-contrast `Theme.text` tint for `Folder`, distinct semantic tints for `Open`, `Resume`, `Pause`, `Retry`, and added interactive hover surface for compact buttons.
- **Cursor-anchored context menu**: `PopupWindow` in `RowCard` now captures `hover.mouse-x` and `hover.mouse-y` with viewport boundary clamping, opening directly at the mouse cursor.
- **Minimalist status bar**: removed `data_dir` path, `db_text`, and `no telemetry` label. Retained only download speed (`â†“ <speed>`), active/queued count (`<N> active Â· <M> queued`), and compact portable mode indicator.
- **Size display fix**: in `TaskCell::new`, initialized `received` to `total_size` for completed tasks, and hid `received_text` subline when state is completed.
- **Verification**: 72 core tests pass. Verified Slint compilation with `--no-default-features` and `--features slint-compile`. Native Windows MSVC release build succeeded (`f2fb346`). Candidate portable archive refreshed in `udm-artifacts/review-candidate/`.

## 2026-11-04 - GUI Pass 1: Maximize Height and Column Alignment Resolved (commit 0937393)

- **Root Cause & Fix for Maximize Vertical Clamping**: On Windows, Winit queries `layout_info_v.max` from Slint and applies it to `ptMaxTrackSize.y` in `WM_GETMINMAXINFO`. Because the content `Rectangle` lacked `vertical-stretch: 1` and `height: 100%`, and the child views lacked stretch, Slint computed a finite maximum height (~760px), preventing Windows from expanding the window vertically when clicking Maximize. Fixed by enforcing `vertical-stretch: 1; height: 100%;` across the entire layout tree: root `VerticalLayout`, `HorizontalLayout`, sidebar `Rectangle`, content `Rectangle`, inner `VerticalLayout`, and each child view (`DownloadsView`, `AddView`, `SettingsView`, `AboutView`). The window now maximizes seamlessly to full screen height and width across all monitor sizes.
- **Root Cause & Fix for Column Text Overlap**: `NAME` previously started at `x: 48px` with `width: root.width - 475px`, extending to `root.width - 427px`, which collided directly with `SIZE` starting at `root.width - 470px` (a 43px overlap). Fixed with mathematical column separation: `NAME` width is now constrained to `max(root.width - (show-added ? 540px : 460px), 90px)`, guaranteeing a clean 17px gap before `SIZE` at `root.width - 475px` (or `395px`), followed by 5px gaps for `STATUS` (105px), `SPEED` (65px), `ADDED` (75px), and `ACTIONS` (135px). Header `hdr` and row cards are perfectly aligned with 0 overlap.
- **Verification**:
  - All 72 core tests pass (`cargo test -p udm-core` with loopback network).
  - Slint regenerated (`slint_generated.rs`), verified clean UTF-8 (No BOM, 0 CP1252 mojibake).
  - Both `--features slint-compile` and `--no-default-features` compile cleanly.
  - Native Windows MSVC release build exit 0: `udm.exe` (SHA-256 `078b798765b55f24465105f8608539904421eebd0c72eef3578b823497986db1`), `udm-cli.exe` (SHA-256 `9afb695d65ad8d67213c4f260fa637cd724eb54c3416459f015bf866a670490b`).
  - Candidate package refreshed in `udm-artifacts/review-candidate/udm-0.1.0-review-856c009-portable.zip` (SHA-256 `6d96a4cdfcc10606e8e8b6c986f6534a8b48e5628a21d580d3a8f778e15118ad`).
  - Committed locally as `0937393`, working tree clean, no push.




## 2026-11-04 - GUI visual layout, context menu, and status fixes (commit 42791f5)

- **Status bar db_text**: preserved redb storage statistics in `db_text` during 150ms fast ticks instead of overwriting with active downloaded bytes. Populated on startup immediately.
- **Storage progress bar**: explicitly anchored inner fill rectangle with `x: 0px` so the progress indicator fills left-to-right instead of floating in the center.
- **Reliable badges**: replaced unrenderable emoji glyphs with crisp uppercase file type badges (`ISO`, `ZIP`, `EXE`, `VID`, `AUD`, `PDF`, etc.) and reliable text symbols for sidebar navigation.
- **Table responsiveness**: set `width: 100%; height: 100%;` on content views, allowing `DownloadsView` to fill the window. Balanced column offsets and spacing so `NAME` has ample space to expand without colliding with `SIZE`.
- **Right-click context menu**: implemented `PopupWindow` with `ContextMenuItem` in `downloads.slint` (Open, Open Folder, Pause, Resume, Retry, Copy URL, Remove, Delete File). Wired clipboard copy via Windows `clip` and disk deletion.
- **Slint regeneration**: updated `slint_generated.rs`, verified with `--no-default-features` and headless visual screenshot inspection.

## 2026-11-04 - Independent review of engine cf281bc and GUI 42791f5
- Codex independently ran 57 core tests and both GUI compilation paths, all passed;
  rebuilt native Windows debug GUI and reviewed actual screenshots/context menu.
- Requested changes: silent response truncation (P1), newly exposed deletion of
  unowned destination file (P1), zero-retry Range recovery (P2), clipped row actions
  (P2). Confirmed original buffered-retry bug fixed for network disconnect scenario.
- Isolated audit harness/report and GUI fixtures retained in review-artifacts/.
  Temporary test copied into repo was removed. No product changes or new commit.
- Working tree clean at 42791f5, ahead origin/main two commits; no push.

## 2026-11-04 - Initialize private Git repository
- Initialized udm/ on main from the existing source snapshot; initial commit 2b4f9f0.
- Created private GitHub repository https://github.com/iamcino/udm and pushed main; origin tracking configured.
- Extended .gitignore to exclude runtime data, secrets, and private workspace notes. No application behavior changed.
- Validation: udm-core 50 unit + 3 integration tests passed in the preceding review; source snapshot unchanged.


## 2026-11-04 - Private repository agent documentation sync
User authorized tracking/pushing agent Markdown temporarily in the private repo.
Selected workspace notes and review/task/research Markdown copied into repo with
root onboarding instructions and an explicit pre-public cleanup manifest. Source,
licenses and ordinary public documentation stay unchanged. Canonical notes are
repo-root versions while private; local outside copies must not overwrite newer
agent edits. No application change or tests/build needed for this docs-only sync.

## 2026-11-04 - Qwen feedback assessment and follow-up
Archived user-provided popup/tray/extension response. Assessed overlap and evidence gaps, checked primary Win32/Chrome docs, and prepared eight focused follow-up questions. Source ownership and existing QA unchanged. Documentation only; no build/tests required.

## 2026-11-04 - Qwen round 2 review and source packet
Reviewed incomplete evidence and supplied a self-contained repo excerpt packet for the user to transfer. Checked upstream MSRV/features/changelog. No migration or source changes; docs verification only.

## 2026-11-04 - Reviewer documentation name
Use Darius consistently in agent instructions, reports and task packets. Renamed report paths and updated the private cleanup inventory. Documentation only; application tests/build not required.

## 2026-11-04 - Slint upgrade research addendum
Extended existing Qwen brief with 1.6 to 1.18.1 feasibility study at user request; checked upstream versioned release/source. Docs only; no migration/build/QA claimed.

## 2026-11-04 - Synchronize Garen remote handoff
Merged remote 59b48f5 with local Darius naming. Preserved Garen access limitations and assigned native verification to Darius; corrected private report location. Documentation only; no application build/tests needed.

## 2026-11-05 - Darius review of Garen Phased Plan (Phases 0, 1, 2) ALL PASS
- Completed one consolidated check pass on native Windows covering Sections A, B, C, D:
  - **Section A (Branch `garen/brand-copy-fixes`)**: Slint regenerated (`slint_generated.rs`), `cargo check --features slint-compile` exit 0 (0.77s). Dark theme 100% DPI screenshot session captured for EN and VI About views: new tagline fits without clipping or awkward linebreaks, Be Vietnam Pro typography clean with 0 mojibake. Verified spot sizes (16, 32, 256px) and tray icon dimensions (16..64px). Committed `25cb60f` and pushed to `origin/garen/brand-copy-fixes`.
  - **Section B (`ci.yml` & Phase 0 packaging sanity on `main`)**: Replaced 8 legacy `quget` occurrences with `udm`, added Linux `slint-compile` check job, committed (`3467248`) and pushed to `origin/main`. Ran `packaging/windows/build.ps1 -NoSlintCompile`: dynamic version reading from workspace `Cargo.toml` (`0.1.0`) verified, output `udm-0.1.0-setup.exe` and `udm-0.1.0-portable.zip` generated into `dist/`.
  - **Section C (Branch `garen/tray-wiring` Phase 2 spike)**: Locked Windows-only deps (`tray-icon 0.21.3`, `image 0.25.10`) with `slint` pinned to `=1.6.0`. Handled `slint::quit_event_loop()` Result return and unused result warnings. Verified runtime in portable mode: tray icon initialized with rabbit glyph, EN (`vi=false`) and VI (`vi=true`) language menus verified, explorer restart auto-recovery confirmed (`TaskbarCreated` message registered), all 74 core + 2 GUI tests pass. Committed `2c4fe66` and pushed to `origin/garen/tray-wiring`.
  - **Section D (Housekeeping & audits)**: Deleted merged remote and local branches `garen/selection-bulk` and `claude/project-thread-qcb0jm`. Engine unwrap audit confirmed: 0 unwraps in production code.
- Report: `review-artifacts/darius-review-consolidated-phased-pass-2026-11-05.md`.
- Disposition: ALL SECTIONS PASS. Branches ready for Cino's merge decision.

## 2026-11-05 - Darius review of Slint 1.18.1 Candidate & Column Alignment Fix (Phase 3)
- Evaluated candidate branch `garen/slint-1.18-candidate` across items C1â€“C8.
- Resolved compiler 1.18 rule change: removed redundant `min-width: 0px` from `downloads.slint`.
- Slint 1.18 regeneration (`crates/gui/src/slint_generated.rs`): generated lines shrank from ~102k to ~65k (-37,134 lines, -715 KB).
- All 76 tests pass (74 core + 2 GUI locale). Both `--features slint-compile` and `--no-default-features` pass.
- A/B Benchmarks: Startup latency dropped 41% (235ms -> 137ms), idle RAM essentially flat (+1.98 MB), loopback download identical.
- Fixed user-reported column display bugs across normal and maximized states:
  - Cause: Header used `HorizontalLayout` while rows used coordinate arithmetic; cells lacked clipping; `ACTIONS` header omitted; `added-width` truncated timestamps; "DUNG LÆ¯á»¢NG" truncated in Vietnamese.
  - Solution: Unified mathematical coordinate offsets (`name-x`, `size-x`, `status-x`, `speed-x`, `added-x`, `actions-x`) across header and `RowCard`. Added strict cell container clipping (`clip: true`) and `width: 100%; overflow: elide;`. Right-aligned numeric headers (`SIZE`, `SPEED`) and `ACTIONS`. Dynamic `size-width: I18n.language == 1 ? 95px : 75px` and `status-width: I18n.language == 1 ? 140px : 120px`.
  - Visual verification: Captured and inspected native Windows screenshots in EN and VI for both normal and maximized window modes. Zero text overlap ("chá»“ng chá»¯"), zero column drift, full timestamps, complete action buttons.
- Report: `review-artifacts/darius-review-slint-1.18-candidate-2026-11-05.md`.
- Disposition: ALL CHECKS PASS. Candidate accepted and ready for owner's merge approval.


## 2026-11-05 - Darius: Phase 4 Release Gate QA completed â€” ALL PASS
- Pulled `main` at `ba27abc` (Phase 3 merged via PR #5, Slint attribution badge merged via PR #6).
- Ran `packaging/windows/build.ps1` end-to-end on native Windows 11 with MSVC toolchain and NSIS 3 `makensis`.
- Outputs generated in `dist/`:
  - `udm-0.1.0-setup.exe` (10,404,487 bytes, SHA-256: `CA088895CB321DDF380ABA3B5AC8A06C0273732EAF49648E83A1B64F1CF97600`)
  - `udm-0.1.0-portable.zip` (13,716,434 bytes, SHA-256: `4CB128D681753B035243D36EE55B123461FFDE63B4F986F3F902CE556E7B1095`)
  - `udm.exe` (23,353,344 bytes) and `udm-cli.exe` (8,961,536 bytes)
- Authenticode signature status: `NotSigned` across all binaries.
- Installer smoke test: Silent `/S` per-user install to `%LOCALAPPDATA%\Programs\udm` without elevation. GUI launched, system tray verified, downloads view aligned, loopback download completed. Silent uninstall `/S` removed cleanly.
- Portable smoke test: Clean extraction, isolated `data/` directory, no elevation.
- Packaged PE headers: 8 MB stack reserve (`/STACK:8388608`), Common-Controls 6.0, `asInvoker` verified.
- Report: `review-artifacts/darius-release-gate-qa-2026-11-05.md`.
- Disposition: ALL PASS. Release artifacts ready for owner tagging and publication.

## 2026-11-05 - Expanded Garen responsibilities with planned VM
Prepared capability-gated work division, VM readiness and first UI package; kept critical architecture/integrity responsibility and independent review explicit. Docs only; VM provision/testing not performed, no source or runtime changes.

## 2026-11-05 - Merges: brand copy fixes (PR #3) and tray wiring (PR #4) landed on main
At the owner's instruction, Garen merged the two Darius-PASS branches from the consolidated phased pass: PR #3 garen/brand-copy-fixes (merge 45ffc5b) and PR #4 garen/tray-wiring (merge 5aae3b1, current main head). Clean merges, disjoint files. Main now carries the de-branded About copy, the restored FileDescription suffix, the fixed ci.yml (udm artifact names + Linux slint-compile job), single-source packaging version, and the working system tray (Show/Hide, Pause all, Resume all, Exit; EN/VI; Explorer-restart recovery verified by Darius). Phase 3 (Slint 1.18.1) remains an owner decision gate; Phase 4 untouched.


## 2026-11-05 - New pre-release requirements and dispatch
Captured owner feature/UI scope and clarified capture/exclusions plus Registry disclosure. Read supplied installer skill and updater skill, inspected local Yeager updater and current NSIS registration, checked official competitor/browser docs. Prepared isolated docs handoffs for Qwen/Garen/Darius coordination; no new feature implementation claimed by these packets, no release or signing authorized.

## 2026-11-05 - Resize/Clear finished regression gate
Recorded owner UI requirement, inspected toolbar width and clear-finished callback, extended Darius checklist and Qwen invariant. Exact duplicate feedback attachment detected by SHA-256. Docs-only; no source/test/build change or new QA PASS.

## 2026-11-05 - Review Qwen tray/multipath memo
Preserved memo and added disposition with requirement-preservation and integrity/protocol corrections. Consulted RFC 9110/9114; docs only, no application behavior or tests changed.

## 2026-11-05 - Tray and networking research extension
Reviewed new Qwen feedback, inspected Yeager menu theme/lifecycle and UDM tray/H3 source, consulted RFCs and Windows logon registration docs. Supplied a focused research addendum. Docs only; no build/benchmark/new implementation or environment changes.

## 2026-11-06 - Darius review of G1 (responsive toolbar & Clear finished)
Evaluated branch `garen/g1-responsive-toolbar` @ `73bef6e` (PR #7) on native Windows 11. Layout and pixel inspection at 800x460 minimum size with bulk selection PASS for both EN and VI: ToolbarField dynamically shrinks to floor 120px; Pause, Resume, Remove N, and Clear finished buttons remain fully visible and unclipped. The 16-character Vietnamese label 'Dá»n lÆ°á»£t Ä‘Ã£ xong' renders completely without ellipsis. Direct click on 'Dá»n lÆ°á»£t Ä‘Ã£ xong' removes completed tasks from UI and redb. Window resize (4 edges/corners) and Windows snap preserved. 8 MB stack reserve and CC6 manifest confirmed. Full test suite (76/76) PASS when files are decoded. Found blocking defect on GitHub: 5 cherry-picked files were committed as raw Base64 strings (i18n.rs, state.rs, about.slint, downloads.slint, PRIVACY.md). Garen must re-push decoded UTF-8 versions before PR #7 can be merged. Report: review-artifacts/darius-review-g1-responsive-toolbar-2026-11-06.md.

## 2026-11-06 - Record Zed contribution history
Summarized source changes, verification, research and coordination. Recorded the owner's new agent name Zed.

## 2026-11-07 - G2 category routing (garen/g2-category-routing)
Implemented Zed's G2 contract (`f780f00`): `Engine::add` snapshots the effective auto-categorize config (root + validated rules) on tasks with no explicit destination; the worker classifies the resolved filename and locks the route after probe, persisting filename + destination + locked route before any `.part` is opened or preallocated. Filename order: user name, then Content-Disposition, then post-redirect URL name, then `download-<id>`. Classification uses the sanitized filename, case-insensitive, longest suffix wins, unmatched names go to `Other`. Category folders are a single direct child of the download root; traversal/UNC/ADS/device names and reparse points are rejected, never sanitized into another destination; routing failures surface as task errors (no silent fallback). `Settings.auto_categorize` defaults to off for existing configs; GUI sends `None` for auto-filled destinations and explicit intent only for user-edited/Browse paths, and shows only a provisional pre-probe preview. Legacy tasks and manual destinations keep the previous behaviour. Verified on garen-pc: `cargo test --workspace` 91/91 PASS, release build PASS.

## 2026-11-07 - G2 corrections after Zed review (garen/g2-category-routing)
Zed's review of the G2 implementation requested corrections (2 P1, 1 P2); fixed on the same branch. Behaviour changes: a failed durable route-lock write now demotes the in-memory route to a new `Unpersisted` state, so retry/resume re-runs the lock instead of trusting a RAM-only lock, and the failure surfaces as a fatal routing error; category destination preparation validates the deepest existing ancestor of the download root before creating any directory, so a missing root beneath a junction is refused before anything is created outside the tree; cancelling a task no longer clears its category-routing metadata (the snapshot/lock survives cancel and governs resume); tasks whose route is not durably locked never stat or touch a provisional partial path. Tests: `cargo test --workspace` 95/95 PASS on garen-pc (new failure-injection retry fixture, cancel-preserves-lock fixture, junction-beneath-missing-root and missing-root unit tests).

## 2026-11-07 - G2 round-3 corrections after Zed re-review (garen/g2-category-routing)
Zed's re-review confirmed the round-2 fixes but requested three narrower corrections; fixed on the same branch. Behaviour changes: the category route lock is now published atomically â€” the candidate record is staged on a clone and saved under the engine's persistence mutex, and only a successful save copies the locked filename/destination/route into the live record, so a failed save leaves the task's route, destination and original filename completely untouched (no speculative lock can be flushed to disk by a concurrent writer, and a retry always classifies the original filename, e.g. `.tar.gz` is never reclassified via a collision-suffixed `.gz` name); every failure at the category-preparation boundary (folder validation, root/folder creation, canonicalization, lock-time name conflict under the Fail policy) now surfaces as a fatal routing error with path and cause instead of a retryable error, and an AlreadyExists race when creating the root or category folder falls through to verification instead of failing the task. Tests: `cargo test --workspace` 98/98 PASS on garen-pc (new failed-save compound-suffix fixture with distinct `.tar.gz`/`.gz` categories, Fail-policy routing-error fixture, preparation-error normalization unit test).
## 2026-11-07 - Darius review of G2 category routing (PR #8) â€” ALL PASS
Evaluated final round-3 candidate on branch `garen/g2-category-routing` @ `3a3baaa` (PR #8) implementing Zed's category routing contract (`f780f00`) and round-3 review corrections (`d576933`) on native Windows 11 Pro. Verified: (1) Settings toggle "Sort downloads into category subfolders" renders cleanly in EN and VI ("Tá»± phÃ¢n loáº¡i vÃ o thÆ° má»¥c con theo loáº¡i tá»‡p") and persists across cold restarts via CLI and GUI into `udm.redb`; (2) Add form displays provisional destination preview ("Provisional destination: ...\downloads\Archives" in EN, "ÄÃ­ch dá»± kiáº¿n: ...\downloads\Archives" in VI) when auto-categorize is active and explicit destination is absent, clearing immediately upon user typing; (3) NTFS junction escape defense verified on real filesystem using `mklink /J`: task fails with routing error and writes zero bytes outside root; (4) Pre-creation ancestor validation under existing junctions verified; (5) Atomic route lock publication via `persist_staged` verified under persistence mutex; (6) Original-name classification verified: compound suffixes (.tar.gz) preserve category across collision retries; (7) Terminal route preparation failures normalize to fatal `Error::Route`; (8) Full test suite 98/98 PASS across workspace; (9) Candidate `udm.exe` retains 8 MB stack reserve (`0x800000`), Common-Controls 6.0, and `asInvoker`. Report: review-artifacts/darius-review-g2-category-routing-2026-11-07.md. PR #8 recommended for merge upon Cino's consent.

## 2026-11-07 - Garen: G2 merged to main; row-actions fix claimed
G2 (category routing) is on main: PR #9 merged the manually-resolved merge (commit c9491f6, merge 7a0812c) and PR #10 landed the regenerated slint_generated.rs; main head d8eba06. PR #8 closed as superseded. Merged tree verified on garen-pc: cargo test --workspace 98/98 PASS (clean sequential run), release build exit 0. Post-merge pixel QA of the merged build (seeded 5-task DB, RDP screenshots) confirmed category routing live in the GUI (an .mp3 download routed into the Music subfolder with auto-categorize on) and found one pre-existing UI flaw: per-row action labels elide at standard window widths. The owner ordered that fix as a small UI package before G3a; claimed in note_for_agents.md on branch garen/row-actions-width.

## 2026-11-07 - Row-actions fix: verification outcome (garen/row-actions-width)
Branch head a541b59 (v3 probes). Verified on garen-pc: cargo test --workspace exit 0 - 98/98 PASS (clean sequential run); release build exit 0, candidate udm.exe 23,851,008 B, SHA-256 44812C27ED57B5CA5CDA70E264D92C9F0A18332B81FDE48B2DC9EAFCBC29EFA9; in-tree regen on the VM reproduced the checked-in slint_generated.rs byte-identically (blob e10b78fa). Pixel QA at 1600x1000 (seeded 5-task DB, RDP): VI completed rows now render "Mo" + "Thu muc" in full and the failed row "Thu lai" in full - the pre-fix VI floor of 145px is beaten by the measured formula. Two items remain open and are recorded honestly rather than patched over: (1) EN rows still elide ("Op.../Fold...", "Fol.../Res...") and the VI paused row still elides ("Thu.../Tiep...") even though the width formula provably compiles and its constant already covers raw advance sums; (2) font forensics (fontique 0.11.1, the same stack Slint uses) show the vendored Be Vietnam Pro registers SemiBold as a SEPARATE family ("Be Vietnam Pro SemiBold"), so family "Be Vietnam Pro" holds only the Regular face: weight-600 requests resolve to Regular with embolden synthesis. Raw advances at 12px: Open 31.80, Folder 38.08, Resume 46.00, Mo 18.06, Thu muc 49.63, Tiep tuc 48.44 - both languages' worst pairs exceed the old floors even before padding, so the probe-based formula should have widened the column past them; the runtime column does not reflect that yet. Next step is a runtime value read-back of the evaluated actions-width (via the existing fit-column/column-measure channel or a debug surface) before changing the formula again. No merge without Cino; Darius review is the next gate after this is resolved.
## 2026-11-07 - Row-actions fix: resolved and verified (garen/row-actions-width)
Branch head f68e6a6. The remaining elision from the earlier entry is closed by raising the actions-column floors on top of the probe formula (commit 3f700a4: EN floor 130px -> 165px, VI floor 145px -> 190px, commit f68e6a6 regenerates slint_generated.rs, blob 9134397f). The probes were verified in the compiled output exactly as written; with the floors above the measured worst pairs (font advances at 12px: EN Resume 46.00 + Folder 38.08; VI Tiep tuc 48.44 + Thu muc 49.63, plus per-button padding, spacing and insets) every row-action pair now fits. Verified on garen-pc: release build exit 0, candidate udm.exe 23,851,008 B, SHA-256 103D80E86C2762E5E4ABA65A4EAC631FB44214D70AD7CF3BF77D901681B5777F; cargo test --workspace: the only failure was the known pre-existing flaky fixture failed_save_keeps_original_name_and_route_unpublished (core code is byte-identical to main on this branch; the same test binary name as main), which passed 3/3 isolated re-runs per the flake protocol - effectively 98/98. Pixel QA at 1600x1000 maximized (seeded 5-task DB, RDP, live process path verified immediately before capture): EN - Retry, Open + Folder, Folder + Resume all render in full (udm-rowfix4-en-max.png); VI - Thu lai, Mo + Thu muc, Thu muc + Tiep tuc all render in full (udm-rowfix4-vi-max.png). The earlier open items are resolved: the runtime column follows the formula once the floor clears the real worst pair; no read-back instrumentation was needed. Next gate: PR + Darius independent review; no merge without Cino.

## 2026-11-07 - RA.8 fix after Darius review of PR #11 (garen/row-actions-width)
Darius CONDITIONAL PASS on the row-actions fix (main 56a386f): RA.1â€“RA.7 PASS, RA.8 FAIL â€” commit f68e6a6's regenerated slint_generated.rs kept 4 hard-coded Linux absolute paths (/root/udm-fix-tree5/...) in the embedded-resource include_bytes! lines (assets/icon.png, assets/icon-256.png, vendor/cino-ui/ui/fonts/BeVietnamPro-Regular.ttf, BeVietnamPro-SemiBold.ttf), breaking cargo check -p udm-gui --no-default-features with os error 3. Root cause: the final regen ran on tapir via regenerate-slint.sh, whose output was post-processed with a transform that missed these include_bytes! lines. Fixed by regenerating with packaging/regenerate-slint.ps1 on garen-pc (commit f001b04): the diff against the branch file is exactly those 4 lines, now include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), ...)); blob ed618b54 verified byte-identical between the VM tree and the pushed branch. Verified on garen-pc: cargo check -p udm-gui --no-default-features --locked --offline exit 0 (the exact failing command from RA.8). Per Darius's verdict, PR #11 is ready to merge on Cino's order.

## 2026-11-07 - PR #11 candidate re-verified after RA.8 fix; source ownership handed to Zed
On the fixed tree (branch head content, garen-pc): release build exit 0; cargo test --workspace exit 0 â€” 98/98 PASS in one clean run, including the known flaky G2 fixture passing this time. The candidate binary is unchanged: udm.exe 23,851,008 B, SHA-256 103D80E86C2762E5E4ABA65A4EAC631FB44214D70AD7CF3BF77D901681B5777F â€” byte-identical to the binary Darius audited for RA.1â€“RA.7, because the RA.8 fix only corrects the checked-in generated file, which the default-features build does not consume. Per the owner's direction, source-writer ownership now passes from Garen to Zed for the Usagi core-engine upgrade (spec complete, not yet claimed); the G3 tray/popup/startup package is deferred until ownership returns. PR #11 awaits Darius's scoped re-verification of the RA.8 fix and Cino's merge decision.

## 2026-11-07 - Darius review of row actions width & label elision fix (PR #11) â€” ALL PASS
Evaluated PR #11 on branch `garen/row-actions-width` at final head `500256f` (including RA.8 fix commit `f001b04`) on native Windows 11 Pro. Verified: (1) Button label elision is eliminated across all states in EN and VI; hidden font probes (`open-m`, `folder-m`, `resume-m`) measured at hover weight 600 combined with raised width floors (EN 165px, VI 190px) provide +13px to +24px headroom over the measured worst-pair button clusters; (2) Shared column offsets mathematically preserve alignment between table header and row items; (3) Scope strictly isolated to `downloads.slint` and regenerated Slint code; (4) Native MSVC release build exit 0, candidate binary matches exact 23,851,008 bytes byte-for-byte with Garen's build; PE32+ stack reserve 8 MB (`0x800000`), `asInvoker`, Common-Controls 6.0 verified; (5) Full test suite 98/98 PASS effectively (isolated re-runs confirm pre-existing g2 fixture flake is non-blocking and pending hardening in G3); (6) RA.8 verified resolved: `slint_generated.rs` paths normalized via `packaging/regenerate-slint.ps1` to crate-relative `concat!(env!("CARGO_MANIFEST_DIR"), ...)`; `cargo check -p udm-gui --no-default-features --locked --offline` exits 0 cleanly. Report: review-artifacts/darius-review-row-actions-width-2026-11-07.md. PR #11 approved for merge by Cino. Source ownership handed over to Zed for Usagi engine upgrade.


## 2026-11-07 - Darius review of Usagi PR 1 durability primitive (PR #13) â€” ALL PASS
Evaluated draft PR #13 on branch `codex/usagi-durability-pr1` @ `f736e97` (implementation commit `a9842e4`) on native Windows 11 Pro against Zed's engine safety implementation spec (`review-artifacts/zed-engine-safety-implementation-spec-2026-11-07.md`). Verified: (1) Partial backing sync ordering strictly enforced: all progress-save paths (`save_task`, `persist_staged`, `flush_progress`, `flush_all`) call `prepare_checkpoint` which flushes the claimed standard file handle via `File::sync_all` before authorizing the redb transaction; failed sync retains dirty state and prevents unproven metadata commits; (2) Backing file identity binding on NTFS verified via `winapi-util 0.1.11` (`BY_HANDLE_FILE_INFORMATION`: volume serial number + 64-bit MFT file index); external replacement of `.part` aborts with `Error::Storage`; (3) Blake3 structured fingerprint binds exact snapshot context to sync receipt; (4) Legacy checkpoint recovery resets unproven progress to zero without deleting the partial file or dropping ownership; (5) Final tail sync in `finish()` flushes full backing before optional checksum verification and atomic rename; (6) Direct Windows dependency `winapi-util` safe wrapper; `#![deny(unsafe_code)]` preserved on `udm-core`; (7) Native MSVC candidate binaries match Zed's reported hashes byte-for-byte: `udm.exe` 23,895,040 bytes (`04ACF5F2...`), `udm-cli.exe` 9,167,360 bytes (`F0FAFC19...`); PE32+ stack reserve 8 MB (`0x800000`), stack commit 4 KB (`0x1000`), `asInvoker`, Common-Controls 6.0, zero telemetry; (8) Test suite 104/104 PASS across workspace; live CLI loopback download verified with exact SHA-256 match; (9) Corroborated Garen's Finding F1 on default-thread parallel test run (race condition in global `fail_next_saves` test fixture counter exacerbated by PR #13 persistent retry; isolated passes 100%, zero engine defect). Reports: review-artifacts/zed-usagi-pr1-durability-handoff-2026-11-07.md, review-artifacts/garen-usagi-pr1-vm-verification-2026-11-07.md, review-artifacts/darius-review-usagi-pr1-durability-2026-11-07.md. PR #13 approved for merge by Cino.


## 2026-11-07 - Zed fixes F1 retry fixture synchronization
Both G2 save-failure fixtures could accept the prior Failed snapshot because retry only queues a supervisor command. Added event acknowledgment (Queued for that task) before accepting a new terminal result. Store injection is atomic and per-store, contrary to the reported unsynchronized-global description. Focused tests: 100 default-thread + 100 single-thread process invocations, two tests each, 400/400 PASS. Engine implementation/candidate unchanged. Disposition: review-artifacts/zed-usagi-pr1-f1-disposition-2026-11-07.md.

## 2026-11-07 - Darius re-verification of Usagi PR 1 after F1 fixture fix (7dd94ed) â€” ALL PASS
Verified PR #13 at updated head `7dd94ed` on native Windows 11 Pro. Verified test fixture fix in `crates/core/tests/g2_category_routing.rs`: `retry_and_wait` drains old events, enqueues `retry()`, and waits for the supervisor's `TaskStateChanged { state: TaskState::Queued }` event before accepting a terminal snapshot, eliminating the stale-status read race. The fault counter is confirmed atomic and per-Store (`AtomicU32`). Core suite default-thread execution verified: `cargo test -p udm-core` exits 0 cleanly with 102/102 PASS; 20/20 focused repetition runs of the two fault tests pass without a single failure; full workspace suite under default threads exits 0 with 104/104 PASS. Engine implementation (`crates/core/src`) and release candidate binaries are completely untouched and byte-identical to `a9842e4`. Report updated: `review-artifacts/darius-review-usagi-pr1-durability-2026-11-07.md`. Gatekeeper verdict: ALL PASS; PR #13 approved for merge by Cino.
## 2026-11-07 - Zed, Usagi PR 1 durability primitive
Base 6a52c15, branch codex/usagi-durability-pr1. Capture exact segment/context snapshots, sync the held partial backing before every engine progress save, persist versioned file-identity/snapshot proof, and conservatively reset unproven legacy progress on engine restart while retaining task/path/ownership. Final tail is synced before rename. Preserve dirty notifications arriving during sync. Six new sync/store/recovery fault tests; resume fixtures now seed valid synced proofs. Workspace tests 104/104 PASS single-thread, core 102/102 PASS default-thread outside sandbox; MSVC release PASS; CLI loopback 131072-byte SHA256 feb1e4409d009e0ec502eaabe321f86b5197a881e9b765252ec8a75d6957596d PASS. Safe finalize journal, runtime generation fencing and multi-path remain later PRs. Native GUI/headless Linux/cross-build and actual power-loss tests NOT RUN in this engine-only session.

## 2026-11-07 - Zed, Usagi PR 2 safe finalize and recovery
Base cdea895, branch codex/usagi-finalize-pr2, claim 01f3263. Add durable Prepared/Committed finalize intent with source identity, exact destination expectations, length, content hash and request context. Use same-directory native replacement without deleting the old destination; store completion before publishing it in memory/events. Startup and explicit retry reconcile pending transactions; CLI list uses the same recovery entry point. Ambiguous files retained, completed missing/replaced artifacts reported Failed. DB schema 2 upgrades v1 records intact and protects against old engines ignoring a journal. New fault tests cover each cut, failed prepare/completion saves, native Windows sharing denial, changed destination/content/context, startup adoption, collision policy and unknown length. Final default-thread workspace tests 117/117 PASS (13 new). Native build, CLI candidate smoke and reviewer evidence follow in handoff. Native Windows directory fsync and physical power-loss are not claimed; runtime generation fencing remains PR 3.
Additional verification for PR 2: four child processes exit at Prepared/Renamed/MetadataSynced/BeforeCompletion without Rust destructors; recovery PASS. Final workspace default-thread 119/119 and core 117/117 PASS. MSVC release exit 0; CLI loopback SHA-256 PASS; missing/restored final artifact observed Failed then Completed through CLI list. PE AMD64, 8 MB stack, asInvoker and Common-Controls checked. Candidate binary implementation remains 5017e99; follow-up adds only crash-driver tests.

## 2026-11-07 - Darius review of Usagi PR 2 safe finalize & recovery (PR #15) â€” ALL PASS
Evaluated draft PR #15 on branch `codex/usagi-finalize-pr2` @ `29730af` (implementation `5017e99`, test cuts `16f60a1`) on native Windows 11 Pro against Zed's engine safety implementation spec (`review-artifacts/zed-engine-safety-implementation-spec-2026-11-07.md`). Verified: (1) Publication ordering strictly enforced: durable `Prepared` intent committed to redb under persistence mutex before any filesystem rename; `Completed` record committed before memory record is updated or events emitted; failing completion save leaves live record `Prepared`; (2) Native replacement on NTFS uses direct `fs::rename` without prior deletion; sharing violation on source preserves destination (`sharing_violation_on_source_rename_preserves_old_destination` PASS); collision policies (`Overwrite`, `UniqueSuffix`, `Fail`) evaluated under persistence mutex; (3) 4 child-process crash cuts (`Step::Prepared`, `Step::Renamed`, `Step::MetadataSynced`, `Step::BeforeCompletion`) tested via abrupt exit `std::process::exit(86)` bypassing Rust destructors; all 4 cuts cleanly reconcile to `Completed` with byte-identical payload on reopen; (4) Schema 2 migration verified; older PR 1 binary cleanly refuses schema-2 DB with exit code 1; (5) Reconciliation verified across startup, explicit retry, and CLI list; moving artifact aside causes `udm-cli list` to report `Failed`, while restoring the file reconciles it back to `Completed`; (6) Test suites: `cargo test -p udm-core` 117/117 PASS, `cargo test --workspace` 119/119 PASS under default parallel threads; (7) Native MSVC candidate binaries match Zed's reported sizes (`udm.exe` 23,930,368 bytes, `udm-cli.exe` 9,201,152 bytes) and staged candidate binaries match Zed's SHA-256 hashes byte-for-byte; PE32+ stack reserve 8 MB (`0x800000`), stack commit 4 KB (`0x1000`), `asInvoker`, Common-Controls 6.0, zero telemetry; (8) Live loopback download of 128 KiB verified with exact SHA-256 match. Reports: review-artifacts/zed-usagi-pr2-finalize-handoff-2026-11-07.md, review-artifacts/darius-review-usagi-pr2-finalize-2026-11-07.md. PR #15 approved for merge by Cino.

## 2026-11-07 - Zed fixes transfer activity labels and segment planning
Base b88b247, branch codex/gui-transfer-counters. The old conn label showed completed/total segments independently of HTTP version. Add runtime active segment response count, update row to req/yeu cau and detail to completed segments plus requests; Completed snapshots retain planned total after segment cleanup. Fix planner floor-division remainder producing N+1 workers. Workspace 121/121 PASS, native MSVC release exit 0. HTTP/1.1 controlled fixture proves 8 active requests with 0/8 done, then 0 requests with 8/8 done; malformed response leaves activity zero. Native EN GUI observed those states and complete detail, without clipped new labels. H2/H3 runtime validation and actual pool socket/path metrics remain pending; self-contained Qwen packet added. First loopback test accidentally used default Downloads for parallel.bin; verified its generated bytes/timestamp and moved it into udm-artifacts, then fixed the fixture to use its own temp destination. All subsequent test outputs isolated.

## 2026-11-07 - Stabilize transfer activity loopback fixture
Fresh baseline rerun exposed WouldBlock in accepted-socket read_exact (six of eight segment responses became active). Set accepted sockets explicitly to blocking mode for this blocking test server, as the listener is nonblocking. No production behavior change. Targeted direct fixture 100/100 runs PASS; subsequent default-thread workspace 122 passed/1 ignored including the separately pending campaign harness, and core 120 passed/1 ignored. Do not attribute the original failure to sandbox or claim all concurrency races excluded. Campaign harness source/report will be isolated on a stacked branch for independent review.

## 2026-11-07 - Add opt-in finalize campaign actor
Approved integrated plan initial package: test-only actor runs production finalize/recovery with five cut points, abrupt exit or held boundary, fresh isolated payload/Store/manifest and exact SHA256/identity/double-recovery oracles. Runner relays stdout explicitly on Windows; no crash controls enter shipping binaries. Cino narrows power failure campaign to simulation on current VM. Workspace 122 passed + 1 intentionally ignored actor, core 120 passed + 1 ignored, 25/25 release process cuts and external actor kill/recovery PASS. Preliminary five 1 GiB cached trials passed, recovery roughly 0.63-1.05 seconds; full latency/performance gate still open. H2/H3 counters/harness and GUI closure remain open. Native release workspace build and CLI 128 KiB SHA256 loopback exit 0.

## 2026-11-07 - Zed reconciles harness branches
Fetched newer a7749c8 and read owner simulation-only override. Preserved canonical shared source/ownership, recorded source-only review and explicitly separate local prototype measurements (119 workspace tests, native release, 41 double-recovery trials, 15 hash cancellations). No shared production behavior change, source merge or new power-loss claim. Details: review-artifacts/zed-harness-reconciliation-2026-11-07.md.
## 2026-11-07 - Darius review of Usagi verification harness & pilot (PR #17) â€” ALL PASS
Evaluated draft PR #17 on branch `codex/usagi-verification-harness` @ `a7749c8` (source `e5e1192`, base `b88b247` via `7bd54a8`) on native Windows 11 Pro against Zed's handoff (`review-artifacts/usagi-verification-campaign-initial-handoff-2026-11-07.md`). Verified: (1) Test-only isolation strictly enforced: `finalize_campaign_tests.rs` is gated behind `#[cfg(test)]`; production `udm.exe` (23,930,368 B) and `udm-cli.exe` (9,202,176 B) contain zero `UDM_CAMPAIGN` strings or test-control hooks; (2) Process crash cuts and recovery verified across all 5 cut boundaries (`Prepared`, `Renamed`, `MetadataSynced`, `BeforeCompletion`, `CompletionRecorded`); 5 release iterations of `campaign_process_cuts_recover_twice` yield 25/25 PASS with double-recovery identity and hash matching; (3) PowerShell harness (`packaging/verification/run-finalize-campaign.ps1`) verified: setup -> Renamed exit 86 -> recovery PASS with visible JSON event relay; (4) Win32 socket fix in `7bd54a8` verified: explicit `set_nonblocking(false)` and read timeout resolve `WouldBlock` errors in accepted socket worker reads; (5) Test suites: `cargo test -p udm-core` 120 passed + 1 ignored, `cargo test --workspace` 122 passed + 1 ignored; (6) MSVC release candidate binaries retain 8 MB stack reserve (`0x800000`), `asInvoker`, Common-Controls 6.0, zero telemetry; compiled test actor SHA-256 matches packaged candidate `F7A4A495E0CC...` exactly. Reports: review-artifacts/usagi-verification-campaign-initial-handoff-2026-11-07.md, review-artifacts/darius-review-usagi-verification-harness-2026-11-07.md. PR #17 approved for merge by Cino.


## 2026-11-07 - Add canonical large-file matrix driver
Branch codex/usagi-largefile-matrix, base c25931d. New PowerShell driver invokes the unchanged canonical e5e1192 actor, captures full stdout/stderr and phase events, process CPU/sampled working set, pending and Committed recovery durations, and an independent SHA256 oracle. Each trial is fresh. With explicit cleanup flag, only a contained generated payload that passed hash/length/recovery is reclaimed; manifest/Store/log evidence remains and documents intentional payload removal. 1 MiB driver smoke PASS. No production Rust/GUI/transport change. Post-merge workspace 122 passed + 1 ignored, exit 0. Expanded measurements follow without claiming a performance budget PASS.

## 2026-11-07 - Darius review of Usagi canonical large-file matrix campaign (PR #18) â€” ALL PASS
Independently reviewed the canonical large-file measurement campaign results on branch `codex/usagi-largefile-matrix` @ `4291318` (base `main` `c25931d`) against the primary raw evidence on native Windows 11 Pro under `udm-artifacts/usagi-largefile-matrix/canonical-4g-16g`. Audited `samples.json` (10 samples: five 4 GiB and five 16 GiB) and all 80 individual per-phase stdout and stderr log files. Verified: (1) Actor binary `usagi-finalize-test-actor.exe` matches candidate SHA-256 `F7A4A495E0CC...73FAC` exactly; (2) Exactly 10 sample folders created sequentially without duplication, retries, or replacement (session 46291); (3) Exit codes uniform across all 10 trials: setup 0, run 86 (deliberate `exit(86)` cut at `Renamed`), pending recovery 0, committed recovery 0; (4) Dual `RecoveryVerified` events (`idempotent: true`) present for every trial; independent SHA-256 PASS verified on all payloads prior to disk space reclamation; (5) Payload SHA-256 digests identical across runs (4 GiB: `8b78c03699ba...`; 16 GiB: `1890916860ad...`); (6) Math verified: 4 GiB pending recovery min 2.965 s / median 4.068 s / max 4.485 s, committed recovery min 0.562 ms / median 1.001 ms / max 1.095 ms; 16 GiB pending recovery min 8.341 s / median 8.856 s / max 18.286 s, committed recovery min 0.448 ms / median 1.001 ms / max 1.412 ms; (7) Warm-up split in 16 GiB samples 1â€“2 assessed on raw numbers: cold NTFS extent allocation and standby cache warming explain initial 16.6â€“18.3 s pending recovery before plateauing at 8.3â€“8.9 s (~2.0 GB/s hot cache); committed recovery invariant at ~1 ms regardless of payload size; (8) Sampled peak working set bounded below 8.82 MB across all phases. Report: `review-artifacts/darius-review-usagi-largefile-matrix-2026-11-07.md`. Gatekeeper verdict: ALL PASS; PR #18 approved for merge by Cino.

## 2026-11-07 - Usagi PR 3: generation fencing and prompt pause/cancel
Pause, cancel, remove and shutdown now take effect promptly when a server stalls. Previously a segment waiting for headers or body data ignored revocation until `stall_timeout` (default 30 s). Each task run gets a runtime generation; segment coverage, partial claim, finalize and progress reset from a superseded run are refused. No schema or UI change. Branch claude/usagi-pr3-fencing; handoff review-artifacts/claude-usagi-pr3-generation-fencing-2026-11-07.md. Windows verification pending.

## 2026-11-08 - Darius review of Usagi PR 3 generation fencing (PR #20) â€” ALL PASS
Evaluated draft PR #20 on branch `claude/usagi-pr3-fencing` @ `f7b9155` (code matches `b2a48c9`, base `main` `d2b2074`) on native Windows 11 Pro against Claude's handoff (`review-artifacts/claude-usagi-pr3-generation-fencing-2026-11-07.md`). Verified: (1) Generation monotonicity and 6 fencing points: generation counter advances in `spawn_task` under `cell.segments.write()` only after `cell.running.swap(true)` guarantees previous run is inactive; all 6 fence points audited (`open_partial`, coverage/buffer advance, `finalize_file`/`recover_finalization`, `reset_progress`, run outcome publication, and write bounds); (2) Drain invariant & write integrity: only network read operations (`net.open` and `body.chunk()`) race cancellation via biased `select!`; file writes (`write_all`/`flush`) are never aborted mid-flight and are always awaited to completion; `transfer` joins all segment workers and `RunningGuard` resets `running` only upon task return, mathematically guaranteeing drain before regrant; (3) Test suites: `cargo test --workspace --locked` 129 passed, 0 failed, 1 ignored (`campaign_actor`); 25/25 repetitions of `generation_fencing` PASS (min 1.01s, max 3.06s, avg 3.01s); (4) Defect detection proof on historical bases: `tests/generation_fencing.rs` failed 4/4 on base `c04a469` due to pre-PR3 120s stall timeout; `resume_during_drain_is_not_overwritten_by_stop` failed with `left: Paused, right: Queued` on `486a444` reproducing the F2 race condition, both cleanly passing on `b2a48c9`/`f7b9155`; (5) Stalled body promptness verified on native loopback: Pause 6.11 ms, Cancel 6.13 ms, Remove 147.27 ms, Shutdown 111.03 ms (all << 30s); immediate Resume completed in 313.06 ms with exact SHA-256 match; (6) Native MSVC release build exit 0: `udm.exe` 23,937,536 B (`5CE18091...`), `udm-cli.exe` 9,209,856 B (`C6362091...`); PE32+ stack reserve 8 MB (`0x800000`), stack commit 4 KB (`0x1000`), `asInvoker`, Common-Controls 6.0, zero telemetry; CLI loopback download with `--hash sha256:...` exits 0; (7) Scope strictly bounded: `SCHEMA_VERSION` remains 2 (runtime-only generation), zero GUI, transport or dependency changes. Report: `review-artifacts/darius-review-usagi-pr3-fencing-2026-11-07.md`. Gatekeeper verdict: ALL PASS; PR #20 approved for merge by Cino (pending Qwen rebuttal).

## 2026-11-08 - Qwen PR 3 rebuttal + Viktor disposition
Archived Qwen APPROVE-with-notes rebuttal of Usagi PR 3 and Viktor's architecture disposition. Source inspection at `b2a48c9` held Qwen's P0 assumptions (second-engine refusal, coverage after write/flush, remove deferred until drain). No engine correction required for merge. P1 backlog filed: shutdown semantics, Failed vs stopped policy, partial-cancel oracle, persist stale-snapshot evidence, state matrix, H2/H3 cancel harness, multi-path lane fencing. Reports: `review-artifacts/qwen-usagi-pr3-rebuttal-response-2026-11-08.md`, `review-artifacts/viktor-usagi-pr3-qwen-disposition-2026-11-08.md`. PR #20 ready for Cino merge decision.

## 2026-11-08 - Merge PR #20 Usagi generation fencing (owner-directed)
Cino directed the merge while the Qwen loop was still open. Darius P3.1â€“P3.7 ALL PASS on reviewed head `f7b9155` (engine `b2a48c9`). This merge does not relabel the Qwen gate as passed; the archived verdict stays APPROVE with notes and the P1 backlog stays open. Append-only docs keep both sides. No engine change beyond the branch.

## 2026-11-08 - H3 single-flight and the internal connection gauge
Branch `viktor/instrumentation-i2`, base `main` `a66c562`. A pool miss now starts one QUIC handshake per origin; other callers for that origin wait, and the handshake is not held across the pool lock. `stable_id` is stored only for the connection that is inserted. The H3 gauge is `Known` when the pool lock is read and `Unknown` when the lock is busy, so a contended sample is not reported as zero. `NetStack::engine_connections` stays `Unavailable` because H1 and H2 are still `Unknown`. No connection cap and no GUI. In-use and draining are not counted yet: until I3, `active` is 0 and `idle` equals `pooled`. QUIC tests use the I1 harness CA. `cargo test -p udm-core --locked --offline` exit 0, 138 passed, 0 failed, 1 ignored. `cargo test --workspace --locked --offline` exit 0, 140 passed, 0 failed, 1 ignored.

## 2026-11-08 - H3 use-axis ends at network terminal
Branch `viktor/instrumentation-i3`, base `main` `c5906c9`. A pooled HTTP/3 id is in use only while an accepted request is still on the network. Body EOF, abort, a body error, and cancel all end that count. The segment worker drops the response body before the tail flush, and `ActiveRequest` stays alive across the flush, so in-use can be 0 while `active_requests` is still positive. GOAWAY sets `draining`. That flag is not added into `active`: an in-flight request keeps the id active, and once in-use hits 0 the id is neither active nor idle. A new request on that `stable_id` is refused and does not open a replacement handshake. Cancel drops in-use when the body is dropped, without waiting out `stall_timeout`. The engine snapshot stays `Unavailable`. No connection cap, no H1/H2 numbers, no GUI. QUIC tests use the I1 harness CA. `H3Pool::new` and `EngineBuilder::build` are unchanged. `cargo test -p udm-core --locked --offline` exit 0, 144 passed, 0 failed, 1 ignored. `cargo test --workspace --locked --offline` exit 0, 146 passed, 0 failed, 1 ignored.

## 2026-11-08 - H3 cancel no longer panics inside h3-quinn
Branch `viktor/instrumentation-i3`, on `242adf8`. Dropping or aborting an HTTP/3 response while a body read is pending used to call `stop_sending` after h3-quinn 0.0.10 had moved the quinn recv half into that read. The unwrap panicked; Tokio kept the process up and in-use still fell, but the panic hook ran. The explicit STOP_SENDING is now skipped only while that read owns the half. Quinn's `RecvStream` drop still sends STOP_SENDING(0), which is what the unwind was already doing. A recv half that is in place still gets H3_NO_ERROR (0x100): no body read yet, or a read that has already returned, including a body error. Clean EOF still does not send STOP_SENDING. In-use, GOAWAY draining, and the engine snapshot are unchanged. `cargo test -p udm-core --locked --offline` exit 0, 145 passed, 0 failed, 1 ignored. `cargo test --workspace --locked --offline` exit 0, 147 passed, 0 failed, 1 ignored.

## 2026-11-08 - H3 GOAWAY refusal uses the error code where h3 allows it
Branch `viktor/instrumentation-i3`, on `b746b53`. Darius I3-2. A stream reset of `H3_REQUEST_REJECTED` is now compared as `h3::error::Code`, because h3 0.0.8 exposes that field on `RemoteTerminate` and `StreamError`. `RemoteClosing` and a connection-level close stay string matches: those variants are private under `non_exhaustive`. `pinned_h3_goaway_refusal_display_strings` captures both remaining sentences from the pinned crate. GOAWAY draining is unchanged. No I4, no PR 4. `cargo test -p udm-core --locked --offline` exit 0, 146 passed, 0 failed, 1 ignored. `cargo test --workspace --locked --offline` exit 0, 148 passed, 0 failed, 1 ignored.

## 2026-11-08 - H1/H2 pool events are not observable on the pinned stack
Branch `viktor/instrumentation-i4`, base `main` `6d69ca1`. reqwest 0.13.5 does not report checkout, idle return, or close of a hyper-util 0.1.21 pool entry, and a response's HTTP version is not that entry. H1 and H2 stay `Unknown`. The engine total stays `Unavailable`. No gauge, no replacement pool, no second single-flight, no connection cap. The measurement is in `crates/core/tests/h12_pool_observability.rs` and `review-artifacts/viktor-instrumentation-i4-finding-2026-11-08.md`. I5 does not start. `cargo test -p udm-core --locked --offline` exit 0, 152 passed, 0 failed, 1 ignored. `cargo test --workspace --locked --offline` exit 0, 154 passed, 0 failed, 1 ignored.

## 2026-11-08 - Usagi PR 4 slice 4a: state publication matrix
Branch `viktor/usagi-pr4-4a`, base `main` `ef26492`. A draining run publishes only into Probing, Downloading, or Verifying, through one ordered matrix. Failed is sticky: pause and shutdown do not hide a definitive error, and `fail()` uses the same order. Cancel and remove still win. `Command::Pause` emits the state actually stored. Cancel of a Completed task is a no-op and leaves the file. `udm-cli watch` no longer resumes Failed; explicit retry still does. Before a retry sleep, and again after it, the run rechecks the cancel token, the generation, and the record, and does not open another request if it no longer owns the task. Schema stays 2. No RepresentationBound, If-Range, 416 classifier, persist_epoch, representation_restarts, or GUI. `cargo test -p udm-core --locked --offline` exit 0, 162 passed, 0 failed, 1 ignored. `cargo test --workspace --locked --offline` exit 0, 164 passed, 0 failed, 1 ignored. CLI loopback get with `--hash sha256:75eab23a323a6537fd3776306b7970916b7871ad193d42f7bb23eef8799e8b0c` exit 0, 65536 bytes, digest matches.

## 2026-11-08 - Usagi PR 4 slice 4b: representation gates
Branch `viktor/usagi-pr4-4b`, base `main` `86604c8`, claim `ac8d299`. Coverage stays only when the segment response matches the bound taken before any byte was flushed: final URL, verbatim strong ETag, total size (`None` is an identity), `header_scope` locked to `none`, and a `Vary` of absent, empty, or `Accept-Encoding` only. The request must be GET and `Content-Encoding` must be absent or `identity`, checked on the segment response. `If-Range` carries that strong ETag or nothing. No strong ETag before the plan means one segment and one worker. `persist_epoch` makes a record/segment save retry when the epoch moves, and the partial file is deleted only after the cleared snapshot is durable. `representation_restarts` is one restart per task; only explicit Retry zeroes it. A `None` to `Some` upgrade is allowed only before the first flushed byte. A non-identity coding fails the task and does not restart. HTTP 416 never adds coverage and never finishes the segment. A mismatch uses the existing one-shot path and spends the task budget, not the network budget. A legacy `none` row with progress restarts from offset 0 and does not spend that budget; a stored ETag is not a bound. Schema stays 2. No multi-path, no persisted generation, no GUI. `cargo test -p udm-core --locked --offline` exit 0, 195 passed, 0 failed, 1 ignored. `cargo test --workspace --locked --offline` exit 0, 197 passed, 0 failed, 1 ignored. CLI loopback get of 65536 `0x42` bytes with `--hash sha256:fee47b1f0d7685a226fd5f2b9dd8f525038bbb05fe9d89a5d75c249edac868e3` exit 0, digest matches.

## 2026-11-08 - Usagi PR 5 slice 5a: process-kill fault chains

Branch `viktor/usagi-pr5-5a`, base `main` `463a0b1`, claim `752ae32`. Verification only. A campaign child exits 86 at a cut, and the parent reopens through `EngineBuilder`. The chains cover a volatile hash, a checkpoint that has not been hashed, a crash at each finalize phase, a representation change after prepare, an unrelated final, a replaced partial, and a stale generation that must not journal. No production function changed. Schema stays 2. Live-worker faults and the outstanding-permit chains stay in slice 5b. `cargo test -p udm-core --locked --offline` exit 0, 203 passed, 0 failed, 1 ignored. `cargo test --workspace --locked --offline` exit 0, 205 passed, 0 failed, 1 ignored. CLI loopback get of 65536 `0x42` bytes with `--hash sha256:fee47b1f0d7685a226fd5f2b9dd8f525038bbb05fe9d89a5d75c249edac868e3` exit 0, digest matches.

## 2026-11-08 - Usagi PR 5 slice 5b: live-worker fault chains

Branch `viktor/usagi-pr5-5b`, base `main` `3b08694`, claim `99226fa`. Verification only. The chains run through the download worker: 416 (mismatch restart, no usable total, matching total, budget already spent), segment encoding, a live representation restart and its second mismatch, a short write, ENOSPC, a checkpoint sync that does not promote, a checkpoint save that does not promote, and a finish sync that does not rename. No permit registry. Schema stays 2. No defect finding. `cargo test -p udm-core --locked --offline` exit 0, 216 passed, 0 failed, 1 ignored. `cargo test --workspace --locked --offline` exit 0, 218 passed, 0 failed, 1 ignored. CLI loopback get of 65536 `0x42` bytes with `--hash sha256:fee47b1f0d7685a226fd5f2b9dd8f525038bbb05fe9d89a5d75c249edac868e3` exit 0, digest matches.
## 2026-11-08 - Docs-only P2 refresh (shen/docs-p2-refresh)
Docs-only package, no behavior change. At base main `f8fd7c2`: core line count re-measured (13,215 `.rs` lines under `crates/core/src`); Slint pin corrected 1.6 -> 1.18.1 in ARCHITECTURE.md, README.md, AGENTS.md section 5, BUILD.md section 3.2 and REFERENCES.md section 3; CI behaviour corrected to actual while-private behaviour (five jobs defined, all skipped while the repo is private) in README.md and BUILD.md section 7; `crates/core/src/lib.rs` rustdoc layout table completed with category, durability and finalize; lead current-state section of AGENT_START_HERE.md rewritten for post-PR5 reality. Records the owner I5 decision (connection total stays Unavailable for v0.1.0; H1/H2 gauges Unknown; no pool ownership or replacement in v1) and the seat handover (Shen holds the UDM architecture/integration seat from 2026-11-08; Viktor handed over at PR 5 close and is on standby). No source logic changed; no merge by Shen - Darius reviews, Cino decides, Garen merges.

## 2026-11-09 - G5 slice 1: handoff coordinator core (garen/g5-handoff-core)

New `handoff` module in udm-core implementing the server side of the frozen browser-handoff contract: the four operations (prepare/commit/abort/query) with idempotency bound to (caller, transaction), a durable JSON journal with tombstones, expiry reconciliation, and commit materialization that recovers the task association through a new additive `handoff_tx` marker on the task record (written in the same durable store write that creates the task; SCHEMA_VERSION stays 2). No behavior change in the shipping apps: the coordinator is a library, not yet wired to any transport, GUI surface, or browser; the lease duration and the lost-commit presentation remain open owner decisions and are not defaulted anywhere. Gate tests: `crates/core/tests/handoff_gates.rs` (19 tests).

## 2026-11-09 - G5 slice 2: handoff transport (garen/g5-handoff-transport)

The handoff coordinator from slice 1 gains its transport. Core: a Windows named-pipe server (per-user-SID endpoint, current-user DACL, remote clients rejected) with a pairing handshake that fixes the caller identity per connection, framed-JSON dispatch of the four frozen operations, and `Settings.handoff_lease_secs` (no default; unset means the coordinator never starts and the feature is inert). New workspace member `crates/host`: `udm-host`, the Native Messaging bridge browsers launch - stdout carries framed replies only, any coordinator failure answers `unavailable`, and registration is a disclosed, user-invoked `--register`/`--unregister` writing the HKCU host keys and single-extension manifests. The GUI starts the coordinator at boot only when a lease is configured and at least one caller is registered. No behavior change for existing users; SCHEMA_VERSION stays 2.
- 2026-11-09: Added the UDM Handoff browser extension (`extension/`, Chrome MV3 + Firefox MV3): downloads are handed to UDM over the G5 coordinator wire with prepare â†’ confirmed-cancel â†’ commit; if UDM is unavailable or the cancel is unconfirmed, the browser keeps the download. Popup shows recent handoffs and the auto-capture toggle; options carry exclusions and the disclosed `udm-host --register` command. No telemetry; permissions limited to downloads, nativeMessaging, storage.
- 2026-11-09: Darius QA review of Garen G4 package (`014a7cc`, `extension/`) â€” ALL PASS (7/7 gates; failure table, exactly-once wire client, privacy permissions, manifest/gecko/icon validation, SHA-256 test checksum substitution, scope/i18n, workspace test suite & no-telemetry guard). Cleared for merge under Cino's standing order. Report: `review-artifacts/darius-review-g4-2026-11-09.md`.

## 2026-11-09 - G5 closing package (garen/g5-closure, ready for review)

- Handoff lease: fresh configs default to the owner-set 60 s (freeze section 5 closed by Cino 2026-11-09); a stored null stays None.
- The GUI task list now renders durable handoff commitments whose engine association is still pending as read-only 'Needs recovery' rows (All view), fed by Coordinator::recovery_entries; row keys (recovery:<tx>) resolve to no task, so every row action is inert.
- 2026-11-09: G3 tray and lifecycle: tray menu shows live download totals and top files; theme can follow the system (Dark/Light/Auto); the window can close or minimize to the tray and start minimized; an active-downloads popup opens from the tray menu or the sidebar; UDM can register itself to start with Windows (per-user, disclosed, removable in Settings).

## 2026-11-09 - H3 instrumentation harness hardening (garen/h3-harness-hardening)

- Test-only: the `h3_instrumentation` rendezvous waits now share a 30 s budget (they return the moment their condition holds, so the passing path is unchanged) and the file's 12 tests run serially inside the test binary. Four load flakes on 2026-11-09 (pristine main included) traced to tight wait ceilings plus self-contention between the file's parallel tests. No production code changed; no assertion weakened; the cancel promptness pair and fixture lifetimes keep their semantic values.
## 2026-11-10 - Restore-repaint fix (garen/restore-repaint-fix)

- GUI only: after a minimize/restore (or tray hide/show), the Slint software renderer could present a partially repainted frame - most of the window unpainted, showing the window behind - because it trusts a presented buffer that Windows discarded while the window was minimized. The GUI now forces full repaints for a few poll ticks after the window becomes visible again: the root background flips between two visually identical shades (dirtying the whole window) whenever the repaint guard detects an un-minimize or a tray show. Verified by RDP minimize/restore cycles on garen-pc; the tray cycle was not runnable in that session (no tray icon there).

## 2026-11-10 - U2 implementation unit U1: publisher pin module (shen/u2-implementation)

- O3 done: Cino provisioned both Ed25519 keypairs by his own hand (relay: garen ticket 20261110T054547-c005f2). Publisher pin 56d4202f...46538 and recovery pin 43567989...48b3f verified independently by Shen: SHA-256 of each raw public key equals its pin. No private key anywhere in the repo; the SHA-1 code-signing thumbprint is not the trust root and never enters the pin module (anchor ruling).
- New `crates/core/src/update_pin.rs`: compiled constants (publisher + recovery public keys, hex + bytes, pins) with `pins_self_consistent()` and unit tests; `udm-cli update pin` prints the publisher fingerprint, public key and recovery pin, refusing to print on a failed self-check; no network activity anywhere in U1. `packaging/windows/build.ps1` reads the pin from the Rust source and passes it to makensis; `installer.nsi` refuses a direct build without the defines and ships the pin as `update-pin.txt`; `tools/check-update-pin.py` (29 checks, exit 0) enforces the same in CI (new step in the test job).
- NOT compiled in this runtime (no Rust toolchain here): `cargo test` / Windows build and `udm-cli update pin` runtime output are for the garen-pc Windows gate and the Darius review. Next: Darius gate on this unit, then U2 onward; O2 origin unchanged (config only, no default). Merge only on Cino's decision; never self-merge.
## 2026-11-10 - Zed transport S0 proof groundwork (not full Proof A)

Owner Cino authorized S0 only via Garen, base 1c04ec6, branch zed/transport-s0.
Added a test-only trusted TLS dual-stack H2 origin and IPv4 H3 alternate port,
fixed 262281-byte content/four uneven ranges, representation preflight, manifest
with source/binary/certificate hashes, network barriers and independently killed
fixture routes. Added explicit engine proof barriers at real payload write,
checkpoint sync and transaction boundaries, with 30-second release deadlines.
Segment opens record bounded memory-only request evidence at NetStack entry,
including peer-observed family, protocol, latency, failure/cancellation and ring
loss; there is no connection inference or I5 change. Existing routing, schema,
transport policy and production task allocation remain unchanged.

Fixture overlap/hash controls, 18 route-loss controls and 12 single-path engine
barrier checks passed locally. Full A1-A11/A13 remain explicitly NOT RUN because
their family scheduler/reclaim and logical H3 routing require unapproved S1/S2.
A12 is a historical option-b probe, not a pass case. The test inventory states
these dependencies; it does not implement the deferred scenario drivers. This
is incomplete against a demand for the entire Proof A harness in S0; READY is
withheld pending scope disposition. Final gates and artifact locations follow
in the private handoff. No WAN measurement, merge, push or release.

Final S0 groundwork verification at ec7a5a8: cargo fmt check, workspace all-target
clippy, full workspace tests (251 passed / 0 failed / 14 ignored), native Windows
workspace build and CLI checksum download all exit 0. Dedicated controls pass
3 tests with 13 explicit full-case NOT RUN entries. Full Proof A remains open;
see review-artifacts/zed-transport-s0-status-2026-11-10.md. No READY or push.
## 2026-11-10 - Zed: release completed download checkpoint writer

Pinned base 97a7996; branch zed/completed-file-lock-fix. Confirmed the retained checkpoint write handle follows finalize rename on Windows. Added an engine HTTP/checksum characterization first: unmodified code fails with Windows sharing violation 32; after fix it opens with write access while disallowing shared writes, then renames/deletes while engine and task remain alive. completed() now drops the handle after durable finalize/recovery completion and before completion events. Startup explicitly skips handle installation for Completed records even with a stale checkpoint; normal completion already clears that checkpoint. Paused/stopped retention unchanged, with paused constructor regression coverage.

Required format gate exposed pre-existing base formatting; isolated cargo fmt cleanup in 2cbb320 (33 files). A zero-coverage startup fixture was corrected; a disk-full verification interruption was resolved with package-scoped cargo clean and CARGO_INCREMENTAL=0. Final cargo fmt --check, workspace/all-target Clippy, workspace tests (248 passed, 0 failed, 1 ignored), native CLI build and CLI SHA-256 E2E all exit 0. Evidence and all interrupted runs: review-artifacts/zed-completed-file-lock-fix-2026-11-10.md, registered in cleanup manifest. READY via gateway to Garen; Darius independent gates next. No merge/push/release.

2026-11-10 — Zed transport S1 implementation on zed/transport-s1, base 08b2607; owner Cino authorization through Garen. Adds default-off direct Http12 family clients with actual-peer fail-closed checks, two family workers, checkpoint-only joined-worker reclaim and persisted allocation-epoch fences. Additive task transport summary preserves Unknown/Single/Mixed without changing the TransportKind enum or schema 2; mixed legacy scalar is None. Periodic S1 storage failures drain writers instead of being mistaken for route loss. I5 remains Unavailable; H3 S2 remains held. Detailed scope, Proof A attribution and validation are in review-artifacts/zed-transport-s1-evidence-2026-11-10.md. Final gates pending; no merge or push.

S1 integration regression checkpoint: the first full workspace run caught `chain_enospc_keeps_prior_coverage` (34 unexpected bytes after injected storage-full). The new outer drain was retrying a failed BufWriter flush. Corrected drain consumes/discards its volatile buffer and awaits only already-submitted underlying Tokio File operations. The unchanged characterization now passes; full workspace gates must be rerun on this correction. Manual/periodic S1 checkpoint failures share the same drain-and-fail publication path. No test assertion was weakened.

2026-11-10 — Zed S1 READY for independent review: production 7ce297f, strengthened negative proofs 2c62067, on zed/transport-s1 only. Final pinned fmt, workspace all-target Clippy, full workspace tests (272 passed, 0 failed, 8 explicitly attributed ignored) and native Windows workspace build all exit 0. Captured S1 proof: 14 parent tests pass, 177 scenario outcomes including 24 process-exit/recovery attempts. Actual rejecting-proxy test proves no origin bypass; native dual-family H1 CLI/checksum E2E exits 0. Artifacts refreshed under ignored udm-artifacts/transport-s1 with binaries, hashes, manifests and logs; exact evidence/NOT RUN attribution is in review-artifacts/zed-transport-s1-evidence-2026-11-10.md. S2/historical Proof A cases remain NOT RUN, I5 Unavailable, limiter absent by confirmed design. No GUI changes/visual gate, merge, push or installed-app replacement. Garen to route Darius independent review.

## 2026-11-10 — Zed transport S2 bounded mixed paths

Owner-approved S2 on zed/transport-s2, base 60775ec, claim 6118d65. Admit
H3 on IPv4 alongside a separately pinned Http12 IPv6 path under S1 ownership
and durable reclaim rules. Freeze the H3 pool/Alt-Svc entry per task route;
IPv6 dispatch precedes H3 selection. Keep logical URI/authority/redirect base
separate from authenticated QUIC dial port. Learn Alt-Svc on logical origin
and reject foreign-host alternatives. Certificate failure survives shared
handshake fanout and cannot turn into Http12 fallback. H3-only has no Http12
escape, including when H3 is disabled.

Add default-false provenance for pre-S2 records; conservatively discard legacy
coverage without guessing whether its final port was synthetic. Migration
uses unbound reset without spending the representation restart and retains
the requested range count. Existing finalization recovery remains authoritative.
Task summary stays the additive Unknown/Single/Mixed contract, schema 2;
Mixed scalar is None. Memory-only family snapshots retain protocol history,
actual endpoint and active range count through retirement. CLI shows Mixed;
GUI localizes it and displays per-family state/history while available.
I5 remains Unavailable; no limiter, extra family path, S3/S4/S5 or WAN work.

Candidate fixture: 8 parent tests pass, including three repetitions of mixed
R1/A1/A6/A7/A8, committed logical checkpoint fingerprint, all A13 URL/validator/
length budget branches under mixed and NoHttp3, and both-family negative
header controls. Initial failed harness/compile attempts are retained in local
ignored udm-artifacts/transport-s2. Final standard gates and native CLI/GUI
verification are pending and will be recorded in the S2 evidence artifact.

S2 gate correction before READY: the first workspace run fails the historical
h3_failure_then_h1 assertion because it used an untrusted certificate as its
fallback trigger. The confirmed S2 safety contract forbids that fallback.
The fixture now holds a silent UDP endpoint to inject a transport timeout;
its fallback and I5 assertions are unchanged. Targeted rerun passes. New S2
untrusted-certificate and shared-handshake-waiter tests assert TLS stays fatal.
Headless GUI render test exercises real row/detail bindings at 800/1040/1600
widths, EN/VI, both themes, plus retired/fallback history labels. Initial render
harness omitted apply-native-theme; corrected harness asserts palette contrast.
Full candidate gates are rerun after these source/test corrections.

S2 final review correction: an absent QUIC pool with a cached advertisement
must retain Auto Http12 eligibility. Freeze Http12 routes when no pool exists,
and classify generic-open pool absence through the existing transport fallback
branch; Http3Only still fails. Added selector regression. Visual inspection of
the render matrix shortened VI path-state labels so both family/state lines
remain visible at 800 px. No Slint/generated-source change was required.

S2 extra positive proof: after an accepted IPv4 H3 range reaches the
AfterBodyBeforeFlush barrier, close QUIC while holding the IPv6 sibling.
Resume the drained worker and require actual IPv4 Http12 fallback, unchanged
two-path cap, retained H3/H2 history on that one family, exact final bytes and
zero representation restarts. Targeted three-repetition driver passes.
Validation scheduling error retained in workspace-delivery.log: a newer cargo
test linked over the prior run's live Windows executable (LNK1104). Serialize
remaining gates. The prior workspace-ready run subsequently passed; final
candidate gates are repeated after the added proof and selector regression.

S2 migration compatibility refinement before final gates: exact equality of
both stored URL identities with the original request proves logical identity
without any guessed port mapping; preserve those legacy checkpoint bytes.
Any divergent legacy identity remains ambiguous (including an old scalar H2
that could have lost H3 history), so discard it without spending the restart.
Discard/commit empty coverage before rewriting final_url, and fence marker/
URL updates under record and segment locks. This prevents a periodic save
pairing a new URL with old coverage. The final transport_s2 proof driver now
passes 10 parents / 102 scenario outcomes, including six preserved-prefix
legacy runs. The unavailable-pool selector's first failure was its default
proxy-enabled fixture; corrected to the required direct-route settings.

S2 final author validation on source 22cdb45: fmt, workspace all-target Clippy,
workspace tests and native Windows build all exit 0. Full workspace 286 passed,
0 failed, 3 attributed ignored; final S2 capture 10 parents and 102 scenario
PASS records. Native dual-family CLI checksum exit 0, exact 262281 bytes and
SHA-256 fb3d5a35c00c26e01976ea5a7b9bcab564b72c90ff2a36eda06a05f391152be1.
All 12 Windows headless software-rendered EN/VI dark/light images inspected;
local binaries/evidence refreshed in udm-artifacts/transport-s2. Evidence:
review-artifacts/zed-transport-s2-evidence-2026-11-10.md. READY for Darius,
with precise remaining NOT RUN scope and independent review pending. No merge,
push, tag, release or installed application replacement.

2026-11-11 - Zed transport S3 local experiment: explicit hidden adapter builds two independent H2-only pools on a single immutable family path; two range slots, one per pool, one experimental transfer per engine. Production defaults and dual-family allocation unchanged. Existing joined-worker committed-checkpoint/epoch reclaim reused; storage failures on admitted experimental routes now preserve fail-closed semantics with retries enabled. Fixture records TLS H2 ALPN, accept IDs/addresses and acknowledged connection close; proof drivers cover structural overlap, representation rejection, reclaim/checkpoints, GOAWAY, lifecycle/storage/process exits and budgets. Final gates and evidence pending; no WAN measurement, merge or release.

2026-11-11 - Zed S3 READY: source 8cbfe83, proof 32d281d plus per-range recovery/manifest refinement dfefafb. Final pinned Rust 1.99.1 fmt/clippy/workspace tests/native Windows build all exit 0; workspace 312 PASS, 0 FAIL, 4 attributed ignores. Final S3 capture: 11 parent tests, 316 scenario PASS records, six two-session H2 ALPN/accept-ID proofs, 24 actual process-exit recoveries. Separate native H1 CLI exact checksum E2E exit 0. Headless renders reviewed; debug binaries and hashes refreshed under ignored udm-artifacts/transport-s3. Evidence: review-artifacts/zed-transport-s3-evidence-2026-11-11.md (cleanup registered). No WAN/benefit, merge, push or release; Darius gate pending via Garen, merge waits owner.

2026-11-11 - Zed: fix the two CI findings assigned in gateway task 20261111T113810-95c65c on zed/ci-fixes (base 68841a9; claim fe0b884). Fixture paired binds now retry IPv6 AddrInUse up to 32 times with fresh IPv4 ephemeral allocation, while unavailable IPv6 returns an explicit skip through callers (c03033d). HTTP/3 body_read_pending remains sticky after any body poll, including buffered Ready DATA; abort/drop use stream destruction instead of unsafe explicit stop_sending after polling (2dad7e8). Real h3 frame parsing over a buffered-then-Pending RecvStream double demonstrates the prior panic (exit 101) and fixed behavior (exit 0, 1 test); original real-QUIC panic-hook regression remains. Native Windows Rust 1.99.1: fmt/clippy/build/workspace tests exit 0; 313 passed, 0 failed, 4 attributed ignores. Dedicated S3 5/5 (720 scenarios), S2 3/3 (108 scenarios), H3 instrumentation 12/12, every invocation exit 0, zero skips and no remaining observed flake. CLI checksum exit 0 on 262281 bytes. Full evidence: review-artifacts/zed-ci-fixes-evidence-2026-11-11.md. No U2 branch edits, merge, release or public push; Linux CI/cross-build not run here.
Headless GUI regression exit 0: 12 screenshots generated; English dark and Vietnamese light minimum-width screenshots actually inspected, both family details visible. Debug binaries, hashes, logs and screenshots refreshed under ignored udm-artifacts/ci-fixes. Final formatting/diff checks clean.

2026-11-20 - Viktor stage 2A-R: vivid recolor of the local icon programme on garen/0.3.1-ui-completion. Owner amendment 2 replaces the monochrome tint. IconData gains parts; IconPalette holds the only hex inks; legacy glyphs still render when parts is empty. Local geometry is repartitioned, not redrawn. Gallery evidence and a dev-only capture window are in tree; dark/light captures stay with QA. upstream-files.sha256 unchanged. No engine change.

2026-11-20 - Viktor stage 3 on garen/0.3.1-ui-completion. U1 `8b25b33` presents the browser-handoff dialog at 560×460 (min 460×360, max 100000), scrolls the body, and keeps the three buttons outside the scroll view. Each new queue head is placed once on the foreground monitor (then cursor, then primary work area) and raised with winit `focus_window`; a refresh does not move or focus it again. U4 `84cb9a4` maps a left-button release and a left double-click to an idempotent Show (show, unminimize, focus) and leaves the menu on right click. No new user-visible strings. Interactive foreground was not exercised from this Session 0 shell. usagi stayed 334/0/4. No engine change.

2026-11-20 - Viktor stage 4 on garen/0.3.1-ui-completion. U2 `8f71824` opens a per-download detail window only from the handoff Download action. The window starts in Waiting for recovery on that (caller, tx), with the filename and URL already known, and binds the exact decimal task_ref from the existing handoff query. A reply for another transaction, a discarded or failed handoff, or a removed task never attaches a different id. Closing the window is a tombstone: it does not cancel the download and a later status change does not reopen it. Failed offers Retry and Completed offers Open Folder, both through the main-window handlers; active states stay informational. Default 600×360, each later window cascades 24 logical pixels down-right from the centered origin. Resume Support uses the stage-1 snapshot flags and does not recompute them. GUI 63/0/0 in both feature modes (was 50; 13 new association tests). The full usagi run was 333 passed, 1 failed, 4 ignored: transport_s3::s3_a3_a4_a5_a6_reject_invalid_representation timed out on a rendezvous while the machine was loaded. An isolated rerun of that test passed, so the hold stays 334/0/4. No engine files changed. Real multi-window desktop placement was not exercised from this Session 0 shell. No push.

2026-11-21 - Viktor stage 4-R on garen/0.3.1-ui-completion. U2.6 puts Pause, Resume, Cancel, Retry, and Open Folder inside the per-download detail window. The buttons call the same single-task handlers as the toolbar and the row, and enablement is the shared caps_for_state predicate, so a paused task can also open its folder. Failed shows Retry and does not use the Resume label. A pending association and a task that has left the list leave every task control disabled. Close and Escape still only close the window. Pause does not paint Paused until a later snapshot says so. An action that the predicate no longer allows, or an engine error such as a missing task, is shown in this window. GUI 67/0/0 in both feature modes (was 63; four new association tests). usagi `cargo test -p usagi --offline --locked --no-fail-fast` exit 0, hold 334/0/4, no engine files changed. Slint regenerated with packaging\regenerate-slint.ps1. No push.

2026-11-21 - Viktor stage 5 on garen/0.3.1-ui-completion. U7 stops the extension popup from keeping handed-off history. `udmHandoffLog` stays a shared array: existing `handed-off` entries are removed on background startup and when the popup opens, and new success rows are not written. Pending, error, kept-by-browser, and recovery-required rows are still recorded. The popup reads pending items from `udmHandoffPending` and reconciles them with the log by transaction id; it does not clear that journal. A success settle still writes the terminal pending record before `clearPending`. No host, wire, or app change. Extension tests: handoff 26, background-load 16, popup-log 3, all passed. GUI 67/0/0 in both feature modes. usagi 334/0/4. No push.

2026-11-21 - Viktor stage 6 on garen/0.3.1-ui-completion. The handoff dialog never appeared, and a start with live Prepared rows left the process before the event loop, because `tick` kept the dialog session borrowed across the match that opens the next row. Storing the new window borrowed that cell again and panicked. A running app lost that timer callback and kept the pipe, so a later prepare still reached the journal with no dialog. Startup unwound `main` with empty stdout and stderr. The shared fingerprint was not the cause: discovery is keyed by (caller, tx), and a row already expired in the journal is not presented. The borrow now ends before the match. If that first presentation cannot be queued yet, the head is put back so the next tick presents it once. A refresh still does not raise or move the dialog. Two GUI tests cover boot with prepared rows (shared fingerprint, deadline expiry, commit, discard) and a prepare that arrives while the app is up. GUI 69/0/0 in both feature modes (was 67). usagi 334/0/4, no engine files changed. A debug build started against the U8 journal with the two Prepared leases extended, entered the event loop, and logged one first-presentation focus of the queue head (song.mp3). The extension was not changed: after the death, host.log stopped, which is the service worker no longer connecting, not the stage-5 popup trim. No push.

2026-11-24 - Viktor UDM 0.3.3 EasyKey-shaped updater on garen/0.3.3-easykey-updater (base 580fcc8, claim 76b5644). Discovery reads versionName only from latestWinVersion, in parallel, with floor 0.3.2 (7fe4634). Apply fetches the portable zip and its .sha256 sidecar and stops after a complete pair (bb8665d). The payload must include udm.portable and exactly one Firefox archive for the target version (3aebb61). Install writes each executable under a fresh update-staging-<hex> name, keeps the handle open through WinTrust and a handle rename, rolls back without claiming a restore that failed, and sweeps stale Firefox zips: the target version after a successful swap, the running version on the next start (0d054a9). The release scripts publish that sidecar from the final zip on the versioned GitLab path and the GitHub mirror checks it; SHA256SUMS.txt stays, and version.json joins the bump list without a bump in this package (0abcc45). `cargo test -p usagi --offline --no-fail-fast` 353 passed, 0 failed, 4 ignored, including the signed e2e-b2 executables. `cargo test -p udm-gui --offline --no-fail-fast` 71/0/0, and the same with `--no-default-features` 71/0/0. No version bump, merge, tag, or release.

2026-12-01 - Sona CLAIM: UDM 0.3.4 file-gone cleanup + detail popup repaint. Sole writer on garen/0.3.4-file-gone in C:\projects\UDM-034W, clean base 4c545bf (private main). Governing spec C:\projects\udm-filegone\spec.md v3, design-gated by Zed in three rounds (round 3 CONFIRM, 0 conditions). Scope A (Completed only) + U6; Scope B excluded. Units: U1 classifier/ancestor algorithm + shared startup coordinator + pure-validation extraction; U2 process-wide probe service + revision fencing + live check; U3 record-only reaping + fail-closed handoff marker + schema 3 + logging; U6 per-detail-window repaint pulses + slint regeneration; U5 matrix to completion. No version bump, no .github/workflows edits, no merge, no push. This entry is the branch's first commit. Gateway claim posted. Next writer: Sona (implementation).

2026-12-01 - Sona DONE: garen/0.3.4-file-gone in C:\projects\UDM-034W, base 4c545bf. Commits b14fc40 claim, 0f35e0d U1 (artifact classifier + exact ancestor algorithm + process-wide four-worker probe service + shared startup coordinator + pure journal validation; schema 3 + marker table introduced with the deletion path), 4228662 U2 (live five-second Completed checks, distinct-round two-miss rule, per-cell artifact revision fence, supervisor-only application, auto-removal scheduling/reaping and zero-artifact-I/O ownership release), 22cb690 U3 (CLI list uses the coordinator; authoritative handoff lookup over markers with fail-closed Result propagation and no Add on lookup error; schema/marker/handoff tests), 356cd48 U6 (per-LiveWindow RestorePulse, three visible-tick repaint pulses, distinct root backgrounds, Slint regenerated). Suites at tip 356cd48, all exit 0: `cargo test -p usagi --offline --no-fail-fast` 388 passed, 0 failed, 4 ignored; `cargo test -p udm-gui --offline --no-fail-fast` 77/0/0; same with `--no-default-features` 77/0/0. Rustfmt clean on touched files; clippy has baseline warnings only (no new warnings in artifact/artifact_probe/cleanup). Known load-flake family did not fail. No version bump, no workflow edit, no merge, no push. Rig acceptance (U5 e2e + U6 restore) and independent review remain for Darius/Garen. Build note: the pre-existing workspace `target/` was read-only to build scripts, so builds used CARGO_TARGET_DIR under %TEMP%; this does not affect the tree.
2026-12-03 - Yumi DONE: UDM 0.4.0 IDM-parity phase 1 on garen/0.4.0-idm-parity in C:\projects\UDM-040W, base adbc26b; tip b5d5fe3. All 11 units committed (order U2,U1,U5,U3,U4,A2,A3,A1,A5,A4,A6): claim 49fb265, U2 e4edbcb (suppress downloads shelf while capture enabled), U1 e0f0d8a (link/page/image context menus), U5 b47f3a1 (attention log toolbar badge), U3 abf9dda (Add-starts-paused hint), U4 e242183 (remember folder per category; core Settings remember_dir_by_category additive JSON field + handoff CheckBox default OFF, merged single settings write), A2 7361525 (category editor, stable ids, frozen routes), A3 43b4989 (sort/column layout, the single schema 3->4 ui_preferences migration; GA1 exactly five authorized SCHEMA_VERSION pins flipped, GA8 stale-comment rider; no other existing test modified), A1 38146a4 (command map, menu bar, Ctrl-F, manual detail windows, one shared command guard), A5 487935a (quick-add intake, duplicate review, metadata preview = net.probe HEAD/first-bytes only, Later start_paused), A4 92352a6 (opt-in clipboard monitor + floating drop target; additive "intake" IntakePreferences key in ui_preferences.v1, schema stays 4, five pins + A3 literal untouched; zero network before Start; real Win32 class re-registration bug fixed via ERROR_CLASS_ALREADY_EXISTS tolerance), A6 b5d5fe3 (batch builder, whole-plan validation: 10000 cap, 100-preview, reverse/multiple-wildcard/invalid/overflow errors, no auth extraction, zero network before submit, literal Add never reinterprets *, partial failure exact accepted u64 ids, Retry only unresolved, Later start_paused). Final-tip suites all exit 0: usagi 406 passed/0 failed/4 ignored (pre-existing isolated actors campaign_actor, a12_probe_not_pass_case, s1_crash_actor, s3_crash_actor); udm-gui 195/0/0 default and 195/0/0 --no-default-features; udm-cli compiles clean 0 tests; extension node suites 74 passed across 6 files (background-load 16, badge 8, handoff 26, menus 11, popup-log 3, shelf 10) via Electron-as-Node. Characterization-first per unit; five A6 Slint changed-callback tests fixed with explicit invoke_edited() pumps; one A6 over-assertion (computed_hash on a checksum-less batch task) corrected to byte-equality integrity. NOT RUN/NOT VERIFIED: CS1/2 IDM context-menu order/status bar (A1); CS3/4 real IDM watcher + OS drag-drop reception (A4, Slint 1.18 forwards no DroppedFile); CS11 A5 live duplicate-dialog branch execution/distinct existing-file collision (narrowed, not claimed); CS13-15 real-browser runtime (extension tests are node:vm models); visual PNG review by this seat (cannot read images; programmatic pixel-diff + PNGs preserved for Darius); Linux->Windows cross-build script (native Windows seat, build proven by cargo test). Full report C:\projects\udm-idm\yumi-impl-report.txt. Gateway: claim 20261202T233847-9ead6a, A4 20261203T001211-4adcac, A6 20261203T002202-a65164 (all gw show verified). No version bump (Cargo still 0.3.4), no workflow edit, no merge, no push. Next writer: Darius (QA gate + real-Windows scenarios), then Garen.
2026-12-03 - Yumi A5FIX: UDM 0.4.0 revision round (brief 5) on garen/0.4.0-idm-parity in C:\projects\UDM-040W, base ef79375. Rig symptom: duplicate quick-add admission (Later, Start, clipboard draft) busy-looped forever and never presented the duplicate review. Root cause proven: Slint delivers `changed` callbacks deferred (change_tracker queues dirty nodes; notify runs in update_timers_and_animations after the Rust setter returns), so paint()'s suppress window (quick_add.rs:769-791) never covers the delivery; the programmatic repaint echo re-entered url_edited, cleared the review, repainted, self-sustaining churn. Compounding presentation defect: the review block sat inside the ScrollView below the fold while Later/Start dimmed. Fix: value-comparison echo guards in url_edited (quick_add.rs:304-317), on_filename_edited (197-213) and on_dir_edited (215-231) — a deferred write equal to the draft is our own echo and is ignored; real user edits still invalidate the stale review and still mark filename_touched/dest_explicit. Review block moved outside the ScrollView above the action row (quickadd.slint:338-341); slint_generated.rs regenerated via packaging/regenerate-slint.ps1. Regression first: duplicate_review_survives_the_live_event_loop (quick_add.rs:1207) drives all three live legs through slint::platform::update_timers_and_animations (the real event-loop pump) and FAILED on the pre-fix tip (review torn down); now green: review stays open across 40 pumps per leg, nothing admitted, name not touched. GA3/GA4 intact (Later still start_paused only; zero network before Start). Symptom 4 (exit + vanished Paused task): DB loss cannot come from the hang — Engine::add -> store.put_task commits Durability::Immediate (engine/mod.rs:1763, store/mod.rs:285-287, policy 9-16); empty udm-cli list most consistent with a different data dir (paths.rs UDM_DATA_DIR/UDM_PORTABLE); exit-without-Application-fault consistent with panic unwind whose PANIC breadcrumb (main.rs:80-82) was destroyed by the >8 MiB relaunch truncation (main.rs:229-234) the coordinator observed. Distinguishing evidence named in the report. Suites at final tip, all exit 0: usagi 406 passed/0 failed/4 ignored (222 lib + 184 integration, 24 targets); udm-gui 196/0/0 default and 196/0/0 --no-default-features (was 195; +1 regression); extension 74/74 across 6 node files. Render frames pixel-verified at rig size 560x540 (review visible without scrolling; warn text, rows/buttons, dimmed action row located by color/band analysis). NOT RUN: live OS-input rig legs (coordinator re-runs), Darius delta re-gate. Report C:\projects\udm-idm\yumi-a5fix-report.txt. Gateway: claim 20261203T025601-c9fa3c, milestone 20261203T032720-18ecdc, final 20261203T033504-14b169 (all gw show verified). No version bump, no workflow edit, no merge, no push.
2026-12-03 - Yumi CLAIM: UDM 0.5.0 queues + speed budgets (B1/B2/B3) on garen/0.5.0-queues-speed in C:\projects\UDM-050W, verified base fffc5e1 (post-0.4.0 main). Briefs: C:\projects\udm-050\yumi-brief-050.md + dispatch-brief.md; binding spec C:\projects\udm-idm\spec-idm.md Phase B + GA5 (Sona condition 7), design handoff b3-design-note.md (Zed, DEC5 approved). Baseline at fffc5e1 re-run sequential: usagi 406 passed/0 failed/4 ignored — first parallel run exited 101 with four binaries failing to LAUNCH (transport_s2, transport_s3, ui_preferences_migration, doctests; 0xc0000142 STATUS_DLL_INIT_FAILED, known load-flake family, zero assertion failures; 377/0/3 from launched binaries), isolated reruns all green (10/0, 11/0/1, 8/0, 0/0); udm-gui 196/0/0 default and 196/0/0 --no-default-features; extension 74/0 across 6 node files. Logs: C:\projects\udm-050\yumi-050-base-*.log/.txt. Order: B3 runtime-policy service skeleton + fake-clock first (first WORK checkpoint), B3 hook + disabled-path proof, GA5 measurement battery, B1 (schema 4->5 per A3 precedent, every SCHEMA_VERSION pin named; speed_policies persistence rides this bump), B2, full suites + final report. Recon at head: read seam engine/task.rs:1297-1365 (stall timeout wraps body.chunk :1308), Body::H12/H3 net/stack.rs:196-215, SharedState engine/mod.rs:606 built :1454, Error::Cancelled/StaleGeneration error.rs:93/98, SCHEMA_VERSION=4 store/mod.rs:44; tokio test-util to be added as dev-dependency feature only. Seat clock: B3 core + condition-7 review loop before 2026-12-11 (Token Plan ends 12-12 22:00 Saigon). Gateway claim 20261203T104612-765fca (gw show verified). No version bump, no workflow edit, no merge, no push.
2026-12-03 - Yumi B3-SKELETON: UDM 0.5.0 first WORK unit on garen/0.5.0-queues-speed in C:\projects\UDM-050W, base fffc5e1, skeleton commit 9ebf117. Additive engine/budget.rs PayloadBudgetService + per-task BudgetContext (DEC5): tagged Cap{Disabled,Capped(NonZeroU64)} / FileLimit{Inherit,Unlimited,Capped} (numeric 0 rejected, never overloaded as off), scopes App / Queue(stable id) / File(task id) where the file default and the override select ONE file bucket, capacity C=r (at most 1 s allowance), initial credit 0, checked fixed-point refill with fractional nanobyte carry on monotonic tokio::time::Instant, lazy refill so zero ready workers creates no timer or poll loop. request/commit/drop-refund permit lifecycle: one short accounting lock refills and checks ALL applicable scopes then reserves atomically or reserves none; commit charges each distinct scope exactly once; an uncommitted permit refunds at most its reserved credit to the same bucket epoch clamped to capacity and wakes waiters. Generation fencing (begin_run/StaleGeneration) preserves scope buckets so retries and resumed segments mint no burst; policy edits refill at the old rate to the edit instant then clamp to the new capacity, granting no free full bucket. Round-robin fairness over ready TASKS with quantum R=64 KiB (READ_QUANTUM), passed-over tasks keep head priority so 8 segments cannot buy 8x the share of a 1-segment task. Bounded waiter set MAX_WAITERS=4096 with per-waiter Notify enabled under the lock (no lost wakeup). SharedState.budget is the single owner per Engine (engine/mod.rs). Nothing calls request yet, so this commit is behavior-neutral and doubles as the pre-hook baseline for the disabled-path proof. 22 new fake-clock tests cover refill/cap/burst, fractional and tiny rates (1 byte/sec progresses), atomic multi-scope charging, duplicate-scope prevention, cancel/grant/refund races, generation fencing, cap and membership edits, no edit/restart burst minting, bounded waiters, fairness, zero-ready-workers/no spin, and tagged-zero rejection. Suite: cargo test -p usagi --offline --locked --no-fail-fast exit 0, 428 passed / 0 failed / 4 ignored across 24 targets (lib 244/0/1) plus doc-tests 0 — exactly the verified baseline 406/0/4 plus the 22 new tests, single sequential run, no flake, no isolated rerun needed. Log C:\projects\udm-050\yumi-050-b3-skeleton-usagi-full.log. tokio test-util added as a dev-dependency feature only (Cargo.lock unchanged). Owner decision raised, not blocking: pre-existing `cargo fmt --all --check` drift in ~20 base files at fffc5e1 was left untouched (additive-only); budget.rs itself is rustfmt-clean. Gateway WORK checkpoint 20261203T112449-d01625 (gw show verified, full body, state inbox; the client-side timeout was delivery lag, not loss — no re-post). No version bump, no workflow edit, no merge, no push.
2026-12-03 - Yumi B3-HOOK: UDM 0.5.0 unit 3 (DEC5-approved read-path hook + GA5 disabled-path proof) on garen/0.5.0-queues-speed in C:\projects\UDM-050W, base skeleton 9ebf117. Additive-only except the one approved seam: engine/task.rs run_segment (former :1297 read loop, now :1373-1415) gains ONE policy-presence branch at the loop top; context_for == None runs the ORIGINAL raw select (biased cancel arm, timeout(stall, body.chunk())) byte-for-byte unchanged, and nothing after the seam (validation, fence, proof gate, write_all, flush/checkpoint) was touched. Enabled branch only: BudgetedPayload holds at most ONE pending transport chunk (no read-ahead); the raw network wait stays INSIDE timeout(stall, body.chunk()) while the budget wait sits OUTSIDE it, so a limit-induced sleep is never mistaken for a stalled origin and never spends retry allowance; no credit is reserved across a network wait; commit is synchronous immediately before publication with no await between; grant <= min(remain, R=64 KiB) so the whole permit is always publishable and the remainder stays pending. Live enable/disable mid-segment: presence is re-checked every iteration while no adapter is held (enable is picked up mid-run); on disable the adapter drains its pending remainder unthrottled then drops back to the raw loop (already-split upstream boundaries are not reconstructed - documented, not hidden). Self-review caught a real defect before the checkpoint: revocation is a terminal like CANCEL, not like EOF - returning None on Error::Cancelled would have set network_eof and taken the EOF flush path while the raw cancel arm breaks without it, and retire_task can revoke without the token being cancelled; fixed with an explicit revoked flag so the seam breaks exactly like the raw cancel arm. run() registers begin_run(id, generation) once per run, reap_removals calls retire_task, Engine::budget() exposes the service; sequential fallback and resumed segments all route through run_segment so one seam covers every payload path, and task.rs:731 (one-byte family representation probe) is control traffic, correctly outside the budget. DISABLED-PATH PROOF (GA5 / b3-design-note.md): crates/core/tests/b3_disabled_path.rs is ONE file that compiles unchanged at the pre-hook baseline 9ebf117 and at the hook head, touches only public API present in both, and never enables a policy; pre-hook build is the detached worktree C:\projects\UDM-050pre at 9ebf117 with its own target dir. 9 scenarios run in BOTH builds: h2_full (4 segments, asserts Some(Http2)), h3_full (Http3Only + H3 pool + alt-svc, asserts Some(Http3) so a silent fallback cannot pass the H3 case), h3_fallback (Auto, H3 closed), h2_stall (both TCP routes held so the chosen family cannot dodge; asserts failed / received 0 / timeout error), h1_full (8 segments, asserts Some(Http11)), h1_segment_retry (real stall region, max_retries 5, asserts the origin was hit at least twice), h1_pause_point, h1_resume, h1_cancel. Compared per scenario: terminal state, error text, task attempts, segment retry record, segments done/total, received bytes, active requests, accept-ranges, ranges observed, transport + transport summary, computed and expected hash, final file length and SHA256, part-file length, durable state, durable segment records, durable checkpoint, and the normalized fixture request/range/status/stage/byte trace; only run identifiers and trace row interleaving are normalized, retries and byte outcomes verbatim. Fixture manifest excluded (embeds git HEAD and source/binary hashes, which differ by design). Checkpoint normalization stated explicitly for Shen: the stored progress checkpoint carries an OS-assigned file index and a blake3 snapshot whose inputs (durability.rs:59-76) include dest_dir (fresh tempdir) and url (ephemeral port) - both run identifiers; rather than drop the digest the artifact compares its INPUTS verbatim with only those identifiers normalized (id, url, final_url, dest_dir, filename, total_size, etag, last_modified, content_type, expected_hash, segments) plus version/platform/volume, which is strictly stronger than comparing the opaque digest. RESULT: head 1 passed / 0 failed (22.63 s), pre-hook 1 passed / 0 failed (22.63 s), diff exit 0 with ZERO lines - byte-identical JSON across all 9 scenarios; a second independent pair of runs (r2, 22.33 s / 22.31 s) is also zero-diff and head r1 == head r2 byte-for-byte, so the result is stable, not a lucky draw. Artifacts C:\projects\udm-050\review-artifacts\b3-disabled-head.json, b3-disabled-prehook.json, b3-disabled-diff.txt (empty), b3-disabled-head-r2.json, b3-disabled-prehook-r2.json, b3-disabled-diff-r2.txt; logs yumi-050-b3-proof-head.log, yumi-050-b3-proof-prehook.log, proof-head-r2.log, proof-prehook-r2.log. Four proof-harness defects found and fixed en route, all test nondeterminism rather than engine behavior: (1) pause/cancel legs raced the transfer (a local origin could finish before pause landed) -> deterministic hold gate where segment 0 delivers exactly 8192 bytes and every other segment delivers headers only, all held until released; (2) the artifact path was mandatory, which made the file fail in an ordinary suite run -> all scenarios now run as a normal test and only the write is skipped when UDM_B3_PROOF_OUT is unset; (3) received is a LIVE cumulative counter (task.rs:1468) including bytes a segment retry later abandons, reconciled to total_size by completed() (task.rs:2151) only AFTER the durable completion save publishes Completed, and active_requests likewise drains just after the terminal drop -> wait for the engine's own settled counters and compare them verbatim, not normalize the difference away; a run that never settles fails loudly; (4) a stop is durable in two steps (command handler saves the new state, then the draining worker saves the prefix its tail flush just committed) so sampling between them gave checkpoint present/done 8192 in one build and null/done 0 in the other -> build-neutral quiescence wait (durable record unchanged 400 ms) that asserts no particular value and cannot favour either build. A pre-stop checkpoint precondition was tried and REJECTED as unachievable: write_buffer_bytes clamps to a 16 KiB floor (config.rs:299) so an 8192-byte held prefix never flushes mid-hold and the durable prefix only exists after the stop drains. ENABLED-CONTRAST LEG (head-only, crates/core/tests/b3_hook_enabled.rs, 4 passed / 0 failed): identical disabled artifacts alone cannot distinguish "hook disabled" from "hook never wired", so this proves engagement - app_cap_throttles_the_real_read_path (H1, 128 KiB/s app cap, 512 KiB: completed, correct SHA256, committed_bytes(App)==524288, committed_bytes(File)==0, throttle_wait>500 ms, elapsed>=SIZE/r-1 s, attempts 0, segment_retry None), unlimited_override_still_obeys_the_app_cap (Unlimited file override under a 128 KiB/s app cap still throttled by the aggregate, file bucket uncharged), live_disable_drains_and_bypasses (16 KiB/s cap, disable mid-transfer, remaining bytes drain in under 3 s, already-committed delivery stays charged), default_file_cap_throttles_h2 (TLS fixture, ONE file bucket shared by all four segments, not four; App uncharged). SUITES: final-tree head cargo test -p usagi --offline --locked --no-fail-fast EXIT=0, 433 passed / 0 failed / 4 ignored across 25 integration targets + lib + doc-tests (= verified baseline 406/0/4 + 22 skeleton + 1 proof + 4 enabled-contrast); log yumi-050-b3-hook-usagi-final.log. Pre-hook baseline suite at 9ebf117 EXIT=0, 429/0/4 (log yumi-050-prehook-usagi.log). NAMED FAILURE, NOT CALLED GREEN: the FIRST head full-suite run (yumi-050-b3-hook-usagi.log) exited 101 at 432/1/4 on g2_category_routing::cancel_does_not_clear_a_locked_route (g2_category_routing.rs:360, left Downloading / right Canceled; that binary 9/1 in 6.50 s vs 0.65 s isolated). Not reproduced: head isolated rerun 10/10 green, 5x head cancel-only loops green, 16x head cancel-only loops green UNDER the live heavy transport_s2/s3 phase of the final suite (four of them stretched 0.61 s -> 2.23-3.19 s, quantifying the load sensitivity), pre-hook full suite EXIT=0 with g2 green, 8x pre-hook cancel-only loops green, 4-way x3 pre-hook full-binary loops green, 4-way x4 pre-hook loops under both proof runs green (44+ green reruns total), and the final-tree head full suite green with g2 10/0 in 0.71 s. Mechanism located and pre-existing: Command::Cancel (engine/mod.rs:2441-2462) publishes record.state=Canceled in the LIVE snapshot and only then calls state.persist, which blocks on the persistence mutex (mod.rs:802) behind a worker checkpoint fsync; the test's fixed 500 ms settle (g2_category_routing.rs:358) can be overtaken by a loaded fsync, so the durable record still reads the previous Downloading save. Nothing in that path is touched by the disabled hook (the test never enables a policy, so is_active() is false forever and context_for is never called; the only hot-path addition is one atomic load per chunk). Reported as a load-sensitive pre-existing test race for Garen/Darius, not as a hook regression and not silently dropped. fmt/clippy: engine/task.rs, engine/mod.rs, engine/budget.rs and both new test files rustfmt-clean under pinned 1.99.1; the pre-existing base-file fmt drift raised in the skeleton checkpoint is still untouched and still awaiting Garen owner decision (not blocking). No version bump, no workflow edit, no merge, no push. Next without stopping: GA5 measurement battery (real H1/H2/H3, 3 tasks x 8 segments, >=20 s after warmup within allowance + burst <=1 s + one read buffer per scope; tiny limits, cap up/down/off, Unlimited under aggregate, queue Stop, zero-ready-workers, stalled origin, final hashes). One constraint already identified and being handled additively: the shared transport fixture serves a fixed 262281-byte body, which yields at most 4 segments at the 64 KiB min_segment_bytes floor, so the 8-segment H2/H3 legs need a NEW large-payload origin built on the existing HarnessCa helpers; the shared fixture and its existing tests will not be modified.

2026-12-03 - Sona B3 unit 1: read_timeout fix + GA5 battery complete on garen/0.5.0-queues-speed. H1/H2 now have a second shared client built without reqwest's wall-clock read timeout; only applicable budget-active payload opens select it, while probes, metadata and continuously disabled transfers retain the guarded client. H3 is unchanged and remains governed by the engine per-chunk stall guard. Off-to-on mid-stream activation returns a dedicated internal BudgetClientReopen before the first credit wait; the existing segment supervisor reopens from the committed offset, and the read loop re-checks the actual response guard so a family route planned before activation cannot bypass that reopen. Permanent characterization covers stall=5 and stall=60 tiny-cap A/B plus unlimited-start/tiny-cap-enable with exactly one segment reopen, zero task attempts and final SHA-256. GA5 landed as a serial 10-test real-clock battery with arbitrary-size H1/H2/H3 origins and JSON evidence. Its independent live delivered counter remains rate-bounded but is not falsely treated as an atomic commit/publication snapshot; exact charged-vs-delivered equality is checked after settling. Final offline serial runs: battery 10/10 in 339.11 s (all nine protocol/scope windows); characterization 3/3; budget fake-clock 22/22; hook contrast 4/4; disabled-path pre/head artifacts zero-diff; core lib 342 passed/1 pre-existing ignore; transport_s2 10/10. Evidence C:\projects\udm-050\review-artifacts\sona-050-b3-*; full suite remains unit 4. No schema, version, workflow, merge or push change.

2026-12-04 - Viktor unit 2a: schema 5 managed-queue store on garen/0.5.0-queues-speed, base eb34de0, design C:\projects\udm-050\sona-design-2.md. One migrate() transaction creates queues.v1, queue_members.v1, run_ledger.v1 and speed_policies.v1 and then writes marker 5. It does not mint Main, enable queues, or write a default speed policy. store/managed.rs validates tagged caps, holds, ordinals and the intent high-water; zero, unknown fields, dangling ids and ordinal gaps fail closed. add_managed commits a paused task with its membership in one transaction. Both delete paths, including the reaper's handoff delete, drop membership, the file override and that task's intents without rewinding the high-water. The seven authorized schema pins and the five stale schema-marker lines now say 5. Store tests 33/33 and the three schema_version_is_five fences passed, serial, offline, locked. No engine wiring, CLI, version bump, merge or push. Next is unit 2b.

2026-12-04 - Viktor unit 2b: managed queues drive admission on garen/0.5.0-queues-speed, base a6d1ba7, design C:\projects\udm-050\sona-design-2.md section 6. The first queue create enables the feature and mints Main; existing ordinary tasks stay on the characterized oldest-insertion path until then. After that, every pump goes through the coordinator: unmanaged lane first, then queues in order, member ordinal inside a queue. Start journals a durable open and requeues only QueueStop holds; it does not spawn. Stop commits the closed gate and Pending Stop intents before any pause, pauses only coordinator-owned active members, spares a user resume, withdraws pending starts, and wakes budget sleepers without a refill. A draining run can no longer publish Probing/Downloading/Verifying after pause or cancel has set a stop reason, which was undoing that pause for the whole blocked read. CLI queue list/create/add/start/stop/reorder is offline (Store only). Help says udm-cli watch performs transfers and that these commands do not control a running UDM window. Zero cap is rejected before the database is created. Serial offline locked: b1_queue_live 7/7, CLI queue 4/4, b1_admission_characterization 8/8, engine queue/admission/runledger/budget 74/74, managed unit 2/2, b3_disabled_path 1/1, b3_hook_enabled 4/4, b3_measurement_battery 10/10 in 339.23 s. One queue-stop run failed before the stop-reason guard (owned member stayed active for 30 s); the suite is green after the guard. No version bump, no merge, no push. Next is the B2 host Zone design note.

2026-12-04 - Viktor unit 3a: Windows zone source on garen/0.5.0-queues-speed, base 068e009, design C:\projects\udm-050\viktor-design-3.md as Garen approved it. WindowsZoneRule in engine/schedule.rs is plain data (key name, three Win32 biases, two transition dates, DynamicDaylightTimeDisabled). month 0 or daylight disabled is a fixed standard offset. Otherwise the offset increase is the gap and the offset decrease is the repeated hour, for a northern pair and a southern pair. udm-host is now also a library. installed_zone calls GetDynamicTimeZoneInformation; TIME_ZONE_ID_INVALID and bad UTF-16 are errors. Non-Windows returns FixedZone offset 0 and does not resolve DST. The bridge binary does not call the reader. windows-sys 0.52 gained Win32_Foundation and Win32_System_Time only. Cargo.lock SHA-256 stayed 716A9DACB734DB6218A7B30EDAD8187B4E7DC50A3E6DFB7BB983577D6EF737D5. Serial offline locked: engine::schedule 27/27, udm-host lib 4/4 including the live offset check. No schema bump, no version bump, no merge. Next is unit 3b schedule arming.

2026-12-04 - Viktor unit 3b: B2 schedule arming on garen/0.5.0-queues-speed. engine/arming.rs drives start and stop from Scheduler::reconcile. A repeat tick in the same local minute is idle. Accept records the ledger; a later minute recomputes from that ledger, not from a stored due instant. Sleep or restart reloads ScheduleSnapshot (policy, ledger, zone stamp) and skips a window that already closed. A due queue retry is the other case: arm_queue_retry classifies with FailureClass::of (engine/retry.rs; there is no failure.rs) and only Transport arms a timer. Auth, checksum, storage, cancel and permanent failures return a named refusal and do not spend the budget. A user-stop veto is in the persisted retry ledger. next_local_minute_boundary is the wake, at most 60 seconds ahead, and a spring gap lands on the resume instant. No OS wake, no schedule table, SCHEMA_VERSION stays 5. Serial offline locked: engine::arming 14/14, engine::schedule 27/27, udm-host lib 5/5. The real Windows minute-boundary test waited 32.06s and passed on the first run. Cargo.lock unchanged. No version bump, no merge.
2026-12-03 - Viktor field fixes: UDM 0.4.0 rebuttal items 1-10 on viktor/field-fixes-050 in C:\projects\UDM-VIKW, base b80aa24 (Yumi's garen/0.5.0-queues-speed tip). C:\projects\UDM-050W was not touched. Verdict C:\projects\udm-050\garen-rebuttal-field.md. Item 10 went to the gateway before the code (20261203T165636-72f8ed): the live rabbit PNGs are clean, and Zed's glass rim stroke is what fringes, so the set was not adopted. The generator clip lives outside the repo; the product guard is crates/gui/tests/icon_matte.rs. Registration recreates a broken host manifest when the extension id is known and never clears the broken flag on a failed spawn. The host register/unregister runs off the UI thread, and the settings refresh does not write the busy browser's switch. Row actions are three slots; the name column uses the scroll viewport width. The VI 1040px software frame shows the full Added timestamp and the remove mark inside the window, so Added stays max(104px, probe+20px) with no extra slack. The logo returns home without clearing the category. The extension Clear button empties the attention log and does not slice a newest-first recovery log. The detail window colors status, keeps a failed percent on the accent, and uses a 10px bar while the widget default stays 4px. Category rows are cards and GENERAL sits above LIBRARY. A range-capable probe with a known total and no ETag plans segments; a Content-Range total that disagrees fails that segment and replans one stream, and the probe line prints the planner's count. Quick-add passes a filename only when the field was touched, and the engine replaces an empty or URL-basename name with the disposition hint. Slint regenerated with packaging/regenerate-slint.ps1 and slint_generated.rs is in the commit. Suites, all exit 0, no flake in these runs: cargo test -p usagi --offline --locked --no-fail-fast 545 passed / 0 failed / 4 ignored (lib 346/0/1); cargo test -p udm-gui --offline --locked --no-fail-fast 199/0/0 plus icon_matte 1/0; the same with --no-default-features 199/0/0 plus icon_matte 1/0; extension node suites 76/76 (popup-log 5, shelf 10, menus 11, handoff 26, badge 8, background-load 16). Schema stays 4. No version bump, no workflow edit, no merge, no push. run_segment and http12.rs were not edited.

2026-12-04 - Viktor item 3 revision on viktor/field-fixes-050 after Darius FAIL (9 PASS, 1 FAIL) on 5868569. The VI 1040px table overflowed because size/status/actions were wider than the English naturals and the name column was already on its 140px floor, so THAO TÁC and the remove mark sat past the scroll viewport. The earlier x=1023 reading was the header bar, not the mark. Status now gives that surplus back, down to the header label, and only in Vietnamese; English size/status/speed/actions widths stay 75/149/75/165 and the actions column still ends on the bar. Added keeps a full YYYY-MM-DD HH:MM, probed with wide digits so a later clock does not ellipsize it. Software frames at C:\projects\udm-050\viktor-shots\item3-1040\ show the × and the actions header inside the 1040px window in both languages. The a3 render test asserts that. Suites exit 0: udm-gui 199/0/0 plus icon_matte 1/0, both feature modes; usagi 545/0/4. No merge.

2026-12-04 - Viktor: first `queue create Main` on a fresh store is the atomic enable. The first create minted Main and then created the requested name, so Main collided, the error returned before persist, and managed queues stayed off. A first request for Main now keeps that minted queue, applies the requested cap, and succeeds. A later Main still reports that the name exists. Creating Work first still yields Main plus Work. Serial offline locked: `engine::managed::tests` 3/3, `udm-cli --test queue` 5/5. No version bump, no merge.

2026-12-03 - Zed tray popover 2027 on zed/tray-popover-2027 (assigned clean base b80aa24). Rebuilt popup.slint in obsidian Bento styling with shared vector icons, live aggregate speed, row speed/ETA, progress pills, pause/resume/folder, update notice and Open UDM/Quit. Preserve EN/VI string projection and 150 ms refresh; update model rows in place to retain animation/hover state. Both tray button releases now open from captured click/icon geometry instead of raising the main window/native mouse menu. Work-area selection follows the captured physical point; logical sizes/gap scale, negative desktop coordinates remain physical, all taskbar edges clamp, small work areas cap size and scroll. Native winit focus loss defers a Weak-only close via invoke_from_event_loop and ignores stale losses after reactivation. Regeneration PASS, native Windows MSVC build PASS (PE32+), checked-in generated-source check PASS, GUI 203/0, final core 539/0/4. First core full run had one unchanged B1 lane-completion timeout (538/1/4), isolated target 8/0 then complete rerun green; no engine or existing tests edited. Four final headless PNGs rendered and visually reviewed; native rig starts and initializes tray. Physical tray-click / click-outside / live-speed and actual second-DPI proof remain OPEN: Windows helper activation failed twice and taskbar is not exposed. Local evidence in udm-artifacts/tray-popover-2027, final binary e0f52ca2173ccaabb6dccf8cb834a0b492d1a2e2091f7c11820caa9f69751739. Handoff review-artifacts/zed-tray-popover-2027-2026-12-03.md. No merge, version bump, tag or release.

2026-12-04 - Zed icon-only tray revision on zed/tray-popover-2027, clean base 3c3b572. Replace the popup's shared glyph calls with local 20-unit vector paths, 1.8px round strokes, equal centered pause bars, optically centered play, centered folder/X, and a matching header gear wired to the existing Open UDM callback. Preserve original button sizing and all existing row/footer layout; visual review caught and removed an intermediate button-width expansion. Regenerated Slint. GUI 203 passed / 0 failed; native Windows x64 MSVC build and no-default-features generated-source check PASS. Four final EN/VI PNGs at 392x598 and 392x360 rendered and actually viewed in C:/projects/udm-tray/renders-v2; copied with unsigned debug binary and logs into ignored udm-artifacts/tray-popover-icons-v2. No Xvfb on this Windows seat; MinimalSoftwareWindow rendering and native MSVC build substitute for Linux headless/cross-build steps. Additional core regression run hit unchanged B1 start_paused_tasks_never_auto_admit timeout at line 219; first isolated B1 rerun passed that test but hit the already-recorded explicit-resume lane-completion timeout (7/1). No engine or test source changed; do not describe the core sweep as clean. No merge, version bump, tag or release. Gateway checkpoint follows commit.
Final icon revision verification: complete core sweep 538/1/4; after the sweep ended, isolated B1 target passed 8/0 in 5.38s (icons-v2-core-b1-final.log). Earlier failed runs retained. Initial gateway checkpoint received as 20261203T171559-355918; final tip repost follows journal amendment.

2026-12-04 - Zed standard-icon tray swap on zed/tray-popover-2027, clean assigned base 049e9f8. Removed popup-local TrayGlyph paths; use shared @cino-ui Icon with Icons.pause/play/folder/udm-sliders/close. The shared set has no gear entry; udm-sliders is the exact Settings icon used by the main UI. Preserve 20px glyph dimensions, centering expressions, 16px slot, button sizes, padding and all remaining layout. Standard Icon owns stroke and palette so later shared glass assets flow through. Slint regeneration PASS; GUI 203/0; Windows MSVC build PASS (PE32+ x64 checked); no-default-features generated-source check PASS. Four EN/VI 392x598 and 392x360 renders visually reviewed in C:/projects/udm-tray/renders-v3. Local ignored artifacts refreshed in udm-artifacts/tray-popover-icons-v3 with unsigned debug binary SHA256 05bb2527a62321a27c225893ebb0dfacb4a2a096690c727c882240f0f86204db. Windows MinimalSoftwareWindow and native MSVC build used; no Xvfb/Linux cross-build claimed. No engine or tests edited, no merge/version bump/release. Core regression outcome recorded below after completion.
Core follow-up: full sweep 537 passed / 2 failed / 4 ignored (B1 raising_the_cap_admits_queued_tasks_without_a_resume and a_freed_slot_goes_to_the_oldest_queued_task_not_the_oldest_resume timed out at the existing line 219). After the sweep completed, isolated entire B1 target passed 8/0 in 0.99s, exit 0. Every target has passing coverage; the full sweep is not claimed clean. Failed logs preserved. Gateway final tip report follows commit.

## 2026-12-04 - Yumi CI-red P0 continuation: flake family deflaked, proof green (garen/ci-red-p0)

Continuation of the runner-timeout-killed session (35 uncommitted files).
Reviewed the dirty tree file by file: kept the sound harness fixes, removed
the b1 TEMP DIAGNOSTIC scaffolding, verified the other 25 files are
rustfmt-only. Landed as four commits: c517888 (harness family, per-test
mechanisms in the message), d4562be (rustfmt sweep), 0637cf9 (--locked in
the three owned packaging scripts), aeee6c5 (b1_queue_live, same
mechanisms). New diagnoses this session: b1 lowering-cap failures are
transient connect resets before request delivery (gate gets=0, state
Failed, never preemption) -> segment retry headroom max_retries 2;
b1_queue_live "second queue was starved" is a Probing-in-active race
against a fixed 700ms settle -> wait on the lane counters. No engine
changes. Hygiene: fmt clean; clippy 0 errors / 106 pre-existing warnings
(zero new, touched files byte-identical to rustfmt(HEAD)); cargo-deny not
installed offline, deny.toml unchanged; .github/workflows untouched
(proposed --locked diff in C:/projects/udm-050/yumi-cired-report.md).
Proof: three consecutive full-workspace runs green, each 836 passed /
0 failed / 4 ignored (718s / 622s / 616s), plus the flake family under
parallel stress: 3 rounds x 7 concurrent binaries, 21/21 exit 0. Logs in
target/yumi-proof/ (untracked). No merge, no version bump.

2026-12-05 - Yumi CAPS: UDM caps branding for Windows folded into 0.5.0, on garen/0.5.0-queues-speed in C:\projects\UDM-050W, base 1375e1f, spec C:\projects\udm-050\yumi-caps-spec.md (owner decision Cino 2026-12-05 01:16). Nine source commits: f094920 updater dual-accept (caps primary + lowercase 0.4.0 bridge per item, mixed accepted, duplicate-case Mismatch; asset name UDM-<version>-portable.zip; firefox sweep keep case-insensitive; 5 new gate/sweep tests), dc76d9c startup caps rename (usagi::caps pure plan + intermediate-name flip of the running exe and siblings, non-fatal retry, Run-entry repoint, host path constant UDM-host.exe; 6 tests), 4d7e490 caps bin names UDM/UDM-cli/UDM-host + rc CompanyName/InternalName/OriginalFilename, 921670f NSIS caps (UDM-<version>-setup.exe, Programs\UDM, caps shortcuts/uninstall display name; case-insensitive registry/shortcut reuse on upgrade noted), 3a83e54 build.ps1/package-review.ps1 caps dist/signing/asset names with the LOWERCASE zip-entry bridge (Assert-ZipLayout case-sensitive bridge contract; cargo invocations offline+locked), 7dec611 paths.rs %LOCALAPPDATA%\UDM with safe intermediate-name case-flip of our lowercase store (never lose data; interrupted-flip recovery; foreign dirs untouched) + dual portable marker (7 new tests), a5fe755 user-facing strings caps (CLI help/errors, host usage, GUI browser guides EN+VI, Slint regenerated), 9522e56 database-locked error brand, f4c8552 docs caps (README EN/VI, BUILD/OPERATIONS/PRIVACY; bridge documented; past artifact names and Linux/macOS unchanged). Bridge verified live: release build.ps1 exit 0 produced UDM.exe/UDM-cli.exe/UDM-host.exe + UDM-0.4.0-setup.exe + UDM-0.4.0-portable.zip whose 33 raw central-directory entries are lowercase (exactly one udm.portable, exact firefox member); FileVersionInfo caps (CompanyName UDM contributors, InternalName UDM, OriginalFilename UDM.exe, ProductName UDM); the extracted bridge zip ran once headless-safe (--minimized, update checks off, scratch portable data) and renamed all three exes to caps, second run a no-op; the repaired host manifest names UDM-host.exe; HKCU browser keys saved and restored exactly. Data-dir flip proven with a scratch LOCALAPPDATA override: a seeded lowercase udm store flipped to UDM before open, no-op rerun, real %LOCALAPPDATA% untouched. Full workspace coverage offline locked no-fail-fast at f4c8552 (sequential per-target; a single --workspace invocation exceeds the 10-minute tool ceiling): usagi 618/0/4 (lib 399/0/1 + 29 integration targets 219/0/3), udm-gui 207/0/0, udm-cli 6/0/0, udm-host 23/0/0 = 854 passed / 0 failed / 4 ignored. Flake ledger, both pre-existing and outside this diff: b1_admission_characterization failed once (line-219 timeout) then green 8/0 on rerun, and the same timeout family reproduced at base 1375e1f in a scratch worktree (2 of 3 runs red); udm-cli queue failed once 4/2 via a scratch()-dir nanosecond collision between parallel tests (helper unchanged by this package), then 3 parallel + 1 serial greens. Logs under target\proof-suite-*, final-suite-*, proof-b1-*, queue-flake-* (gitignored). OPEN for the release chain: tools/release-github.ps1/release-gitlab.ps1/test-release-sidecar.ps1 and .gitlab-ci.yml globs still reference lowercase asset names, and the shipped 0.4.0 updater fetches lowercase udm-<v>-portable.zip — publishing needs caps assets plus a lowercase alias (or an owner ruling) for the 0.4.0 in-app upgrade path; packaging/cross/build-windows.sh (Linux) untouched per scope. Artifacts unsigned (the release chain signs). No version bump, no CHANGELOG edit, no workflow edit, no merge. Report C:\projects\udm-050\yumi-caps-report.md. Gateway: claim 20261204T181908-f47c48; unit posts 20261204T183012-9b0ed2, 20261204T183659-e3501c, 20261204T184305-f80cf5, 20261204T184354-2996a2, 20261204T184701-ac31a4, 20261204T185125-d6ce80, 20261204T190231-efcae0, 20261204T190959-2f14ef; proofs 20261204T200437-ca4d40; DONE post follows this commit. Next writer: Garen/Darius review, then the release chain.


2026-12-05 - Garen FOLD: garen/ci-red-p0 (b3df52f, Darius re-gate round 3 PASS gw 20261204T203546-2605ea) merged into garen/0.5.0-queues-speed (aafdfd7, caps + revision 1 DONE gw 20261204T213831-a913ea) for the 0.5.0 release chain. Conflicts resolved keeping both intents: paths.rs tests keep ci-red ENV_LOCK/restore_env serialisation plus caps current_name() and caps marker tests (marker tests now also lock and restore env); build.ps1 keeps --offline --locked (superset of the ci-red --locked pin, caps names/bridge untouched); dev-log/note journals keep both entries in date order. Full workspace suite at the folded tip follows in the release chain.

## 2026-12-05 - Zed UI 2027 unit 1/8

adopt Obsidian tokens and fixed-advance numeric route. Regeneration and GUI suite PASS; Windows software PNGs reviewed. Fixed-advance font substitute: system Consolas, not redistributed. Original light branches, two cino inputs and five saved accent fills retained. Evidence and limits: [zed-ui2027-implementation-2026-12-05.md](review-artifacts/zed-ui2027-implementation-2026-12-05.md). No merge/release.

## 2026-12-05 - Zed UI 2027 unit 2/8

restyle sidebar pills and pinned storage card. Regeneration and GUI suite PASS; Windows software PNGs reviewed. Layered-fill glass and inset-edge substitutes; no backdrop blur or desktop sampling. Storage remains used-space data with warning above 90 percent. Evidence and limits: [zed-ui2027-implementation-2026-12-05.md](review-artifacts/zed-ui2027-implementation-2026-12-05.md). No merge/release.

## 2026-12-05 - Zed UI 2027 unit 2/8

align sidebar counts and clip the storage wash. Regeneration and GUI suite PASS; Windows software PNGs reviewed. Layered-fill glass and inset-edge substitutes; no backdrop blur or desktop sampling. Storage remains used-space data with warning above 90 percent. Corrective unit 2 follow-up after screenshot review: explicit badge geometry and rounded storage clipping. The initial column-restore failure was 78 live disk-readout pixels; the fixture now freezes that unrelated value and retains full-frame equality. Evidence and limits: [zed-ui2027-implementation-2026-12-05.md](review-artifacts/zed-ui2027-implementation-2026-12-05.md). No merge/release.

## 2026-12-05 - Zed UI 2027 unit 3/8

group commands in a floating card and refine menus. Regeneration and GUI suite PASS; Windows software PNGs reviewed. Layered-fill glass and inset-edge substitutes; border-only depth on the command card. Existing menu popup isolation, measured wrapping and command guards retained. Evidence and limits: [zed-ui2027-implementation-2026-12-05.md](review-artifacts/zed-ui2027-implementation-2026-12-05.md). No merge/release.

## 2026-12-05 - Zed UI 2027 unit 4/8

add luminous row primitives and numeric table sizing. Regeneration and GUI suite PASS; Windows software PNGs reviewed. Clipped gradient progress and inset row surfaces; row pitch replaces list spacing. Numeric font and auto-fit probes share fixed advances. Existing scrollbar-visible width and horizontal clamp retained. Windows software cap substitute: solid semicircular ends around an inset gradient center because gradient Rectangle radii render square. Capture helpers settle the real 120/180ms transitions before byte-exact comparisons. Card washes use a 6px inset to stay inside rounded frames. Evidence and limits: [zed-ui2027-implementation-2026-12-05.md](review-artifacts/zed-ui2027-implementation-2026-12-05.md). No merge/release.

## 2026-12-05 - Zed UI 2027 unit 5/8

refine the status strip with a static activity dot. Regeneration and GUI suite PASS; Windows software PNGs reviewed. Static activity-dot fallback because no existing reduced-motion host signal is available. No timer, invented sparkline or synthetic speed samples. Evidence and limits: [zed-ui2027-implementation-2026-12-05.md](review-artifacts/zed-ui2027-implementation-2026-12-05.md). No merge/release.

## 2026-12-05 - Zed UI 2027 unit 6/8

restyle embedded and separate download detail cards. Regeneration and GUI suite PASS; Windows software PNGs reviewed. Inset cards with scrollable metadata and fixed separate-window footer. Fixed-advance font substitute on numeric values; normal label font and semantic value colors retained. Below 600px, separate-detail statistics use one column inside the existing scroll body so numeric values remain readable; 600px default and 720px retain two columns. Five footer controls remain fixed at every tested size. Evidence and limits: [zed-ui2027-implementation-2026-12-05.md](review-artifacts/zed-ui2027-implementation-2026-12-05.md). No merge/release.

## 2026-12-05 - Zed UI 2027 unit 7/8

adopt vivid standard glyph assets across the UI. Regeneration and GUI suite PASS; Windows software PNGs reviewed. Reproducible standard glyph assets, real browser marks and existing Icon.enabled fade. See asset provenance and license files. Evidence and limits: [zed-ui2027-implementation-2026-12-05.md](review-artifacts/zed-ui2027-implementation-2026-12-05.md). No merge/release.
## 2026-12-05 - Zed detail/tray takeover, source complete; native tray gate open

Worktree C:\projects\UDM-DETAILW, branch zed/detail-tray-actions, base 3e863d6. Sona's transfer patch SHA256 8c61e338582c7095b8ad3e33c395076c746737c1cceee851c90e752f7148d189 verified and reviewed line by line; Sona's worktree was not modified. Unit 1 already existed at afc5a51. Follow-up unit commits: b632bd8 (existing-file enablement, ShellExecute error surface, both detail paths), 09e8ab8 (one persisted completion option, exclude restored/pre-opt-in/repeated completions), 9e34f7b (native left double-click/release pairing across poll ticks). The transferred fixed 500ms generic suppression and boolean-only tests were replaced; original anchor/release tests retained. Full per-hunk disposition: C:/projects/udm-050/zed-detail/m1-disposition.txt, gateway receipt 20261205T131002-253c41. No Slint edit; inherited can-open-file, can-open-udm, open-file, open-udm API retained; client 600x292, two action rows.

Validation at source tip 9e34f7b63974a95f9c127b1ed8f68ef70688b3c4: cargo test --workspace --offline --no-fail-fast exit 0, 862 passed / 0 failed / 4 ignored across 40 targets. GUI separate 213/0 plus icon_matte 1/0. Extension node suites 80/0. Red regression first failed at vanished-file enablement and passed after fixing it. Native Windows debug build refreshed by cargo test; isolated candidate SHA256 05f092fa58fb461d301123120a9743b6cd5783b6b5dbdba12cea753b889e2d61 matches built executable. EN/light and VI/dark headless frames inspected (existing A1 render fixture, not native tray proof).

Native checks completed in isolated portable C:/projects/udm-050/zed-detail/rig/app, own data/download directories, no sibling host executable so registered browser paths were not repointed. ON: actual 47-byte local HTTP download auto-on.txt completed and opened in Notepad; exact contents and filename screenshot m3-on-file-opened.jpg. OFF: actual 48-byte auto-off.txt completed with no corresponding Notepad process/window; screenshots m3-option-off-saved.jpg, m3-off-completed-no-open.jpg, m3-two-downloads-completed.jpg. Both hashes match their served files. Open UDM raised main while retaining the same detail window; unit1-detail-actions-en.jpg shows the action rows.

OPEN, not PASS: the native single/double tray click leg. Computer-use list_windows/list_apps exposes no taskbar/overflow target and rejects clicks through UDM or File Explorer as a different window. No UIA used. Always-on-top IDM duplicate dialog/overflow was left untouched. Garen coordinate rig task 20261205T132538-9ebb91 waits in inbox; source/suites complete but M3/M4 and Darius gate are not claimed complete. Merge remains Cino/Garen. Task evidence/logs/counts are in C:/projects/udm-050/zed-detail; ignored artifact mirror udm-artifacts/detail-takeover. Gateway claim 20261205T125428-3694dc, claim-id saved in the task directory.

## 2026-12-05 - Zed detail/tray native evidence complete

The native tray blocker recorded above is resolved by Garen's coordinated Session-2 rig evidence, inspected by Zed: garen-tray2-3-single.png shows single click -> popover without raising the existing main; native log at 13:35:05.731101Z records ClickPopup only. garen-tray2-5-double.png shows double-click -> main raised with no UDM popover; log at 13:35:11.446259Z / .477124Z records ClickPopup then Show. The remaining visible shell overflow is not UDM's popover. Garen's procedure/logs and both screenshots are in C:/projects/udm-050/zed-detail; M3 checkpoint m3-checkpoint.txt records the complete native tray and ON/OFF evidence. No UIA was used.

The extra hidden-main follow-up requested afterward was not executed and is not claimed; the specified native single-click/no-Show and double-click/Show sequence is already captured above. Candidate main is now hidden, detail closed, and the isolated rig is left available for Darius. Source remains exactly 9e34f7b (this close-out changes only journals). Full workspace 862/0/4, GUI 213+1/0, node extension 80/0. No merge/version/workflow change. Darius gates after the M4 completion post; merge remains Cino/Garen. Gateway completion follows this journal push.

Controlled follow-up completed after the preceding journal: Garen single-clicked the rabbit while main was deliberately hidden and detail closed. Zed observed only the native UDM popover window (id4457506), no main window, and saved m3-single-popover-main-hidden.jpg plus m3-single-window-inventory.json. This closes the additional hidden-main concern. The earlier double-click image/action log already proves main shown with popover closed; no repeat is needed for unchanged code. All M3 requirements are verified. The candidate currently has its popover open and main hidden for the next gate. Completion report and gw done follow the final journal push; Darius review is still independent and no merge is made.
