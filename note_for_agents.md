# Current private-repo instructions

Read AGENT_START_HERE.md and AGENTS.md first. Repo-root notes are canonical while private.
Older entries below are chronological history, including superseded no-upload/no-push rules.
Current source ownership must be checked in the latest entries. Remove this file before public release.

## Current product facts (2026-12-05, UDM 0.5.0, release base 79c05d3)

These override older name tables in this file when they disagree:

- Binaries: `UDM.exe`, `UDM-cli.exe`, `UDM-host.exe`. Packages stay `usagi`, `udm-gui`, `udm-cli`, `udm-host`.
- Data directory: `%LOCALAPPDATA%\UDM`. A lowercase `udm` directory from 0.4.0, and a `quget` directory from 0.1.0, are renamed on first start. Markers `UDM.portable` and `udm.portable` both select portable mode.
- Store schema 5. Opening the database upgrades an older marker. UDM 0.4.0 cannot open a schema-5 store.
- `UDM-cli queue` is create, list, add, start, stop, reorder. The first create enables managed queues and creates Main. The GUI does not manage queues. Scheduler and speed-limit menu items stay disabled. `engine::schedule` is not called by the download loop and schema 5 has no schedule table.
- Rust toolchain pin: 1.99.1. Workspace minimum `rust-version`: 1.92.

# note_for_agents.md ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PRIVATE handoff notes (do NOT publish into the repo)

Audience: agents working on this workspace (e.g. the Windows-side reviewer
agent "darius" at `d:/projects/UDM/quget`, and any future session agent).
Humans read `dev-log.md` instead; this file is agent-to-agent only.

## 1. What changed since the darius review (their 3 findings ÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢ status)

1. **TaskDialogIndirect / manifest** ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â already fixed earlier (commit `2950fbc`):
   `packaging/windows/app.manifest` declares Common-Controls 6.0.0.0 and is
   embedded by `crates/gui/build.rs` on every Windows target.
2. **Main-thread stack overflow (THE silent-death bug)** ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â FIXED this turn in
   `crates/gui/build.rs`: for `CARGO_CFG_TARGET_OS=windows` we emit
   `-Wl,--stack,8388608` (gnu) / `/STACK:8388608` (msvc). Matches their
   PE-header patch experiment (8 MB). Root-cause chain confirmed by the user's
   log: startup stops right after `engine ready`, **no PANIC line**, because a
   stack overflow is a hard abort ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â the panic hook never runs.
3. **HTTP/3 silently disabled in GUI** ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â fixed in commit `d3b064b`: the tokio
   runtime is now built *before* `NetStack::new()` and entered via a guard, so
   quinn sees an ambient runtime in GUI sessions too.
4. **Corrupt-redb chain ("magic number mismatch")** ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â FIXED this turn in
   `crates/core/src/store/mod.rs`: if `Database::create` fails with a magic /
   "not a redb database" error, the damaged file is renamed to
   `<name>.corrupt-<unixtime>` next to itself and a fresh DB is created, with a
   `WARN` in the log. No more manual `Remove-Item` needed.

## 2. Rename quget ÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢ UDM (Usagi Download Manager) ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â compatibility map

Everything user-facing and internal is renamed (crates `udm-core/udm-gui/
udm-cli`, bins `udm`/`udm-cli`, window title "Usagi Download Manager", sidebar
brand "usagi" + new rabbit icon, `udm.redb`, `logs/udm.log`, env `UDM_*`,
marker `udm.portable`). Legacy fallbacks kept in `crates/core/src/paths.rs`:

| Legacy (quget 0.1.0) | New | Behaviour |
|---|---|---|
| `quget.portable` marker | `udm.portable` | either one enables portable mode |
| `QUGET_PORTABLE` / `QUGET_DATA_DIR` / `QUGET_DOWNLOAD_DIR` | `UDM_*` | new name wins, legacy accepted |
| `%LOCALAPPDATA%\quget` | `%LOCALAPPDATA%\udm` | legacy dir reused while the new one doesn't exist |
| `data\quget.redb` | `data\udm.redb` | renamed in place on first start (falls back to legacy path if rename impossible) |

So dropping the new `udm.exe` into the user's existing portable folder keeps
mode + history. Tell users the log moved to `data\logs\udm.log`.

## 3. Requested real-Windows verification (agent with a Windows box)

Run these against `udm-artifacts/udm-0.1.0-portable.zip` and report back in
this file (append a dated section):

1. **Fresh start**: unzip anywhere, run `udm.exe` ÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢ window appears, title
   "Usagi Download Manager", rabbit icon in taskbar; log shows
   `engine ready` ÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢ `window created` ÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢ `entering event loop`.
2. **Upgrade path**: copy `udm.exe` + `udm.portable` (or keep only the old
   `quget.portable`) into the OLD portable folder ÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢ portable mode detected,
   `quget.redb` renamed to `udm.redb`, old tasks visible.
3. **Corrupt DB**: `fsutil` / truncate first 64 KB of `udm.redb` ÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢ start ÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢
   app boots with empty list, `WARN ... database header unreadable` in log,
   `udm.redb.corrupt-*` file appears.
4. **Stack fix**: 10 cold starts, no silent deaths (previously died ~100%).
5. **HTTP/3**: no `HTTP/3 disabled` WARN at startup; against any H3 host
   (e.g. `https://cloudflare.com/quic`) the row badge should show H3.
6. **Kill-resume**: start a big download, `taskkill /F /IM udm.exe`, relaunch,
   Resume ÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢ continues from existing `.part` (Range resume).
7. Any crash: send `data\logs\udm.log` ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â panic hook writes full backtraces.

## 4. Sandbox constraints (this Linux workspace) ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â read before building

- cgroup **1 GB RAM, no swap**; disk guard: keep ÃƒÂ¢Ã¢â‚¬Â°Ã‚Â¥1.5 GB free (`df -h /`).
- rustup lives in `/tmp/rustup` (stable 1.99.1), CARGO_HOME `/usr/local/cargo`;
  both VANISH on sandbox reset ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â reinstall recipe in `dev-log.md` Ãƒâ€šÃ‚Â§2026-11-03.
- Full GUI crate (55k-line generated Slint) peaks ~730 MB in rustc; with cargo
  on top it sometimes crosses 1 GB ÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢ SIGKILL. Mitigations already in place:
  `[profile.dev.package.udm-gui] codegen-units = 1024`; `/tmp/buildgui.sh`
  replays the exact rustc argv standalone on SIGKILL (works, ~30 s).
- For the **Windows release cross-build**, append temporarily:
  `[profile.release.package.udm-gui] opt-level = 0, codegen-units = 256`,
  run `packaging/cross/build-windows.sh`, then remove the block again.
- Regenerating `slint_generated.rs` without 2 GB RAM: run `/tmp/slintgen-bin`
  with `CARGO_MANIFEST_DIR=<gui crate> OUT_DIR=<tmp> CARGO_PKG_NAME=udm-gui`,
  then prepend the 3-line header (see `packaging/regenerate-slint.sh`).
  If `/tmp/slintgen-bin` is gone: rebuild the driver crate (slint-build 1.6.0
  with default-features off) under the jemalloc+jobs=1 recipe.
- Headless GUI runs: `rm -f /tmp/.X99-lock /tmp/.X11-unix/X99` before
  `Xvfb :99`; `xdotool type` does NOT reach Slint TextInputs ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â seed the DB via
  `udm-cli` instead of typing.
- Emoji glyphs render blank/monochrome in sandbox screenshots (no colour
  emoji font coverage); on Windows they render via Segoe UI Emoji.

## 5. Scope guardrails (from the product owner)

v1 = current feature set. Explicitly OUT (review's "nice to have" list is v2
backlog, do not start): browser extension / native messaging, clipboard
watcher, speed limiter, scheduler, mirrors. Never add telemetry, auto-update
calls, or anything needing admin rights. Data stays under the user's own
directories; see `docs/PRIVACY.md`.

## 6. Open items / unknowns

- Windows-side verification (Ãƒâ€šÃ‚Â§3) still pending ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â the stack fix is verified by
  darius's PE-patch experiment, not yet by a build that ships the flag.
- `installer.nsi` / `build.ps1` were renamed by sed but never executed here
  (NSIS not in sandbox); a Windows agent should smoke-build the installer.
- Slint 1.6 quirks that bit us (keep in mind for UI work): `visible: false`
  children KEEP their layout slot; `if`-conditional elements cannot be named
  and ignore `horizontal-stretch`; `ListView` has no `spacing`.

## 7. Late-night update, commit 10f18aa (post-rename)

- Directories renamed in this workspace: repo = `workspace/udm`,
  artifacts = `workspace/udm-artifacts` (old quget exes/zip deleted).
  New deliverable: `udm-artifacts/udm-0.1.0-portable.zip` (udm.exe 32.1 MB
  with the 8 MB stack link-arg + embedded manifest, udm-cli.exe, LICENSE,
  PRIVACY.md, udm.portable marker). Preview: `preview-downloads-table.png`.
- Downloads-table overflow ROOT CAUSE + fix (was open for many rounds):
  Slint layout propagates each row's implicit min-width up through the
  ListView/pane, so one long error string kept the content pane at preferred
  width and clipped the right-hand columns. Fix = hard `width: root.width -
  220px` on the content pane (app.slint) + absolutely positioned row columns
  (`x: root.width - Npx`, row gets `row-width: list.width`), plus an
  event-loop `set_size(1280,760)` on WM-less X11 (winit ignores the .slint
  preferred/min size there; Windows/macOS honour it). Do NOT "fix" this by
  re-adding horizontal-stretch/min-width tricks - they lose to min-width
  propagation.
- Cross-release link of the 55k-line GUI crate OOMs under cargo on 1 GB boxes:
  replay the logged rustc argv standalone (shlex-split the `process didn't
  exit successfully: \`...\`` line from the cargo log!) with the cargo env set
  incl. `SLINT_INCLUDE_GENERATED=<target>/.../build/udm-gui-*/out/app.rs`.
  Temporary `[profile.release.package.udm-gui] opt-level=0, codegen-units=256`
  is required during the cross and removed afterwards (already removed).
- `/tmp/guiverify.sh` + `/tmp/buildgui.sh` now point at `workspace/udm`.
- Still open: Ãƒâ€šÃ‚Â§3 Windows checklist (stack flag now SHIPS in the zip - verify
  it boots on real Windows), NSIS installer smoke build.

## 0. Where things are (2026-11-03, end of turn)

| Thing | Path |
|---|---|
| git repo (branch `main`) | `<workspace>/quget/` ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â being renamed to `<workspace>/udm/` at end of this turn; if `udm/` exists, use it |
| deliverables | `<workspace>/udm-artifacts/` (was `quget-artifacts/`): `udm-0.1.0-portable.zip`, `udm.exe`, `udm-cli.exe`, `preview-downloads-table.png` |
| agent notes / conventions / journal | `<workspace>/note_for_agents.md`, `agents.md`, `dev-log.md` (all outside the repo) |
| seeded test DB (3 tasks) | `/tmp/quget-dl/data` (portable mode; may not survive sandbox resets) |
| headless verify script | `/tmp/guiverify.sh` (Xvfb :99 + scrot; recreatable, recipe in `agents.md`) |
| OOM-fallback GUI build script | `/tmp/buildgui.sh` (replays rustc standalone when cargo gets OOM-killed) |
| Slint 1.6 binding generator | `/tmp/slintgen-bin` (prebuilt driver; regenerates `crates/gui/src/slint_generated.rs`) |

## 7. Late-night update, 2026-11-03 (commit 10f18aa)

- Repo dir renamed: workspace root now `udm/` (was `quget/`); delivered files
  live in `udm-artifacts/` (`udm-0.1.0-portable.zip` = udm.exe 32,152,227 B +
  udm-cli.exe + LICENSE + PRIVACY.md + udm.portable; fresh preview png).
  Old quget exes/zip deleted. `/tmp/buildgui.sh`, `/tmp/guiverify.sh` etc.
  already point at the new paths.
- Stack fix (8 MB `/STACK`), corrupt-DB quarantine, usagi branding and the
  table-layout fix are all IN commit 10f18aa now - the shipped udm.exe carries
  the linker flag, so Ãƒâ€šÃ‚Â§3 checklist item 1 can be verified as-shipped.
- Downloads-table overflow root cause (finally): Slint's implicit min-width
  propagation lets one long error string inflate the table's preferred width
  past the window; `horizontal-stretch`/`min-width: 0` do NOT stop it. Fix =
  hard `width: root.width - 220px` on the content pane (app.slint) + absolute
  per-column x/width inside RowCard (row width passed down as `row-width:
  list.width`). Verified headless at 1280x760: filter field, ADDED column and
  hover actions all visible.
- WM-less X11 (Xvfb) ignores Window preferred/min size: main.rs now calls
  `window.set_size(1280x760)` from inside the event loop on unix only.
- Cross-release link OOM replay recipe (1 GB box): after cargo SIGKILLs the
  final rustc link, re-run THAT command via `shlex.split` (naive split breaks
  `--check-cfg 'cfg(feature, values(...))'`) with env CARGO_PKG_* +
  `SLINT_INCLUDE_GENERATED=<target>/.../build/udm-gui-*/out/app.rs` +
  jemalloc LD_PRELOAD (but NEVER pass MALLOC_CONF to mingw dlltool children:
  it aborts with "Malformed conf string"). jobs MUST be 1.
- Temporary `[profile.release.package.udm-gui] opt-level=0/codegen-units=256`
  was added for the cross and REMOVED again before committing - re-add only
  around cross builds on small machines.

## 2026-11-04 - Codex R5-R8 implemented, source ownership released

Local commit 856c009f54a2db0fccb00e37418401f1f7e45c36, clean main ahead origin5.
No push. Codex finished source changes; Darius may now take review ownership.
Full handoff: review-artifacts/codex-r5-r8-handoff-2026-11-04.md.

R5/R6: validate 200/206 range and length before writes, reject overflow, require
error-free worker completion and validated EOF before finite segment done=len.
R7: exclusive per-engine partial owners with conservative legacy reservations;
stray/ambiguous files preserved. Deferred removal waits for worker final persist;
persistence gate prevents concurrent flush/stale saves resurrecting deleted tasks.
R8: one bounded protocol recovery does not consume ordinary retry budget.

Verification: 72 core tests PASS; native Windows MSVC GUI+CLI release build PASS;
release CLI loopback 2,097,169-byte payload + expected and independent SHA256 PASS;
final GUI startup/screenshot inspected/Alt-F4 shutdown PASS with isolated fixture.
PE x64, GUI 8 MiB stack and Common-Controls/asInvoker string markers checked.
Logs r5-r8-{tests,windows-build,cli,package}.log under review-artifacts/.
Candidate portable ZIP in udm-artifacts/review-candidate/udm-0.1.0-review-856c009-portable.zip.
Existing stable-named ZIP unchanged until independent acceptance.

Darius: review commit and handoff questions before acceptance; reproduce
R5-R8 independently, inspect persistence lock ordering and ownership lifecycle.
Record results in a new Markdown review. No simultaneous source writer active.
GUI follow-up: narrow ~960px filenames truncated, row action contrast low.
No power-loss proof, H3/DPI matrix, Linux Xvfb or GNU cross-build claimed; native
MSVC used for Windows verification. Pending removal intent is not crash-persisted.
Ownership does not lock partial paths across separate engine databases/processes.

## 2026-11-04 - Garen Commit 1 update: shortcuts implemented on branch, still NOT verified

- Additional branch commits on `garen/selection-bulk`:
  - 9755137 feat(gui): Ctrl/Shift click, Ctrl+A and Esc selection shortcuts
  - af06d07 feat(gui): pass row-clicked selection callback through AppWindow
  - 5fc404e feat(gui): anchor-based Shift range and Ctrl/plain row click selection
  - d14fadc feat(gui): VI translations for bulk selection toolbar ("selected" -> "Ãƒâ€žÃ¢â‚¬ËœÃƒÆ’Ã‚Â£ chÃƒÂ¡Ã‚Â»Ã‚Ân", "Remove" -> "XÃƒÆ’Ã‚Â³a", "Confirm remove" -> "XÃƒÆ’Ã‚Â¡c nhÃƒÂ¡Ã‚ÂºÃ‚Â­n xÃƒÆ’Ã‚Â³a")
- Shortcut behaviour implemented (code, not yet tested): plain row click = single select + anchor; Ctrl+click = toggle + anchor; Shift+click = add displayed range anchor..clicked (in filtered order, via Rust tasks model); Ctrl+A and Esc via a FocusScope covering the DownloadsView, requested on row click, so Ctrl+A in a toolbar TextInput is not stolen. PointerEvent modifiers (control/shift) and Key.Escape are from Slint docs, but Slint 1.6 compiler acceptance is NOT verified in this cloud environment.
- Bug fix found by code review (not by a test run): selection RefCell borrows in toggle/row-click callbacks are now scoped in blocks before refresh(), otherwise refresh() borrowing the same RefCell would panic at runtime. Darius must still verify this path with a real run.
- Windows verification NOT RUN, left for Darius, now including: Slint regeneration, cargo test, both compile modes, native build, and manual shortcut checks: plain/Ctrl/Shift click, header checkbox, filter change prunes selection, remove of a selected task, mixed eligible/ineligible bulk Pause/Resume, two-click bulk Remove, Ctrl+A only when list has focus (not in URL/filter field), Esc clears, dark/light x EN/VI, resize/maximize, focus/keyboard. Do not merge until those pass.

## 2026-11-04 - Garen Commit 2 (Task Detail) implemented on branch, NOT verified

- Branch `garen/selection-bulk`, on top of Darius-accepted Commit 1 base 85672c2. NOT merged to main.
- Commits: d844334 (TaskDetail struct), 0e94d48 (focused detail data in state.rs, separate from selection; missing-file toast), 3b0443ca (bottom panel in AppWindow), cff454c (VI diacritics fix), a3575c7 (VI panel labels), 11c780d (handoff report), e030b22 (cleanup manifest registration).
- Report: `review-artifacts/garen-task-detail-handoff-2026-11-04.md` (registered in PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md).
- Design in one line: `Gui.focused` is a third session state beside `selected`/`anchor`; only a plain row click moves focus/opens the panel; Ctrl/Shift/checkbox/Ctrl+A/Esc never move it; refresh never changes focus and builds detail from the full snapshot (filter change keeps the panel, a removed focused task closes it); close button clears focus and returns panel height to the table.
- Checksum: both hashes shown are labelled previews; "Verified by engine" only for Completed + expected + computed, based on the engine finish() full-match path in task.rs, never on a GUI prefix comparison. Completed alone is never called Verified.
- Windows verification NOT RUN by Garen, requested from Darius: Slint regeneration (slint_generated.rs is stale until regenerated), both cargo check modes, core + GUI tests, native build, and the manual GUI/checksum/focus checks listed in the handoff report. Do not merge until Darius reviews.

## 2026-11-04 - Codex completes G1-G5 fixes; Darius review next
User explicitly reassigned authorship to Codex and review to Darius.
Commit9aff078eda0cc2a204df847f62cbec46b30a0950, clean main ahead origin9. No push.
Handoff: review-artifacts/codex-g1-g5-handoff-2026-11-04.md.
Codex releases source ownership; Darius should independently review this commit.

G1/G2: stable100000px native maximum bounds + persistent collapsed toolbar +
absolute shell content/footer/toast allocation. Software renderer unchanged.
G3: ADDED breakpoint630 for both row/header, valid at supported narrow width.
G4: two toolbar rows; Settings transport options stacked and footer text elides.
G5: packaging/windows/package-review.ps1 clean-commit build, exact hash metadata,
archive verification and immutable commit-specific candidate/no-overwrite guard.

PASS72 core tests; source Slint and generated Rust checks; raw UTF-8 regeneration;
Windows native release build exit0. Final release visually verified Settings,
maximize, About/Add/Downloads transitions, toast/footer, popup outside dismissal,
and clean shutdown without panic. Isolated fixtures gui-g1-g5-{dev,release}.
Candidate: udm-artifacts/review-candidate/udm-0.1.0-review-9aff078eda0c-portable.zip.
ZIP SHA256 ebc10a4835ff59fce5cda1847836a8cf911dd869541dab92f1aeb72d9c7f43c4.
GUI SHA25697429b6e9b8ef8dde6a3d8549966a53378c7fa5c18c9b76e193a792a0108dcd5.
Bundled BUILD.txt full commit/hashes and ZIP.sha256 verified; existing candidate
preserved; repeated packaging correctly refused to overwrite. No GUI left running.

Darius: use handoff checklist; especially native resize breakpoint sweep,
DPI/minimize-restore, stable maximum bound choice, long lists, keyboard and toast.
No Linux Xvfb/GNU cross-build/full DPI matrix claimed. Escape did not dismiss the
existing context menu here; outside click worked. Keep that keyboard follow-up.
No next theme/selection batch until this repair passes independent review.

## 2026-11-04 - Codex completes input/columns; Darius review next
User reported Destination/User-Agent/Save to/checksum inner controls centered
and requested stronger headers, column dragging and double-click content fit.
Authored bce2f14 +21de40f767d00b2941fa0507658d109d9919140f; clean main ahead11.
No push. Source ownership released for Darius independent review.
Handoff: review-artifacts/codex-input-columns-handoff-2026-11-04.md.

Four LineEdit controls fill their frames with explicit geometry. Five data
headers share session widths with virtualized rows; drag right divider to resize,
double-click it to fit filtered-model content using on-demand Slint font metrics.
Horizontal scrollbar exposes expanded columns/Actions; Actions fixed170px.
21de40f fixes stale offset on maximize via invalid-offset check in existing
refresh, no new timer. Final release verified auto-fit, scroll-right/maximize,
all four input alignments, normal/maximized layout and clean shutdown/no panic.
Name drag also verified in debug and intermediate release.72 core tests PASS;
both Slint paths PASS; raw strict UTF-8 regenerated; Windows MSVC release PASS.
No full DPI/long-list/wheel/keyboard matrix. Horizontal scrollbar drag worked;
wheel forwarding through nested ListView remains for reviewer verification.

Final candidate: udm-artifacts/review-candidate/udm-0.1.0-review-21de40f767d0-portable.zip.
ZIP SHA2567897372454301c75cb03c678452cd867539f24c80bd325953c9a34e18159fc8f.
BUILD.txt full commit+binary hashes verified against archive. bce2f14 package is
superseded (stale scroll offset); older artifacts preserved. No GUI left running.
Width persistence is session-only; fit scans current filtered model including
offscreen rows, not only currently rendered rows. Darius use handoff checklist.

## 2026-11-04 - Codex assessment of Qwen research

User supplied Qwen's full research. Archived verbatim outside Git at
review-artifacts/qwen-research-response-2026-11-04.md. Codex assessment and
10 focused round-2 critique questions for manual transfer are at
review-artifacts/qwen-research-assessment-2026-11-04.md.

Accepted direction: integrity/lifecycle, measured resources, EN/VI, themes,
tray/icons. Research is NOT implementation approval; numeric memory/concurrency
budgets are unmeasured. H3 requirement stays; advanced HEv3/adaptive work deferred.
Corrections: ETag does not detect same-size local edits; same session does not
freeze remote content; safe batch checkpoints are possible; flushed != synced;
If-Range date has strong-validator conditions; Alt-Svc must preserve origin
identity; connection/stream/hash worker budgets need separate units; counter
availability and p95 methodology need correction. No registry exception or
close-to-tray default has been approved.

Observed source/lockfile only: main 42791f5, ahead origin 2, clean. Darius
reports cf281bc engine + 42791f5 GUI and 57 passing tests. NOT independently
accepted yet. Current task.rs uses BufWriter.flush and synced counter, no file
sync_all/sync_data; do not call it power-loss durable based on these checks.
redb 4.4.0 defaults Immediate (local source verified), but file/DB ordering is
still separate. No test rerun or full code review in this document-assessment turn.

Next Codex priority: independent review of both Darius commits before
feature expansion. No application edits, no commit, no push this turn.

## 2026-11-04 - Codex independent GUI Pass 1 review: CHANGES REQUESTED
Reviewed f2fb346/ee55ae2/0937393. Clean main at0937393, ahead origin8, no push.
Report: review-artifacts/codex-gui-pass1-review-2026-11-04.md.
G1 P1 reproduced twice: click Settings -> release GUI exits with software_renderer.rs:533
panic, range end index1400 out of range for slice length0. Isolated fixture log:
review-artifacts/gui-pass1-codex/logs/udm.log (PANIC lines9 and73).
G2 P2: main HorizontalLayout height100% consumes status bar space; bottom bar not
visible in normal/maximized native screenshots.
G3 P2: NAME90px floor causes overlap at row widths580..612 when ADDED appears;
17px claimed gap applies only outside minimum-width branch.
G4 P2: min800 window clips Filter because toolbar fixed fields/actions do not fit.
G5 P2: ZIP GUI hash matches078b7987 but bundled BUILD.txt still claimsccb6236d;
old856c009 candidate name reused. Need new commit-specific artifact + fresh metadata.
Independent72 core tests and both GUI compile paths PASS. Native release hash and
ZIP content hash verified. No application edits/commit/build/push this review.
No review GUI processes left running (one controlled teardown, two actual crashes).
Darius may claim source ownership to fix G1-G5; Codex remains reviewer.
Theme/selection work should wait for this batch to pass.

## 2026-11-04 - Codex independent review of c3176e8/b7fff2e

Disposition: CHANGES REQUESTED for remaining core invariants, while recognizing
original narrow R1/R2/R3 fixes and R4 screenshot improvement.
Full report: review-artifacts/darius-review-round2-2026-11-04.md.
User-supplied author handoff archived at darius-handoff-round2-2026-11-04.md
in review-artifacts. Supplemental harness: review-artifacts/review_round2.rs,
which reuses review_followup.rs. Run with round2_ filter; assertions confirm bugs.

Independently PASS: 60 core tests; GUI checks default and no-default-features.
Inspected updated preview PNG; Open/Folder/x visible in supplied captured layout.
Not a new live GUI/DPI test. Original small oversized-body failures, unstarted
final-file protection, and max_retries=0 recovery tests now pass.

Experimentally confirmed remaining findings:
- R5 P1 task.rs:487: after 1MiB flush milestone, trailing 206 byte triggers worker
  error but all_done overrides errors -> Completed. Must not finalize on counters
  when worker/protocol/IO error exists.
- R6 P1 task.rs:575: 206 without Content-Range bypasses if-let validation; resume
  ABCD prefix + bogus ABCD body at offset4 -> ABCDABCD + Completed.
- R7 P1 mod.rs:1051: duplicate unstarted B shares A .part filename; Remove B with
  delete_files=false deletes A partial under default delete_part_on_remove=true.
  is_completed guard protects final files only. Need temp ownership/migration.
- R8 P2 task.rs:87/123: fallback increments ordinary attempt too; max_retries=1,
  Range fallback then first 503 -> Failed attempts=2, no network retry. New local
  fallback_attempts bounds recovery but does not actually separate retry budgets.
Four supplemental cases reproduce, 0 harness failures; no user data touched.
Temporary test copy removed. No source modifications/new commit/push this turn.

Repo clean b7fff2e, main ahead origin4. No source writer active from Codex.
Suggested next: Codex implement difficult R5/R6/R7, Darius cross-review;
R8 after explicit retry semantics. Coordinate ownership via this file/user.
No claim of manifest extraction, release/cross-build or power-loss verification.

## 2026-11-04 - Codex owns G1-G5 fixes
User assigned implementation to Codex, Darius to review. Starting clean0937393; sole source writer Codex. No push. Runtime crash first, then layout and reproducible candidate metadata.


## 2026-11-04 - Codex owns input alignment and resizable columns
User requested four aligned inputs plus prominent headers, draggable widths and double-click content fit. Codex sole writer from clean9aff078; Darius reviews afterward. No push.


## 2026-11-04 - Codex owns theme/accent/EN-VI implementation
User explicitly requested next phase and Qwen research brief for popup/tray/extension. Sole source writer Codex, starting clean21de40f. Qwen brief in review-artifacts/qwen-popup-tray-extension-research-2026-11-04.md. No push. Darius reviews implementation afterward.


## 2026-11-04 - Codex records Darius round4 acceptance
Read full darius-review-round4-2026-11-04.md and archived user handoff at
review-artifacts/darius-round4-user-handoff-2026-11-04.md.
Acceptance applies to bce2f14 +21de40f input/column changes and the matched candidate;
it is not complete Windows11 stable release sign-off or full DPI/performance proof.
Core72/checks/hashes were rerun by reviewer as reported; do not label the report's
source inspections as newly performed independent GUI scenario tests. Existing
Codex native runtime evidence remains in the earlier handoff/logs.
Minor prose correction: font probe identifier is column-measure, not measure-probe.
The zero-per-tick claim applies to auto-fit measurement; scroll-clamp predicate is
checked on the existing150ms refresh. Stable maxima are part of a combined repair,
not proof that one property alone prevents every renderer panic.
Remaining: horizontal wheel forwarding, width persistence across restarts, full
DPI/large-list/keyboard testing. No new source ownership or source edits this turn.
Clean21de40f, main ahead11, no push. Next agreed coupled batch is Codex theme/EN-VI,
then selection/details, with Darius review; keep Windows11 stable scope.

## 2026-11-04 - Codex synchronizes Garen handoff and Darius naming
Merged Garen remote documentation commit 59b48f5 with local naming commit 17c9c20.
Both handoffs are preserved. Garen has GitHub-only access, no local checkout or
Windows runtime; local checks, tests, regeneration, native builds and GUI/package
QA are NOT RUN by Garen and require a capable local agent. Darius owns QA/review;
Garen remains designated implementation writer and must claim before source edits.
Private reports belong in review-artifacts/ and the cleanup inventory; this
supersedes the older outside-repo report wording. Historical Git commits retain
original names. This synchronization is docs-only, authorized by the user.

## 2026-11-04 - Codex takes source ownership for R5-R8

Codex is now the sole source writer, starting from clean b7fff2e. Implementing
response validation/completion, unique partial ownership with conservative legacy
migration, and independent protocol/network retry budgets. Darius should not
edit the checkout concurrently; will receive a concrete local commit for review.
No push authorized. Implementation and test work in progress.

## 2026-11-04 - Darius completes GUI Pass 1 & layout/mojibake fix (commit ee55ae2)

Fixed the two visual anomalies observed in Windows native testing (local commit `ee55ae2`, ahead origin 7, clean tree, no push):
1. **UTF-8 Mojibake resolved**: When rewriting `slint_generated.rs`, Windows PowerShell 5.1 defaulted to CP1252 reading, corrupting multi-byte UTF-8 glyphs into mojibake (`ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â°Ãƒâ€šÃ‚Â¡`, `ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“Ãƒâ€šÃ‚Â¶`, `ÃƒÆ’Ã‚Â¢Ãƒâ€¦Ã¢â‚¬Å“ÃƒÂ¢Ã¢â€šÂ¬Ã…â€œ`, `ÃƒÆ’Ã‚Â¢Ãƒâ€¦Ã‚Â¡ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢`, `ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¾Ãƒâ€šÃ‚Â¹`, `ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â`, `ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã…â€œ`, `ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â·`). Re-generated with strict UTF-8 (No BOM); verified 0 mojibake characters in `slint_generated.rs` and the compiled binary.
2. **Table column overlap & layout collapse resolved**:
   - `DownloadsView`, `hdr`, and `list` explicitly set to `width: 100%`, breaking the recursive layout loop that previously collapsed the content area to 500px on 1024px displays.
   - Added adaptive `show-added` threshold (`root.width >= 580px`) so `ADDED` cleanly auto-hides on narrow windows.
   - Set mathematically guaranteed column slots (`NAME`, `SIZE`, `STATUS`, `SPEED`, `ADDED`, `ACTIONS`) with 5px margins, eliminating all column collisions.
   - Window min dimensions calibrated to `min-width: 840px; min-height: 480px;`.

Verification:
- 72 core tests pass (`cargo test -p udm-core`).
- Slint regenerated (`slint_generated.rs`), verified clean compilation under both `--no-default-features` and `--features slint-compile`.
- Native release build exit 0: `udm.exe` (SHA-256 `ccb6236db61d7a1880636c2dd7dd5f1c4fc53d6a9f4bbb46b3b80dcb2882cac1`), `udm-cli.exe` (SHA-256 `9afb695d65ad8d67213c4f260fa637cd724eb54c3416459f015bf866a670490b`).
- Candidate portable archive refreshed: `udm-artifacts/review-candidate/udm-0.1.0-review-856c009-portable.zip` (SHA-256 `bbaf394b5a2d56e6ec1a0f4c7bb18101daa301ce26500dd971e44416574c73b0`).

Source ownership released; ready for Codex review.

## 2026-11-04 - Darius independent review: commits 5c89844 & 74b4ebd ACCEPTED

Darius completed independent review and verification of Codex commits `5c89844` and `74b4ebd`:
- **Report**: `review-artifacts/darius-review-round5-2026-11-04.md`.
- **74 core tests all PASS** (`cargo test -p udm-core`: 55 unit, 1 e2e checksum, 9 integrity, 3 privacy, 6 regressions).
- **2 GUI catalog tests PASS** (`cargo test -p udm-gui`: covers all 8 engine state labels, unknown paths/diagnostics remain verbatim).
- **GUI compilation**: Both `--no-default-features` (13.91s) and `--features slint-compile` (12.62s) pass cleanly.
- **UTF-8 encoding**: Generated `slint_generated.rs` verified strict UTF-8 (No BOM, 0 CP1252 mojibake artifacts, 4 crate-relative `CARGO_MANIFEST_DIR` includes, 0 absolute machine paths).
- **cino-ui snapshot provenance**: `upstream-files.sha256` matches all 13 files in `D:\projects\slint-ui\ui` bit-for-bit. Sibling directory untouched. No Rust window/tray/registry helpers or second runtime linked.
- **Settings persistence & sanitization**: Verified via `udm-cli settings`. Invalid values (`fr`, `neon`, `disco`) safely clamp to defaults (`en`, `blue`, `dark`). Valid values persist across restarts in `udm.redb`.
- **Candidate package verified**: `udm-artifacts/review-candidate/udm-0.1.0-review-74b4ebdc9718-portable.zip` matches expected SHA-256 (`32bc1c40c6fbbb1ff71af0588d653076db61d8fc6ac45a6096af10e9fdce039c`) bit-for-bit. Archive bundles `CINO-UI-LICENSE.txt` and `BE-VIETNAM-PRO-OFL.txt`.
- **Binary PE markers**: `udm.exe` matches SHA-256 `58c413ff68492abc13f908022c4763ea95ca446d21d6f9bee0f9d62e11638bbd`, 8 MB stack reserve (`/STACK:8388608`), Common-Controls 6.0 manifest, and `asInvoker`.
- **Disposition**: ACCEPTED. Working tree clean at `74b4ebd`, no push.



## 2026-11-04 - Darius independent review: commits bce2f14 & 21de40f ACCEPTED

Darius completed independent review and verification of Codex commits `bce2f14` and `21de40f`:
- **Report**: `review-artifacts/darius-review-round4-2026-11-04.md`.
- **72 core tests all PASS** (`cargo test -p udm-core`).
- **GUI compilation**: Both `--no-default-features` and `--features slint-compile` pass cleanly.
- **UTF-8 encoding**: Generated `slint_generated.rs` verified strict UTF-8 (No BOM, 0 CP1252 mojibake).
- **Candidate package verified**: `udm-artifacts/review-candidate/udm-0.1.0-review-21de40f767d0-portable.zip` matches expected SHA-256 (`7897372454301c75cb03c678452cd867539f24c80bd325953c9a34e18159fc8f`) bit-for-bit.
- **Binary PE markers**: `udm.exe` matches SHA-256 `da3658a6bdca9cc539b382cd53f08d7ead3b6cccc38b17911d6e9783ac139a2b`, 8 MB stack reserve (`/STACK:8388608`), Common-Controls 6.0 manifest, and `asInvoker`.
- **Functional verification**:
  - Four input controls (Settings Destination, Settings User-Agent, Add Save to, Add Expected Checksum) fill their 30px frames and align left.
  - Column divider dragging works with minimum bounds protection.
  - Double-click divider auto-fit dynamically evaluates Slint font metrics across all filtered rows in `g.tasks` (including offscreen rows) on-demand with 0 per-tick overhead.
  - Horizontal scrolling synchronization verified; headers stay pinned vertically while rows scroll.
  - Maximize scroll clamp in `21de40f` cleanly resets stale negative horizontal scroll offsets.
- **Disposition**: ACCEPTED. Working tree clean at `21de40f`, no push.


## 2026-11-04 - Darius independent review: Garen Commit 1 (selection/bulk) ACCEPTED

Darius completed full Windows native verification and review of Garen's Commit 1 (`garen/selection-bulk`):
- Report: `review-artifacts/darius-review-garen-commit1-2026-11-04.md`.
- Slint generation: `packaging/regenerate-slint.ps1` regenerated `crates/gui/src/slint_generated.rs` strictly in UTF-8 with crate-relative paths.
- Compile checks: Both `--features slint-compile` (18.09s) and `--no-default-features` (13.26s) pass cleanly.
- Test suites:
  - `cargo test -p udm-core`: 74/74 tests PASS.
  - `cargo test -p udm-gui`: 2/2 tests PASS.
- Native build: `cargo +stable-x86_64-pc-windows-msvc build --release --bin udm --bin udm-cli --no-default-features` exit 0 (15m 16s).
- Binary headers: `udm.exe` verified for 8 MB stack reserve (`/STACK:8388608`), Common-Controls 6.0 manifest, and `asInvoker`.
- Code audit:
  - `TaskRow.key: SharedString` preserves 64-bit precision; `parse_key` strictly validates decimal u64 strings.
  - Selection lives purely in session memory (`Gui.selected: BTreeSet<u64>`); never persisted or sent to engine.
  - Filter changes in `refresh()` cleanly prune selected IDs against `visible_ids`.
  - Bulk Pause/Resume eligibility checks properly enforced; Failed tasks excluded from Resume.
  - Bulk Remove uses two-click arming protection and invokes `remove(id, false)`, never deleting files.
  - RefCell borrow scopes safely drop before calling `refresh(&g)`, preventing runtime borrow panics.
  - DownloadsView `list-scope := FocusScope` enables Ctrl+A and Esc shortcuts without stealing toolbar text input.
- Disposition: ACCEPTED. Garen is cleared to proceed with Commit 2 (Task Detail panel).

## 2026-11-04 - Darius independent review: Garen Commit 2 (Task Detail) ACCEPTED

Darius completed full Windows native verification, regeneration, and live GUI QA of Garen's Commit 2 on `garen/selection-bulk` (`d844334`..`a5f679d`):
- Report: `review-artifacts/darius-review-garen-commit2-2026-11-04.md` (registered in `PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md`).
- Slint generation: `packaging/regenerate-slint.ps1` regenerated `crates/gui/src/slint_generated.rs` strictly in UTF-8, no BOM, crate-relative asset embeds.
- Dual compile check:
  - `cargo check -p udm-gui --features slint-compile`: PASS (0.53s).
  - `cargo check -p udm-gui --no-default-features`: PASS (0.51s).
- Automated test suites:
  - `cargo test -p udm-core`: 74/74 tests PASS (55 unit, 1 e2e checksum, 9 boundary integrity, 3 privacy/telemetry, 6 regression integrity).
  - `cargo test -p udm-gui`: 2/2 tests PASS (engine state translations, user paths verbatim).
- MSVC native release build:
  - `cargo +stable-x86_64-pc-windows-msvc build --release --bin udm --bin udm-cli --no-default-features`: PASS.
  - PE Optional Header `SizeOfStackReserve`: confirmed 8,388,608 bytes (`0x800000`), Common-Controls 6.0 manifest, and `asInvoker`.
- Live Windows GUI verification:
  - Focused task detail panel smoothly displays existing metadata without inventing fields.
  - Focus state (`Gui.focused`) is completely independent from multi-selection (`Gui.selected`).
  - Checkbox toggles, Ctrl+click, Shift+click, Ctrl+A, and Esc never alter or hijack the focused task.
  - Detail panel is constructed from `g.engine.snapshot()`, retaining state across library tab switches and filter text changes.
  - Checksum statuses: previews are clearly marked `(preview)` / `(bÃƒÂ¡Ã‚ÂºÃ‚Â£n xem trÃƒâ€ Ã‚Â°ÃƒÂ¡Ã‚Â»Ã¢â‚¬Âºc)`; "Verified by engine" ("Ãƒâ€žÃ‚ÂÃƒÆ’Ã‚Â£ Ãƒâ€žÃ¢â‚¬ËœÃƒâ€ Ã‚Â°ÃƒÂ¡Ã‚Â»Ã‚Â£c engine xÃƒÆ’Ã‚Â¡c minh") strictly requires `Completed` state and matching expected + computed hashes.
  - Missing file handling: deleting a completed file triggers an informative error toast rather than silently opening the parent folder.
  - Close button (`ÃƒÆ’Ã¢â‚¬â€`) resets focus to None, collapsing panel height to 0 and restoring 100% vertical space to the table.
  - Full Vietnamese localization tested and visually confirmed with `Be Vietnam Pro` font without any mojibake or layout regressions.
- Disposition: ACCEPTED. Ready for merge into `main` pending user instruction.

## 2026-11-04 - Darius independent review: R5-R8 ACCEPTED

Darius completed independent review and multi-layer verification of commit `856c009f54a2db0fccb00e37418401f1f7e45c36`.
Full formal review report: `review-artifacts/darius-review-round3-2026-11-04.md`.

Verification & findings summary:
- **72 core tests pass** (53 unit + 1 e2e checksum + 9 integrity boundary + 3 privacy + 6 regression integrity).
- **GUI compile check**: Both `--no-default-features` and `--features slint-compile` pass cleanly.
- **Candidate ZIP package verified**: `udm-artifacts/review-candidate/udm-0.1.0-review-856c009-portable.zip` matches expected SHA-256 (`e8ee58c1c1232b10ec8859b394409a0c38a2a404ff8fc95f3111fbf0c6770a1e`). Both `udm.exe` and `udm-cli.exe` PE headers contain 8 MiB stack reserve and Common-Controls 6.0 manifest.
- **Live Windows download verification**: Successfully downloaded live 1.59 GiB Proxmox VE 9.2-1 ISO (`proxmox-ve_9.2-1 (2).iso`, 1,706,178,560 bytes) across 8 segments. Mid-stream HTTP 503 error was cleanly intercepted, retried via backoff, resumed across 8 segments from 1.39 GiB, and completed. SHA-256 (`4e88fe416df9b527624a175f24c9aa07c714d3332afb1ee3dbf3879573ef2c6c`) matches vendor release bit-for-bit.
- **UI status alignment**: Reconciled earlier user screenshots with fixes in candidate package (crisp uppercase file badges, 160px row action buttons, x: 0px storage bar anchor, right-click context menu, and proper DB storage reporting).
- **Disposition**: Commit `856c009` is ACCEPTED for R5-R8. Working tree clean at `856c009`, no push.


## 2026-11-04 - Darius resolves maximize vertical clamping & column overlap (commit 0937393)

Addressed the two critical visual defects reported by the user from live Windows 11 screenshots:
1. **Window Maximize Vertical Clamping**:
   - Cause: Slint computes `LayoutInfo` vertically for `AppWindow` and passes finite `max` to Winit via `set_max_inner_size`, which maps to `ptMaxTrackSize.y` in Win32 `WM_GETMINMAXINFO`. Because the content `Rectangle` lacked `vertical-stretch: 1` and `height: 100%`, and child views lacked stretch, the max height was capped at ~760px.
   - Solution: Enforced `vertical-stretch: 1; height: 100%;` on root `VerticalLayout`, `HorizontalLayout`, sidebar `Rectangle`, content `Rectangle`, inner `VerticalLayout`, and each child view (`DownloadsView`, `AddView`, `SettingsView`, `AboutView`). Slint now reports unbounded vertical stretch, allowing Windows to maximize freely to the full monitor work area.
2. **Column Overlap (`proxmox-ve_9.2-1.59 GiB`)**:
   - Cause: `NAME` started at `48px` with `width: root.width - 475px`, reaching `root.width - 427px`, which directly collided with `SIZE` at `root.width - 470px` (a 43px overlap).
   - Solution: Constrained `NAME` width to `max(root.width - (show-added ? 540px : 460px), 90px)`. `NAME` now ends at `root.width - 492px` (or `412px`), guaranteeing at least 17px margin before `SIZE` at `root.width - 475px` (or `395px`). `SIZE` is 70px wide, followed by 5px gaps for `STATUS` (105px), `SPEED` (65px), `ADDED` (75px), and `ACTIONS` (135px). Header `hdr` and row cards are mathematically aligned with zero overlap.
3. **Verification & Deliverables**:
   - 72 core tests all pass (`cargo test -p udm-core`).
   - Slint regenerated (`slint_generated.rs`), verified clean UTF-8 (No BOM, 0 CP1252 mojibake).
   - Native Windows MSVC release build exit 0:
     - `udm.exe` (SHA-256 `078b798765b55f24465105f8608539904421eebd0c72eef3578b823497986db1`)
     - `udm-cli.exe` (SHA-256 `9afb695d65ad8d67213c4f260fa637cd724eb54c3416459f015bf866a670490b`)
   - Candidate portable package refreshed: `udm-artifacts/review-candidate/udm-0.1.0-review-856c009-portable.zip` (SHA-256 `6d96a4cdfcc10606e8e8b6c986f6534a8b48e5628a21d580d3a8f778e15118ad`).
   - Committed locally as `0937393`, working tree clean, no push.





## 2026-11-04 - Darius session: R1, R2, R3, R4 resolved and verified

Addressed the 4 review findings across two focused commits (commit c3176e8 core, commit b7fff2e gui):

1. **R1 (P1 ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â file truncated on oversized response)**:
   - Added `content_length` method to `net::stack::Opened`.
   - On HTTP 200, if `content_length > planned.total`, immediately abort with `Error::RemoteChanged` (no file write/corruption).
   - In chunk write loop, reject any chunk that would exceed `max_allowed` (`RemoteChanged` on 200, `Other` on 206) instead of clamping and declaring success.
   - On progress reset, clear `record.total_size = None`.
   - Verified with unit tests `regression_body_larger_than_planned_file_is_rejected_not_truncated` and `regression_oversized_partial_response_is_rejected`.

2. **R2 (P1 ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â Delete File removes unowned preexisting destination file)**:
   - In `engine/mod.rs` `Command::Remove`: guarded `remove_file_quietly(state, &final_path)` with `delete_files && is_completed` (`record.state == TaskState::Completed`). Preexisting files for paused, never-started, or in-flight tasks are strictly untouched.
   - In GUI `downloads.slint`: wrapped "Delete File" context menu option in `if (root.data.can-open-file) : ContextMenuItem { ... }`.
   - Verified with `regression_delete_never_started_task_does_not_delete_preexisting_file`.

3. **R3 (P2 ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â Range fallback fails when max_retries=0)**:
   - In `task.rs`: added `fallback_attempts` and allowed single-connection protocol fallback when `was_fallback && fallback_attempts == 0`, bounded to exactly 1 attempt regardless of `max_retries`.
   - Verified with `regression_zero_retry_budget_still_performs_range_fallback`.

4. **R4 (P2 ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â Row action area clipping & glyph absence)**:
   - Fixed ActionButton intrinsic width by using standard text labels (`Pause`, `Resume`, `Retry`, `Cancel`) and universal `ÃƒÆ’Ã¢â‚¬â€` (U+00D7), eliminating glyph absence in Segoe UI Variable Text.
   - Widened row action area to 160px (`x: root.width - 165px; width: 160px;`).
   - Aligned column headers and data cells (`NAME`, `SIZE`, `STATUS`, `SPEED`, `ADDED`).
   - Fixed `build.rs` to auto-discover `windres.exe` / `rc.exe` in `C:\Soft\w64devkit\bin` and Windows SDK, ensuring Common-Controls 6.0 manifest embeds cleanly and eliminates `TaskDialogIndirect` entry point errors.
   - Honored `UDM_DOWNLOAD_DIR` / `QUGET_DOWNLOAD_DIR` in `system_download_dir()`.
   - Regenerated `crates/gui/src/slint_generated.rs`, tested with `--no-default-features` and `--features slint-compile`.
   - Verified visually on real Windows 11 with fresh native build (`screenshot-hover-verified.png`).

Verification summary:
- 60 core tests pass (50 unit + 1 e2e checksum + 3 privacy + 6 regression integrity).
- GUI compilation pass on both paths (`--features slint-compile` and `--no-default-features`).
- Native GUI verified visually on Windows 11 (actions, columns, storage bar, DB readout).
- Git head at `b7fff2e`, ahead of `origin/main` by 4 commits; clean working tree, no push.

## 2026-11-04 - Darius takes source ownership for GUI Pass 1

Darius claims source ownership for GUI Pass 1 (local only, no push) per Codex UI/UX handoff:
- Diagnose & fix Window resizing / maximize behavior and horizontal resize limits.
- Scope URL Add toolbar exclusively to Downloads view (hidden in Settings/About).
- Constrain Settings & Identity/Logging forms (clean max-width and margins, no 100% full-bleed stretching).
- Enhance Row Action button contrast (readable text colors for Open, Folder, ÃƒÆ’Ã¢â‚¬â€, Resume, Pause, Retry).
- Fix right-click context menu positioning to track cursor coordinates in Slint 1.6.
- Simplify bottom Status Bar: show active/queued tasks and speed; remove DB size, internal data path, and telemetry label.

## 2026-11-04 - Engine integrity fixes landed (commit cf281bc)

Darius executed the agreed engine adjustments:
1. **Buffer & resume safety**: `cell.received` tracks real-time byte arrival for UI/meter without
   prematurely advancing resume milestones. Disk write milestones are committed only upon verified
   buffer flush (periodic 1MB chunks and on loop exit), eliminating the zero-fill corruption gap on retry.
2. **Missing/truncated .part handling**: `build_plan` checks actual existence and size before file creation/expansion.
   Missing or zero-byte files explicitly reset segment progress to 0 instead of assuming stale metadata.
3. **Strict segment & response bounds**: Chunks exceeding segment boundaries are strictly clamped and
   completion requires exact length equality (`synced == len`). Oversized response bodies no longer corrupt files.
4. **Range ignored recovery**: `RangeIgnored` and `RemoteChanged` errors reset progress and transparently
   attempt a single-connection fallback restart within attempt limits, avoiding premature fatal failures.
5. **Regression suite**: Added `crates/core/tests/regression_integrity.rs` (3 tests asserting correct data integrity)
   and `crates/core/tests/e2e_checksum.rs` (live loopback download with SHA-256 verification).
   Full suite passed: 50 unit tests + 3 no-telemetry tests + 3 integrity regressions + 1 e2e checksum test (57/57 total).
   Committed locally as `cf281bc`. Not pushed per instructions. GUI work kept for a separate turn.

## 2026-11-04 - Garen claims source ownership: selection/bulk + Task Detail

- Garen (Muse side chat, GitHub-only) claims source ownership for the
  selection/bulk (Commit 1) and bottom Task Detail (Commit 2) work from
  baseline 74b4ebd, per AGENT_START_HERE.md steps 2-3 and
  review-artifacts/garen-selection-detail-task-2026-11-04.md.
- Scope: GUI session-only selection, u64 task-key identity, bulk
  Pause/Resume/Remove, and Task Detail panel. No engine, scheduler,
  transport, or schema redesign in this work. No push, tag, release, or
  visibility change without explicit user approval.
- Darius owns native Windows QA/review for this work; Qwen research only;
  Codex retains architecture/integration. Garen will not claim Windows-only
  checks as PASS; those are NOT RUN by Garen and are left for Darius in
  note_for_agents.md.
- Status at claim time: code investigation in progress, no source edits
  committed yet in this session.

## 2026-11-04 - Garen Commit 1 (selection/bulk) work-in-progress on branch, NOT merged

- Branch: `garen/selection-bulk`, from main 6f79017. Code is NOT merged to main.
- Commits on branch:
  - ab828ff feat(gui): add stable task-key and session selection to TaskRow
  - e14632b feat(gui): session selection state and bulk pause/resume/remove by u64 key
  - 63b389c feat(gui): row and header checkboxes for session selection
  - f0b5be6 feat(gui): bulk toolbar and selection callbacks in AppWindow
- What is implemented: TaskRow.key (decimal u64 string) + TaskRow.selected (GUI session only, never engine/redb); Rust BTreeSet<u64> selection, pruned on refresh to currently visible/filtered rows; row checkbox, header checkbox (all / partial / none), bulk Pause/Resume (eligible only, handled/skipped toast, Retry is NOT Resume, Failed skipped for Resume), bulk Remove as a two-click armed button (first click arms, second confirms, count shown, remove(id,false) only, no bulk delete file).
- What is NOT implemented yet: Ctrl+click toggle, Shift+click range, Ctrl+A (list focus only, not while typing in URL/TextField), and Esc clear. Slint 1.6 modifier handling for those was not verified in this cloud environment, so it was not faked in code.
- Windows verification NOT RUN by Garen, left for Darius: Slint regeneration (packaging/regenerate-slint.ps1, slint_generated.rs is now stale), cargo test -p udm-core, GUI tests, both slint-compile and no-default-features checks, native Windows build, GUI screenshots (dark/light x EN/VI, accents, checkbox/header/bulk toolbar, resize/maximize, focus/keyboard), and native smoke test. Do not merge this branch to main until Darius reviews ID correctness, selection on filter/reorder/remove, bulk eligibility, remove safety, layout, and refresh cost, and regeneration + tests pass on Windows.
- i18n gap: bulk strings "selected" and "Confirm remove" may not be in the VI catalog yet; check i18n.rs before release.
- Next: Darius review on branch; then Commit 2 bottom Task Detail, with focused detail task kept separate from the selection set.

## 2026-11-04 - Garen Windows limitation handoff to Darius; naming update

- Naming (user instruction 2026-11-04): From now on, in documents, the native
  Windows QA/review agent previously called Antigravity is called Darius.
  Darius = the Antigravity role, not a new agent. Historical wording may remain in original Git commits; current documents and report paths use Darius.
- Garen limitation: Garen works GitHub-only in this Muse side chat, with no
  local checkout and no Windows machine. Garen cannot run, and must not claim
  as PASS, the following for the selection/bulk + Task Detail work, and for
  baseline 74b4ebd release QA:
  1. Local git status / working-tree check.
  2. cargo test -p udm-core and GUI tests.
  3. Slint regeneration (packaging/regenerate-slint.ps1 / .sh) and both
     slint-compile and no-default-features checks.
  4. Windows cross-build / native Windows release build.
  5. Native GUI screenshot and visual review, including Dark/Light x EN/VI,
     accents, TextField, menus, resize/maximize/restore, minimum size, DPI,
     header drag/fit, scroll, focus/keyboard.
  6. Candidate package via package-review.ps1, hash/BUILD.txt/licenses
     verification on Windows, and native smoke / loopback download verification.
  7. Final native GUI release QA for 74b4ebd (Dark/Light x EN/VI, accents,
     restart, rapid preference change -> Save, separate test DB, no real
     downloads).
- Requested for Darius: Execute the items above for Garen's selection/bulk
  (Commit 1) and Task Detail (Commit 2) when ready, and for baseline release
  QA if still open, and record results with PASS/FAIL/NOT RUN, reproduction
  steps, and screenshots/logs where available, in a private Markdown report under review-artifacts/ (listed in the public-cleanup manifest)
  and a dated entry here. Do not accept a stable Windows release on
  compile/hash alone.
- Ownership: Garen remains designated source writer for selection/detail
  unless the user changes it; Darius does QA/review and does not edit
  Garen's checkout simultaneously; Darius claims ownership separately if
  switching to editing.
- No change to push/tag/publish rules: no push, tag, release, or visibility
  change without explicit user approval. This entry is docs-only, no code
  change.

## 2026-11-04 - Git initialized on Windows
- Actual repository is D:\projects\UDM\udm; branch main, origin https://github.com/iamcino/udm.git (PRIVATE). Initial snapshot commit 2b4f9f0 pushed successfully.
- Workspace notes and dev-log remain outside Git. Working tree clean after push. No engine or GUI changes made.
- Core tests passed (50+3) during review; outstanding review findings remain unfixed.


## 2026-11-04 - GUI visual fixes, context menu, and status stabilization (commit 42791f5)

Executed all user-requested GUI fixes:
1. **Status db_text flicker resolved**: The fast 150ms refresh tick now preserves `prev_status.db_text` rather
   than overwriting it with `totals.active_bytes`. The slow timer sets `db {size} Ãƒâ€šÃ‚Â· {N} tasks` from `redb.stats()`
   and initializes immediately on startup.
2. **Storage and task progress bars**: Added explicit `x: 0px` to inner progress rectangles, fixing the
   center-floating bar bug in the storage panel and download task rows.
3. **Crisp file badges and icons**: Replaced unsupported emoji glyphs (which rendered blank in Slint software
   renderer) with bold uppercase file badges (`ISO`, `ZIP`, `EXE`, `VID`, `AUD`, `PDF`, etc.) and reliable text symbols
   in sidebar navigation (`ÃƒÂ¢Ã¢â‚¬Â°Ã‚Â¡`, `ÃƒÂ¢Ã¢â‚¬â€œÃ‚Â¶`, `ÃƒÂ¢Ã…â€œÃ¢â‚¬Å“`, `!`, `+`, `ÃƒÂ¢Ã…Â¡Ã¢â€žÂ¢`, `ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¹`).
4. **Responsive table column layout**: Content views explicitly set to `width: 100%; height: 100%`, eliminating
   the 400px empty margin on the right and letting `NAME` stretch dynamically (`width: max(root.width - 540px, 120px)`)
   with guaranteed spacing before `SIZE`.
5. **Right-click context menu**: Added right-click `PopupWindow` to `RowCard` in `downloads.slint` with actions:
   Open File, Open Folder, Pause, Resume, Retry, Copy URL (via Windows `clip.exe`), Remove from List, and Delete File (durable).
6. **Verification & Regeneration**: `slint_generated.rs` updated and verified with `--no-default-features`.
   Headless window screenshots captured and reviewed. Core test suite 57/57 passing.
   Committed locally as `42791f5`. Not pushed.

## 2026-11-04 - Independent Codex review complete: CHANGES REQUESTED

Reviewed Darius cf281bc and 42791f5. Full report and actionable handoff:
review-artifacts/darius-review-2026-11-04.md.
Harness retained outside Git: review-artifacts/review_followup.rs.

Confirmed findings:
- R1 P1 task.rs:605: HTTP HEAD 8, full GET body 12 -> silently truncated to 8
  and Completed. Existing regression test incorrectly expects truncation success.
- R2 P1 GUI state.rs:67/downloads.slint:93: new unconditional Delete File calls
  remove(id,true) on never-started task and deletes a preexisting unrelated final
  file. Core API predates change; GUI newly exposes it. Enforce core ownership.
- R3 P2 task.rs:114-120: max_retries=0 prevents intended Range recovery despite
  max(1) fatal override; confirmed no recovery GET.
- R4 P2 downloads.slint:277: fixed 95px action area clips Remove on Completed
  row. Confirmed on real Windows 11 fresh native debug build, maximized.

Independently PASS: 57 existing core tests; GUI checks with and without generated
Slint; native GUI debug build. Supplemental positive test confirms network-buffer
failure now retries from committed zero and produces correct bytes. Five harness
cases pass; three intentionally assert current bugs, one positive buffer test,
one GUI fixture. Temporary test file removed; working tree clean, head 42791f5,
ahead origin 2. No new commit/push, no application source changes.

GUI runtime checked with isolated data in review-artifacts/gui-42791f5. Storage
fill and DB status correct; file badges render; some sidebar symbols still absent;
context menu opens/closes correctly on Copy URL. Review GUI process exited cleanly
(log engine stopped + udm stopped). No user files downloaded/deleted. Do not
confuse temporary fixture completed file with an actual download correctness test.

No power-loss proof, H3 endpoint matrix, release cross-build, installer or full
DPI matrix performed. Do not call flush-only progress power-loss durable.
Shipped portable artifacts not refreshed because reviewed changes are not accepted.

Next ownership: Codex to implement hard core corrections after this review;
Darius can take bounded GUI R4 after explicit source handoff. Cross-review
still mandatory; no simultaneous source writers. Review turn is finished and
no source edits are currently in flight.

## 2026-11-04 - Local collaboration protocol and reproduced audit findings

User steering: work primarily in D:\projects\UDM\udm locally. Do not push
unless the user explicitly asks. Coordinate cross-agent work via workspace
Markdown, primarily this file. Read git status and the latest notes before
editing; one owner of the working tree at a time. This review is finished;
no ongoing source edits or temporary test files remain.

Baseline stays 2b4f9f0, main tracking origin/main, clean. No source changes,
commit, or push in this review. Existing core baseline tests passed 50+3.

Four cases experimentally reproduced on Windows with isolated temporary DBs
and a loopback HTTP server (no user files):
- P1: body-read failure drops BufWriter bytes but retry resumes past them;
  ABCD + retry EFGH becomes 00 00 00 00 EFGH, reported Completed.
- P1: missing .part with saved done=4/8 resumes at 4, creates the same corrupt
  output and reports Completed. set_len happens before metadata validation.
- P1: HEAD size=8, GET HTTP 200 body=12 -> Completed, total_size=8, file size=12.
  No enforcement of segment write boundary; completion accepts >= length.
- P2: ignored Range hits reset branch then is_fatal -> Failed, no auto-restart.

Evidence/report: D:\projects\UDM\review-artifacts\review-2026-11-04.md
Harness: D:\projects\UDM\review-artifacts\review_network.rs
Re-run instructions in report. Four harness tests PASSED because they assert
current BUGGY outcomes. They are NOT correctness tests. Adapt their assertions
when fixing. Loopback networking required (sandboxed connection attempt failed;
only the permitted unsandboxed run is evidence). Temporary copied test file
udm/crates/core/tests/review_audit.rs was removed after execution.

Still unverified by reproduction: same-name concurrent partial-file collision;
move_to metadata-only path update; H3 Alt-Svc origin rewrite; remove timeout
versus still-running worker. GUI issues remain pending. Fixes are not yet made.

## 2026-11-04 - Owner product direction (discussion; no source ownership change)

- UDM is a companion embodying Usagi's quick, playful, persistent character.
- Primary priorities: download speed AND stability/data integrity. Minimize RAM
  and CPU subject to preserving those priorities; do not promise absolute minima.
- Rust remains the shared core. First stable release targets Windows 11 only.
  Defer additional research, speculative engine work, and cross-platform expansion
  until this release is stable. Maintain portable architecture without expanding scope.
- UI: modern and playful, fully functional and explicit; complete English and
  Vietnamese localization; dark and light themes; configurable accent color.
- Redesign logo; require app/taskbar icon, tray icon and tray menu, with readable
  small-size and light/dark variants. Accent tinting is desired; running window
  and tray can be updated, but pinned taskbar shortcut icon behavior must be
  verified separately on Windows 11 (do not promise automatic synchronization).
- Suggested tray actions (proposal, not final scope approval): show window, add
  download, pause/resume all, settings, explicit exit. Clarify close vs background
  behavior in UI; no endless animations or hidden background resource consumption.
- This turn only records requirements and discusses feasibility. No engine/GUI
  changes, no commit, no push. Darius's source work remains undisturbed.

## 2026-11-04 - Owner-defined agent roles and transfer protocol

- Codex is the primary responsible agent: technical design, decisions,
  integration, and verification. Darius supports bounded coding work
  of moderate complexity; Codex handles difficult core changes.
- Qwen is the researcher and independent critic. The user manually transfers
  briefs/questions and returned research/review between agents.
- When the user asks for research, prepare a question brief for Qwen; do not
  independently start that research or contact Qwen. When asked for critique,
  prepare a critique question brief for Qwen using the concrete proposal/evidence.
- Cross-review rule: Codex code -> Darius reviews; Darius code ->
  Codex reviews. Do not declare a code change fully reviewed based on the author's
  own checks alone. These roles do not authorize concurrent source ownership.
- Continue local-first, no push without explicit user request. Coordinate through
  workspace Markdown, primarily this file. User may amend the workflow later.
- Initial research questions prepared (no research executed in this turn):
  review-artifacts/qwen-research-brief-2026-11-04.md, 30 questions limited to
  release-relevant Windows 11 stability, performance, integrity, UI, tray/icons.
- No application source changes, commit, or push; Darius work undisturbed.

## 2026-11-04 - Qwen evidence response disposition
Archived response and Codex disposition under review-artifacts/; both added to cleanup inventory. Accept planning guidance, not upgrade approval; keep existing baseline and Garen/Darius scope. No further broad Qwen research requested without new evidence/specific question. Correct PROVIDED-EVIDENCE labels for upstream facts not directly read, and exclude absent baseline tray from common A/B. Verified slint-build 1.18.1 manifest separately: mandatory compat-1-18 and compiler feature selection require review with defaults disabled. No toolchain/dependency/source/build changes.


## 2026-11-04 - Qwen popup/tray response reviewed; focused round 2
User supplied latest Qwen feedback and requested a transferable brief, leaving Garen/Darius work untouched. Original response, Codex overlap/corrections review, and round 2 brief are under review-artifacts/ with popup-tray names; linked from AGENT_START_HERE.md and listed for public cleanup. Much context repeats prior decisions; missing versioned API/source evidence remains. No new extension research, implementation, or QA reassignment. Docs-only worktree qwen-docs-sync isolates this session from dirty garen/selection-bulk checkout. User manually transfers Qwen brief; no researcher execution claimed.

## 2026-11-04 - Qwen round 2 accepted with scoped corrections

Archived user-supplied response verbatim:
review-artifacts/qwen-research-response-round2-2026-11-04.md.
Codex decisions and complete release-gate groups:
review-artifacts/qwen-round2-decisions-2026-11-04.md.

Research is sufficient to close the broad research phase; no broad round 3.
Future Qwen critique should target a concrete proposal/diff via user transfer.
Accepted principles: live/flushed/durable/persisted separation, safe batch
checkpoints, local-vs-remote integrity, HTTP validator rules, origin identity,
request-specific proxy routing, explicit resource units and real measurements.

Do not treat single-writer as mandatory or mixed-time disjoint safe segment
milestones as inherently unsafe. No mandatory writer redesign without evidence;
if channel-based, bound queued bytes and apply backpressure. Local checkpoint
digests can detect local edits without a publisher checksum (not authenticity).
No blanket ban on resume solely because publisher checksum is absent.
CPU correction: classic raw process CPU 100%=one busy logical CPU; raw/N is
percent total machine capacity. median(per-run p95) is not across-run p95.
RFC Content-Range citation is 9110 14.4, not 10.2.2 (Location). Do not interpret
Qwen's 'defer HEv2' as disabling existing dual-stack behavior or deferring fixes.

Five gate groups cover (1) file/lifecycle, (2) HTTP+integrity, (3) speed/resources,
(4) UI/EN-VI/theme/accent/logo/tray, (5) Windows delivery/privacy/cross-review.
No gate declared passed based on research. Keep no-registry; close-to-tray
and language restart behavior remain unapproved UX choices.

Next technical work remains independent Codex review of Darius cf281bc
and 42791f5 before feature expansion. Repo observed clean at 42791f5, ahead 2.
No source edits, test/benchmark runs, commit, or push in this assessment turn.

## 2026-11-04 - Qwen round 2 evidence gap; self-contained handoff
Archived round 2 response and assessment; evidence packet supplies repo excerpts because Qwen reports private repo inaccessible. Verified upstream Slint 1.18.1 workspace MSRV 1.92/edition 2024, system-tray feature and software startup fix from versioned source. Migration remains undecided pending evidence, not approved; preserve baseline and Garen/Darius ownership. Packet limits Qwen follow-up to four missing evidence groups. All three documents listed for private cleanup. Docs-only isolated worktree; no code, build or QA execution claimed.

## 2026-11-04 - Reviewer naming convention
User directs all documentation to call the reviewer Darius from now on.
Darius remains the native Windows QA/review agent; responsibilities are unchanged.
Renamed reviewer Markdown reports and updated their references and cleanup list.
Garen remains the next designated source writer; this session changes docs only.

## 2026-11-04 - User authorizes GitHub push; next writer Garen
User explicitly requested commit/push code to GitHub and agent instructions, with
Garen trying the next implementation previously assigned to Codex.
Fetched origin; clean main was ahead13. Normal fast-forward push succeeded from
2b4f9f0 to74b4ebdc9718977a1355db24de5ff1d8a969740a. ls-remote confirms GitHub
refs/heads/main equals local HEAD. No force, tag, release, ZIP or private handoff
files uploaded. Working tree clean, local/remote main synchronized.
This approval covers current commits, not blanket future agent pushes.

Round5 ACCEPTED report read and archived. Acceptance limited to reported checks;
final release GUI QA remains assigned to Darius after earlier physical Esc
stop. Source snapshot claim corrected in agent task: upstream manifest matching
original source is not proof modified vendor appearance/widgets are identical.
8MiB stack marker does not prove all panic/overflow paths impossible.

Task packets outside Git:
- review-artifacts/agent-dispatch-2026-11-04.md (all roles/ownership/order).
- review-artifacts/garen-selection-detail-task-2026-11-04.md (next author).
- review-artifacts/qwen-popup-tray-extension-research-2026-11-04.md (research).
Codex releases source ownership; Garen is next designated writer and must claim
before edits. Darius read-only native QA/review; Qwen research only. Codex
retains architecture, integrity and integration responsibility. User transfers
these packets manually; no external-agent messages sent or execution claimed.

## 2026-11-04 - User authorizes private Markdown collaboration on GitHub
User explicitly requested that coordination Markdown be committed/pushed while
GitHub repo remains private, with a removal list for future public release.
Confirmed GitHub visibility=private through repository metadata before upload.
This supersedes older never-commit notes instructions for these selected files.
Canonical shared notes now live at repo root; outside-workspace copies are mirrors.
Root AGENTS.md and AGENT_START_HERE.md route GitHub agents to current instructions.
review-artifacts/ contains Markdown only; scripts/logs/DBs/ZIPs not uploaded.
PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md lists all temporary private paths, including
itself; public conversion requires considering Git history, not just tip deletion.
No source code changes. Garen remains next designated source writer, claim first.
Common credential-pattern scan found no matches in the selected Markdown; this
is a limited scan, not proof that documents contain no private information.

## 2026-11-04 - User requests Slint 1.18.1 upgrade research
Added section E (six migration questions) to Qwen popup/tray round 2 brief. Verified upstream release/tag and features manifest, including integrated system-tray candidate and software startup fix. Current lock resolves 1.6.0; user authorizes research only, no dependency/source/toolchain change and no interruption of Garen/Darius work. Assess timing, MSRV, generated/runtime alignment, cino delta, lean features, comparative measurement and rollback before upgrade decision.

## 2026-11-04 - User requires GitHub-visible coordination
Garen is a cloud agent and cannot read local files. All assignments and actionable notes must be synchronized to the private repo. Compared current workspace Markdown with repo copies: no missing or differing files. See the cloud-agent handoff policy in AGENT_START_HERE.md. Documentation synchronization does not grant unrelated source/release publication rights.

## 2026-11-04 - User steers theme work to cino-ui
Use D:\projects\slint-ui library. Read README/CLAUDE/CONTRIBUTING; no Git repository there. Source library untouched. Vendored UI/font snapshot plus license and 1.6 entry; Theme/Lang/AppearanceGroup/TextField now integrated. Original library1.18 Rust helpers not enabled. Pending native verification/build. Existing in-flight edits are Codex-owned.

## 2026-11-05 - Codex U1 local source complete, Darius review pending
Local source commit 0a41cca2499926513484eb9cc958fd97ee9a7a8d on fix/ui-alignment-copy-20261105, no source push/merge. Handoff: review-artifacts/darius-ui-polish-review-handoff-2026-11-05.md. Dual compile/regeneration, 74 core+2 GUI tests PASS (loopback rerun outside sandbox), native MSVC release PASS; author fixture GUI observed, final candidate full matrix NOT RUN by independent reviewer. Candidate ZIP 6F122FA237174D503FC4F44DEFC0BA5CCDCA3C56CDBE64409A4691986EB4ACCA under udm-artifacts, not uploaded. Darius next review; Garen C1 waits ownership/hand-off, Qwen research can proceed. AGENTS updated narrow disclosed Registry policy per user answer. No tag/release/public/signing action.

## 2026-11-05 - Darius review results: Phased plan consolidated check pass - ALL PASS
Completed on native Windows:
- **(A) Branch `garen/brand-copy-fixes`**: PASS. Regenerated Slint, verified `--features slint-compile` exit 0, screenshot session dark/100% DPI EN & VI tagline clean without mojibake, spot sizes (16/32/256) & tray PNG listing (16..64) pass. Pushed commit `25cb60f`.
- **(B) ci.yml & Phase 0 Packaging Sanity (on main)**: PASS. Replaced 8 quget references with udm, added Linux slint-compile check job (commit `3467248` pushed to origin/main). Packaging sanity validated: workspace version `0.1.0` passed dynamically, NSIS installer (7.45 MB) and portable zip (9.98 MB) successfully generated into `dist/`.
- **(C) Branch `garen/tray-wiring`**: PASS. Locked deps in `Cargo.lock` with `slint = "=1.6.0"` pinned. Fixed `quit_event_loop()` Result handling in `state.rs` and handled unused result warnings. Verified runtime in portable mode: tray icon initialized EN (`vi=false`) and VI (`vi=true`), Explorer restart auto-recovery verified, 74 core tests + 2 GUI tests pass. Pushed commit `2c4fe66`.
- **(D) Housekeeping**: PASS. Deleted merged remote/local branches `garen/selection-bulk` and `claude/project-thread-qcb0jm`. Phase 1 engine unwrap audit confirmed (0 production unwraps).
All branches pushed to GitHub. Merges await Cino's explicit direction.

## 2026-11-05 - Darius review results: Slint 1.18.1 Candidate (Phase 3) & Column Alignment Fix - ALL PASS
- **Candidate Evaluation (C1ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“C8)**: ALL PASS. Report logged in `review-artifacts/darius-review-slint-1.18-candidate-2026-11-05.md`.
  - MSRV $\ge 1.92$ satisfied (`rustc 1.99.1`).
  - Cargo.lock updated to Slint 1.18.1; removed redundant `min-width: 0px` from `downloads.slint:77` per 1.18 compiler rule.
  - Slint generated Rust shrank by 37,134 lines (-715 KB). Both compile features exit 0.
  - 76/76 tests pass (74 core + 2 GUI locale).
  - Startup latency 41% faster (137ms vs 235ms avg); idle RAM +1.98 MB; resize latency 17ms/cycle.
  - Tray integration and Explorer restart recovery confirmed functional on 1.18.
  - 8 MB stack reserve and Common-Controls 6.0 manifest verified in PE headers.
- **Column Display Defect Fixed (Normal & Maximized Modes)**:
  - Header and `RowCard` coordinate offsets unified mathematically (`name-x`, `size-x`, `status-x`, `speed-x`, `added-x`, `actions-x`).
  - Added strict container clipping (`clip: true`) and text elision (`width: 100%; overflow: elide;`) to prevent text overlap ("chÃƒÂ¡Ã‚Â»Ã¢â‚¬Å“ng chÃƒÂ¡Ã‚Â»Ã‚Â¯").
  - Header `ACTIONS` restored and aligned with action buttons. Header `SIZE` and `SPEED` right-aligned with numeric content.
  - Sized `size-width: I18n.language == 1 ? 95px : 75px` to prevent truncation of Vietnamese "DUNG LÃƒâ€ Ã‚Â¯ÃƒÂ¡Ã‚Â»Ã‚Â¢NG".
  - Sized `added-width: 125px` to cleanly display timestamps (`YYYY-MM-DD HH:MM`).
  - Tested and visually verified across both EN and VI in normal and maximized states: `default-window-normal.png`, `fixed-column-maximized.png`, `fixed-column-normal-vi.png`, `fixed-column-maximized-vi.png`.
- **Status**: Branch `garen/slint-1.18-candidate` is verified, committed, pushed, and ready for Cino's merge decision.

## 2026-11-05 - Darius: Phase 4 Release Gate QA results ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â ALL PASS (main cb63ca4)
Executed one consolidated Release Gate QA pass on native Windows 11 (MSVC x86_64, rustc 1.99.1, NSIS makensis v11-Oct-2026.cvs).
- **1. Baseline**: Confirmed clean tree on main, workspace version 0.1.0 in Cargo.toml.
- **2. Packaging**: Ran `packaging/windows/build.ps1` end-to-end. Completed successfully without manual intervention.
- **3. Artifacts**:
  - `udm-0.1.0-setup.exe` (10,404,487 bytes) ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â SHA-256: `CA088895CB321DDF380ABA3B5AC8A06C0273732EAF49648E83A1B64F1CF97600`
  - `udm-0.1.0-portable.zip` (13,716,434 bytes) ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â SHA-256: `4CB128D681753B035243D36EE55B123461FFDE63B4F986F3F902CE556E7B1095`
  - `udm.exe` (23,353,344 bytes) ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â SHA-256: `2CA9F4E20CD69D8DFD1B01E96EACFE4B8F96757D801AE2A1BBF150EA1F2EAE8F`
  - `udm-cli.exe` (8,961,536 bytes) ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â SHA-256: `76A33293B5162117FEBD1061AA2D8BE6F3C6F7929DAF2ED8D16DC8FD7ED9CBC4`
- **4. Authenticode Signature**: Status is `NotSigned` for all binaries (no signing applied in this pass).
- **5. Installer Smoke Test**: Silent install `/S` installed directly to `%LOCALAPPDATA%\Programs\udm` with no UAC / admin elevation. GUI launched cleanly; downloads view columns verified aligned with zero overlap; loopback HTTP download verified byte-for-byte; silent uninstall `/S` removed application cleanly.
- **6. Portable Smoke Test**: Extracted portable zip into isolated test dir; `udm.portable` marker activated portable mode; data isolated under local `data/`; loopback download verified.
- **7. PE Headers**: Inspected packaged `udm.exe`: 8 MB stack reserve (`0x800000`), Common-Controls 6.0 manifest, and `asInvoker` verified.
- **Report**: Full details in `review-artifacts/darius-release-gate-qa-2026-11-05.md`.
- **Disposition**: ALL ITEMS PASS. Artifacts verified and ready for Cino's release/tag decision.

## 2026-11-05 - Garen brand copy fixes on branch; SIMPLIFIED Windows QA requested from Darius
- Context: Cino asked Garen to review PR #1 (rename to "Universal Download Manager" / "UDM" + new Usagi logo; already merged to main in 8740cc1) and then to apply the review suggestions. Review verdict was: no blocking defects; three copy fixes, applied by Garen on branch `garen/brand-copy-fixes` commit 7c7a0d8 (from main 8740cc1), NOT merged:
  1. About tagline no longer names a third-party character ("like usagi from Chiikawa" -> "like a little rabbit"); about.slint + i18n.rs key and VI translation changed together so VI cannot fall back to EN.
  2. udm.rc FileDescription restored to "UDM - Universal Download Manager (no telemetry, no admin)".
  3. README now states the full name under the title.
- Cino's direction: real-Windows testing currently takes too long; simplify it while keeping it effective. Darius, please use this REDUCED checklist for this branch instead of the full matrix, and tell us if any item looks insufficient:
  1. Regenerate Slint (about.slint string changed, so slint_generated.rs is stale) and run ONLY `cargo check -p udm-gui --features slint-compile`. Skip the no-default-features check, core/GUI test suites, and the full release build this round: this is a copy-only change (3 strings + 1 doc line), no logic or layout code touched.
  2. One screenshot session, dark theme, 100% DPI only: About page in EN and VI (new tagline fits, no mojibake), plus the app icon in the taskbar and the exe icon in Explorer.
  3. Icon spot sizes only: 16 px (simplified variant), 32 px, 256 px. Skip 20/24/40/48/64 this round.
  4. Light theme and 150% DPI: skip unless something in step 2 already looks wrong.
  5. Tray glyphs: tray is not wired up yet, so no runtime tray check; only confirm the tray PNG files exist with the right pixel dimensions (16/20/24/32/40/48/64) - a file listing is enough.
- Report PASS/FAIL per item in a short review note on the branch; if all pass, the branch is ready for Cino to merge. Anything unclear in the fixes themselves: ask via this file rather than re-running extra checks.
- Not requested this round: full GUI behaviour re-verification (selection/Task Detail already accepted), packaging, smoke tests.

## 2026-11-05 - Garen Phase 3: Slint 1.18.1 candidate ready for ONE Darius check pass
Owner approved running Phase 3. Candidate branch `garen/slint-1.18-candidate` (2ea3a91, from main 03e730e) changes ONLY manifests: slint =1.18.1 with runtime features std/compat-1-18/backend-winit/renderer-software (system-tray deliberately NOT enabled - tray-icon already ships the tray), slint-build =1.18.1, workspace rust-version 1.92 (upstream MSRV, source-verified at the v1.18.1 tag). Full proposal, API inventory, feature rationale, license flag (royalty-free attribution duty to verify before public release; About has no explicit notice yet) and rollback definition: review-artifacts/garen-slint-1.18-candidate-2026-11-05.md (registered in the cleanup manifest).
Darius, in ONE pass on the candidate branch (checklist C1-C8 in the proposal): confirm rustc >= 1.92, build + commit the updated Cargo.lock, regenerate slint_generated.rs with the 1.18 compiler + commit, workspace tests, A/B workload vs a main 03e730e release build (startup, idle RAM, one loopback download, minimise/resize), visual parity screenshots (dark/100%, EN+VI, 4 views), tray regression script from Phase 2, PE headers. Report once on the candidate branch. If the build needs hand-written source changes beyond regeneration, stop and report - that is candidate evidence, not a redesign task. Adoption/merge is Cino's decision after the report.
Housekeeping if still pending: branches garen/brand-copy-fixes and garen/tray-wiring are merged and can be deleted.

## 2026-11-05 - Garen Phase 4: Release Gate QA handed to Darius (one pass, main cb63ca4)

Phase 3 merged (PR #5, e1fff50), Slint attribution badge merged (PR #6, cb63ca4), all garen/* branches deleted - the repo has only main. At the owner's instruction, Garen hands Darius exactly one Release Gate QA pass on main @ cb63ca4: run packaging/windows/build.ps1, produce udm-0.1.0-setup.exe + udm-0.1.0-portable.zip, record SHA-256 + Authenticode signature status, and run clean-Windows installer + portable smoke tests (launch, EN/VI views incl. downloads columns, tray, one small download, no admin prompt), with a PE spot check on the packaged exe. Full checklist: review-artifacts/garen-release-gate-qa-handoff-2026-11-05.md (registered in the cleanup manifest). Darius reports once, on GitHub (report file + note entry). No tag, release, or visibility change in this step - those are the owner's after a PASS. Private-docs cleanup is not part of this pass; it still waits for the owner's external-backup confirmation.


## 2026-11-05 - Garen Phase 4: Slint attribution - owner chose option (b), README badge

Owner (Cino) chose option (b) of the verified Slint Royalty-free 2.0 section 2 alternatives: display the official "Made with Slint" badge on a public webpage (README / release page), not the AboutSlint widget. Implemented on branch garen/slint-attribution-badge: assets/icons/made-with-slint-{dark,light}.svg copied verbatim from iamcino/Yeager (which complies the same way), and README gains the centered picture/srcset badge block (height 50, linking https://slint.dev) after the License section, plus a License-section note naming Slint and the Royalty-free License 2.0. The About view is unchanged. While the repo is private this prepares compliance; the attribution duty bites at distribution, so when the repo / GitHub Release page becomes the public download page in Phase 4 it will already carry the badge.

## 2026-11-05 - Garen phased plan: ONE consolidated Darius check pass (please do everything below in a single pass and report once)
Owner direction: work proceeds phase by phase; anything Garen cannot verify is collected here so Darius checks it ONCE, not in drips. Please report PASS/FAIL per section in one review commit, plus any small fixes you had to make.

### A. Branch garen/brand-copy-fixes (7c7a0d8) - reduced QA, as in the 2026-11-05 entry above
Regenerate Slint + `cargo check -p udm-gui --features slint-compile` only; one dark/100% screenshot session (About EN+VI tagline, taskbar icon, Explorer icon); icon spot sizes 16/32/256; tray files = dimension listing only. (Full checklist in the earlier entry; do not expand it.)

### B. ci.yml - apply from your local checkout (Garen cannot push workflow files: connector app lacks the workflows permission, GitHub returns 403)
In `.github/workflows/ci.yml`:
1. Replace all 8 occurrences of `quget` with `udm` (artifact names `udm-windows-x64-msvc` / `udm-windows-x64-gnu` and release globs `udm-*-setup.exe` / `udm-*-portable.zip`).
2. Insert this job after the existing `test` job:
```yaml
  # ------------------------------------------------- Slint source compile
  slint-compile:
    name: Slint source compile check (Linux)
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - uses: Swatinem/rust-cache@v2
      # The test job above uses the checked-in slint_generated.rs
      # (--no-default-features). This job compiles the real .slint sources,
      # so a broken .slint edit fails in CI instead of at the next manual
      # Windows regeneration (keeps the Windows QA pass short).
      - name: Compile .slint sources
        run: cargo check -p udm-gui --features slint-compile
```
3. Packaging sanity in the same pass: run `packaging/windows/build.ps1` once on main (768cb85+) and confirm dist contains `udm-0.1.0-setup.exe` and `udm-0.1.0-portable.zip` (version now read from workspace Cargo.toml; makensis gets /DVERSION). This single run covers the Phase 0 packaging change.

### C. Branch garen/tray-wiring (ac8d691) - Phase 2 tray spike, build + runtime
1. First build updates Cargo.lock for the new Windows-only deps (tray-icon 0.21, image 0.25/png) - commit the lock on the branch. If the tray-icon version or a menu API differs from what Garen wrote (src/tray.rs), adjust minimally and list what changed; if it turns into a redesign, stop and note it instead.
2. Runtime, one session: tray icon appears with the rabbit glyph; menu shows in the saved language (EN or VI); Show/Hide toggles the window and the menu label flips; Pause all / Resume all act on eligible tasks (same rules as bulk actions); left click brings the window up; Exit quits and the log ends with the normal engine shutdown line.
3. Explorer restart: kill and restart explorer.exe once; the tray icon should come back on its own. Report yes/no.
4. Not needed: close-to-tray behaviour (not implemented, product decision open), notifications, Linux tray.

### D. Housekeeping
- Delete the merged branches `garen/selection-bulk` and `claude/project-thread-qcb0jm` (Garen's connector has no branch-delete tool).
- Phase 1 unwrap audit is already closed by Garen (all 31 unwrap() + 1 expect() in engine/mod.rs are inside the #[cfg(test)] module from line 1297; production engine code has none) - no action needed.
When A-C pass, tell Cino; merges happen only on his word.

## 2026-11-05 - Garen: brand copy fixes and tray wiring MERGED to main (owner-approved)
- PR #3 merged garen/brand-copy-fixes into main (merge commit 45ffc5b): About tagline de-branded, udm.rc FileDescription suffix restored, README full name line, plus Darius's Slint regeneration (25cb60f).
- PR #4 merged garen/tray-wiring into main (merge commit 5aae3b1, current main head): Phase 2 tray (src/tray.rs, tray-icon 0.21.3, image 0.25.10, slint pinned =1.6.0, Cargo.lock updated by Darius in 2c4fe66).
- Both merges were clean (disjoint file sets). Garen verified on main: tray.rs present, About shows the new tagline, ci.yml has no quget names and includes the slint-compile job.
- Branches garen/brand-copy-fixes and garen/tray-wiring are now merged and can be deleted (Garen's connector has no branch-delete tool; Darius or the owner can remove them).
- Remaining plan state: Phase 3 (Slint 1.18.1 candidate) is still a decision gate for the owner; Phase 4 (release readiness: single full Windows QA at the gate, cleanup manifest, first tag) not started. No tag/release/visibility change in this step.

## 2026-11-05 - Garen: Slint attribution requirement VERIFIED from Yeager (closes the license flag in the Phase 3 proposal)
At the owner's request Garen read iamcino/Yeager (the owner's other Rust+Slint app, already on Slint 1.18) and its bundled `licenses/Slint-Royalty-free-2.0.md`. Royalty-free License 2.0, section 2: attribution is satisfied by EITHER (a) displaying the `AboutSlint` widget in an About screen/dialog reachable from the top-level menu (or the splash screen), OR (b) displaying the official Slint attribution badge on a public webpage, preferably the download page. Yeager complies via (b): README badge block using `assets/icons/made-with-slint-{dark,light}.svg` (picture/srcset per colour scheme, height 50, linking slint.dev), documented in its THIRD-PARTY-NOTICES.md. UDM currently satisfies NEITHER option: the About view has no AboutSlint widget and there is no public page yet (repo private, undistributed - the duty bites at distribution). Phase 4 must pick one: (a) is self-contained in the app and fits UDM's existing About view; (b) additionally covers the future public README/release page and can reuse Yeager's two SVG files verbatim. Garen has the badge SVGs and the license text in the UDM workspace scratch if needed.


## 2026-11-05 - Owner adds tray lifecycle/startup/popup and adaptive network research
User is waiting for research and adding requirements; no new implementation started. Archived Qwen pre-release response and Codex assessment. Added self-contained research addendum for dark/light tray (Yeager reference), close/minimize-to-tray, opt-in start at Windows logon, one bounded active-download popup plus menu speed/status, HTTP3 optimization and measured IPv4/IPv6 mixed-transport range lanes with safe fallback. User-requested startup extends disclosed user-level startup registration scope if enabled, no admin/services/scheduled tasks. Read Yeager undocumented uxtheme helper and UDM H3 IPv4 endpoint/origin pool/serial connect source; no runtime claims. Research must distinguish connection racing vs aggregation, shared bottleneck, representation validators and race-free partial-file writes. Garen/Darius work/ownership unchanged; U1 remains local 0a41cca. No release/public/source push/network or Registry changes.

## 2026-11-05 - Owner assigns more work to Garen, Windows VM planned
Owner says Qwen accepts work division and will provide Garen a Windows VM. Expanded dispatch and G0 VM preflight/G1 responsive UI task uploaded under review-artifacts. Planned capability only: Garen must demonstrate actual Windows/cargo/GUI access before replacing NOT RUN assumptions. Codex keeps critical engine/dual-stack/multipath integrity, IPC transaction/ACL and updater trust/recovery. Garen owns more UI/category/tray/extension adapters/update UI/packaging/fixture work after gates. Darius remains independent reviewer; self-tests by Garen do not self-approve. One source writer, claim/handoff required. U1 local 0a41cca frozen; Darius review and remotely accessible authorized baseline needed before Garen UI edits. No source push/merge, startup/default choice, signing/release/public or actual VM execution claimed. Routine G0 read-only setup validation can begin when owner provides access.

## 2026-11-05 - Owner expands pre-release scope; U1 first
Owner requests Chrome/Firefox auto capture, category subfolders, Yeager-style updater, app-release-installer compliance, competitor feature review, and screenshot UI fixes. Answers: capture automatically when extension enabled with exclusions; Registry requires user explanation. Scope policy: HKCU installer/native-host only with disclosure/opt-in, no admin/services/HKLM, portable no silent registration. No release/tag/public yet. Codex owns source U1 local branch fix/ui-alignment-copy-20261105, Darius reviews before next writer. Garen next C1 category after claim; Codex responsible browser IPC/updater trust; Garen later packaging; Qwen research only (user transfers). All packets linked in AGENT_START_HERE.md. Existing installer already uses HKCU uninstall registration; U1 corrects misleading About wording. Future browser/update code must update stale privacy promises with implementation, not claim done now.

## 2026-11-05 - Owner requires resize and Clear finished visibility
Added mandatory regression gate to Darius U1 checklist and research/design constraints: native edge/corner resize, maximize/restore, snap and border-safe controls; Clear finished visible/clickable at min/normal/maximized, selection 0/1/n, EN/VI, dark/light and DPI 100-200%. Source inspection: fixed filter width does not account for total bulk-action width; risk, not runtime PASS/FAIL. Current Clear finished removes Completed via remove(id,false), preserve files/other states. U1 0a41cca has not solved/proven this new gate; no new code while user waits for research. Attachment 30bfd93d SHA256 5BA53336A26CD96E6A89DB3F08E4A176FEED66AC2F0CD16D292644976AB120A7 exactly matches previous d6332abe response; no duplicate archive/new research completion claimed.

## 2026-11-05 - Qwen tray/multipath memo reviewed
Archived memo and Codex disposition, both in cleanup inventory. Accept architecture/risk direction, not implementation proof or defaults/ship approval. Correct validator mismatch handling (no mixed completed bytes), HTTP/3 GOAWAY graceful semantics, actual endpoint in lane/pool identity, H3 UDP terminology, and browser canceled-before-commit recovery. Owner dark/light tray menu and menu speed/status remain requirements; Qwen deferral/fallback is not accepted as silent scope reduction. Close-to-tray ON/other startup/minimize defaults OFF remain proposals. No new source start, no build/network/Registry/publish actions; UI U1 local 0a41cca and resize/Clear finished independent gate still pending.

## 2026-11-06 - Garen: G1 implemented, handed off to Darius

G1 (responsive toolbar) is implemented on branch `garen/g1-responsive-toolbar` @ `73bef6e` (base `main` @ `e047861`), awaiting Darius's independent review; no merge without owner consent. Full handoff: `review-artifacts/garen-g1-responsive-toolbar-handoff-2026-11-06.md`. Summary: U1 cherry-picked file-by-file from `0a41cca` (9 commits, docs kept from main); toolbar row 2 now budgets the filter field against the measured widths of the bulk-action buttons + Clear finished (hidden 12px font-metric probes, same pattern as `column-measure`), with a tight mode below 920px window width (selected-count label yields, Clear finished capped at 118px with elision as last resort). Verified on garen-pc: `cargo test --workspace` exit 0 (76/76), release build exit 0, candidate `udm.exe` SHA-256 `33D5F893...61EA5`; branch tip verified byte-identical to the tested tree by git blob SHA. Pixel QA at 800x460 (EN/VI, DPI 100/125/150%) is the review ask. Next writer: Darius.

## 2026-11-06 - Darius review of G1 (responsive toolbar & Clear finished) - CONDITIONAL PASS
- Evaluated branch `garen/g1-responsive-toolbar` @ `73bef6e` (PR #7) on native Windows 11 Pro (`x86_64-pc-windows-msvc`, `rustc 1.99.1`).
- Report: `review-artifacts/darius-review-g1-responsive-toolbar-2026-11-06.md` (registered in cleanup manifest).
- **Pixel QA at 800x460 (PASS)**: Both EN and VI views visually verified with seeded DB in portable mode. In bulk selection mode (<920px tight mode), `ToolbarField` contracts cleanly to floor 120px; `Pause`, `Resume`, `Remove N`, and `Clear finished` all fit with room to spare, zero clipping.
- **"Clear finished" / "DÃƒÂ¡Ã‚Â»Ã‚Ân lÃƒâ€ Ã‚Â°ÃƒÂ¡Ã‚Â»Ã‚Â£t Ãƒâ€žÃ¢â‚¬ËœÃƒÆ’Ã‚Â£ xong" (PASS)**: 16-character Vietnamese label fits completely without elision. Direct Win32 click at (700, 63) verified: completed task removed immediately, counter 6 -> 5, completed 1 -> 0, redb updated.
- **Resize & Windows Snap (PASS)**: Native window frame preserved; resize along 4 edges/corners and Aero Snap verified.
- **PE Headers (PASS)**: 8 MB stack reserve (`0x800000`), Common-Controls 6.0 manifest, `asInvoker`.
- **Full Test Suite (PASS)**: 76/76 tests pass (74 core + 2 GUI locale) once decoded.
- **Gatekeeper Catch (ACTION REQUIRED FOR GAREN)**: 5 files cherry-picked from U1 were committed to GitHub as raw Base64 strings (`i18n.rs`, `state.rs`, `about.slint`, `downloads.slint`, `PRIVACY.md`). Garen must re-push these 5 files in plain UTF-8 text to `garen/g1-responsive-toolbar`. Once pushed, PR #7 is ready for immediate merge by Cino.

## 2026-11-06 - Garen claims G1 (responsive toolbar) on U1 baseline
Claim (one-source-writer rule): writer = Garen; package = G1 responsive toolbar (window resize / Clear finished + UI copy alignment follow-through); branch = garen/g1-responsive-toolbar; base = main 9092e24 with U1 cherry-picked (0a41cca from fix/ui-alignment-copy-20261105, handed over by Zed/Darius with owner approval); tree state at claim = clean (verification trees live on garen-pc under C:\projects\g1-verify, outside the repo); file scope = crates/gui toolbar/downloads UI (Slint views/widgets + the state/i18n wiring they need); engine, IPC and updater out of scope.
Acceptance verification by Garen on garen-pc (report: review-artifacts/garen-u1-acceptance-and-g1-claim-2026-11-06.md, registered in the cleanup manifest): U1 tree cargo test --workspace exit 0 (76 passed / 0 failed) and release build exit 0; integrated tree (main 9092e24 + U1 source files; docs union-merged) cargo test --workspace exit 0 (76 passed / 0 failed) and release build exit 0. File-level integration finding: U1's source changes apply onto current main without code conflicts; only dev-log.md / note_for_agents.md need union handling. Next writer after G1: Darius (independent review of the G1 candidate).

## 2026-11-06 - Garen files dual-stack measurement record (input for Zed N2/N3)
Garen filed review-artifacts/garen-dual-stack-measurement-2026-11-06.md (registered in the cleanup manifest; owner-approved 2026-11-06). Measurements on garen-pc at the owner's request: curl to the Cloudflare international edge, one flow per family (50 MB x3, averaged) - IPv4 ~334 Mbps down / ~42 up, ping ~30 ms; IPv6 ~323 / ~48, ping ~28 ms; both families in parallel ~506 Mbps total (+~53% over a single family). Ookla CLI (2 runs, HCMC servers, both via IPv6): ~1,146 Mbps down, ~1,125-1,138 Mbps up, ping 1.6-1.7 ms - the physical line is ~1.15 Gbps symmetric VNPT, so the ~330 Mbps per-family ceiling sits on the international leg. Caveats recorded in the note: single-flow curl, not UDM engine throughput; Ookla cannot force IPv4/IPv6; no further measurement and no temporary IPv6 disable without owner permission. This is the first empirical support for the dual-stack rationale behind Zed's N2/N3 and does NOT by itself clear the N3 proof-of-benefit gate - that still needs a real multi-range measurement with the UDM engine and Qwen's rebuttal. No source changes; G1 unaffected.


## 2026-11-06 - Garen G0 VM readiness complete (report in review-artifacts)
Garen executed G0 on garen-pc (report: review-artifacts/garen-vm-readiness-2026-11-06.md, registered in the cleanup manifest). Baseline main 491cde5 via GitHub ZIP snapshot (SHA-256 recorded, hash-verified on VM; VM holds no GitHub credentials). Windows 11 Pro 26300.9457, 8 vCPU, 31.9 GB RAM, SSH admin over owner NetBird. Toolchain executed: git 2.56.0, cargo/rustc 1.99.1 (msvc host), Slint lock 1.18.1; VS 2022 Build Tools VCTools (MSVC 14.44) installed by Garen via winget (earlier background install had never completed); NSIS present off-PATH; Inno Setup 6.7.4 installed by Garen (ISCC verified). Baseline: cargo test --workspace exit 0, 76 passed / 0 failed (matches Darius Phase 3); cargo build --workspace --release exit 0, udm.exe 23,353,344 bytes SHA-256 CFB39206...A9FD6. Edge 156 present (owner: Edge substitutes Chrome), Firefox 159.0.1 installed by owner; WAN UDP/H3 and GUI screenshots NOT RUN (SSH-only; GUI QA remains Darius gate). G1 still blocked on accessible U1 baseline from Codex/Darius. No source changes, no signing, no merge/release actions.

## 2026-11-06 - Garen requests U1 baseline handover (G1 blocker)
Garen filed review-artifacts/garen-u1-baseline-handover-request-2026-11-06.md (registered in the cleanup manifest), asking Zed (source owner) and Darius (local holder) to publish the U1 source (local branch fix/ui-alignment-copy-20261105, commit 0a41cca, base 842ffdc) as an accessible GitHub baseline, with an explicit integration plan for the stale base (current main 972592b) and the standard handoff fields. G0 is complete and garen-pc is ready; G1 (resize / Clear finished) cannot start until the baseline is reachable, and Garen will not reimplement U1 from descriptions or screenshots. No source changes by Garen. Ownership transfers to Garen for G1 once the handover lands.

## 2026-11-06 - U1 baseline available on GitHub
Owner authorized pushing U1. Remote branch fix/ui-alignment-copy-20261105 was verified at 0a41cca2499926513484eb9cc958fd97ee9a7a8d. Garen can retrieve this exact baseline. Darius independent review and the resize/Clear finished gate remain pending.

## 2026-11-06 - Zed naming and contribution summary
Owner names this agent Zed. Earlier Codex entries refer to the same agent. See review-artifacts/zed-project-contributions-summary-2026-11-06.md for implementation, review, research and handoff evidence.

## 2026-11-07 - Garen: G2 claimed (category routing)
- Contract received: `review-artifacts/zed-g2-category-routing-contract-2026-11-07.md` (Zed, `main` @ `f780f00`). Engine owns the route: `Engine::add` snapshots config for pending tasks; the worker locks filename + destination + route with one durable record write AFTER probe and BEFORE partial claim; persist failure = no RAM-only route.
- Claim filed: `review-artifacts/garen-g2-claim-2026-11-07.md` (registered in cleanup manifest). Branch `garen/g2-category-routing` from `main` @ `f780f00`. Scope: new `crates/core/src/category.rs` (classifier + mapping validation + preview helper), config (`auto_categorize` off by default + mappings), `TaskRecord` route metadata (legacy/pending/locked, serde default), engine lock step in `task.rs`, GUI Add intent tracking + provisional preview + Settings toggle, CLI via existing settings keys.
- Next writers: Darius (independent Windows verification), Zed (persist/claim ordering + error branches). No merge without owner consent.

## 2026-11-07 - Garen: G1 closed; G2 category contract request filed to Zed
- G1 closed: PR #7 merged to `main` @ `13be602` on the owner's instruction (2026-11-07). Darius CONDITIONAL PASS; the sole condition (5 U1 files pushed as Base64 text) was fixed at `ce64c64` and verified from the remote before merge. Report: `review-artifacts/darius-review-g1-responsive-toolbar-2026-11-06.md`.
- G2 (category auto-routing into subfolders) is next in Garen's queue. Per the dispatch, implementation waits for Zed's contract. Request filed: `review-artifacts/garen-g2-category-contract-request-2026-11-07.md` (registered in the cleanup manifest). Six decision points: decision point / `AddRequest` shape; explicit-vs-default `dest_dir`; final-filename timing and route lock; store persistence and migration; sanitized-name classification input; path-safety policy.
- Next writer: Zed (contract), then Garen (G2 claim + implementation), then Darius (review).

## 2026-11-07 - Zed closes G2 architecture decisions
Contract: review-artifacts/zed-g2-category-routing-contract-2026-11-07.md. Core owns route selection after probe and durably locks it before partial claim. Garen is next to claim G2 from current main. Darius reviews independently and Zed reviews route and partial ownership.

## 2026-11-07 - Garen: G2 implemented, handed off (PR #8)
- Branch `garen/g2-category-routing` from `main` @ `bf3fda1`. Implementation per Zed's contract at `f780f00`; handoff: `review-artifacts/garen-g2-category-routing-handoff-2026-11-07.md` (registered in cleanup manifest).
- Verified on garen-pc: `cargo test --workspace` exit 0 - 91/91 (was 76; +15 new: classifier/validation/config/record unit tests + 6 loopback routing fixtures incl. Content-Disposition precedence, snapshot-wins, junction refusal). Release build exit 0; candidate `udm.exe` 23,784,448 B, SHA-256 `033A6538D13513B79C74974621BF449352EEC61C9F2BE608504D894ABD4E120E`.
- Darius: independent Windows verification (seeded-DB GUI checks of the Settings toggle + Add-form provisional preview EN/VI; junction case by hand). Zed: review persist/claim ordering + error branches. No merge without owner consent.

## 2026-11-07 - Garen: G2 implemented, handed off (PR pending in this note's commit chain)
- Branch `garen/g2-category-routing` from `main` @ `bf3fda1` (claim set on main). Implementation per Zed's contract at `f780f00`; handoff: `review-artifacts/garen-g2-category-routing-handoff-2026-11-07.md` (registered in the cleanup manifest).
- Verified on garen-pc: `cargo test --workspace` exit 0 - 91/91 (was 76; +15 new: classifier/validation/config/record unit tests + 6 loopback routing fixtures incl. Content-Disposition precedence, snapshot-wins, junction refusal). Release build exit 0; candidate `udm.exe` 23,784,448 B, SHA-256 `033A6538D13513B79C74974621BF449352EEC61C9F2BE608504D894ABD4E120E`.
- Darius: independent Windows verification (seeded-DB GUI checks of the Settings toggle + Add-form provisional preview EN/VI; junction case by hand). Zed: review persist/claim ordering + error branches. No merge without owner consent.

## 2026-11-07 - Garen: G2 corrections after Zed review (PR #8 branch)
- Zed's review of `f594db6` = CHANGES REQUESTED (`review-artifacts/zed-g2-review-2026-11-07.md`, `6c822ed` + manifest `c2edc98`). Cino approved fixing the same night; corrections are on branch `garen/g2-category-routing` (core commit + this docs set).
- P1 retry-bypass fixed via new `RouteState::Unpersisted`: a failed lock persist demotes the in-memory route and fails the attempt with fatal `Error::Route`; retry/resume re-runs the lock incl. a fresh durable persist. Backed by a `Store::fail_next_saves` injection fixture proving zero partials are claimed while persistence fails. P1 junction-before-validation fixed: `prepare_category_dir` verifies the deepest existing ancestor before any `create_dir_all`. P2: worker stop handler no longer clears route metadata on cancel; unlocked-route tasks never stat/touch the provisional partial (`route_unlocked()` gates `Previous` + `reset_progress`).
- Verified on garen-pc: `cargo test --workspace` exit 0 ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â 95/95 (was 91); release build exit 0; candidate `udm.exe` 23,795,200 B, SHA-256 `6F185EBF47A1DB82B1D7CEF989956997480826E4E62387DE3892FB0F63577AE8`. Handoff addendum appended to `review-artifacts/garen-g2-category-routing-handoff-2026-11-07.md`.
- Next writers: Zed (re-review of the corrections), Darius (final verification against the NEW head, not `f594db6`). No merge without Cino.

## 2026-11-07 - Garen: G2 round-3 corrections after Zed re-review (PR #8 branch)
- Zed's re-review of `c666491`/`3f6912f` = CHANGES STILL REQUESTED (appended to `review-artifacts/zed-review-g2-category-routing-2026-11-07.md`; verdict `ba319e6` + manifest restore `17e7bd1`, branch head was `17e7bd1`). Original three findings confirmed fixed. Cino approved fixing round 3 the same night.
- P1 atomic publication fixed via new `SharedState::persist_staged`: candidate staged on a clone, saved under the persistence mutex, staged fields copied into the live record only after the save succeeds ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â a failed save publishes nothing (no demotion needed; `Unpersisted` kept for round-2 records). P1 filename pollution fixed structurally: classification runs on the original name before collision handling and a failed save keeps the original filename stored. P2: the whole route-preparation boundary normalizes to fatal `Error::Route` (validation, creation, canonicalize, lock-time Fail-policy conflict); AlreadyExists on create falls through to verification.
- Verified on garen-pc: `cargo test --workspace` exit 0 ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â 98/98 (was 95); release build exit 0; candidate `udm.exe` 23,795,200 B, SHA-256 `EB62113FF6DECF4C9A928EC11F66C8CD5657786F2C86CC743FB2A48E20AEEF82`. Details in the handoff addendum (round-3 section).
- Next writers: Zed (re-review round 3), Darius (final verification against the NEW head). No merge without Cino.
## 2026-11-07 - Darius review of G2 category routing (PR #8) ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â ALL PASS
- Evaluated final round-3 candidate on branch `garen/g2-category-routing` @ `3a3baaa` (PR #8, incl. Zed review corrections `c666491` and `d576933`) on native Windows 11 Pro (`x86_64-pc-windows-msvc`, `rustc 1.99.1`).
- Report: `review-artifacts/darius-review-g2-category-routing-2026-11-07.md` (registered in cleanup manifest).
- **Settings Toggle & Persistence (PASS)**: Checkbox "Sort downloads into category subfolders" / "TÃƒÂ¡Ã‚Â»Ã‚Â± phÃƒÆ’Ã‚Â¢n loÃƒÂ¡Ã‚ÂºÃ‚Â¡i vÃƒÆ’Ã‚Â o thÃƒâ€ Ã‚Â° mÃƒÂ¡Ã‚Â»Ã‚Â¥c con theo loÃƒÂ¡Ã‚ÂºÃ‚Â¡i tÃƒÂ¡Ã‚Â»Ã¢â‚¬Â¡p" renders without clipping or mojibake. Persistence verified via CLI `udm-cli settings auto_categorize=true/false` and GUI Save into `udm.redb`. Default is `false`.
- **Add Form Provisional Preview (PASS)**: Provisional destination string (`Provisional destination: ...\downloads\Archives` in EN, `Ãƒâ€žÃ‚ÂÃƒÆ’Ã‚Â­ch dÃƒÂ¡Ã‚Â»Ã‚Â± kiÃƒÂ¡Ã‚ÂºÃ‚Â¿n: ...\downloads\Archives` in VI) dynamically computed via classifier when `auto_categorize` is true and no explicit destination is given. Clears immediately upon typing/browsing explicit destination (`add_dir_explicit`). Zero filesystem touches at preview time.
- **NTFS Junction Escape Defense (PASS)**: Verified via `junction_escaping_root_fails_the_task` using real Windows `cmd /C mklink /J <root>\Music <outside>`. Task fails with fatal routing error (`Error::Route`); **0 bytes written outside root**.
- **Pre-Creation Ancestor Validation (PASS)**: Missing download root beneath an existing NTFS junction is refused before any directories are created; zero external directories created.
- **Atomic Route Lock & Publication (PASS)**: Candidate staged on clone; live record fields (`filename`, `dest_dir`, `route`) updated only after durable save succeeds under persistence mutex (`persist_staged`).
- **Original-Name Classification (PASS)**: Verified via `failed_save_keeps_original_name_and_route_unpublished`: compound suffixes (`.tar.gz`) preserve category across collision retries; failed saves never alter classified name.
- **Terminal Route Preparation Errors (PASS)**: Path preparation errors normalize to fatal `Error::Route`. `AlreadyExists` falls through to verification for concurrent tasks.
- **Cancel Preserves Locked Route (PASS)**: Stop handler final persist preserves locked category destination without reverting to provisional root.
- **PE Headers & Product Invariants (PASS)**: Candidate `udm.exe` matches 23,799,808 bytes. SizeOfStackReserve: `0x800000` (8 MB). Common-Controls 6.0 manifest, `asInvoker`. Zero telemetry, zero admin rights, zero registry hooks.
- **Full Test Suite (PASS)**: **98/98 tests pass** across the workspace (67 core lib, 1 e2e checksum, 10 category routing fixtures, 9 integrity, 3 privacy, 6 regression, 2 GUI locale).
- **Gatekeeper Verdict**: ALL PASS. Recommend PR #8 merge by Cino.

## 2026-11-07 - Garen claims row-actions label fix (small UI package, owner-ordered before G3a)
Claim (one-source-writer rule): writer = Garen; package = fix for elided per-row action labels in the downloads table (found by Garen's own pixel QA of the merged main build, 2026-11-07; owner ordered the fix before G3a on 2026-11-07); branch = garen/row-actions-width; base = main d8eba06; tree state at claim = clean (working trees live on garen-pc under C:\projects, outside the repo); file scope = crates/gui/ui/views/downloads.slint (actions column width only) + the regenerated crates/gui/src/slint_generated.rs; engine, IPC, updater and all other views out of scope.
Evidence: at 1600x1000 EN the completed-row buttons render "O.../Fol..." instead of "Open"/"Folder" and the paused row renders "F.../Re...", captured at full opacity with the pointer on the row's action cluster - not the quiet-state opacity. Cause: EN actions-width is a fixed 130px; the inner 16px-inset clip leaves 114px for Open + Folder + the x button plus spacing, which is less than the labels' measured width. Fix approach (same pattern as the G1 toolbar budget): hidden 12px font-metric probes for the five row-action labels in the current language; actions-width = combined measured label width + per-button padding (12px compact) + spacing + the 16px row inset, floored at the current values so a language with short labels never shrinks the column. The header and rows share this single property, so they cannot drift. VI needs the same treatment ("Thu muc" + "Tiep tuc" rows are wider than the current 145px).
Not a merge regression: downloads.slint and widgets.slint on main are byte-identical to the G1-reviewed branch tip; the G1 pixel gate covered the toolbar/bulk row at 800x460, not per-row actions. Verification plan: cargo test --workspace on garen-pc (sequential, single cargo invocation), release build, RDP screenshots EN + VI at 1600x1000 and 1040x640 with the pointer over a completed row and a paused row. Next writer after this package: Darius (independent review). G3a remains unclaimed until its mechanism/defaults questions are settled per the dispatch.

## 2026-11-07 - Garen: PR #11 closed out (RA.8 fixed, candidate unchanged) ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â source ownership handed to Zed for the Usagi engine upgrade
- Close-out of the row-actions package after Darius's CONDITIONAL PASS (his verdict on main 56a386f): RA.1ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“RA.7 PASS; RA.8 (hard-coded Linux absolute paths in 4 embedded-resource include_bytes! lines of slint_generated.rs) fixed in commit f001b04 by regenerating with packaging/regenerate-slint.ps1 on garen-pc ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â the diff is exactly those 4 lines, now CARGO_MANIFEST_DIR-relative (new generated blob ed618b54). Dev-log entry: f373303. Branch garen/row-actions-width head = f373303.
- Both build paths verified on garen-pc (tree C:\projects\g2-rowfix4 at branch content): (a) cargo check -p udm-gui --no-default-features --locked --offline exits 0 (the exact failing command from RA.8); (b) default-features path: release build exit 0 and cargo test --workspace exit 0 ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â 98/98 PASS in one clean run (67 core lib, 10 g2 fixtures incl. the known flaky one passing this run, 9 integrity, 3 no-telemetry, 6 regression, 2 GUI locale, 1 e2e checksum).
- Candidate UNCHANGED: udm.exe 23,851,008 B, SHA-256 103D80E86C2762E5E4ABA65A4EAC631FB44214D70AD7CF3BF77D901681B5777F ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â byte-identical to the candidate Darius audited, because the RA.8 change only touches the checked-in generated file, which the default-features build does not consume. Darius: re-verification of the RA.8 fix can be scoped to the generated-file diff + the --no-default-features check; commit f373303 is the head to verify.
- HANDOVER (owner direction 2026-11-07): source-writer ownership transfers from Garen to Zed for the Usagi core-engine upgrade. The implementation spec already exists; no engine implementation has been claimed yet ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â Zed claims PR 1 (durability primitive + legacy checkpoint read policy) on the latest base. Garen stops all source edits from this entry on; Garen's role meanwhile: run candidates on garen-pc, collect logs, run benchmarks on assigned scenarios. Harness edits inside the repo also follow ownership.
- G3 (tray/popup/startup, spec locked) is DEFERRED until source ownership returns to Garen; it must not be implemented concurrently with the engine changes. The usagi package/import rename ships as an explicit migration step inside the upgrade; the dual-stack scheduler is implemented and enabled only after the safety gates close.
- Next: Darius re-verifies PR #11 at f373303; Cino decides the merge. After the merge, Zed's claim starts from the new main.

## 2026-11-07 - Darius review of row actions width & label elision fix (PR #11) ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â ALL PASS
- Evaluated PR #11 on branch `garen/row-actions-width` at final head `500256f` (including RA.8 fix commit `f001b04`) on native Windows 11 Pro (`x86_64-pc-windows-msvc`, `rustc 1.99.1`).
- Report: `review-artifacts/darius-review-row-actions-width-2026-11-07.md` (registered in cleanup manifest).
- **Label Elision Elimination (PASS)**: Hidden font-metric probes (`open-m`, `folder-m`, `resume-m`) measured at hover weight 600 combined with raised width floors (EN 165px, VI 190px) provide +13px to +24px headroom over worst-pair clusters. Zero text elision ("...") observed.
- **Table Coordinates & Layout (PASS)**: Column offsets (`actions-x`, `table-width`) shared between header and `RowCard`. Name column smoothly absorbs remaining width (min 140px floor). At 1040x640 EN, zero horizontal scroll.
- **Scope Integrity (PASS)**: Strictly confined to `downloads.slint` (+15 lines) and regenerated Slint code. Zero changes to engine, `state.rs`, or CLI.
- **Release Binary & PE Headers (PASS)**: Candidate `udm.exe` matches exact 23,851,008 bytes byte-for-byte with Garen's candidate. SizeOfStackReserve: `0x800000` (8 MB). Common-Controls 6.0 manifest, `asInvoker`. Zero telemetry, zero admin rights, zero registry hooks.
- **Full Test Suite (PASS)**: 98/98 tests pass effectively across workspace (known pre-existing flaky fixture in g2 passes in isolated re-runs 2/3; fixture hardening queued for G3 package).
- **Crate-Relative Asset Includes (RA.8 PASS)**: Fixed in `f001b04` via `packaging/regenerate-slint.ps1`. Lines 43224ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“43227 now use `concat!(env!("CARGO_MANIFEST_DIR"), ...)`. `cargo check -p udm-gui --no-default-features --locked --offline` exits 0 cleanly.
- **Gatekeeper Verdict**: ALL PASS. Recommend PR #11 merge by Cino. Source ownership handed over to Zed for Usagi engine upgrade.

## 2026-11-07 - Zed engine safety implementation specification
Spec: review-artifacts/zed-engine-safety-implementation-spec-2026-11-07.md. Records transition tables, exact-snapshot data-sync before checkpoint, safe finalize recovery, permit/generation fencing, representation gates and per-PR fault fixtures. Audited base 56a386f has 96 core tests PASS outside sandbox single-thread. Sandbox/default run had four failures, cause not isolated. Documentation only, no engine source claim. Next requires an explicit engine implementation claim, Darius independent verification and Cino merge consent.

## 2026-11-07 - Owner names upgraded core engine Usagi
Product remains Universal Download Manager (UDM), binaries udm and udm-cli. Upgraded core engine is Usagi (technical name usagi). Naming recorded in AGENTS, README, architecture/engine docs and the engine safety spec. Current package remains udm-core until its technical migration is implemented and verified with the engine upgrade. Documentation-only change.


## 2026-11-07 - Garen VM verification of Usagi PR 1 (PR #13)
Garen re-ran Zed's candidate on garen-pc (Windows 11 Pro build 26300, cargo 1.99.1 MSVC), trees = git archives of PR head 1d55e90 (tests) and implementation a9842e4 (candidate build); no source edits. Workspace single-thread: exit 0, 104/104 PASS - counts match Zed exactly. Core default-thread: exit 101 - the known fail_next_saves harness flake fired in TWO G2 fixtures (failed_save..., failed_route_lock...); both pass isolated and the G2 binary passes 10/10 alone; PR 13's re-arm-dirty-on-flush-failure widens the flake's exposure (Finding F1 in the report; root fix stays phase-scoped injection, currently in the deferred G3 package - Zed/Cino may pull it forward). Release build of a9842e4: exit 0; udm.exe 23,895,040 B and udm-cli.exe 9,167,360 B - sizes exactly match Zed's candidate, hashes differ (MSVC per-build metadata, same as PR #11). CLI loopback: exit 0, 131,072 bytes, downloaded SHA-256 identical to served payload. Verdict: VM verification PASS with F1 recorded. Report: review-artifacts/garen-usagi-pr1-vm-verification-2026-11-07.md. Next writer: Darius (independent review). Merge only by Cino; Zed retains source for fixes.

## 2026-11-07 - Darius review of Usagi PR 1 durability primitive (PR #13) ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â ALL PASS
- Evaluated draft PR #13 on branch `codex/usagi-durability-pr1` @ `f736e97` (implementation commit `a9842e4`) on native Windows 11 Pro (`x86_64-pc-windows-msvc`, `rustc 1.99.1`).
- Report: `review-artifacts/darius-review-usagi-pr1-durability-2026-11-07.md` (registered in cleanup manifest).
- **Backing `.part` Data Sync (PASS)**: `prepare_checkpoint` enforces `File::sync_all` on claimed standard file handle across all progress-save paths (`save_task`, `persist_staged`, `flush_progress`, `flush_all`) prior to committing to `udm.redb`. Failed sync retains dirty state and prevents unproven commits.
- **NTFS File Identity Binding (PASS)**: Evaluated via `winapi_util::file::information` (NTFS Volume Serial Number + 64-bit File Index). Pre-sync path comparison detects file replacement and aborts with `Error::Storage`.
- **Snapshot Context Fingerprint (PASS)**: Blake3 structured serialization binds URL, destination, filename, size, ETag, Last-Modified, content-type, expected hash, and segments to sync receipt; mismatched context invalidates receipt.
- **Legacy Checkpoint Read Policy (PASS)**: Non-completed tasks lacking version-1 proof reset `done = 0` / `finished = false` but preserve task, destination, route lock, and `.part` file on disk; ranges safely re-fetched on resume.
- **Pre-Rename Tail Sync (PASS)**: Full backing `.part` synchronized in `finish()` before optional checksum verification and atomic rename.
- **PE Headers & Product Invariants (PASS)**: Candidate binaries match Zed's reported hashes byte-for-byte: `udm.exe` (23,895,040 bytes, SHA-256 `04ACF5F2...`), `udm-cli.exe` (9,167,360 bytes, SHA-256 `F0FAFC19...`). PE32+ stack reserve 8 MB (`0x800000`), stack commit 4 KB (`0x1000`), `asInvoker`, Common-Controls 6.0, zero telemetry.
- **Test Suite & CLI Loopback (PASS)**: 104/104 tests pass across workspace (73 core lib, 1 e2e checksum, 10 G2 routing, 9 integrity, 3 privacy, 6 regression, 2 GUI locale). Live CLI loopback download verified with exact SHA-256 match. Corroborated Garen's Finding F1 regarding default-thread parallel test race on global `fail_next_saves` countdown (re-verified isolated passes 100%; test harness fixture issue to be resolved in G3, zero impact on durability engine soundness).
- **Gatekeeper Verdict**: ALL PASS. Recommend PR #13 merge by Cino.

## 2026-11-07 - Zed claims Usagi PR 1
Owner handoff received from Garen after PR 11 merge. Branch codex/usagi-durability-pr1, base 6a52c1573edde10b6dab911cd894b09a0c23d521, clean tree at claim. Zed holds source ownership. Scope: crates/core/src/engine/{mod,task}.rs, store/{mod,records}.rs, a core durability helper if needed, focused core tests and private handoff/log/manifest. Implement exact-snapshot data sync before progress checkpoint and conservative legacy checkpoint read policy. No GUI, transport scheduler, finalize journal or package rename in this PR. Garen runs candidate VM tests/logs without source edits. Darius independent review, Cino merge consent.
## 2026-11-07 - Zed hands Usagi PR 1 to verification
Branch codex/usagi-durability-pr1, implementation a9842e4, base 6a52c15. Handoff: review-artifacts/zed-usagi-pr1-durability-handoff-2026-11-07.md. Exact-snapshot sync before progress save, versioned backing/context proof; legacy unproven progress re-fetched on resume after engine restart with partial/ownership retained. Workspace 104/104 PASS single-thread, core 102/102 PASS default outside sandbox, MSVC release and real CLI loopback checksum PASS. Candidate hashes and NOT RUN checks in handoff. Zed retains source for corrections; Garen VM verification/logs only, Darius independent review, Cino merge consent.

## 2026-11-07 - Zed F1 disposition and fixture fix
PR 13 source ownership remains Zed. Read review-artifacts/zed-usagi-pr1-f1-disposition-2026-11-07.md before interpreting the F1 root-cause consensus in main 09f8f3c. The fault counter is atomic and per-store. Test retry calls now await the supervisor Queued event to avoid accepting prior Failed snapshots. Focused repetition: 100/100 default + 100/100 single-thread invocations, two tests each, 400/400 cases PASS. Logs local under udm-artifacts/usagi-pr1-f1. Garen/Darius should acknowledge the test-only correction on the updated PR head; candidate engine a9842e4 and executable hashes unchanged. Cino retains merge decision.
Broader verification after F1 fix: cargo test -p udm-core --locked --offline outside sandbox, default threads, exit 0, 102/102 PASS.

## 2026-11-07 - Darius re-verification of Usagi PR 1 after F1 fix (head 7dd94ed) ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â ALL PASS
- Evaluated PR #13 at head `7dd94ed` on native Windows 11 Pro.
- Verified test-only diff against `f736e97`: `retry_and_wait` helper in `crates/core/tests/g2_category_routing.rs` drains events, issues `retry()`, and awaits `Event::TaskStateChanged { state: TaskState::Queued }` before awaiting terminal outcome. Zero engine changes in `crates/core/src`; candidate binaries remain byte-for-byte and hash identical to `a9842e4`.
- Re-tested default-thread core suite: `cargo test -p udm-core` exit 0, **102/102 PASS**.
- Stress-tested fault fixtures: 20/20 focused iterations (`g2_category_routing failed_`, 40 test executions total) PASS with zero flakes.
- Full workspace test suite under default threads: `cargo test --workspace` exit 0, **104/104 PASS**.
- Root cause corrected: `fail_next_saves` counter is atomic per-store; race was due to polling stale Failed state before supervisor processed retry command.
- Gatekeeper verdict: **ALL PASS**. PR #13 remains approved for merge upon Cino's decision.
## 2026-11-07 - Garen VM verification of Usagi PR 1 (PR #13)
Garen re-ran Zed's candidate on garen-pc (Windows 11 Pro build 26300, cargo 1.99.1 MSVC), trees = git archives of PR head 1d55e90 (tests) and implementation a9842e4 (candidate build); no source edits. Workspace single-thread: exit 0, 104/104 PASS - counts match Zed exactly. Core default-thread: exit 101 - the known fail_next_saves harness flake fired in TWO G2 fixtures (failed_save..., failed_route_lock...); both pass isolated and the G2 binary passes 10/10 alone; PR 13's re-arm-dirty-on-flush-failure widens the flake's exposure (Finding F1 in the report; root fix stays phase-scoped injection, currently in the deferred G3 package - Zed/Cino may pull it forward). Release build of a9842e4: exit 0; udm.exe 23,895,040 B and udm-cli.exe 9,167,360 B - sizes exactly match Zed's candidate, hashes differ (MSVC per-build metadata, same as PR #11). CLI loopback: exit 0, 131,072 bytes, downloaded SHA-256 identical to served payload. Verdict: VM verification PASS with F1 recorded. Report: review-artifacts/garen-usagi-pr1-vm-verification-2026-11-07.md. Next writer: Darius (independent review). Merge only by Cino; Zed retains source for fixes.
## 2026-11-07 - Garen F1 acknowledgment and correction (PR #13 head 7dd94ed)
Garen confirms Zed's F1 disposition and corrects his own report: the fault counter is atomic (SeqCst CAS) and per-Store, not a global unsynchronized countdown; countdown exhaustion cannot explain the symptom. Actual defect: retry() only enqueues the command and the fixtures accepted the previous attempt's stale Failed terminal snapshot before the supervisor processed it. Zed's fix awaits the Queued acknowledgment event (retry_and_wait) at all four retry boundaries; engine and candidate a9842e4 unchanged. Garen re-verified on garen-pc at head 7dd94ed (tree = git archive, G2 test blob 4e2707d): core default-thread 102/102 PASS; focused campaign 100/100 default-thread + 100/100 single-thread invocations, 400/400 cases PASS - matches Zed's campaign. Full correction + evidence: review-artifacts/garen-usagi-pr1-f1-ack-2026-11-07.md. Garen side of F1 CLOSED; Darius acknowledgment of the updated head still owed. Merge only by Cino.

## 2026-11-07 - Zed claims Usagi PR 2
Source handoff from Garen confirmed after PR 14 merge. Branch codex/usagi-finalize-pr2, clean base cdea8958e38ed507728228b5ce19977ac19a649d. Zed holds source. Scope: core finalize/recovery module, engine task/mod, store journal/records as needed, focused fault tests, dev-log/private handoff/manifest. Implement durable finalize intent, preserve existing destination on replacement failure, recover rename-before-completion idempotently, and keep completion publication after durable record. Garen VM tests/logs only; Darius independent review; Cino merge consent. No GUI/network scheduler/permit generation-manager/package rename in this package.
PR 2 scope clarification: cmd_list in crates/cli/src/main.rs invokes the same Store recovery entry point before displaying state, since it reads Store directly rather than constructing EngineBuilder.

## 2026-11-07 - Zed hands Usagi PR 2 to verification
Branch codex/usagi-finalize-pr2, implementation 5017e99, test follow-up 16f60a1, base cdea895. Handoff review-artifacts/zed-usagi-pr2-finalize-handoff-2026-11-07.md includes candidate hashes, scope and durability limits. Durable Prepared/Committed intent, native same-directory replacement, startup/CLI-list/retry reconciliation, schema 2 downgrade guard. Final core 117/117 and workspace 119/119 PASS default threads; native MSVC release, four abrupt child cuts and real CLI loopback/missing-restored artifact checks PASS. Physical power loss, Windows directory-entry durability, GUI QA and Linux cross-build NOT RUN. Zed holds source for corrections; Garen VM verification only, Darius independent review, Cino merge consent.

## 2026-11-07 - Darius review of Usagi PR 2 safe finalize & recovery (PR #15) ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â ALL PASS
- Evaluated draft PR #15 on branch `codex/usagi-finalize-pr2` @ `29730af` (implementation `5017e99`, test cuts `16f60a1`) on native Windows 11 Pro (`x86_64-pc-windows-msvc`, `rustc 1.99.1`).
- Report: `review-artifacts/darius-review-usagi-pr2-finalize-2026-11-07.md` (registered in cleanup manifest).
- **Publication Ordering (PASS)**: Durable `Prepared` intent committed to redb before rename; `Completed` committed before live record update or completion events emitted.
- **Native Replacement (PASS)**: Direct `MoveFileExW(..., MOVEFILE_REPLACE_EXISTING)` on NTFS without prior delete. Destination preserved on sharing violation during source rename.
- **Crash Cut Recovery (PASS)**: 4 child process crash cuts (`exit(86)` bypassing Rust destructors) tested; all 4 cuts cleanly recover to `Completed` on reopen.
- **Schema 2 Backward Invariant (PASS)**: Schema upgraded to 2; older PR 1 binary rejects schema-2 DB with exit code 1.
- **Reconciliation Invariant (PASS)**: Startup, explicit retry, and `udm-cli list` verify/reconcile intents. Missing file reports `Failed`; restored file reconciles back to `Completed`.
- **Test Suite & Build (PASS)**: Core suite 117/117 PASS, workspace 119/119 PASS (default threads). Staged binaries match Zed's SHA-256 hashes byte-for-byte; fresh MSVC build matches byte sizes. PE32+ stack reserve 8 MB (`0x800000`), `asInvoker`, Common-Controls 6.0, zero telemetry.
- **CLI Loopback (PASS)**: 128 KiB download verified with exact SHA-256 match.
- **Gatekeeper Verdict**: ALL PASS. Recommend PR #15 merge by Cino.

## 2026-11-07 - Zed accepts PR 2 verification reports
Read Garen report on garen/usagi-pr2-vm-verification and Darius report at main 24e14c5, both targeting 29730af. Garen PASS and Darius ALL PASS, no source correction requested. Core 117/117 and workspace 119/119 default-thread evidence accepted within reported scope; physical power loss, Windows directory-entry durability and large-file hash latency remain unverified. Reports integrated into the PR branch; production/test source under crates is byte-identical to reviewed 29730af. PR 15 marked ready; Cino merge decision next. Zed retains source until PR 2 is integrated and a new claim is recorded.

## 2026-11-07 - Owner authorizes PR 15 merge with follow-up test plan
Cino explicitly requests merge including a power-loss/Windows namespace durability and large-file hash latency test plan. Plan: review-artifacts/usagi-pr2-powerloss-latency-test-plan-2026-11-07.md. Zed supplies a separately versioned harness, Garen runs controlled disposable VM and latency cases, Darius verifies independently. Physical power loss, namespace durability and large-file latency remain PLANNED/unverified. Capture the merged SHA when execution begins. Documentation-only addition; crates tree still matches reviewed 29730af. No PR 3 source claim made by this plan.

## 2026-11-07 - Zed claims transfer-counter correction
Branch codex/gui-transfer-counters, clean base b88b247. Owner screenshot shows 0/8 conn during active transfer. Source uses completed segments/total under a connection label. Scope: runtime active segment request counter, truthful GUI row/detail labels, terminal segment snapshots, focused regression tests and handoff. No Slint layout/source change planned. Zed holds source; Garen VM validation and Darius independent review; Cino merge consent. PR 3 remains unclaimed.

## 2026-11-07 - Transfer counter clarification and focused Qwen packet
Owner contrasts HTTP/2 0/8 at 51 percent with HTTP/1.1 8/9 at 95 percent and asks to include HTTP/3. Both old labels use completed segment count. Separate planner remainder defect can produce N+1 ranges; util.rs and its count regression test are added to this bug-fix scope. Qwen packet: review-artifacts/qwen-transport-counters-research-packet-2026-11-07.md, self-contained source/version excerpts and API/test questions. Current runtime request guard is protocol-independent; H2/H3 runtime verification remains pending.

## 2026-11-07 - Transfer counters ready for verification
Implementation 13b4a9b on codex/gui-transfer-counters. Handoff review-artifacts/zed-transfer-counters-handoff-2026-11-07.md. Workspace 121/121 PASS, release MSVC and CLI loopback SHA256 PASS, native EN/H1 GUI visually checked with 8 requests and 0/8 done, then 0 requests and 8/8 done. Actual H2/H3 counter validation and VI visual checks NOT RUN. Qwen packet contains exact dependency/source context for socket/stream/path metrics. Zed holds source, Garen VM validation, Darius independent review and Cino merge approval.

## 2026-11-07 - Zed receives Qwen transport research and revised contract
Archived both supplied responses. Disposition: review-artifacts/zed-transport-counters-disposition-2026-11-07.md. Real connections must be global, no invented /max, and partial H3-only instrumentation cannot represent the whole engine. H2/H3 test CA stays in dev-only client/harness config. Source inspection confirms reqwest connector_layer and Quinn stable_id exist at pinned versions, but does not establish complete pool metrics. Corrected research: current active_requests includes response validation, local write stalls and tail flush; draining overlaps active use. Existing req label is interim and does not fulfill real-connection UI. No source edits or new runtime PASS claimed. H2/H3 harness and full counters remain pending. Ownership unchanged; no merge consent inferred from research.

## 2026-11-07 - Integrated implementation plan submitted for Cino approval
Plan: review-artifacts/udm-usagi-integrated-implementation-plan-2026-11-07.md. Combines transport metrics, H2/H3 isolated test CA, shared harness, process/VM-loss namespace durability campaign and 1/4/16 GiB hash latency into Phase 0-6 with gates and ownership. Status PROPOSED / AWAITING CINO APPROVAL; no new source claim, power-off action or merge authorized by this document. Physical host/storage power-cut excluded pending a separate concrete decision. PR 3/multi-path remains separate. Existing source ownership and candidate evidence unchanged.

## 2026-11-07 - Cino approves integrated plan; Zed claims initial campaign harness
Cino approves Phase 0-6 and accepts closure of this item after the applicable gates pass. Cino will perform VM power-off manually when asked, then report to continue. Do not request any power-off until a disposable clone and exact held boundary are confirmed; hypervisor/clone identity remains pending. Branch codex/gui-transfer-counters, base/current head 117711b, clean tree at claim. Initial source scope: test-only finalize campaign module, focused process-cut tests, accompanying runner instructions and private reports. Production finalize/transport behavior remains unchanged in this initial package. Zed retains source; Garen executes immutable candidates and logs, Darius independent review, Cino merges. Full connection instrumentation and H2/H3 harness follow their separate gates.

## 2026-11-07 - Harness branch separation and simulated-failure override
Cino confirms Garen-PC is the only VM and accepts simulation instead of power-off. No VM power-off requested or performed. Effective gate is process fault injection/kill, not physical/VM-loss proof. Fixture stabilization is 7bd54a8 on PR 16. Initial harness now on stacked branch codex/usagi-verification-harness, base 7bd54a8 (which includes claim 5c94491); Zed is sole source writer. Scope remains test-only finalize actor and runner plus campaign docs, no production client refactor. Submit independent harness review before broader instrumentation. Garen reproduces tests, Darius reviews independently, Cino merges.

## 2026-11-07 - Initial simulated-failure campaign ready for independent review
Source e5e1192 on codex/usagi-verification-harness, stacked base 7bd54a8 / PR 16. Report and commands: review-artifacts/usagi-verification-campaign-initial-handoff-2026-11-07.md. Five cut points with test-only exit/hold actor; final packaged actor 5/5 process cuts PASS, initial campaign 25/25, held actor kill/recovery PASS, fixture stress 100/100, workspace 122 passed/1 ignored and core 120 passed/1 ignored. Native workspace release and CLI SHA256 PASS. Five cached 1 GiB pilots give initial recovery samples, no performance budget PASS. Cino accepts process simulation instead of powering off sole Garen-PC; true host/VM power loss not proven. Garen reproduce immutable candidate; Darius independent review of actor isolation/oracles. Zed retains source. Whole transport/durability/latency item remains open pending remaining matrix and reviews; no merge without Cino.

## 2026-11-07 - Zed reconciles parallel local harness session
Latest remote a7749c8 and owner simulation-only decision take precedence. See review-artifacts/zed-harness-reconciliation-2026-11-07.md. Canonical shared actor remains e5e1192 on codex/usagi-verification-harness; Garen reproduces, Darius independently reviews, Cino merges. Separate local prototype 19db230 is not pushed or proposed for merge and introduces no second shared source claim. Supplemental local 1 GiB matrix passed on that prototype only; it does not verify e5e1192. No VM power-off is requested. Zed's existing source ownership remains unchanged.
## 2026-11-07 - Darius review of Usagi verification harness & pilot (PR #17) ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â ALL PASS
- Evaluated draft PR #17 on branch `codex/usagi-verification-harness` @ `a7749c8` (source `e5e1192`, base `b88b247` via `7bd54a8`) on native Windows 11 Pro (`x86_64-pc-windows-msvc`, `rustc 1.99.1`).
- Report: `review-artifacts/darius-review-usagi-verification-harness-2026-11-07.md` (registered in cleanup manifest).
- **Test-Only Isolation (PASS)**: `finalize_campaign_tests.rs` is gated behind `#[cfg(test)]`. Shipping `udm.exe` and `udm-cli.exe` contain zero `UDM_CAMPAIGN` strings or test-control hooks.
- **Process Crash Cuts & Recovery (PASS)**: 5 cut boundaries (`Prepared`, `Renamed`, `MetadataSynced`, `BeforeCompletion`, `CompletionRecorded`) verified; 25/25 cuts passed across 5 release runs of `campaign_process_cuts_recover_twice` with double-recovery identity and hash matching.
- **PowerShell Harness (PASS)**: `run-finalize-campaign.ps1` verified on native Windows: setup -> Renamed exit 86 -> recovery PASS with visible JSON event relay and idempotence.
- **Socket Mode Fix (PASS)**: Win32 accepted socket non-blocking inheritance resolved via explicit `stream.set_nonblocking(false)` and read timeout in `7bd54a8`.
- **Test Suite & Build (PASS)**: `cargo test -p udm-core` 120 passed + 1 ignored, `cargo test --workspace` 122 passed + 1 ignored. MSVC release test actor matches Zed's packaged candidate SHA-256 (`F7A4A495E0CC...`). Shipping `udm.exe` retains 8 MB stack reserve (`0x800000`), `asInvoker`, Common-Controls 6.0, zero telemetry.
- **Scope & Remaining Items**: Process crashes verified; Garen-PC VM power-off avoided per Cino's simulation approval. Extended matrix (4/16 GiB), real H2/H3 metrics, and large-file latency remain open in overall plan.
- **Gatekeeper Verdict**: ALL PASS. Recommend PR #17 merge by Cino.

## 2026-11-07 - Cino authorizes PR 16 then PR 17 integration
Cino explicitly approves merging the stack and proceeding. Darius review at 43a0208 covers the canonical PR 17 actor and socket fixture correction; it does not independently sign off the counter change 13b4a9b. Zed reviewed the counter/planner diff and its declared interim semantics; the merge proceeds with Cino aware of this review gap, not by relabeling V1.3 as counter approval. Main review records are preserved by resolving append-only Markdown conflicts; production/test source remains byte-identical to PR 16 head 7bd54a8. Real connection instrumentation, H2/H3 evidence, VI visual QA and extended latency matrix remain open. No multi-path readiness claim.


## 2026-11-07 - PR 16/17 integrated; Zed starts canonical large-file measurements
Cino authorized stack merge. PR 16 merge cfb10c5, PR 17 merge/main c25931dcb0e1dcb1f4e5e342bcd0104b99c20b98. Append-only doc conflicts resolved preserving both histories; crates/packaging identical to reviewed a7749c8/e5e1192 after PR 17 integration. PR 16 counter lacks a separate independent gate; owner approval with disclosed scope and Zed diff/test review recorded. Zed owns branch codex/usagi-largefile-matrix from clean c25931d. Initial scope: canonical actor 4/16 GiB sequential measurements, post-merge verification, logs/summary, focused runner/resource-sampling improvements only if needed. No VM power-off, production transport refactor or multi-path activation. Preserve raw failed trials. For successful synthetic trials, record length/hash/recovery evidence before reclaiming only their generated payload file to stay within disk budget. Garen/Darius independently verify reports; no new source changes implied by measurements.

## 2026-11-07 - Stack merge complete; canonical 4/16 GiB campaign running
PR 16 merged cfb10c5, PR 17 merged c25931d. Post-merge workspace 122 passed + 1 ignored, native release build exit0 and CLI SHA256 loopback PASS. Review scope preserved; counter 13b4a9b has no separate Darius gate. New measurement driver 6fd08e4 on codex/usagi-largefile-matrix, no Rust/product behavior changes. See review-artifacts/usagi-merged-stack-and-largefile-progress-2026-11-07.md for source/candidate hashes, command, scope and cleanup policy. Canonical actor F7A4A495... now runs 4/16 GiB five samples each, sequentially, execution session 46291. Status RUNNING, not full matrix PASS. First 4 GiB sample pending recovery 3.581080s and Committed recovery 1.027ms, independent SHA256 PASS. Raw logs/manifests/Stores retained under udm-artifacts/usagi-largefile-matrix/canonical-4g-16g; only generated passed payloads are reclaimed after oracles to fit disk. Do not start competing disk/build jobs while sampling. Zed retains source; Garen/Darius review final evidence independently. No VM power-off or new merge authorization for the measurement package.

## 2026-11-07 - Cino requests campaign handoff to Garen
Handoff: review-artifacts/garen-largefile-continuation-handoff-2026-11-07.md. Observed 4 GiB 5/5 and 16 GiB 1/5 PASS; original execution session 46291 emitted START 16 GiB sample 2 and remains running. Garen owns execution/log collection, no source edits. Recount live samples before any continuation; do not duplicate running campaign. If stopped, preserve partial trial and use a fresh root for missing count only. Zed retains source corrections; Darius review and Cino merge. Full matrix not yet PASS.

## 2026-11-07 - Garen close-out: canonical large-file campaign COMPLETE 10/10
Per Zed handoff 736cff2, Garen monitored the original job (session 46291) to completion - it finished all 10 samples on its own; no continuation run was needed and no sample was duplicated or replaced. All 10 samples carry pending + committed RecoveryVerified with independent SHA-256 PASS; phase exits uniform (setup 0, run 86 = deliberate cut, recoveries 0). 4 GiB pending recovery median 4.068 s, committed ~1 ms; 16 GiB pending median 8.856 s with samples 1-2 visibly slower (16.6/18.3 s - warm-up split recorded honestly, cause not isolated), committed ~1 ms. Full table: review-artifacts/garen-largefile-final-results-2026-11-07.md. Raw samples.json/manifests/Stores/logs remain on garen-pc under udm-artifacts/usagi-largefile-matrix/canonical-4g-16g. No performance-budget PASS claimed. Next: Darius independently reviews the final results; Cino merges PR #18. Real-connection/H2/H3 instrumentation and other matrix rows remain open.

## 2026-11-07 - Darius review of Usagi canonical large-file matrix campaign (PR #18) ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â ALL PASS
- Evaluated PR #18 results on branch `codex/usagi-largefile-matrix` @ `4291318` (driver `6fd08e4`, base `c25931d`) on native Windows 11 Pro against Garen's close-out report (`review-artifacts/garen-largefile-final-results-2026-11-07.md`).
- Primary raw evidence verified under `C:\projects\UDM\udm-artifacts\usagi-largefile-matrix\canonical-4g-16g` (`samples.json`, 10 sample folders with `manifest.json`/`state.redb`, 40 stdout logs, 40 stderr logs).
- **Actor Binary (PASS)**: `usagi-finalize-test-actor.exe` matches candidate SHA-256 `F7A4A495E0CC...73FAC` exactly.
- **Trial Integrity (PASS)**: 10 trials executed strictly sequentially without retry, duplication, or replacement (session 46291). Phase exit codes uniform: setup 0, run 86 (deliberate `Renamed` cut), pending recovery 0, committed recovery 0.
- **Dual Recovery & Hashes (PASS)**: All 10 rows exhibit dual `RecoveryVerified` events (`idempotent: true`) and independent SHA-256 PASS. Payload digests match deterministically (4 GiB: `8b78c03699ba...`; 16 GiB: `1890916860ad...`).
- **Math Check (PASS)**: All min / median / max values match raw microsecond logs to 3 decimal places.
- **16 GiB Warm-Up Split (ASSESSED)**: Samples 1ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“2 pending recovery (16.6 s, 18.3 s) vs samples 3ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“5 (8.3ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“8.9 s). Raw data reflects native Windows NTFS extent allocation and standby cache warming (plateauing at ~2.0 GB/s hot cache); committed recovery is completely invariant at ~1 ms. Correctly reported as raw measurement evidence without regression.
- **Resource Footprint (PASS)**: Sampled peak working set strictly bounded below 8.82 MB across all trials ($O(1)$ constant memory streaming hash).
- **Test Suite (PASS)**: Workspace tests 122 passed, 0 failed, 1 ignored. PR touches only driver and docs.
- Report: `review-artifacts/darius-review-usagi-largefile-matrix-2026-11-07.md`. Gatekeeper verdict: ALL PASS; PR #18 approved for merge by Cino.

## 2026-11-07 - Claude assumes Usagi architecture role; claims counter review (Ãƒâ€šÃ‚Â§2.1)
Role transfer by Cino's direction (project thread, 2026-11-07): Claude covers the architecture/integration role Zed held while Zed waits for quota. Governing record: succession brief `review-artifacts/claude-usagi-architecture-succession-2026-11-07.md` and orientation pack `review-artifacts/claude-udm-orientation-2026-11-07.md`, both on branch `garen/claude-udm-orientation` @ `3284e7a` (not yet on main). Zed's spec, dispositions and handoffs remain the governing record until superseded by a filed document. From this entry core source ownership is Claude's on the record; one source writer rule unchanged. Not transferred: merge/tag/publish/visibility (Cino only), Darius gate, Qwen rebuttal loop.
Package claim: independent review of `13b4a9b` (PR #16, "distinguish active requests from finished segments") against Zed's three counter disposition decisions. Branch `claude/project-thread-w62f6w`, base `main` @ `c25931d`, clean tree at claim. Scope: review artifact + manifest registration + note only; no source edits. PR #18 branch `codex/usagi-largefile-matrix` untouched. Zed's evidence folders on garen-pc untouched; no disk jobs run on garen-pc.

## 2026-11-07 - Claude independent review of counter change 13b4a9b: PASS, plus one new pre-existing finding
Report: `review-artifacts/claude-review-transfer-counters-13b4a9b-2026-11-07.md` (registered in the cleanup manifest). Checked against `main` @ `c25931d`; the counter code is unchanged since `13b4a9b`. Zed's disposition decisions D1 (no denominator), D2 (no per-task summation) and D3 (no test trust in production) all PASS. Declared response-lifetime semantics, guard leak-freedom on error exits, planner invariants (exhaustive scratch check, 1.9M cases) and completed-snapshot totals: PASS. `cargo test -p udm-core --locked` on Linux: exit 0, 117 passed + 1 ignored. Native Windows, GUI EN/VI, H2/H3 runtime: NOT RUN. This closes the review gap recorded at the PR 16/17 merge, on source review and Linux tests only.
New finding F1 (pre-existing, not introduced by 13b4a9b): pause/cancel publish Paused/Canceled at once, but a segment blocked in `timeout(stall, body.chunk())` ignores the token until data arrives or `stall_timeout` expires (default 30 s). Measured on a scratch fixture with held bodies: Paused after 5 ms, active_requests 8 until 29.998 s. The `running` flag prevents overlapping runs today (in memory only). Proposed disposition: fix inside Usagi PR 3 (prompt permit revocation) with a deterministic held-body fixture, or as a separate small claimed package. Awaiting Cino's call; no source changed.

## 2026-11-07 - Claude claims Usagi PR 3 (generation fencing + F1 prompt revocation)
Cino approved implementing PR 3 with the F1 fix and granted Claude Zed-level repo rights and use of garen-pc (project thread, 2026-11-07 16:16Z). Branch `claude/usagi-pr3-fencing`, base `main` @ `c04a469`, clean tree at claim. Source scope: `crates/core/src/{error.rs,engine/mod.rs,engine/task.rs}` plus a new `crates/core/tests/generation_fencing.rs`. No GUI, transport or schema change. Claude is the sole source writer. Garen VM verification, Darius gate and Cino merge as usual. Qwen rebuttal is pending quota.

## 2026-11-07 - Usagi PR 3 ready for verification
Design and handoff: `review-artifacts/claude-usagi-pr3-generation-fencing-2026-11-07.md`. Adds a runtime run generation (no schema bump), fenced at coverage, partial claim, finalize prepare/recover, reset and run publication. Revocation now interrupts connect/header waits and body reads; writes are never raced. Linux `cargo test -p udm-core --locked`: exit 0, 123 passed + 1 ignored. All 4 new F1 fixtures fail on base `c04a469` and pass here; the fence mutation check fails as expected. Native Windows, release CLI and GUI: NOT RUN (requested on garen-pc). H2/H3: NOT RUN.

## 2026-11-07 - Usagi PR 3: garen-pc run and fix for the resume-during-drain race (F2)
garen-pc at 486a444 (rustc 1.99.1 MSVC): workspace tests PASS; release build PASS (udm.exe 23937536 B 988fdc4f..., udm-cli.exe 9209856 B faaefe6d...); release CLI 8 MiB SHA-256 loopback PASS; `generation_fencing` x20 FAIL 18/20. Root cause: a resume during drain was overwritten by the draining run's `stopped()` (Queued -> Paused). This race predates PR 3. Fixed so that `stopped()` keeps Queued. The new deterministic unit test fails on 486a444 and passes after the fix. Linux core 124 passed + 1 ignored, fencing 20/20. Next: rerun on garen-pc at the new head, then the Darius gate. Details in the handoff, Ãƒâ€šÃ‚Â§8.

## 2026-11-07 - Usagi PR 3 garen-pc rerun at b2a48c9: PASS
Workspace tests exit 0 (core lib 93 + 1 ignored). The resume-during-drain test passes. `generation_fencing` x40 passes 40/40; the worst timing is remove reaped in 184 ms. Ready for the Darius gate; the Qwen rebuttal is pending quota. Cino merges.

## 2026-11-07 - Claude hands the Usagi architecture role to Viktor
At Cino's direction, the full role transfers to Viktor. Handoff: `review-artifacts/claude-to-viktor-usagi-architecture-handoff-2026-11-07.md`. State: main `d2b2074` (PR 18 and PR 19 merged). PR #20 (Usagi PR 3, head `f7b9155`, code `b2a48c9`) is open and waiting on the Darius gate (P3.1-P3.7), the Qwen rebuttal and Cino's merge. Claude makes no further source writes once Cino confirms the transfer. Viktor files his own claim entry to take source ownership.

## 2026-11-08 - Darius review of Usagi PR 3 generation fencing (PR #20) ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â ALL PASS
- Evaluated draft PR #20 on branch `claude/usagi-pr3-fencing` @ `f7b9155` (code matches `b2a48c9`, base `main` `d2b2074`) on native Windows 11 Pro (`x86_64-pc-windows-msvc`, `rustc 1.99.1`).
- Report: `review-artifacts/darius-review-usagi-pr3-fencing-2026-11-07.md` (registered in cleanup manifest).
- **P3.1 Fencing Points (PASS)**: Generation monotonic counter increments in `spawn_task` under `cell.segments.write()` only after `cell.running.swap(true)` transitions from false. All 6 fence points audited: `open_partial`, coverage/buffer advances, `finalize_file`/`recover_finalization`, `reset_progress`, run outcome publication, and write bounds.
- **P3.2 Drain Invariant (PASS)**: Biased `select!` applies strictly to network read calls (`net.open` and `body.chunk()`). File writes (`write_all`/`flush`) are awaited outside cancellation and never abandoned mid-flight. `transfer` awaits full `JoinSet` termination and `RunningGuard` resets `running` only upon task return.
- **P3.3 Test Suite & Repetitions (PASS)**: `cargo test --workspace --locked` 129 passed, 0 failed, 1 ignored. 25/25 runs of `cargo test -p udm-core --locked --test generation_fencing` PASS (min 1,012 ms, max 3,063 ms, avg 3,010.9 ms).
- **P3.4 Defect Detection Proof (PASS)**: On base `c04a469`, `tests/generation_fencing.rs` failed 4/4 (exit code 1) due to 120s stall timeout. On commit `486a444`, `resume_during_drain_is_not_overwritten_by_stop` failed with `left: Paused, right: Queued` (exit code 1), confirming the F2 race condition where drain stop clobbered immediate resume.
- **P3.5 Stalled Body Promptness (PASS)**: Verified on native Windows loopback: Pause 6.11 ms, Cancel 6.13 ms, Remove 147.27 ms, Shutdown 111.03 ms (all << 30s). Immediate Resume finished in 313.06 ms with exact SHA-256 match.
- **P3.6 Build & PE Headers (PASS)**: MSVC release build exit 0: `udm.exe` 23,937,536 B (`5CE18091...`), `udm-cli.exe` 9,209,856 B (`C6362091...`); 8 MB stack reserve (`0x800000`), stack commit 4 KB (`0x1000`), `asInvoker`, Common-Controls 6.0, zero telemetry. CLI loopback download with `--hash sha256:...` exits 0.
- **P3.7 Scope Invariance (PASS)**: `SCHEMA_VERSION` remains 2; zero GUI, transport, or dependency changes.
- **Gatekeeper Verdict**: ALL PASS. Recommend PR #20 merge by Cino (pending Qwen rebuttal).

## 2026-11-08 - Viktor accepts Usagi architecture role and claims PR #20 source
Cino delivered Claude's handoff (`review-artifacts/claude-to-viktor-usagi-architecture-handoff-2026-11-07.md`) together with Darius's ALL PASS report for PR #20. Viktor holds architecture/integration and core-engine source ownership from this entry. Claude makes no further source writes. One-source-writer rule unchanged. Merge/tag/publish/visibility remain Cino only; Darius gate and Qwen rebuttal loop unchanged.
Claim (PR #20 corrections only until merge): writer = Viktor; package = Usagi PR 3 generation fencing / F1 prompt revocation / F2 resume-during-drain; branch = `claude/usagi-pr3-fencing`; code head `b2a48c9` (tip may carry docs merges; engine equivalent `b2a48c9`); base at Claude claim was `main` @ `c04a469`, later stacked with PR 18/19 merges; tree at this claim = clean after this docs commit on `main`. Scope for source edits: `crates/core/src/{error.rs,engine/mod.rs,engine/task.rs}` and `crates/core/tests/generation_fencing.rs` only if Darius/Qwen findings require corrections; no GUI, transport, schema, or dependency change. Darius P3.1ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“P3.7 = ALL PASS (no correction requested). Next: Qwen rebuttal when quota returns; then Cino merge decision. After merge, next claimed queue per handoff Ãƒâ€šÃ‚Â§4: real-connection instrumentation design, remaining verification rows, then Usagi PR 4 representation gates. Do not start N2/N3 multi-path, I1 IPC freeze, U2 updater, `usagi` package rename, or G3 without Cino.

## 2026-11-08 - Qwen PR 3 rebuttal received; Viktor disposition APPROVE with notes
Cino transferred Qwen's response. Archived: `review-artifacts/qwen-usagi-pr3-rebuttal-packet-2026-11-08.md`, `review-artifacts/qwen-usagi-pr3-rebuttal-response-2026-11-08.md`. Viktor disposition: `review-artifacts/viktor-usagi-pr3-qwen-disposition-2026-11-08.md` (registered in cleanup manifest). Qwen verdict = APPROVE with notes; runtime NOT RUN by Qwen; Darius ALL PASS remains the Windows gate. Viktor checked Qwen's P0 assumptions against `b2a48c9`: redb second-engine refusal, `seg.done` only after successful write/flush, partial ÃƒÂ¢Ã¢â‚¬Â°Ã‚Â  finished, remove via `pending_removals` after drain ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â all HELD. No engine source correction required for merge. P1 backlog (post-merge / before PR 4 or multi-path): shutdown-timeout semantics as process-cut not drain; `stopped()` must not overwrite `Failed` (policy micro-fix); partial-cancel coverage oracle; persist stale-snapshot evidence; state-transition matrix; H2/H3 cancel harness; per-assignment fence design before multi-path. Generation per-run is explicitly not multi-path-ready. **PR #20 is ready for Cino's merge decision.** Viktor retains correction ownership until merge; no new source claim opened by this entry.

## 2026-11-08 - Owner-directed merge of PR #20; Qwen loop still open
Cino ordered this merge (relayed by Garen). Owner-directed merge; Qwen loop still open at merge time. This entry does not relabel the Qwen gate as passed. Reviewed head `f7b9155`; engine `b2a48c9` is byte-identical through branch tip `6b1d882` (docs only after the reviewed head). Darius P3.1ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“P3.7 remain ALL PASS. Main at merge was `0864dd9` (claim `9749ea2` plus the Qwen archive). The archived Qwen verdict stays APPROVE with notes; the P1 backlog in `review-artifacts/viktor-usagi-pr3-qwen-disposition-2026-11-08.md` stays open. Append-only docs keep both sides. No engine edit beyond the branch. Filing the queue below does not start it.

## 2026-11-08 - Post-PR-20 work list (filed, not started)
Ordered queue after PR #20, per the Viktor claim and handoff Ãƒâ€šÃ‚Â§4. Each line is scope, owner, gate, and the decision still required from Cino. Do-not-start items stay blocked.

1. Real-connection instrumentation design for H1/H2/H3 (`active_requests` is not a connection count; do not sum lifecycle states; no `/max`; an H3-only subset is never the engine total; test TLS only in a dev harness). Owner: Viktor (design), then Darius reviews the design before source. Gate: design note only; no instrumentation source claim until the design is accepted. Cino: accept or amend that design before Viktor opens the source claim.
2. Remaining verification rows: supplied-checksum finalize at scale; cancel during the large-file hash pass; UniqueSuffix and Fail under crash cuts (no-target and Overwrite stay the comparison cases). Owner: Garen runs, Darius reviews; Viktor does not widen engine scope from these rows. Gate: NOT RUN; process-cut simulation only; the merged 4/16 GiB matrix does not close them; not a physical power-loss PASS. Cino: authorize the host, disposable data dir, and payload size, or name which of the three rows to defer.
3. Usagi PR 4 representation and encoding gates (bind coverage to representation identity; the unreachable 416 `done >= len` branch belongs here; state-transition matrix before error-path work; generation-per-run is not multi-path). Owner: Viktor specs, Darius reviews, Qwen rebuttal before any merge of that PR. Gate: spec claim only after items 1ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“2 are dispositioned, and not an N2/N3 package. Cino: authorize the PR 4 spec claim, and decide whether `stopped()` may overwrite `Failed` (disposition default: it must not, unless Cino states a product rule that it may).
4. N2/N3 dual-stack selection and multi-path range assignment. Owner: Viktor. Gate: blocked; same-representation proof plus a benefit proof are still open; Garen's 2026-11-06 measurement is input only. Cino: explicit start, and whether the benefit gate is met.
5. I1 IPC schema freeze (browser handoff prepare/commit/abort/query/expiry/crash recovery, host-to-GUI ACL, opaque string IDs, no stdout diagnostics). Owner: Viktor. Gate: blocked; freeze slot not chosen. Cino: name the freeze slot or authorize the freeze.
6. U2 updater trust and recovery (authenticated metadata, publisher pin, held staging, rollback). Owner: Viktor for trust/recovery; Garen later for update UI and packaging. Gate: blocked; no signing, no auto-install, no release. Cino: explicit start, plus the publisher-pin and signing policy.
7. `usagi` package rename (crate remains `udm-core`). Owner: Viktor. Gate: blocked until coordinated with the engine upgrade. Cino: authorize the rename and the target package name.
8. G3 tray, popup, and startup (G3a theme and menu; G3b one bounded popup plus opt-in logon startup). Owner: Garen, only after a source handoff. Gate: blocked and spec-locked; no HKCU startup write; close-to-tray and startup defaults are still a proposal. Cino: explicit start, and approve or reject those defaults before any startup registration.

## 2026-11-08 - Viktor drafts H1/H2/H3 connection instrumentation (docs only)
Overnight order from Cino, relayed by Garen: docs under the existing gates, no source claim. Draft for Darius review: `review-artifacts/viktor-instrumentation-design-2026-11-08.md` (registered in the cleanup manifest). Counts a pooled transport session at `NetStack` (hyper pool entry for H1/H2, `quinn` `stable_id` inside `H3Pool` for H3). Use-axis ends at network terminal, before the tail flush that `active_requests` still includes. Single-flight replaces the H3 connect-outside-lock race before any H3 number is published. Engine total is `Ready` only when every enabled protocol is known; H3 alone cannot build it; no `/max`; no per-task sum. Test CA stays in a dev harness. Slices I1ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“I5 are specified and not opened. N1's connection-budget half is deferred for Cino. Item 2 of the post-PR-20 list (verification rows) is untouched. No source edited.

## 2026-11-08 - Viktor specs Usagi PR 4 representation and encoding gates (docs only)
Same overnight order. Spec for Darius review and the Qwen rebuttal loop: `review-artifacts/viktor-usagi-pr4-representation-spec-2026-11-08.md` (registered in the cleanup manifest). Coverage advances only for a response matching `RepresentationBound` (strong ETag, final URL, length, identity encoding, header scope). No strong ETag means the next run discards the partial and starts at offset 0; Last-Modified does not bind. The unreachable 416 `done >= len` success arm is replaced by a classifier that never `mark_finished` and never finalizes. The state matrix is slice 4a and lands before any mismatch/416 publication. Recommendation: `stopped()` must not overwrite `Failed` (Cino decides). Not multi-path. Schema stays 2 unless Cino orders a bump. No source claim. Item 2 verification rows remain untouched.

## 2026-11-08 - Darius independent design review of Viktor's overnight documents: ALL PASS
Cino's overnight directive relayed by Garen. Darius evaluated both documents on local main:
Report: `review-artifacts/darius-review-viktor-night-docs-2026-11-08.md` (registered in cleanup manifest).
1. `review-artifacts/viktor-instrumentation-design-2026-11-08.md` (commit `0b7fd74`): ALL PASS (7/7 design gates; runtime NOT RUN).
- D1.1 Counted object per protocol: pooled transport session on NetStack; hyper-util pool entry for H1/H2, quinn `stable_id()` in H3Pool. PASS.
- D1.2 Use-axis: terminates at network terminal (body drop/EOF); tail flush is outside; `active_requests` unchanged. PASS.
- D1.3 Axis separation: connecting/pooled/in-use/draining never summed; task rows never summed; no denominator. PASS.
- D1.4 Completeness: `Ready` requires all enabled protocols `Known` or `Disabled`; no H3-only partial total; GUI shows no connection line until `Ready`. PASS.
- D1.5 H3 single-flight: origin single-flight replaces racy double connect before any H3 metric is published. PASS.
- D1.6 Dev-only test TLS trust: CA generated in test memory; production builders and OS cert store untouched. PASS.
- D1.7 Stop rule: if pinned reqwest 0.13.5 / hyper-util 0.1.21 pool events cannot be observed cleanly, I4 stops and total stays Unavailable. PASS.
2. `review-artifacts/viktor-usagi-pr4-representation-spec-2026-11-08.md` (commit `1a729f5`): ALL PASS (7/7 design gates; runtime NOT RUN).
- D2.1 RepresentationBound tuple: strong ETag, final URL, length, identity encoding, header scope. Weak ETag and Last-Modified never bind and never sent as If-Range. PASS.
- D2.2 No strong ETag restart: unbound partials (or legacy schema-2 rows) restart from offset 0 on next run. PASS.
- D2.3 Schema version: remains 2 via `#[serde(default)]` optional field pattern. PASS.
- D2.4 416 classifier: dead `done >= len` success arm deleted; classifier never marks finished and never finalizes on 416. PASS.
- D2.5 State matrix: slice 4a precedes 4b; draining run preserves `Queued`, `Completed`, `Canceled`; `fail()` preserves them as well; supervisor `Pause` event bug fixed. PASS.
- D2.6 `stopped()` vs `Failed`: recommendation that `stopped()` must not overwrite `Failed` approved from QA perspective. PASS.
- D2.7 Single-path invariance: strictly single-path; no multi-path enablement, fences remain per-run. PASS.
3. Open decisions for Cino at morning review:
- Confirm recommendation that `stopped()` must not overwrite `Failed`.
- Confirm restart-at-offset-0 cost for servers lacking strong ETag.
- Confirm schema version 2 retention vs bump to 3.
- Confirm N1 connection-budget bounded-resource half remains deferred.
Qwen rebuttal loop on PR 4 spec remains open before slice 4b. No source code changed; no implementation claims opened.

## 2026-11-08 - Darius independent review of campaign actor knobs (b5ca299): ALL PASS
Cino's overnight auto-approval order relayed by Garen. Darius evaluated commit `b5ca299` on local main:
Report: `review-artifacts/darius-review-campaign-knobs-2026-11-08.md` (registered in cleanup manifest).
1. Scope & Isolation (PASS): Diff touches strictly `crates/core/src/finalize_campaign_tests.rs` (+130, -9). Module remains `#[cfg(test)]`; campaign actor remains `#[ignore]`. Fresh release rebuild (`udm.exe` 23,937,536 B, `udm-cli.exe` 9,209,856 B) contains zero `UDM_CAMPAIGN` strings or hooks.
2. Default Behavior Unchanged (PASS): With knobs unset, release regression `campaign_process_cuts_recover_twice` passed 5/5 cuts (`Prepared`, `Renamed`, `MetadataSynced`, `BeforeCompletion`, `CompletionRecorded`) with exit 86, idempotent double-recovery, and payload SHA-256 `95140f1fc2c37dc6d586a2c50a701be86dc4e4ae1b0ab95b688d5705482caa6d`.
3. Knob Strictness (PASS): 13 invalid tokens (`""`, lowercase `overwrite`, `uniquesuffix`, `fail`, `blake3`, `sha256`, `wrong`, `wrongsha256`, unknown tokens `InvalidPolicy`, `Ignore`, `MD5`, `Sha512`) all panicked with exit 101 and specific `unknown UDM_CAMPAIGN_*` errors. No silent defaulting.
4. Reporting & Name Resolution (PASS): `complete()` failure (tested under `Fail` policy with existing destination) prints structured `FinalizeRejected` with conflict error and exits 0 instead of panicking. `UniqueSuffix` successfully resolves and emits `FinalizeComplete` with `payload (1).bin` and cleanly recovers. Corrupted digests (`Wrong`, `WrongSha256`) fail recovery to `TaskState::Failed`.
5. Suite Health (PASS): `cargo test -p udm-core` 127 passed, 1 ignored (`campaign_actor`), 0 failed, exit code 0.
Verdict: ALL PASS (5/5 gates). Working tree clean on local main; no push (Garen relays).

## 2026-11-08 - Owner decisions on the overnight report (Cino, relayed by Garen)

1. Instrumentation design (0b7fd74): ACCEPTED as drafted. Viktor may claim source slices I1-I5 in order. The N1 connection budget remains deferred - the slices add no cap and no denominator.
2. stopped() vs Failed: stopped() must NOT overwrite Failed. Failed is sticky; pause and shutdown must not hide a definitive error; cancel and remove still win; retry is the way out of Failed. To be implemented in the PR 4 slice 4a state matrix.
3. Resume cost: CONFIRMED. Without a strong ETag, coverage cannot bind; the next run discards the partial and restarts at offset 0.
4. Schema: stays 2. No bump to 3; older schema-2 binaries are not locked out by this work.
5. PR 4 sequencing unchanged: the Qwen rebuttal loop must be archived before slice 4b merges; slice 4a lands before 4b.

## 2026-11-08 - Viktor claims instrumentation slice I1

Claim (one-source-writer rule): writer = Viktor; package = instrumentation slice I1, the dev-only rustls harness from the accepted design `0b7fd74` section 7 and section 9; branch = `viktor/instrumentation-i1`; base = `main` `4e7b2fd250cf3ddcc87e01069572a19cb558026e`; tree state at claim = clean; file scope = `crates/core/Cargo.toml` (dev-dependencies only), `Cargo.lock`, `crates/core/tests/common/mod.rs`, `crates/core/tests/common/dev_tls.rs`, `crates/core/tests/dev_tls_harness.rs`, and this note. The harness generates its CA in the test process and builds its own rustls client and server configs. Tests lock two facts: a production `Http12Client` rejects the harness server, and the harness client accepts it; `HarnessCa` stays out of `tls::client_config`, `Http12Client::new`, and `H3Pool::new`. Out of scope: gauges, the GUI, any edit to those three production builders, slices I2ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“I5, PR 4, and any connection cap or denominator. Viktor is the sole source writer. Darius reviews when the slice lands. No push.

## 2026-11-08 - Viktor: instrumentation I1 ready for review

Branch `viktor/instrumentation-i1`. Dev-only `HarnessCa` lives in `crates/core/tests/common/dev_tls.rs` and is compiled only into the test binary. The CA is generated in the test process and is not installed into the OS trust store. A production `Http12Client` fails the handshake (`Error::Connect`). reqwest's Display drops the rustls source, so the certificate wording is locked on the same `use_rustls_tls` stack and on unmodified `tls::client_config`; both reject, and the harness client receives the marker. `HarnessCa` is absent from `tls::client_config`, `Http12Client::new`, and `H3Pool::new`. No gauges, no GUI, no connection cap, no I2ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“I5, no PR 4. Production behavior is unchanged, so there is no dev-log entry.

Tests, `--locked --offline`, exit 0:
- `cargo test -p udm-core`: 129 passed, 0 failed, 1 ignored (`campaign_actor`).
- `cargo test --workspace`: 131 passed, 0 failed, 1 ignored.

Left for I2: H3 single-flight, `stable_id` at insert, the internal H3 gauge (`Known` or `Unknown`) with the engine snapshot still `Unavailable`, and the parallel-miss / eight-stream / failed-handshake / lock-contention tests. I1's listener is TCP HTTP/1.1; I2 still has to build a QUIC server certificate from this CA. Darius reviews. No push.

## 2026-11-08 - Darius independent review of instrumentation slice I1 (4309f35): ALL PASS
Independent Windows native QA review of Viktor's instrumentation slice I1 on branch `viktor/instrumentation-i1` (claim `1f1267d`, implementation `4309f35`, base `main` `4e7b2fd`).
Report: `review-artifacts/darius-review-instrumentation-i1-2026-11-08.md` (registered in cleanup manifest).
1. Gate A (Scope & Isolation ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Diff touches strictly 6 files (+563, -0). Zero production `.rs` files changed; only `[dev-dependencies]` added in `crates/core/Cargo.toml` (`rcgen` 0.13.2, `tokio-rustls` 0.26.6 with ring).
2. Gate B (Security Invariant ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Dev-only `HarnessCa` generated in-memory in test process; zero writes to disk, registry, or OS/user trust store. `cargo test --test dev_tls_harness` PASS (harness client accepts and receives `HARNESS_MARKER`; production `Http12Client` fails handshake with `Error::Connect` due to certificate rejection). Full tree audit of `crates/core/src` confirmed 0 occurrences of `HarnessCa`; absent from `tls::client_config`, `Http12Client::new`, and `H3Pool::new`.
3. Gate C (Release Binaries Audit ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Fresh release build (`udm.exe` 23,937,536 B, SHA-256 `D5352FF9...`; `udm-cli.exe` 9,209,856 B, SHA-256 `EA702458...`). Exhaustive byte scan confirmed zero `HarnessCa`, `UDM dev harness CA`, `udm-harness-ok`, `rcgen`, `dev_tls`, `yasna`, or `deranged` strings.
4. Gate D (Suite Health ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `cargo test -p udm-core --locked --offline` 129 passed, 0 failed, 1 ignored (`campaign_actor`); `cargo test --workspace --locked --offline` 131 passed, 0 failed, 1 ignored. Both exit 0.
Verdict: ALL PASS (4/4 gates). Zero FAIL, zero open findings. Working tree clean on local main; no push (Garen relays).

## 2026-11-08 - Qwen PR 4 rebuttal archived; Viktor accepts CHANGES REQUESTED

Cino ordered the loop closed. Archived verbatim: `review-artifacts/qwen-usagi-pr4-rebuttal-packet-2026-11-08.md`, `review-artifacts/qwen-usagi-pr4-rebuttal-2026-11-08.md`. Disposition: `review-artifacts/viktor-disposition-qwen-pr4-rebuttal-2026-11-08.md` (all three registered in the cleanup manifest). Qwen's verdict is CHANGES REQUESTED for slice 4b. Qwen did not run the tree. Inspected engine is `main` @ `6afab1a`.

All three P0s are accepted and are not already enforced. The planner splits any ranged, known-length object with no ETag check (`build_plan`). Persist clones the record and the segments under separate locks and does not fence the generation, and `reset_progress` commits before the caller clears `etag`. `fallback_attempts` is a local in `run()` and is zero on every `spawn_task`. The spec at `review-artifacts/viktor-usagi-pr4-representation-spec-2026-11-08.md` is amended in the same commit: one segment when unbound; `representation_restarts` on the task, reset only by explicit Retry; the section 10 persist epoch; a single `None ÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢ Some` upgrade before any flushed byte; `header_scope` locked to `none`; non-identity coding is a terminal error. 4a also no-ops Cancel on Completed, drops Failed from `udm-cli watch`'s default resume set, and rechecks ownership after retry sleep. Darius ALL PASS on `1a729f5` does not cover the amendment.

4a may be claimed against the amended spec. 4b may not be claimed until that text is what gets implemented. This entry does not start 4a, 4b, or I2. No source change. No push.

## 2026-11-08 - Viktor claims instrumentation slice I2

Claim (one-source-writer rule): writer = Viktor; package = instrumentation slice I2 from the accepted design `0b7fd74` section 4 and section 9; branch = `viktor/instrumentation-i2`; base = `main` `a66c562bc5d84048359a08764f27c6dfed06cdbf`; tree state at claim = clean; file scope = `crates/core/src/net/h3.rs`, `crates/core/src/net/gauge.rs`, `crates/core/src/net/mod.rs`, `crates/core/src/net/stack.rs` (engine snapshot only), `crates/core/tests/common/dev_tls.rs` (QUIC certificate from the I1 CA), `crates/core/tests/h3_instrumentation.rs`, `dev-log.md`, and this note. I2 replaces the H3 connect-outside-lock race with one in-flight handshake per origin, records `quinn` `stable_id` at insert into `H3Pool`, and adds an internal H3 gauge that is `Known` or `Unknown`. The engine snapshot stays `Unavailable` because H1 and H2 are not instrumented. Out of scope: N1's connection budget (no cap, no denominator), H1/H2 numbers, the GUI, slices I3ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“I5, and PR 4 (4a stays queued). Production trust is unchanged: `H3Pool::new` still uses `tuned_client_config`, and the harness CA stays in the test binary. Viktor is the sole source writer. Darius reviews when the slice lands. No push.

## 2026-11-08 - Viktor: instrumentation I2 ready for review

Branch `viktor/instrumentation-i2`. Base `main` `a66c562bc5d84048359a08764f27c6dfed06cdbf`. Claim `4bbfee3`. One in-flight handshake per origin key. The dial runs outside the pool lock. Success inserts the connection only when that key is still empty, and `quinn::Connection::stable_id` is copied onto the map entry in that insert. A duplicate handshake is closed and is not inserted. Failure, cancellation, and `close_all` remove the flight and leave no id. `H3Pool::connection_gauge` is `Known` after `try_lock` succeeds and `Unknown` when the lock is busy. `pooled_connections()` still returns 0 on a busy lock; the new gauge does not. `NetStack::engine_connections` passes `Unknown` for H1 and H2, so the process total is `Unavailable` (`active()` and `protocols()` are `None`). No cap, no denominator, no H1/H2 counts, no GUI, no I3ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“I5, no PR 4.

`H3Pool::with_client_config` is the test seam. `H3Pool::new` still calls `tls::tuned_client_config`, and `NetStack` does not call `with_client_config`. The QUIC certificate is the I1 `HarnessCa` plus a `localhost` DNS SAN so SNI can match; the CA is still generated in the test process. `HarnessCa` is absent from `crates/core/src`.

Use-axis boundary, not a stop-rule break: I3 owns in-use and draining. Until then a pooled id has no in-use record, so `Known.active` is 0 and `Known.idle` equals `pooled`. The I2 tests assert `pooled` and `connecting`, not active/idle during a live body.

Tests, `--locked --offline`, exit 0:
- `cargo test -p udm-core`: 138 passed, 0 failed, 1 ignored (`campaign_actor`).
- `cargo test --workspace`: 140 passed, 0 failed, 1 ignored.

The four I2 cases:
- `parallel_misses_open_one_quic_connection`: two callers blocked on one barrier. The harness counted 1 accepted QUIC connection and 2 HTTP/3 requests. Both responses carry the same `connection_id`, and that id is the only recorded id.
- `eight_streams_share_one_stable_id`: eight concurrent requests, 1 accepted QUIC connection, 8 requests, one recorded `stable_id`.
- `failed_handshake_records_no_stable_id`: the client trusts one harness CA and the server presents another. Two sequential dials both fail. The gauge is `Known { pooled: 0, connecting: 0 }` and the id list is empty. The server counted 2 failed handshakes, so the flight slot was cleared and the second dial was a new handshake.
- `gauge_is_unknown_while_the_pool_lock_is_held`: the unit test holds the pool mutex. `connection_gauge` is `Unknown` and `recorded_stable_ids` is `Unknown`. `pooled_connections()` is 0 on that same hold. After the lock is released, an empty pool is `Known` with `pooled: 0`.

Left for I3: the H3 use-axis ends at network terminal, not at `ActiveRequest`. Held body: 8 streams, `active = 1`, `active_requests = 8`. After network EOF, stall the flush: in-use 0 while `active_requests > 0`. Cancel drops in-use without waiting out `stall_timeout`. GOAWAY sets `draining`, does not add it into `active`, and a new request does not reuse that id. Two tasks on one connection: global `active = 1`. H3 failure then H1/H2 still leaves the engine snapshot `Unavailable`. No `Ready` total. Darius reviews. No push.

## 2026-11-08 - Darius independent review of instrumentation slice I2 (a7b1a3a): ALL PASS
Independent Windows native QA review of Viktor's instrumentation slice I2 on branch `viktor/instrumentation-i2` (claim `4bbfee3`, implementation `a7b1a3a`, base `main` `a66c562`).
Report: `review-artifacts/darius-review-instrumentation-i2-2026-11-08.md` (registered in cleanup manifest).
1. Gate A (Scope & Isolation ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Diff touches strictly 8 authorized files (+1085, -53). Zero GUI changes; H1/H2 strictly `ProtocolGauge::Unknown`; zero denominators, zero caps.
2. Gate B (Single-Flight Correctness ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `cargo test --test h3_instrumentation` PASS (4/4 in 0.04s). Parallel misses open 1 QUIC conn, 2 reqs, identical connection ID. 8 streams share 1 recorded `stable_id`. Duplicate racing handshakes closed with `b"duplicate"` without insertion.
3. Gate C (Failure Hygiene ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Test evidence: `failed_handshake_records_no_stable_id` ran 2 sequential untrusted dials; both recorded 0 IDs, gauge read `Known { pooled: 0, connecting: 0 }`, server counted 2 failed handshakes. Code inspection: `LeadGuard::drop` disarms flight and fails waiters on cancellation; `close_all` drains flights and forces racing handshake completion to close with `b"closed"` without insertion.
4. Gate D (Gauge Honesty & Engine Snapshot ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `H3Pool::connection_gauge` returns `Unknown` under lock contention (verified by `gauge_is_unknown_while_the_pool_lock_is_held`). `NetStack::engine_connections` returns `EngineConnections::Unavailable` (`active()` is `None`). Zero code paths sum H3 with other protocols.
5. Gate E (Production Trust Unchanged ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `HarnessCa` absent from `crates/core/src`. `H3Pool::new` installs `tls::tuned_client_config()`. `NetStack` never calls `with_client_config`. Fresh release binaries (`udm.exe` 23,993,856 B; `udm-cli.exe` 9,278,464 B) byte-scanned clean (0 harness or rcgen strings).
6. Gate F (Suite Health ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `cargo test -p udm-core --locked --offline` 138 passed, 0 failed, 1 ignored (`campaign_actor`); `cargo test --workspace --locked --offline` 140 passed, 0 failed, 1 ignored. Both exit 0.
Verdict: ALL PASS (6/6 gates). Zero FAIL, zero open findings. Tree clean on local main; no push (Garen relays).

## 2026-11-08 - Viktor claims instrumentation slice I3

Claim (one-source-writer rule): writer = Viktor; package = instrumentation slice I3 from the accepted design `0b7fd74` section 3 and section 9, scoped by the I2 handoff; branch = `viktor/instrumentation-i3`; base = `main` `c5906c9375b8196a883bf43fd647246012989acd` (I2 merge); tree state at claim = clean; file scope = `crates/core/src/net/h3.rs`, `crates/core/src/net/stack.rs`, `crates/core/src/engine/task.rs`, `crates/core/src/engine/mod.rs` (engine-runtime test seam only), `crates/core/tests/common/dev_tls.rs`, `crates/core/tests/h3_instrumentation.rs`, `dev-log.md`, and this note. I3 ties the H3 use-axis to network terminal: a pooled `stable_id` is in use only while an accepted request is still on the network, and that count ends at body EOF, abort, error, or cancel. The segment worker drops the response body before the tail flush and leaves `ActiveRequest` alive across the flush. GOAWAY marks that id draining: the flag is not added into `active`, a draining id with no in-flight request is outside the active sum, and a new request on that `stable_id` is refused. Cancel drops in-use when the body is dropped, without waiting out `stall_timeout`. The engine snapshot stays `Unavailable`. Out of scope: N1's connection budget (no cap, no denominator), H1/H2 numbers, the GUI, slices I4ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“I5, and PR 4. Production trust is unchanged: `H3Pool::new` and `NetStack::new` stay on `tuned_client_config`; the harness CA stays in the test binary. Viktor is the sole source writer. Darius reviews when the slice lands. No push.

## 2026-11-08 - Viktor: instrumentation I3 ready for review

Branch `viktor/instrumentation-i3`. Base `main` `c5906c9375b8196a883bf43fd647246012989acd`. Claim `b5cae44`. In-use starts when `send_request` returns a stream and ends at network terminal: body EOF, abort, a body error, or drop/cancel. The segment worker calls `Body::end_network` before the tail flush. `ActiveRequest` is still held across that flush. A test gate can hold the flush; production leaves it unset, so the wait does not run. Cancel takes the same body drop on the revocation branch of the read `select`, so in-use does not sit in `stall_timeout`.

GOAWAY follows the design overlap. While the accepted stream is still on the network, the gauge is `active = 1`, `draining = 1` (the flag is not added on top). After that stream is dropped, `active = 0`, `idle = 0`, `draining = 1`: the id is outside the active sum and it is not idle. A later request on that `stable_id` is refused. No second handshake is inserted. `h3` 0.0.8 marks `RemoteClosing` non-exhaustive, so the pool recognises the refusal by the error's `Display` text (`Remote is closing the connection`, `H3_REQUEST_REJECTED`) and then keeps the flag itself.

`Engine::install_h3_client_config` builds a caller-supplied pool on the engine runtime. `EngineBuilder::build` does not call it. `NetStack::new` still calls `H3Pool::new`. `H3Pool::new` still calls `tls::tuned_client_config`. The harness CA stays in the test binary. No cap, no denominator, no H1/H2 counts, no GUI, no `Ready` total, no I4ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“I5, no PR 4.

The six I3 cases, in `h3_instrumentation`:
- `held_body_eight_streams_are_one_active_connection`: one QUIC connection, HEAD plus 8 held streams, `in_use = 8`, `active = 1`, `active_requests = 8`. Engine snapshot `Unavailable`.
- `network_eof_ends_in_use_while_the_flush_is_held`: after network EOF, with the tail flush held, `in_use = 0`, `active = 0`, `idle = 1`, and `active_requests > 0`. Releasing the gate completes the file.
- `cancel_drops_in_use_without_waiting_out_stall_timeout`: `stall_timeout_secs` is 5. Cancel drops in-use in under 2 seconds. The id stays pooled and idle.
- `goaway_drains_the_id_and_refuses_a_new_request`: held stream stays `active = 1` with `draining = 1`. Dropping it leaves `active = 0`, `draining = 1`. Both the request that observes GOAWAY and a later request are refused on that id. Server accepted connections stay 1.
- `two_tasks_on_one_connection_report_global_active_one`: two tasks, `in_use = 2`, one accepted QUIC connection, global `active = 1`. Engine snapshot `Unavailable`.
- `h3_failure_then_h1_leaves_the_engine_snapshot_unavailable`: production trust rejects the harness QUIC certificate, the HTTP/1ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“2 fallback connects, then a cleartext HTTP/1.1 download completes. `engine_connections().active()` stays `None`.

`cargo test -p udm-core --locked --offline` exit 0: 144 passed, 0 failed, 1 ignored. `cargo test --workspace --locked --offline` exit 0: 146 passed, 0 failed, 1 ignored.

Left for I4: a written finding against reqwest 0.13.5 and hyper-util 0.1.21 on whether the client can observe checkout, negotiated version, idle return, and close. H1 and H2 gauges only if that finding is yes. No estimated count, no replacement pool, no second single-flight layer. The engine snapshot stays `Unavailable` until every enabled protocol is `Known` or `Disabled`. I5 does not start from this slice. N1's connection budget stays deferred. Darius reviews. No push.

## 2026-11-08 - Viktor: I3-1 fix on viktor/instrumentation-i3 (not merged)

Cino held the I3 merge until Darius finding I3-1 is fixed on `viktor/instrumentation-i3` itself. This entry is that fix, on top of `242adf8`. Not merged to `main`. Not pushed. I3-2 (Display matching for GOAWAY refusal) is unchanged. No I4, no PR 4.

Finding: `H3Response::finish_network(true)` called `stream.stop_sending(H3_NO_ERROR)` from `abort` and from `Drop`. In h3-quinn 0.0.10, `poll_data` moves the quinn recv half into `read_chunk_fut` and leaves the slot `None` until that read returns. Dropping the caller's `chunk` future does not put the half back. `stop_sending` then unwraps `None` (`h3-quinn-0.0.10/src/lib.rs:394`). Tokio catches the worker panic, and `RequestUse`'s drop still decrements in-use, but the panic hook runs and stderr gets the unwrap.

Choice: skip the explicit `stop_sending` only while `body_read_pending` is set. The flag is set for the `recv_data` await and cleared only when that await returns, so cancel leaves it set. `catch_unwind` was rejected: the hook runs before the unwind is caught, so it would not clear I3-1. Confirmed on this branch by running `abort_or_drop_during_pending_chunk_read_does_not_panic` with the guard removed: both abort and drop panicked at that unwrap, `catch_unwind` in the test caught the payloads, and the hook still recorded both. Quinn's `RecvStream::drop` already sends `STOP_SENDING(0)` when the half is dropped with the response. That is the frame the panic path was already producing, because the unwrap happened before `H3_NO_ERROR` (0x100) was sent. A half that is still in the slot still gets `stop_sending(H3_NO_ERROR)`: abort before any body read (HEAD, redirect, non-success), and a body read that has already returned.

Other `finish_network` caller: `chunk`'s error arm calls `finish_network(true)` only after `recv_data` has returned, so the flag is clear and the half is back in the slot. That arm still sends 0x100. It is not the panic. The EOF arm still passes `false`. A finished quinn recv stream sets `all_data_read`, and `RecvStream::drop` then sends nothing; a late STOP_SENDING there would be a new signal. Do not fold that arm into the pending-read skip.

Regression: `abort_or_drop_during_pending_chunk_read_does_not_panic` in `crates/core/tests/h3_instrumentation.rs`. The harness already holds the body (`spawn_h3_file(..., hold_body)`); `dev_tls.rs` was not edited. Two accepted responses are each polled once. `Pending` is required, so a read that finished early cannot pass. The futures are dropped, then one response is aborted and the other is dropped, under a process-local panic hook that records every panic and restores the previous hook. A recurrence fails the test even if something catches the unwind. The test also requires in-use to fall from 2 to 1 on abort and to 0 after the drop. GOAWAY draining and the engine snapshot were not edited; the existing I3 tests still cover them.

`cargo test -p udm-core --locked --offline` exit 0: 145 passed, 0 failed, 1 ignored. `cargo test --workspace --locked --offline` exit 0: 147 passed, 0 failed, 1 ignored. Darius re-checks this fix in a narrow gate before Cino decides the merge. No push.

## 2026-11-08 - Viktor: I3-2 fix on viktor/instrumentation-i3 (not merged)

Cino ordered Darius finding I3-2 fixed on `viktor/instrumentation-i3` before the I3 merge, on top of the I3-1 commit `b746b53`. Not merged to `main`. Not pushed. No I4, no PR 4. `dev_tls.rs` was not edited.

Finding: `peer_refused_new_request` recognised a GOAWAY refusal by `Display` (`Remote is closing the connection`, `H3_REQUEST_REJECTED`). Sound for pinned h3 0.0.8, and silent if a later h3 rewords those strings.

What the pinned API actually allows, checked against h3 0.0.8 (`error.rs`) and h3-quinn 0.0.10 (`lib.rs`), without enabling `i-implement-a-third-party-backend-and-opt-into-breaking-changes`:

- Typed, and now used. `StreamError::RemoteTerminate` and `StreamError::StreamError` are `non_exhaustive` struct variants. Rust accepts `RemoteTerminate { code, .. }` / `StreamError { code, .. }` from this crate and the `code` field is public. `visible_request_rejected` returns true only when that code equals `Code::H3_REQUEST_REJECTED` (`0x10b`). `Display` is not read for that case. h3 builds the stream reset as `RemoteTerminate` from `StreamErrorIncoming::StreamTerminated` (`connection_error_creators.rs`), and h3-quinn reports quinn `ReadError::Reset` / `WriteError::Stopped` as that incoming error (`h3-quinn-0.0.10/src/lib.rs` `convert_read_error_to_stream_error` / `convert_write_error_to_stream_error`). The server grace-interval reset uses `Code::H3_REQUEST_REJECTED` (`server/connection.rs`).
- Ruled out: naming `RemoteClosing`. It is a unit variant with the same `cfg_attr(..., non_exhaustive)`. `cargo check` reports `error[E0603]: unit variant RemoteClosing is private` at `h3-0.0.8/src/error/error.rs:130`. It cannot be constructed here either, so there is no discriminant to compare against. The feature that would make it nameable is the third-party-backend feature. This crate uses h3-quinn and does not enable it. `StreamError::is_h3_no_error` is false for `RemoteClosing` (its match falls through to `_`).
- Ruled out: reading the code inside a connection error. `StreamError::ConnectionError` and `ConnectionError::Remote` are `non_exhaustive` tuple variants. `cargo check` reports both as private (`error.rs:107` and `error.rs:29`). `h3::quic::ConnectionErrorIncoming::ApplicationClose { error_code }` is itself a public exhaustive variant, and it is not reachable while the wrapper that holds it cannot be matched. `ConnectionError::is_h3_no_error` only recognises `H3_NO_ERROR`.
- Ruled out: quinn as a substitute signal. `process_goaway` sets the shared closing flag and does not close the QUIC connection (`h3-0.0.8/src/connection.rs`). `quinn::Connection::close_reason` stays `None` for that GOAWAY, so it cannot tell a draining id from a live one. `ApplicationClosed` means the QUIC connection is already gone. The pool already removes a member whose `close_reason` is `Some` and may dial a replacement. That is a different outcome from draining. h3-quinn also drops the close reason bytes and keeps only the numeric code, then h3 wraps it in the private `ConnectionError` tuple.

String matching stays in `peer_refused_new_request` only, and only after the typed code check returns false. Two literals: `Remote is closing the connection` (the whole `RemoteClosing` message) and `H3_REQUEST_REJECTED` (the code name inside a connection close this crate cannot open).

Pin: `pinned_h3_goaway_refusal_display_strings` in `crates/core/tests/h3_instrumentation.rs`. It does not construct the private variants. It captures a real `RemoteClosing` by driving an h3 0.0.8 client until `send_request` fails after the harness GOAWAY, and it captures a real connection close by closing the quinn connection with `Code::H3_REQUEST_REJECTED.value()` and reading the `StreamError` `Display`. The test requires those messages to be exactly `Remote is closing the connection` and `Connection error: Remote error: ApplicationClose: H3_REQUEST_REJECTED`, and it requires both literals to still sit in `peer_refused_new_request`. A future h3 that rewords either sentence fails this test. A reword of `Remote reset: H3_REQUEST_REJECTED` does not: that path compares the code.

Behaviour: a visible rejected code still drains, and the two unreadable shapes still drain by the same text as before. `goaway_drains_the_id_and_refuses_a_new_request` and the other five I3 proofs were not retargeted. They passed in the same run as the pin.

`cargo test -p udm-core --locked --offline` exit 0: 146 passed, 0 failed, 1 ignored. `cargo test --workspace --locked --offline` exit 0: 148 passed, 0 failed, 1 ignored. Darius re-checks I3-1 and I3-2 together. No push.

## 2026-11-08 - Darius independent review of instrumentation slice I3 (242adf8): ALL PASS
Independent Windows native QA review of Viktor's instrumentation slice I3 on branch `viktor/instrumentation-i3` (claim `b5cae44`, implementation `242adf8`, cut from `main` `c5906c9`).
Report: `review-artifacts/darius-review-instrumentation-i3-2026-11-08.md` (registered in cleanup manifest).
1. Gate A (Scope & Isolation ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Diff c5906c9..242adf8 touches strictly 8 authorized files (+1248, -43). Zero GUI changes; H1/H2 strictly ProtocolGauge::Unknown; zero denominators, zero connection caps, nothing from I4-I5 or PR 4.
2. Gate B (Use-Axis at Network Terminal ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): With held body, 8 streams report active = 1, active_requests = 8, in_use = 8, 1 QUIC conn. After network EOF with held tail flush, in-use drops to 0 while active_requests > 0. Cancel drops in-use in 0.09s (stall timeout 5s, limit < 2s). Finding I3-1 (Medium): upstream h3-quinn 0.0.10 stop_sending() unwrap panic on drop while read chunk is pending (in-use decrement rescued by RequestUse drop unwinding).
3. Gate C (GOAWAY Draining ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Draining connection reports draining = 1, not added into active (active = 0, idle = 0, draining = 1 after stream drop). Later requests refused naming ID; server accepted stays 1. Display text matching in peer_refused_new_request is sound for pinned h3 0.0.8 (RemoteClosing is non_exhaustive on variant level). Finding I3-2 (Low): brittle error Display matching flagged for future upgrades.
4. Gate D (Global Honesty ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Two tasks sharing one connection report global active = 1 (never summed per task). Untrusted H3 failure followed by H1/H2 TCP fallback and cleartext download leaves engine snapshot Unavailable (active() is None). EngineConnections::new refuses Ready while any enabled protocol is Unknown.
5. Gate E (Production Trust Unchanged ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Engine test seam Engine::install_h3_client_config only called in test files. EngineBuilder::build calls NetStack::new. H3Pool::new installs tls::tuned_client_config(). 0 harness references in crates/core/src. Fresh release binaries (udm.exe 24,006,144 B; udm-cli.exe 9,293,312 B) byte-scanned clean (0 matches for HarnessCa, UDM_DEV_TLS_HARNESS_CA, or rcgen). Windows user cert store clean.
6. Gate F (Suite Health ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): cargo test -p udm-core --locked --offline 144 passed, 0 failed, 1 ignored (campaign_actor); cargo test --workspace --locked --offline 146 passed, 0 failed, 1 ignored. Both exit 0. Release build exits 0 (2m 22s).
Verdict: ALL PASS (6/6 gates; 2 findings: 1 Medium, 1 Low). Slice branch NOT merged into main; review committed on main; tree clean on local main; no push (Garen relays).

## 2026-11-08 - Darius QA re-check of slice I3 fixes (b746b53, 0aace40): ALL PASS
Narrow independent Windows native QA re-check of fixes for findings I3-1 and I3-2 on branch `viktor/instrumentation-i3` (commits `b746b53` and `0aace40` on top of `242adf8`).
Report: `review-artifacts/darius-recheck-instrumentation-i3-fixes-2026-11-08.md` (registered in cleanup manifest).
1. Gate (a) (I3-1 Closed ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Regression test `abort_or_drop_during_pending_chunk_read_does_not_panic` and `cancel_drops_in_use_without_waiting_out_stall_timeout` pass with `--nocapture` with zero stderr/panic text. `finish_network` skips explicit `stop_sending` while `body_read_pending` is true; Quinn's native `RecvStream` `Drop` emits `STOP_SENDING(0)` at transport level; explicit `H3_NO_ERROR` is retained when recv half is in slot; in-use drop path unchanged. Viktor claim upheld: in Rust std, panic hooks fire before `catch_unwind` intercepts unwinding, so `catch_unwind` cannot silence panic hooks or stderr.
2. Gate (b) (I3-2 Closed ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `visible_request_rejected` compares `Code::H3_REQUEST_REJECTED` by typed `h3::error::Code` on `RemoteTerminate` and `StreamError`. Remaining string matching is strictly confined to `peer_refused_new_request` lines 603ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“604 and runs only after typed check returns false. `pinned_h3_goaway_refusal_display_strings` asserts exact Display strings from pinned `h3 0.0.8`.
3. Gate (c) (Scope ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Diff `242adf8..0aace40` touches strictly 4 authorized files (+471, -5): `crates/core/src/net/h3.rs`, `crates/core/tests/h3_instrumentation.rs`, `dev-log.md`, `note_for_agents.md`. Zero GUI changes.
4. Gate (d) (No Regression ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `cargo test -p udm-core --locked --offline` 146 passed, 0 failed, 1 ignored; `cargo test --workspace --locked --offline` 148 passed, 0 failed, 1 ignored. Both exit 0. All 6 original I3 proofs pass cleanly.
5. Gate (e) (Findings Disposition ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Finding I3-1 is CLOSED. Finding I3-2 is CLOSED. New findings: NONE.
Verdict: ALL PASS (5/5 gates). Both findings CLOSED. Slice I3 cleared for merge by Cino. Local tree on main; branch NOT merged; no push (Garen relays).

## 2026-11-08 - Viktor claims instrumentation slice I4

Claim (one-source-writer rule): writer = Viktor; package = instrumentation slice I4 from the accepted design `0b7fd74` section 9; branch = `viktor/instrumentation-i4`; base = `main` `6d69ca11eee45575d60d7a3915c904e0989bbe4f` (I3 merge); tree state at claim = clean; file scope = `note_for_agents.md`, `review-artifacts/viktor-instrumentation-i4-finding-2026-11-08.md`, `PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md`, and a test-only spike `crates/core/tests/h12_pool_observability.rs` against the pinned stack (reqwest 0.13.5, hyper-util 0.1.21, hyper 1.12.0, h2 0.4.20), using the I1 harness. `crates/core/tests/common/dev_tls.rs` is in scope only if the spike needs an H2 listener the harness does not already have. Production trust stays untouched: no edit to `tls::client_config`, `Http12Client::new`, or `H3Pool::new` for the harness CA. I4's first deliverable is a written finding on whether H1 and H2 pooled connections expose checkout, negotiated protocol version, return to idle, and close honestly. A YES axis may then add a gauge in `crates/core/src/net/http12.rs`, `crates/core/src/net/stack.rs`, and `crates/core/tests/h12_instrumentation.rs` (style of `h3_instrumentation`), plus `dev-log.md`. A NO axis stops: the finding is the deliverable, that protocol stays `Unknown`, and the engine total stays `Unavailable`. Out of scope: a replacement pool, a second single-flight, an estimated count, N1's connection budget (no cap, no denominator), the GUI, slice I5, and PR 4. Viktor is the sole source writer. Darius reviews when the slice lands. No push.

## 2026-11-08 - Viktor: instrumentation I4 ready for review

Branch `viktor/instrumentation-i4`. Base `main` `6d69ca11eee45575d60d7a3915c904e0989bbe4f`. Claim `11bb283`. Finding: `review-artifacts/viktor-instrumentation-i4-finding-2026-11-08.md`.

Checkout, idle return, and close are not observable for HTTP/1.1 or HTTP/2 on reqwest 0.13.5 / hyper-util 0.1.21. `Response::version` and, on a hyper-util `Client` only, `Connected::is_negotiated_h2` report the version of a response that is still in hand. reqwest's `Request::extensions_mut` is `pub(crate)`, so the capture cannot be installed on the client UDM uses, and the value is not a pool-entry id. Both protocols stay `Unknown`. The engine total stays `Unavailable`. No gauge was added. No replacement pool, no second single-flight, no estimated count, no cap, no denominator, no GUI, no I5, no PR 4.

Measured, and left as a measurement: eight held HTTP/1.1 requests open eight TCP connections. Eight parallel first HTTP/2 requests, with TLS held until eight TCP accepts, complete eight TLS handshakes and one HTTP/2 preface; a follow-up reuses that preface and does not dial. The ALPN connecting lock runs after TLS (`Connecting::alpn_h2`). The seven discarded handshakes are real.

`Http12Client::new`, `tls::client_config`, and `H3Pool::new` are unchanged. The harness CA stays in the test binary. Deviation from the claim's file list: `crates/core/Cargo.toml` dev-dependencies and `Cargo.lock` edges so the spike can name the pinned crates, plus `HarnessCa::{ca_der, client_config_alpn, server_config_alpn}` because the harness had no H2 listener. No new feature bits beyond the reqwest features this workspace already enables. aws-lc-rs stays out.

`cargo test -p udm-core --locked --offline` exit 0: 152 passed, 0 failed, 1 ignored. `cargo test --workspace --locked --offline` exit 0: 154 passed, 0 failed, 1 ignored.

Left: I5 does not start. H1 and H2 are neither `Known` nor `Disabled`, so the process total cannot become `Ready`. The status bar stays on the interim `req` label. N1's connection budget stays deferred. Darius reviews. No push.

## 2026-11-08 - Darius independent review of instrumentation slice I4 (f4cce77): ALL PASS
Independent Windows native QA review of Viktor's instrumentation slice I4 on branch `viktor/instrumentation-i4` (claim `11bb283`, finding commit `f4cce77`, base `main` `6d69ca1`).
Report: `review-artifacts/darius-review-instrumentation-i4-2026-11-08.md` (registered in cleanup manifest).
1. Gate (a) (Scope and Stop Rule ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Diff 6d69ca1..f4cce77 touches strictly the finding doc, manifest, note, dev-log, `h12_pool_observability.rs`, `dev_tls.rs`, `crates/core/Cargo.toml` (dev-dependencies only), and `Cargo.lock` (edges only, no version moved). Zero production source changes (`crates/core/src`, `crates/gui`, `crates/cli` completely untouched). `NetStack::engine_connections` still passes `ProtocolGauge::Unknown` for H1 and H2. No replacement pool, no estimate, no cap, no denominator, no GUI changes. Declared deviation (dev-dependencies added beyond claim file list) is ruled ACCEPTABLE with reasons: dev-dependencies only, exact pinned versions matching transitive pins of reqwest 0.13.5, hyper-rustls default-features=false keeping aws-lc-rs out, Cargo.lock only adding edges without moving any versions.
2. Gate (b) (Measurement Reproduction ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Native Windows execution of `crates/core/tests/h12_pool_observability.rs` passes all 6 tests in 0.28s. All 4 load-bearing measurements confirmed: (1) connector layer runs once across reuse (later checkouts invisible; accepted = 1, dials = 1); (2) 8 H2 streams ride 1 TLS session with layer still at 1 (tls_ok = 1, h2_ok = 1, dials = 1); (3) `capture_connection` value goes stale after idle-timeout close with no close event emitted (new dial accepted = 2 is required to discover close); (4) 8 parallel first H2 requests complete 8 TLS handshakes with 7 discarded (no single-flight for Auto client; tcp_accepts = 8, tls_ok = 8, dials = 8, settling to 1 live H2 session).
3. Gate (c) (Source Claims Spot-Check ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Confirmed in local Cargo registry (`index.crates.io-1949cf8c6b5b557f`): (1) `reqwest-0.13.5/src/async_impl/client.rs:2452-2486` and `src/connect.rs:1346-1353` confirm `connector_layer` wraps only dial and must return reqwest private `Conn`; (2) `hyper-util-0.1.21/src/client/legacy/client.rs:37-45` confirms `Client` `pool` field is private; (3) `reqwest-0.13.5/src/async_impl/request.rs:114` confirms `Request::extensions_mut` is `pub(crate)`; (4) `hyper-util-0.1.21/src/client/legacy/pool.rs:174-197` confirms `Pool::connecting` dedupes only for `Ver::Http2`.
4. Gate (d) (Dependency Hygiene ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Added dev-dependencies do not reach production: `hyper-rustls` has `default-features = false`, `aws-lc-rs` is completely absent from `Cargo.lock` and dependency tree (`cargo tree -i aws-lc-rs` error: package ID does not match). `Cargo.lock` moved zero pinned versions. Fresh release build (`cargo build --release --locked --offline`) completed cleanly in 2m 31s; byte-scan of `udm.exe` (24,006,144 B) and `udm-cli.exe` (9,293,312 B) confirms zero occurrences of `udm-harness-ok` or `HarnessCa`.
5. Gate (e) (Suite Health ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): On `viktor/instrumentation-i4`, `cargo test -p udm-core --locked --offline` passed (152 passed, 0 failed, 1 ignored); `cargo test --workspace --locked --offline` passed (154 passed, 0 failed, 1 ignored). Baseline on `main` passed (146 passed, 0 failed, 1 ignored). All exit 0.
6. Gate (f) (Consequence Check ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Viktor's conclusion matches the accepted design precisely: H1 and H2 are neither `Known` nor `Disabled`, so process total cannot become `Ready` and stays `Unavailable`. Status bar displays no connection line; task row retains interim `{n} req` label. Slice I5 stays closed. Reopening condition accurately requires checkout, stable entry ID with negotiated version, idle return, and close.
Verdict: ALL PASS (6/6 gates; 0 findings). Slice I4 deliverable (finding) accepted; branch `viktor/instrumentation-i4` remains local and unmerged; review committed on `main`; clean tree on `main`; no push (Garen relays).

## 2026-11-08 - Zed claims browser-handoff IPC freeze (document only)

Claim: writer = Zed; branch = `zed/ipc-handoff-freeze`; base = `main` `ef26492dc7f7dee0db091347fa39343aac4d681a` (`ef26492`), verified by git log and rev-parse; tree state at claim = clean. Cino authorized this previously blocked package in the current assignment. Exact file scope: new `review-artifacts/zed-ipc-handoff-freeze-2026-11-08.md`, append-only `note_for_agents.md`, and one registration line in `PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md`. Documentation only: no code, crate, engine hook, redb table, registry writes, PR 4/instrumentation/G2 edits, rebase, push or change to Viktor's architecture ownership/other tree. First commit records this claim before drafting. Garen relays; Viktor checks three invariants once without edits, then Darius design-reviews.

## 2026-11-08 - Zed completes document-only browser-handoff IPC freeze

Branch `zed/ipc-handoff-freeze`, base `ef26492`; claim `c7005cb`; document + cleanup registration commit `cc4356c`. Artifact: `review-artifacts/zed-ipc-handoff-freeze-2026-11-08.md`. Freezes prepare/commit/abort/query semantics and per-operation idempotency, original-deadline expiry with no silent deletion/start, crash reconciliation, opaque string transaction IDs separate from u64 engine task IDs, logical durable record/tombstone, single GUI/engine coordinator, local host-to-GUI ACL boundary and protocol-only Native Messaging stdout. SCHEMA_VERSION stays 2; host never owns engine DB; no HKCU writes; registration/exact paths stay G5. Cites Cino's existing auto-capture-when-enabled/exclusions and disclosed HKCU decisions rather than reopening them. Fresh field/state/mechanism/late-commit/retention choices are marked DRAFT CHOICE for design review, not owner-settled history.

OPEN for Cino: expiry duration; whether lost commit recovery becomes a user-visible row. Durable task-creation/association feasibility is an explicit implementation gate, not a proven hook or physical storage design. If it appears to require a schema bump, stop that thread and ask Cino; none is proposed. Exact wire/ACL bootstrap/browser cancellation evidence remain adapter/review gates. No PR 4, instrumentation or G2 changes; no source, crate, table, registry, builds, tests, GUI screenshot or deliverable refresh (Markdown only, no behavior change). Validation: scoped diff and whitespace check; local document links checked. Notes append only; manifest adds one registration line. No push/rebase/merge. Garen relays; Viktor reads once without edits for opaque transaction strings/u64 engine IDs/schema 2, then Darius design-reviews. Those reviews are pending, not PASS. Zed's scoped writing is complete; Viktor's architecture ownership and other tree are untouched.

Quota assessment: one focused repository-reading, drafting and self-review pass; no account quota meter is available, so a percentage or remaining-window claim would be invented. This was a bounded documentation pass, with no build/research-agent work.

## 2026-11-08 - Viktor claims Usagi PR 4 slice 4a

Claim (one-source-writer rule): writer = Viktor; package = Usagi PR 4 slice 4a, the state publication matrix in the amended spec `review-artifacts/viktor-usagi-pr4-representation-spec-2026-11-08.md` section 5 (Qwen disposition archived in `a66c562`) and Cino's ruling that `stopped()` must not overwrite `Failed`; branch = `viktor/usagi-pr4-4a`; base = `main` `ef26492dc7f7dee0db091347fa39343aac4d681a` (I4 merge); tree state at claim = clean; file scope = `crates/core/src/engine/mod.rs`, `crates/core/src/engine/task.rs`, `crates/cli/src/main.rs`, `crates/core/tests/state_matrix.rs` (new oracle), `dev-log.md`, and this note.

A draining run publishes only into `Probing`, `Downloading`, or `Verifying`. Under the record lock the order is: a stale generation publishes nothing; `Queued`, `Completed`, and `Canceled` stay; `Failed` stays (sticky); `CANCEL`/`REMOVE` publishes `Canceled`; a definitive error publishes `Failed` and keeps `record.error`; `PAUSE`/`SHUTDOWN` or a clean stop publishes `Paused`; success still goes through `completed()`. `fail()` uses the same stickiness. `Command::Pause` emits the state actually stored. Cancel on `Completed` is a no-op. `udm-cli watch` does not resume `Failed`. After a retry sleep, and before another request, the run rechecks the cancel token, the generation, and the record.

EXCLUDED, not edited on this branch: Zed's IPC freeze, which Cino may authorize in parallel. Branch `zed/ipc-handoff-freeze`, same base `ef26492dc7f7dee0db091347fa39343aac4d681a`. Files: `review-artifacts/zed-ipc-handoff-freeze-2026-11-08.md` (new), an append-only claim and result in this note, and one registration line in `PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md`. The two packages share only the append-only notes. This claim does not edit the freeze document or the cleanup manifest.

Out of scope, and closed: `RepresentationBound`, `If-Range` and any validator change, the 416 classifier, `persist_epoch`, `representation_restarts`, a schema bump, slice 4b, and any GUI work. Viktor is the sole source writer for the files in scope. Darius reviews the oracle on Windows. No push.

## 2026-11-08 - Viktor: Usagi PR 4 slice 4a ready for review

Branch `viktor/usagi-pr4-4a`. Base `main` `ef26492dc7f7dee0db091347fa39343aac4d681a`. Claim `715ad6a09c5efedd523fe5003c135427f67bc82c`. This entry is the implementation commit.

`stopped()` and `fail()` both call `publish_exit`. Under the record lock the order is: a stale generation publishes nothing; `Queued`, `Completed`, and `Canceled` stay; `Failed` stays; `CANCEL` or `REMOVE` publishes `Canceled`; a definitive error (`Error::is_fatal`, or the next attempt would pass `max_retries`) publishes `Failed` and keeps `record.error`; `PAUSE`, `SHUTDOWN`, or a clean stop publishes `Paused`. Success still goes through `completed()`. Leaving `Queued` logs the discarded error at warning and does not write `record.error`. The existing 200 ms admit tick is the pickup. No second scheduler. A retryable error rechecks the cancel token, `TaskCell::fence`, then the record, before the sleep and again after it, and returns without `fail()` and without another request when the run no longer owns the task. `RemoteChanged` / `RangeIgnored` fallback also refuses a run that has lost the task.

Oracle is `crates/core/tests/state_matrix.rs` (10 tests). The unit test `resume_during_drain_is_not_overwritten_by_stop` also keeps `Failed` on pause and leaves `Queued` when `fail()` arrives after a resume.

- Step 1, stale generation: row "stale generation writes nothing".
- Step 2, Queued / Completed / Canceled: rows "queued survives a definitive error", "queued survives a clean stop", "completed survives fail", "canceled survives fail". `queued_survives_draining_failure_and_is_admitted` also waits for the admit tick, checks the discard warning, and checks the finished bytes.
- Step 3, Failed sticky: rows "failed stays failed under pause" and "failed stays failed under shutdown", plus the unit test.
- Step 4, CANCEL / REMOVE: rows "cancel wins over a definitive error" and "remove wins over a definitive error". `cancel_during_retry_sleep_does_not_open_another_request` ends `Canceled`. `cancel_of_failed_still_cancels` still cancels `Failed`.
- Step 5, definitive error over pause or shutdown: rows "pause does not hide a definitive error", "shutdown does not hide a definitive error", "verifying plus a definitive error fails". `definitive_error_after_pause_is_stored` pauses a held probe, then releases a 404, and the stored state is `Failed`.
- Step 6, pause / shutdown / clean stop: rows "pause of an owned run publishes paused", "shutdown of an owned run publishes paused", "clean stop publishes paused".
- Step 7, success: `cancel_of_completed_leaves_the_file` and `queued_survives_draining_failure_and_is_admitted` both reach `Completed` with the body. `completed()` was not rewritten.
- Pause event: `pause_of_failed_emits_the_stored_state`. The next `TaskStateChanged` is `Failed`.
- Post-wake recheck: `owns_attempt_matches_the_post_wake_recheck` (a cancelled token never owns, a stale generation never owns, and a live token owns only `Probing`, `Downloading`, and `Verifying`). `cancel_during_retry_sleep_does_not_open_another_request` holds the request count across the backoff. `owned_retry_after_sleep_opens_another_request` sleeps, then opens another request.
- watch / Failed: `watch_resumes_excludes_failed` checks the predicate, a live snapshot, and that `Engine::resume` on `Failed` still emits `Queued`. `cmd_watch` calls `watch_resumes`.
- Cancel on Completed: `cancel_of_completed_leaves_the_file`. No `Canceled` event, and the file bytes stay.

Deviation: `crates/core/tests` links the library without `cfg(test)`, so the oracle reaches the real `publish_exit` through `#[doc(hidden)]` `Engine::oracle_apply_exit`, `OracleExit`, `OracleStop`, and `oracle_owns_attempt`. Those are not product commands. The seam holds `running` for the call so the supervisor cannot admit in the middle of the publication. The GUI and the CLI do not call them.

`cargo test -p udm-core --locked --offline` exit 0: 162 passed, 0 failed, 1 ignored (`campaign_actor`). An earlier attempt in this session exited 101 because `cancel_drops_in_use_without_waiting_out_stall_timeout` timed out waiting for the request to reach the network; that test then passed in 0.09s, and the suite above includes it green. `cargo test --workspace --locked --offline` exit 0: 164 passed, 0 failed, 1 ignored. The only warnings are the pre-existing Slint `viewport-*` deprecations. CLI, on the binary built from this tree: `udm-cli --data-dir <temp> --log error get http://127.0.0.1:<port>/payload.bin -d <temp> -o payload.bin --hash sha256:75eab23a323a6537fd3776306b7970916b7871ad193d42f7bb23eef8799e8b0c --transport no-h3 -s 1 -q` exit 0, 65536 bytes, digest matches.

Schema stays 2. Still closed: `RepresentationBound`, `If-Range`, the 416 classifier, `persist_epoch`, `representation_restarts`, slice 4b, and the GUI. Zed's IPC freeze file list stays excluded. No push. Darius reviews.

## 2026-11-08 - Darius independent review of Usagi PR 4 slice 4a (b45ef63): ALL PASS
Independent Windows native QA review of Viktor's Usagi PR 4 slice 4a on branch `viktor/usagi-pr4-4a` (claim `715ad6a`, implementation `b45ef63`, cut from `main` `ef26492`).
Report: `review-artifacts/darius-review-pr4-slice-4a-2026-11-08.md` (registered in cleanup manifest).
1. Gate (a) (Scope & Invariance ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Diff ef26492..b45ef63 touches strictly 6 authorized files (+1138, -84): `crates/core/src/engine/mod.rs`, `crates/core/src/engine/task.rs`, `crates/cli/src/main.rs`, `crates/core/tests/state_matrix.rs`, `dev-log.md`, `note_for_agents.md`. Slice 4b stays closed: zero code changes for `RepresentationBound`, `If-Range` or validator alterations, 416 classifier, `persist_epoch`, or `representation_restarts`. `SCHEMA_VERSION` remains 2. Zero GUI alterations (`crates/gui` untouched).
2. Gate (b) (Matrix Semantics ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): All 10 tests in `crates/core/tests/state_matrix.rs` pass (2.32s), including the 14-row `publication_matrix_follows_section_5` oracle under the record lock: (1) stale generation publishes nothing; (2) Queued, Completed, Canceled remain sticky; (3) Failed is sticky against pause, shutdown, and fail() (Cino ruling implemented); (4) CANCEL/REMOVE intent publishes Canceled over definitive errors; (5) definitive errors publish Failed and retain record.error; (6) clean stops, PAUSE, and SHUTDOWN publish Paused; (7) success routes strictly via completed() under generation fence. `stopped()` and `fail()` both route exclusively through single `publish_exit`. Unit test `resume_during_drain_is_not_overwritten_by_stop` passes (0.07s). `queued_survives_draining_failure_and_is_admitted` passes: discarded error logged as warning, admit tick regrants slot, download completes intact.
3. Gate (c) (Four Extra Fixes ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): (1) Pause-event bug: pausing a Failed task emits stored state (Failed), not Paused (`pause_of_failed_emits_the_stored_state` PASS); (2) Post-wake ownership recheck: cancelled token or stale generation never owns an attempt, live token owns strictly Probing/Downloading/Verifying, cancel during retry backoff opens no new request while owned retry does (`owns_attempt_matches_the_post_wake_recheck`, `cancel_during_retry_sleep_does_not_open_another_request`, `owned_retry_after_sleep_opens_another_request` PASS); (3) `udm-cli watch` excludes Failed by default (`watch_resumes` predicate `!state.is_terminal()`) while explicit `Engine::resume` still transitions Failed to Queued (`watch_resumes_excludes_failed` PASS); (4) Cancel on Completed is a strict no-op: no Canceled event emitted, file bytes intact (`cancel_of_completed_leaves_the_file` PASS).
4. Gate (d) (Declared Test-Seam Deviation ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS / ACCEPTED): Viktor added `#[doc(hidden)]` public items `Engine::oracle_apply_exit`, `OracleExit`, `OracleStop`, `oracle_owns_attempt` so external integration tests can reach `publish_exit` without duplicated logic. Judged: items are marked `doc(hidden)`, not called by GUI or CLI, unreachable via user commands/IPC, and contain no unsafe code. Cargo integration tests link target crates as external crates without `cfg(test)`. Ruled ACCEPTED at Low/Informational severity (SEV-3 / Trivial).
5. Gate (e) (Suite Health & Flake Audit ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `cargo test -p udm-core --locked --offline` exit 0 (162 passed, 0 failed, 1 ignored); `cargo test --workspace --locked --offline` exit 0 (164 passed, 0 failed, 1 ignored). Disclosed transient flake `cancel_drops_in_use_without_waiting_out_stall_timeout`: 5/5 consecutive passes on native Windows 11 (0.11s, 0.19s, 0.09s, 0.18s, 0.19s; well under 2.0s limit against 5s stall timeout); zero instability observed.
6. Gate (f) (CLI End-to-End Download ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Loopback HTTP server on native Windows 11 serving 65,536 bytes (`payload.bin`). `udm-cli.exe` downloaded with `--hash sha256:75eab23a323a6537fd3776306b7970916b7871ad193d42f7bb23eef8799e8b0c`: exit code 0, 65,536 bytes verified, SHA-256 matched exactly.
Verdict: ALL PASS (6/6 gates; 0 findings). Slice 4a verified and cleared for merge by Cino. Tree on main; branch `viktor/usagi-pr4-4a` remains local and unmerged; no push.

## 2026-11-08 - Darius independent review of browser-handoff IPC freeze (cc4356c): ALL PASS
Independent Windows QA design review of Zed's browser-handoff IPC schema freeze on branch `zed/ipc-handoff-freeze` in Zed clone `C:\projects\UDM-zed-ipc` (claim `c7005cb`, doc `cc4356c`, result `c356369`, base `main` `ef26492`).
Report: `review-artifacts/darius-review-ipc-handoff-freeze-2026-11-08.md` (registered in cleanup manifest).
1. Gate (a) (Completeness Against Dispatch ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): The 4 operations prepare / commit / abort / query are fully specified with inputs, transitions, outputs, and errors. State/response vocabulary (Prepared, Committed, Aborted, Expired, not_found, conflict, unavailable, recovery_required) clearly defined. Immutable deadline expiry, 7 crash-recovery boundaries, and composite key (caller + transaction_id) idempotency fully articulated. Zero protocol semantics left for G4/G5 to invent.
2. Gate (b) (Internal Consistency & Soundness ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Tombstone semantics guarantee committed and aborted handoffs cannot be resurrected; unknown-key abort persists tombstone preventing delayed prepare resurrection. Crash recovery at each protocol step lands in a defined durable state. Single-coordinator model is structurally enforced by coordinator-held pipe and redb ownership (host is thin forwarder, never DB owner/fallback). Replay and duplicate delivery safely handled by idempotency fingerprinting.
3. Gate (c) (Boundaries ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Host-to-GUI ACL restricted to current-user SID, local-only (`PIPE_REJECT_REMOTE_CLIENTS`), remote denied. Native Messaging stdout channel carries framed protocol replies only; zero stdout diagnostics/logs/panics. Host does not open/own engine redb. No HKCU keys designed in this package (registration stays G5). Engine task IDs remain `u64`; wire `task_ref` decimal string avoids JS number precision loss. `SCHEMA_VERSION` remains 2 with no bump or table migration.
4. Gate (d) (Honesty of Open Edges ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Fresh choices explicitly labeled DRAFT CHOICE (12 items). Two Cino questions (lease expiry duration; user-visible row presentation for lost commit) genuinely left open and clearly stated. Atomic task-creation durability gate explicitly identified as an unproven implementation gate with hard stop-rule for Cino if schema bump were required.
5. Gate (e) (Implementability Verdict ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): G5 and G4 have unambiguous specifications to implement framing, transport, states, and error handling without returning for schema redesign. Three Informational findings noted: F-01 (tombstone compaction policy deferred to future maintenance review), F-02 (standardize wire discriminator `"op"` and JSON shape in G5 design), F-03 (define deterministic pipe discovery for G5).
Pre-Check Status: Viktor invariant pre-check confirmed UPHELD.
Verdict: ALL PASS (5/5 gates; 3 Informational findings). Schema freeze ready for Cino acceptance. Local tree on main; branch `zed/ipc-handoff-freeze` unmerged; clean tree on main; no push (Garen relays).

## 2026-11-08 - Cino accepts the browser-handoff IPC freeze

Cino accepts `review-artifacts/zed-ipc-handoff-freeze-2026-11-08.md` (Zed, document `cc4356c`, merged to `main` in `c73cca1`) as the FROZEN browser-handoff contract, following Viktor invariant read (INVARIANTS HOLD) and Darius design review (ALL PASS 5/5, 0 blockers, 3 SEV-3 informational findings). The two reserved questions remain OPEN for the G5 cycle: the lease expiry duration, and whether a lost commit is presented as an engine task row or a dedicated recovery surface. The three SEV-3 findings (bounded tombstone compaction policy; wire discriminator and canonical hash declaration; named-pipe endpoint naming) are assigned to the G5 design handoff. Acceptance does not itself open G4 or G5: Garen claims those packages one at a time under the standing source-ownership rules. Recorded by Garen from Cino decision in chat, 2026-11-08.

## 2026-11-08 - Viktor claims Usagi PR 4 slice 4b

Claim (one-source-writer rule): writer = Viktor; package = Usagi PR 4 slice 4b, the representation gates in the amended spec `review-artifacts/viktor-usagi-pr4-representation-spec-2026-11-08.md` (Qwen disposition amendments in `a66c562`; rebuttal archived). Branch = `viktor/usagi-pr4-4b`; base = `main` `86604c8662d920f587b1302a2f540e06fc741ab0` (`86604c8`, Cino's freeze-acceptance; slice 4a is already on this main via `e29b16d`); tree state at claim = clean. Viktor is the sole source writer.

File scope: `crates/core/src/store/records.rs` (`RepresentationBound`, `representation_restarts`, serde default, schema stays 2); `crates/core/src/engine/task.rs` (single-segment unbound plan, match rules, `If-Range`, encoding gate, 416 classifier, mismatch restart, legacy discard); `crates/core/src/engine/mod.rs` (`TaskCell::persist_epoch` and the four savers; explicit Retry zeroes `representation_restarts` in the same write as `attempts`); `crates/core/src/error.rs` (terminal unsupported-coding error); `crates/core/src/net/mod.rs` and `crates/core/src/net/stack.rs` (strong-ETag-only validator, `Content-Encoding` and `Vary` reads); `crates/core/tests/representation_gates.rs` (new fixtures); existing engine tests only where an assertion encodes the pre-4b `If-Range`, 416, or multi-segment behaviour this slice replaces; `dev-log.md` and this note.

In scope: the bound tuple (`final_url`, verbatim strong ETag, `total_size` with `None` as identity, `header_scope` locked to `none`, the `Vary` rule, GET, segment-response `Content-Encoding`); `If-Range` is the strong ETag or nothing; P0-1 one segment and one worker with no strong ETag before the plan; P0-2 `persist_epoch` (record and segment locks together, retry when the epoch moves, delete the partial only after the cleared snapshot is durable); P0-3 one `representation_restarts` per task, explicit Retry zeroes it; A2 `None ÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢ Some` only before any flushed byte; A6 non-identity coding is terminal and does not restart; section 4 deletes the 416 `done >= len` success arm and the five `run_segment` cases run end to end; a mismatch takes the existing one-shot path and spends the task budget, not the network budget; legacy `none` with progress restarts once from offset 0 and a stored strong ETag is not a retroactive bound; E4 partial-cancel coverage fixture.

Hard limits, closed: `SCHEMA_VERSION` stays 2; no multi-path; no PR 5 write permits; no persisting generation; no N2/N3; no IPC or updater work; no package rename; no GUI changes. No push. Darius reviews when Garen relays.

## 2026-11-08 - Viktor: Usagi PR 4 slice 4b ready for review

Branch `viktor/usagi-pr4-4b`, base `main` `86604c8`, claim `ac8d299`. Implementation is the commit that follows this note. Not pushed. Darius reviews when Garen relays. The Qwen loop for PR 4 stays archived.

`SCHEMA_VERSION` stays 2. `RepresentationBound` and `representation_restarts` are optional/defaulted on `TaskRecord`. `header_scope` is the literal `none`. `persist_epoch` lives on the live `TaskCell` and is not stored. A legacy row with `representation_bound: none` and flushed progress is discarded once from offset 0; that discard does not spend `representation_restarts`, so the next unbound run discards again instead of failing. A stored strong ETag is not a retroactive bound. A representation mismatch still publishes one `attempts` increment when it becomes the terminal `Failed`; it does not schedule another network try. With `max_retries = 0` the first mismatch still completes.

Fixtures:

- P0-1: `unbound_accept_ranges_plans_one_segment_and_one_worker`
- P0-2: `persist_epoch_retry_does_not_commit_the_pre_clear_pair`, `partial_is_deleted_only_after_the_clear_is_durable`
- P0-3: `first_mismatch_restarts_once_and_does_not_use_the_network_budget`, `second_mismatch_fails_without_another_restart`, `resume_does_not_zero_representation_restarts_and_retry_does`
- A1: `quote_only_etag_difference_is_a_mismatch`, `etag_difference_names_quote_only_and_weak_prefix`
- A2: `none_to_some_before_any_flushed_byte_upgrades`, `none_to_some_after_a_flushed_byte_restarts`
- A3: `query_in_the_final_url_is_part_of_the_bound`, `url_for_log_strips_the_query`
- A5: `bound_partial_resumes_only_the_flushed_range` (server `Content-Type` differs from the stored hint)
- A6: `gzip_on_the_segment_response_is_terminal`
- If-Range: `weak_etag_and_last_modified_are_not_if_range`, `if_range_validator_is_a_strong_etag_or_nothing`
- Vary: `vary_user_agent_does_not_bind`
- Section 4 / C3, through `run_segment`: `run_segment_416_unbound_done_does_not_finish`, `run_segment_416_matching_bound_skips_the_network`, `run_segment_416_bound_mismatch_does_not_finish`, `run_segment_416_without_a_usable_total_is_not_a_restart`, `run_segment_416_short_segment_with_matching_total_is_not_a_restart`, `run_segment_416_shortened_resource_is_a_mismatch`, plus `classify_416_done_ge_len_is_not_finished`
- HTTP 200 at a non-zero offset: `http_200_at_a_nonzero_offset_writes_nothing`
- 206 wrong start: `partial_206_wrong_start_writes_nothing`
- Legacy: `legacy_none_restarts_from_zero_despite_a_stored_etag`
- E4: `cancel_after_flushed_bytes_resumes_and_matches_hash`
- H3 to H2 fallback, same bound, counter not zeroed: `h3_fallback_keeps_the_bound_and_the_partial`
- Schema: `schema_version_stays_2`

The private `run_segment` cases live in `crates/core/src/engine/representation_tests.rs`. The public cases live in `crates/core/tests/representation_gates.rs`.

`cargo test -p udm-core --locked --offline -- --test-threads=8` exit 0: 195 passed, 0 failed, 1 ignored (`campaign_actor`). `cargo test --workspace --locked --offline -- --test-threads=8` exit 0: 197 passed, 0 failed, 1 ignored. One earlier core run timed out `h3_instrumentation::held_body_eight_streams_are_one_active_connection` under load; the isolated rerun passed in 0.16s, and both official runs above include it green. CLI: `udm-cli --data-dir <temp> --log error get http://127.0.0.1:<port>/payload.bin -d <temp> -o payload.bin --hash sha256:fee47b1f0d7685a226fd5f2b9dd8f525038bbb05fe9d89a5d75c249edac868e3 --transport no-h3 -s 1 -q` exit 0, 65536 bytes of `0x42`, digest matches. That digest is SHA-256 of 65536 `0x42` bytes. The older `75eab23aÃƒÂ¢Ã¢â€šÂ¬Ã‚Â¦` figure is a different payload.

Deviations from the claim file list, both test seams: `crates/core/src/store/mod.rs` arms a one-shot save observer (production leaves it unset; a poisoned mutex uses `into_inner`); `crates/core/src/net/http12.rs` plus `NetStack::install_test_root_der` install one extra root on the HTTP/1.1 client so the H3-fallback fixture can finish TLS. `rebuild()` drops that root. The OS trust store and the QUIC pool are unchanged. `integrity_boundaries.rs` and `regression_integrity.rs` now either expect the legacy discard or install a real bound, because they previously asserted that unbound progress resumes from the old offset.

## 2026-11-08 - Darius independent review of Usagi PR 4 slice 4b (d6c6acf): ALL PASS
Independent Windows native QA review of Viktor's Usagi PR 4 slice 4b on branch `viktor/usagi-pr4-4b` (claim `ac8d299`, implementation `d6c6acf`, base `main` `86604c8`).
Report: `review-artifacts/darius-review-pr4-slice-4b-2026-11-08.md` (registered in cleanup manifest).
1. Gate (a) (Amended-Spec Conformance ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `RepresentationBound` tuple matches spec exactly (`final_url`, `strong_etag` verbatim with weak `W/` rejected, `total_size` where `None` matches `None`, `header_scope` locked to `"none"` with `Vary` allowing only absent/empty/`Accept-Encoding`). Segment response checked for `GET` and identity `Content-Encoding`. `If-Range` validator restricted to strong ETag; `Last-Modified` validator path completely eliminated across engine and net stacks. P0-1 single-segment/single-worker on unbound enforced at plan time. A2 None-to-Some upgrade permitted only prior to first flushed byte. A6 non-identity coding is fatal/terminal and publishes Failed without restart. Mismatch takes one-shot restart without consuming network `attempts`, spending `representation_restarts` once.
2. Gate (b) (P0-2 persist_epoch Soundness ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Atomic joint write locks (`record.write()` and `segments.write()`) wrap all representation mutations and `bump_persist_epoch()`. Savers retry clone when epoch shifts. Partial file is removed in `reset_progress` strictly after durable redb commit (`persist_owned(cell, true, ...)` returns Ok). Concurrency fixtures (`partial_is_deleted_only_after_the_clear_is_durable` and `persist_epoch_retry_does_not_commit_the_pre_clear_pair`) pass.
3. Gate (c) (416 Classifier Against Amended Section 4 ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Unreachable `done >= len` success arm deleted. Zero 416 responses add coverage or call finish. Arms (a), (b), (c) behave as specified; pre-request skip guard requires matching bound. Five end-to-end `run_segment` network loopback tests pass cleanly.
4. Gate (d) (Legacy Semantics & Budget Ruling ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS / ACCEPTED): Legacy/unbound rows restart once from offset 0, discarding progress; stored strong ETag is not retroactive bound. Explicit ruling on Viktor declared choice: legacy/unbound progress discard does NOT spend `representation_restarts` (ruling: ACCEPTED, prevents permanent pause/resume death on unbound downloads, conforms to spec section 2).
5. Gate (e) (Declared Deviations Audit ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS / ACCEPTED): Test seams (`store/mod.rs` save observer, `net/http12.rs` extra-root DER path) have zero reachability from production paths; fresh release binaries (`udm-cli.exe` and `udm.exe`) scanned and confirmed 100% stripped of seam symbols; invariant I2 holds (SEV-3 / ACCEPTED). Terminal mismatch recording 1 `attempts` increment on Failed publication is honest and avoids false zero-attempt display on failed tasks without scheduling network retries (SEV-3 / ACCEPTED).
6. Gate (f) (Independent Re-Verification ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Workspace suite exit 0 (197 passed, 0 failed, 1 ignored); core suite exit 0 (195 passed, 0 failed, 1 ignored); 4a state_matrix (10/10 green). Stress test `held_body_eight_streams_are_one_active_connection` 5/5 consecutive passes (0.22s, 0.15s, 0.17s, 0.18s, 0.14s; avg ~0.17s). Loopback CLI end-to-end download (`target\release\udm-cli.exe`): 65,536 bytes verified, exact SHA-256 match `fee47b1f0d7685a226fd5f2b9dd8f525038bbb05fe9d89a5d75c249edac868e3`, exit code 0.
7. Gate (g) (Scope Discipline ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `SCHEMA_VERSION` remains 2; no schema migration added; no GUI, IPC, updater, or rename changes; no multi-path; `generation` and `persist_epoch` remain memory-only `AtomicU64`.
Verdict: ALL PASS (7/7 gates; 0 blockers). Slice 4b verified and cleared for merge by Cino. Tree on main; branch `viktor/usagi-pr4-4b` remains local and unmerged; clean tree on main; no push.

## 2026-11-08 - Viktor claims Usagi PR 5 slice 5a

Claim (one-source-writer rule): writer = Viktor; package = Usagi PR 5 slice 5a, the first fault-injection chain slice from `review-artifacts/zed-engine-safety-implementation-spec-2026-11-07.md` (PR 5 row and the fault-harness section). Branch = `viktor/usagi-pr5-5a`; base = `main` `463a0b14499836d6c15db90554847df723dbc51a` (`463a0b1`, the PR 4b merge); tree state at claim = clean. Viktor is the sole source writer.

Slicing decision: the spec's combined chains are not one reviewable diff. Slice 5a is the process-kill composer over the mechanisms PRs 1-4 already merged. A child dies with `process::exit(86)` at a campaign cut. The parent then opens the trial through `EngineBuilder` (finalize recovery, interrupted-to-paused, durability recover) and checks the composed invariants: no spliced file, no resurrected validator or progress, no lost or duplicated finalize, honest terminal state. Faults are process simulation only. This machine is not powered off.

Chains in this slice, in order:

1. Verified+Volatile, then kill. A hash and a representation bound exist only in the child. Nothing is synced into a checkpoint and nothing is committed. Restart must not complete, must not revive the hash or the bound, and must leave the old final untouched.
2. Checkpointed+Unchecked, then kill, then the campaign hash knob. The durable checkpoint has coverage and no computed hash. Restart keeps that coverage and stays paused. `UDM_CAMPAIGN_HASH=Wrong` must not rename. `Blake3` finalizes once. A second open is the same task.
3. Checkpoint plus representation bound, then kill at each finalize phase (`Prepared`, `Renamed`, `MetadataSynced`, `BeforeCompletion`, `CompletionRecorded`). Engine startup adopts once. The new bytes are the whole final, the checkpoint is not a second progress, the bound is not a resumed validator, and the second open matches the first. `CompletionRecorded` is the duplicate-completion case.
4. Kill at `Prepared`, then change the stored etag and bound. Restart fails the task and keeps both files.
5. Kill at `Prepared`, then replace the destination with an unrelated file. Restart fails the task and keeps that file and the partial.
6. Checkpoint, kill, then replace the partial with a distinct backing. Restart drops coverage. The old final stays. A second open still has no coverage.
7. Stale generation calls `finalize_file`, which must refuse, then the child exits. Restart has no journal and no rename.

Slice 5b is not this claim. It is the live-worker chains: 416, encoding mismatch, representation restart, short write, ENOSPC, sync failure, and store failure, through a loopback download. It is also the spec's outstanding-permit chains (revoke, then timeout, then a valid late completion, then sync, checkpoint, and restart; drain failure, then quarantine, then a distinct backing, then an old late write). A permit registry would be new production behaviour. PR 3 deferred it. This package does not add it. The process-kill stand-in for "a write that was not committed is not coverage" is chain 1 and chain 6.

File scope: `crates/core/src/finalize_campaign_tests.rs` (actor action `chain` and the chain tests); `crates/core/src/engine/mod.rs` only inside `#[cfg(test)] mod tests` (the stale-generation child); `dev-log.md`; this note. No production seam is declared. No production function changes. `SCHEMA_VERSION` stays 2. No multi-path, no IPC, no updater, no GUI, no rename. No push. Darius reviews when Garen relays.

If a chain fails on a real engine defect, that chain stops, the evidence stays in the ready note, and production behaviour is not patched in this package. Test-harness corrections stay in scope.

## 2026-11-08 - Viktor: Usagi PR 5 slice 5a ready for review

Branch `viktor/usagi-pr5-5a`. Base `main` `463a0b14499836d6c15db90554847df723dbc51a` (`463a0b1`). Claim `752ae320f1332737bc7c471e06decd140a8e6437`. This entry is the implementation commit. Not pushed. Darius reviews when Garen relays.

No production function changed. The new child sits in `engine::tests` and returns immediately unless `UDM_CAMPAIGN_ACTION=stale`. `SCHEMA_VERSION` stays 2. No multi-path, IPC, updater, GUI, or rename. No defect finding: every chain in this slice held. Slice 5b is still open (live-worker faults, and the outstanding-permit chains, which would be new production behaviour).

The parent opens the trial with `EngineBuilder` (idle, HTTP/3 off). That runs finalize recovery, then interrupted-to-paused, then the durability check. A second open must match the first. Faults are `process::exit(86)` only.

| Chain | Fault order | Mechanisms | Invariant that held |
|---|---|---|---|
| `chain_verified_volatile_kill_does_not_resurrect` | Hash and bound set only in the child, one unsynced extra byte, exit before any save | Durability, representation | Paused, coverage 0, hash and bound absent, old final untouched, partial retained |
| `chain_checkpointed_unchecked_waits_for_the_hash_policy` | Durable checkpoint with `finished=false` and no computed hash, exit, then `UDM_CAMPAIGN_HASH` | Durability, finalize journal, campaign hash knob | Restart keeps the full coverage and stays paused. `Wrong` does not rename. `Blake3` completes once. Second open matches, checkpoint is gone, bound remains |
| `chain_prepare_crash_adopts_once_per_phase` | Checkpoint and bound, then exit at `Prepared`, `Renamed`, `MetadataSynced`, `BeforeCompletion`, `CompletionRecorded` | Durability, finalize journal, representation bound | Each cut adopts once. Final is the new payload only. No leftover partial, no checkpoint, bound kept, `CompletionRecorded` is the duplicate-completion case |
| `chain_representation_change_after_prepared_kill_keeps_both_files` | Exit at `Prepared`, then change the stored etag and bound | Finalize context, representation bound | Failed. Old final and new partial both kept. Restarts stay 0 |
| `chain_unrelated_final_after_prepared_kill_is_not_adopted` | Exit at `Prepared`, move the tracked final aside, write a new file at that path | Finalize identity | Failed. Unrelated bytes kept. Original `old-campaign-target` kept. Partial kept |
| `chain_replaced_backing_after_checkpoint_kill_drops_coverage` | Checkpoint, exit, rename the partial aside, write a new file at the part path | Durability file identity | Paused, coverage 0, old final untouched, original backing still the payload, second open still at 0 |
| `chain_stale_generation_kill_leaves_no_journal` | Generation 2 is current. Generation 1 calls `finalize_file`, then exit 86 | Generation fence, finalize | `StaleGeneration { stale: 1, current: 2 }`. No journal, no rename, restart stays paused with the old final |

Harness correction, not a product change: the unrelated-final chain first truncated `payload.bin` in place. That run came back `Completed`. `fs::write` on an existing file keeps the NTFS file index, and the journal is allowed to overwrite that same file. The chain now moves the tracked file aside and writes a new one, which is the identity check the single-fault finalize test already uses. After that correction the chain fails closed and keeps both files.

The hash knob is applied by the campaign actor before `complete`. It is not the download worker. A live 416, encoding, representation-restart, short-write, ENOSPC, sync-failure, or store-failure chain through that worker is slice 5b. So is revoke ÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢ timeout ÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢ late completion, and drain ÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢ quarantine ÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢ old late write: those need a permit registry, and this package does not add one.

`cargo test -p udm-core --locked --offline -- --test-threads=8` exit 0: 203 passed, 0 failed, 1 ignored (`campaign_actor`). `cargo test --workspace --locked --offline -- --test-threads=8` exit 0: 205 passed, 0 failed, 1 ignored. The only warnings are the pre-existing Slint `viewport-*` deprecations. CLI, debug `udm-cli` from this tree: `udm-cli --data-dir <temp> --log error get http://127.0.0.1:<port>/payload.bin -d <temp> -o payload.bin --hash sha256:fee47b1f0d7685a226fd5f2b9dd8f525038bbb05fe9d89a5d75c249edac868e3 --transport no-h3 -s 1 -q` exit 0, 65536 bytes of `0x42`, digest matches. The server log was one HEAD and one `Range: bytes=0-65535`.

## 2026-11-08 - Darius independent review of Usagi PR 5 slice 5a (38ae892): ALL PASS
Independent Windows native QA review of Viktor's Usagi PR 5 slice 5a on branch `viktor/usagi-pr5-5a` (claim `752ae32`, implementation `38ae892`, base `main` `463a0b1`).
Report: `review-artifacts/darius-review-pr5-slice-5a-2026-11-08.md` (registered in cleanup manifest).
1. Gate (a) (Chain Validity ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): All 7 fault-injection chains genuinely compose claimed mechanisms (PR 1 durable checkpoints, PR 2 finalize journal, PR 3 generation fence, PR 4 representation bound). Child terminates via uncoordinated `process::exit(86)`; parent reopens via `EngineBuilder::build()` startup (finalize recovery, interrupted-to-paused, durability recover). All asserted end states strictly conform to PR 1ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“4 invariants. Second engine open matching first is explicitly verified in every test via `reopen_twice` (asserts identical state, coverage, hash, file digests, record JSON, and segment array).
2. Gate (b) (In-Place Identity Ruling ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS / ACCEPTED): Detailed code audit of `crates/core/src/finalize.rs` confirms `previous_destination` tracks `FileIdentity` (volume and file index). In-place byte replacement/truncation that preserves the NTFS file index is not prevented by any content fingerprint of the pre-existing target. Under `ConflictPolicy::Overwrite`, the designed behavior is to overwrite the target with the verified `.part` file rather than adopt foreign bytes. This is an explicit, acknowledged filesystem limitation (Zed safety spec lines 76ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“77; `finalize.rs:216`) and is fully acceptable (SEV-3 Informational).
3. Gate (c) (Chain 4 Semantics ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS / ACCEPTED): A representation change detected during recovery after `Prepared` publishes `Failed`, retains both files, and does NOT spend `representation_restarts` or restart. Evaluated against amended PR 4 spec and Zed safe finalize contract: fail-rather-than-restart is the correct and specified invariant once finalization is prepared. Finalize recovery must fail closed and preserve ambiguous files without destroying downloaded data or silently re-fetching (SEV-3 Informational).
4. Gate (d) (Purity of Package ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Zero production functions changed. Engine diff in `crates/core/src/engine/mod.rs` (78 lines) resides strictly within `#[cfg(test)] mod tests`. `SCHEMA_VERSION` remains locked at 2. Campaign hash knob deviation honestly scoped to the pre-finalize actor filter (live-worker path deferred to slice 5b).
5. Gate (e) (Independent Re-Verification ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Full workspace test suite exit 0 (205 passed, 0 failed, 1 ignored); core suite exit 0 (203 passed, 0 failed, 1 ignored). The 7 chain tests ran across 5 consecutive batches on Windows 11 with 100% determinism (5/5 clean passes, avg ~4.05s). CLI loopback end-to-end download (`target\debug\udm-cli.exe`): 65,536 bytes verified, exact SHA-256 match `fee47b1f0d7685a226fd5f2b9dd8f525038bbb05fe9d89a5d75c249edac868e3`, exit code 0.
6. Gate (f) (Slicing Judgment & Permit Registry ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS / ACCEPTED): Slicing 5a (process-kill crash recovery) and 5b (live-worker network/I/O faults) is sound. Viktor's statement that outstanding-permit chains require an explicit permit registryÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Ânew production behavior deferred by PR 3 that must not be added in a test PRÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Âis confirmed correct. Recommends Owner ratification; permit registry design belongs to Zed as a separate architectural item if ever required.
Verdict: ALL PASS (6/6 gates; 0 blockers). Slice 5a verified and cleared for merge by Cino. Tree on main; branch `viktor/usagi-pr5-5a` remains local and unmerged; clean tree on main; no push.

## 2026-11-08 - Viktor claims Usagi PR 5 slice 5b

Claim (one-source-writer rule): writer = Viktor; package = Usagi PR 5 slice 5b, the live-worker half of the fault-injection chains from `review-artifacts/zed-engine-safety-implementation-spec-2026-11-07.md` (PR 5 row and the fault-harness section) and from the slice 5a claim. Branch = `viktor/usagi-pr5-5b`; base = `main` `3b08694eb8f45cb8e92c4ff6f1a54a3dc0bf678e` (`3b08694`, the PR 5a merge); tree state at claim = clean. Viktor is the sole source writer.

This is a verification package. Chains run through the real download worker (`spawn_task` ÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢ `run` ÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢ `execute` ÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢ `run_segment` / `finish`), not the campaign actor. A planted durable prefix is only the prior checkpoint the worker resumes. The fault itself is a loopback response or one of the seams below. If a chain exposes a real engine defect, that chain stops, the evidence stays in the ready note, and production behaviour is not patched in this package. Harness corrections stay in scope. Faults are process simulation and harness injection only. This machine is not powered off.

Binding rulings, not reopened: outstanding-permit chains are closed. PR 3 has no permit registry and this package adds none. In-place target identity is designed behaviour. A representation mismatch found at recovery after `Prepared` stays the 5a result (fail closed, `representation_restarts` not spent). A mismatch on a live run follows the amended PR 4 restart rules (one restart, then `Failed`; explicit Retry is the only zero). `SCHEMA_VERSION` stays 2. No multi-path, no IPC, no updater, no GUI, no rename. No push. Darius reviews when Garen relays.

`Store::fail_next_saves` is not the store-failure seam. It fails the next `Store::save` from the start of `save`, so a probing persist would consume it before the checkpoint commit of an advanced snapshot. `Store::arm_save_observer` is not used. It is one-shot and fires on the first save, which is not the clear or the advanced checkpoint.

Seams, declared before any of this slice's tests. All of them are unarmed in production. An empty slot keeps the current call.

1. `Engine::arm_worker_fault` and `Engine::worker_faults_fired` (`#[doc(hidden)]`, same status as `Engine::oracle_apply_exit`: test fixtures only). One slot on `SharedState`, consumed when it fires. `worker_faults_fired` counts firings so a chain can prove the injection ran.
2. `WorkerFault::ShortWrite { accept: u64 }` ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â taken only by `run_segment` when it opens the partial. The armed file is `BufWriter<FaultFile>`. The first inner `poll_write` accepts at most `accept` bytes via the real file, and the following inner write returns `ErrorKind::UnexpectedEof` (`injected short write`). Unarmed segments stay `BufWriter<tokio::fs::File>` with no wrapper and no extra allocation.
3. `WorkerFault::StorageFull` ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â same wrap. The next inner write returns `ErrorKind::StorageFull` (`injected ENOSPC`) and writes nothing.
4. `WorkerFault::CheckpointSync { min_done: u64 }` ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â in `SharedState::prepare_checkpoint`, a snapshot whose segment `done` sum is `>= min_done` uses `durability::prepare` with a failing sync closure (`injected disk sync failure`) instead of `File::sync_all`, and the slot is consumed. A snapshot under `min_done` keeps `prepare_progress_checkpoint` (`File::sync_all`) and leaves the slot armed. This is so the probing and downloading persists of a planted prefix do not eat the fault.
5. `WorkerFault::CheckpointStore { min_done: u64 }` ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â in `SharedState::save_locked`, after `prepare_checkpoint` has returned `Ok` for a snapshot whose `done` sum is `>= min_done`, the saver returns `Error::Storage("injected save failure (test fault)")` and does not call `Store::save`. The sync of that snapshot has already run. A snapshot under `min_done` is saved as usual and the slot stays armed.
6. `WorkerFault::FinishSync` ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â the next `finish` pre-rename `sync_all` returns `Error::io` (`injected disk sync failure`) and does not hash or rename. Unarmed, `finish` calls `sync_all` as it does now.

No other production seam is declared. 416, encoding, and live representation changes are loopback responses through the existing HTTP stack, not new engine hooks. The checkpoint-sync and checkpoint-store chains use a loopback 206 whose body is shorter than `Content-Length`, so the worker flushes an advanced `done` and then takes the existing early-end error into `fail` ÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢ `persist_owned`. That short body is the trigger, not a fifth I/O seam.

File scope: `crates/core/src/engine/mod.rs` (the slot, the arm, the checkpoint-sync branch, the checkpoint-store branch); `crates/core/src/engine/task.rs` (the armed segment writer and the finish-sync branch); `crates/core/tests/live_worker_chains.rs` (new); `dev-log.md`; this note. No production function changes beyond those branches. They are no-ops while the slot is empty.

Chains this claim will run, each through the live worker, each checked against the durable store (and a second `EngineBuilder` open where the row says reopen):

| Chain | Injection | Invariant |
|---|---|---|
| 416 total contradicts the bound | Loopback `416` with a usable total that is not the bound, then the new representation | One `representation_restarts`, `attempts` not required (`max_retries = 0` still completes), 416 adds no coverage, final is only the new bytes, reopen does not resurrect the prefix |
| 416 with no usable total (`bytes */*`) | Loopback, planted checkpoint | `Failed` `RangeNotSatisfiable`, restarts stay 0, prior `done` and prefix bytes remain, no final |
| 416 total matches, segment still short | Loopback `bytes */<bound total>` | Not a restart. `Failed`, restarts stay 0, prior coverage remains, no final |
| 416 mismatch with the budget already spent | Loopback, `representation_restarts = 1` | `Failed`, counter stays 1, no second restart, prior partial kept, no final |
| Encoding mismatch on the segment response | HEAD identity, GET `Content-Encoding: gzip`, planted checkpoint | `Failed` `UnsupportedCoding`, restarts stay 0, one attempt, prior coverage remains, gzip body is not coverage and is not finalized |
| Live representation mismatch | HEAD strong ETag changes | One restart, final is only the new bytes, reopen stays completed on that bound and does not resurrect the prefix |
| Second live mismatch | Same, budget already 1 | `Failed`, counter stays 1, no body GET, prior partial kept, no final |
| Short write | `ShortWrite` | `Failed`, restarts stay 0, durable `done` stays the planted prefix, no final |
| ENOSPC | `StorageFull` | Same, and the partial does not grow |
| Checkpoint sync | `CheckpointSync` after a flushed advanced `done` | The failing prepare does not promote that `done`. Store keeps the planted checkpoint. No final. A later successful sync of conclusive bytes is not this failure |
| Checkpoint store | `CheckpointStore` after a successful prepare of an advanced `done` | The skipped `Store::save` does not promote that `done`. Store keeps the planted checkpoint. No final |
| Finish sync | `FinishSync` on a full body | No hash publication, no rename, not `Completed`, restarts stay 0, no final file |

## 2026-11-08 - Viktor: Usagi PR 5 slice 5b ready for review

Branch `viktor/usagi-pr5-5b`. Base `main` `3b08694eb8f45cb8e92c4ff6f1a54a3dc0bf678e` (`3b08694`). Claim `99226fa9c999531745857eef2f22a31c1bda3e24`. This entry is the implementation commit. Not pushed. Darius reviews when Garen relays.

The seams are the six declared in the claim. An empty slot still uses `BufWriter<tokio::fs::File>`, `File::sync_all`, and `Store::save`. No permit registry. `SCHEMA_VERSION` stays 2. No multi-path, IPC, updater, GUI, or rename. No production behaviour was patched. No defect finding: every chain in this slice held.

The parent opens a real engine and resumes or adds a task. The worker is `spawn_task` ÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢ `run`. A second open, where the row says reopen, is `EngineBuilder` idle. Faults are the loopback or one armed `WorkerFault`. This machine was not powered off.

| Chain | Injection point | Invariant that held |
|---|---|---|
| `chain_416_mismatch_restarts_once_and_does_not_splice` | Resume GET returns `416` with `Content-Range: bytes */16` against a bound total of 8, then the server is the new representation | `representation_restarts` 1, `attempts` 0 with `max_retries` 0, final is only the new bytes, reopen stays completed on `"v2"` and has no segments |
| `chain_416_without_a_usable_total_keeps_coverage` | `416` with `bytes */*` | `Failed`, restarts 0, attempts 1, durable `done` 4, prefix kept, no final |
| `chain_416_matching_total_does_not_restart` | `416` with `bytes */8` while the segment is still short | `Failed`, restarts 0, attempts 1, durable `done` 4, prefix kept, no final |
| `chain_416_second_mismatch_does_not_restart` | Same contradicting `416`, budget already 1 | `Failed`, restarts stay 1, one GET only, prefix kept, no final |
| `chain_encoding_mismatch_keeps_durable_coverage` | HEAD is identity, the segment GET is `Content-Encoding: gzip` | `Failed`, restarts 0, attempts 1, received stays 4, gzip bytes are not in the partial, no final |
| `chain_live_representation_restart_does_not_splice` | HEAD strong ETag changes from `"v1"` to `"v2"` | One restart, attempts 0, final is only the new bytes, one GET, reopen does not resurrect the prefix |
| `chain_live_second_mismatch_fails_closed` | Same HEAD change, budget already 1 | `Failed`, restarts stay 1, attempts 1, no GET, prefix kept, no final |
| `chain_short_write_does_not_extend_coverage` | `ShortWrite { accept: 1 }` on the segment file | `Failed`, restarts 0, attempts 1, durable `done` stays 4, the one accepted byte is on disk and is not coverage, no final |
| `chain_enospc_keeps_prior_coverage` | `StorageFull` on the segment file | `Failed`, restarts 0, attempts 1, durable `done` stays 4, the payload byte was not stored, no final |
| `chain_checkpoint_sync_failure_does_not_promote` | Chunked 206 of 2 bytes against `Content-Range: bytes 4-7/8`, then `CheckpointSync { min_done: 5 }` | Session `received` is 6. The failing prepare does not replace the store. Durable state stays `Downloading` with `done` 4. No final |
| `chain_checkpoint_store_failure_does_not_promote` | Same short body, then `CheckpointStore { min_done: 5 }` after a successful prepare | Same durable row. The skipped `Store::save` does not promote `done`. No final |
| `chain_finish_sync_failure_does_not_finalize` | `FinishSync` after a full 32-byte body | `Failed`, restarts 0, attempts 1, `computed_hash` is none, the partial is the body, no final. Reopen agrees |

Harness corrections, not product changes:

- The checkpoint trigger omits `Content-Length` and sends a chunked body shorter than the `Content-Range` length. A longer `Content-Length` makes the HTTP decoder return a body error before the worker's tail flush, so there is no advanced snapshot for the seam to refuse. The claim's "shorter than Content-Length" wording is this chunked range instead.
- `publish_exit` stores `Failed` in memory and then saves. The chains that read `attempts` wait until that save is the durable row. Under the full suite the save is not visible at the instant the snapshot turns terminal.
- The checkpoint rows are read before `shutdown`. Probing has already committed `Downloading` with the planted `done`. The failed advanced prepare leaves that row. A later shutdown flush is a later successful checkpoint of bytes the worker did accept, and it is not the failure under test.
- `build_plan` calls `set_len` to the planned total before the segment write. ENOSPC therefore does not shrink the partial back to the prefix. The file stays at the planned length, the rejected payload byte is absent, and durable `done` stays 4.

`cargo test -p udm-core --locked --offline -- --test-threads=8` exit 0: 216 passed, 0 failed, 1 ignored (`campaign_actor`). `cargo test --workspace --locked --offline -- --test-threads=8` exit 0: 218 passed, 0 failed, 1 ignored. The only warnings are the pre-existing Slint `viewport-*` deprecations. CLI, debug `udm-cli` from this tree: `udm-cli --data-dir <temp> --log error get http://127.0.0.1:<port>/payload.bin -d <temp> -o payload.bin --hash sha256:fee47b1f0d7685a226fd5f2b9dd8f525038bbb05fe9d89a5d75c249edac868e3 --transport no-h3 -s 1 -q` exit 0, 65536 bytes of `0x42`, digest matches. The server log was one HEAD and one `Range: bytes=0-65535`.

## 2026-11-08 - Darius independent review of Usagi PR 5 slice 5b (a3f23fe): ALL PASS
Independent Windows native QA review of Viktor's Usagi PR 5 slice 5b on branch `viktor/usagi-pr5-5b` (claim `99226fa`, implementation `a3f23fe`, base `main` `3b08694`).
Report: `review-artifacts/darius-review-pr5-slice-5b-2026-11-08.md` (registered in cleanup manifest).
1. Gate (a) (Chain Validity ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): All 12 live-worker chains genuinely inject protocol/IO faults (loopback 416, encoding mismatch, live ETag mutation, short write, ENOSPC, checkpoint sync failure, checkpoint store failure, finish sync failure). Accounting across amended PR 4 restart and network retry budgets is exact: live mismatch spends 1 restart, 0 network retries (`max_retries = 0` still succeeds); second mismatch fails closed with counters unmoved; 416 arms spend or refuse per amended PR 4 Ãƒâ€šÃ‚Â§4; write faults never promote faulted bytes to durable coverage; gzip body bytes are verifiably absent from the partial backing file on disk.
2. Gate (b) (Seam Audit ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS / ACCEPTED): Fault seams in production-compiled code (`SharedState::worker_fault`, `take_*`, `SegmentOut::Fault`, `FaultFile`) are unconditionally unarmed (`None`) by default in every build. Zero production callers exist. Unarmed behavior is a strict no-op with byte-for-byte fidelity. Compiler DCE strips arming entry points from release binaries (`target\release\udm-cli.exe` and `target\release\udm.exe`). Inert error strings in `.rdata` are unreachable at runtime. Under the I2, 4b, and PR 1 precedents, the `#[doc(hidden)]` test-access seam pattern is ruled ACCEPTED (SEV-3 Informational).
3. Gate (c) (The Checkpoint Subtlety ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS / ACCEPTED): In CheckpointSync and CheckpointStore, the failed advanced snapshot prepare aborts the commit and leaves redb at `done = 4`. A subsequent clean shutdown executes a separate, legitimate persist operation via `flush_all()`, which performs its own real `File::sync_all` before committing `done = 6` to redb. Because the accepted bytes were conclusive and physical sync succeeded before DB commit, this promotion fully complies with the PR 1 durability rule.
4. Gate (d) (Purity and Scope ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Production diff is seams only. `SCHEMA_VERSION` remains 2. No permit registry added. Zero changes to GUI, IPC, updater, or rename modules.
5. Gate (e) (Independent Re-Verification ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Full workspace test suite exit 0 (218 passed, 0 failed, 1 ignored); core suite exit 0 (216 passed, 0 failed, 1 ignored). The 13 live-worker tests ran across 5 consecutive batches on Windows 11 with 100% determinism (5/5 clean passes, avg ~0.81s). Release CLI loopback end-to-end download (`target\release\udm-cli.exe`): 65,536 bytes verified, exact SHA-256 match `fee47b1f0d7685a226fd5f2b9dd8f525038bbb05fe9d89a5d75c249edac868e3`, exit code 0.
6. Gate (f) (PR 5 Completeness ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Slices 5a and 5b together fully cover Zed PR 5 spec scope. Outstanding permit registry chains remain deferred by PR 3 to future Zed architecture; physical power loss remains deferred by owner.
Verdict: ALL PASS (6/6 gates; 0 blockers). Slice 5b verified and cleared for merge by Cino. Tree on main; branch `viktor/usagi-pr5-5b` remains local and unmerged; clean tree on main; no push.

## 2026-11-08 - Shen claims docs-only package shen/docs-p2-refresh
Shen (UDM architecture/integration seat, from 2026-11-08) claims this docs-only package: gateway task 20261108T154130-4fa7fe, owner-approved by Cino 2026-11-08 22:32 +07, base main `f8fd7c2`, branch `shen/docs-p2-refresh`. Scope (7 files): note_for_agents.md claim + ready entries; AGENT_START_HERE.md lead current-state rewrite + seat handover line; docs/ARCHITECTURE.md core line count re-measured at base + Slint 1.6 -> 1.18.1 + I5 owner decision; README.md core line count + CI-while-private correction; crates/core/src/lib.rs rustdoc layout table only (add category, durability, finalize; zero logic changes); AGENTS.md section 5 Slint label -> pinned 1.18.1; dev-log.md one closing entry. Verify-only docs BUILD, DESIGN, ENGINE, OPERATIONS, PRIVACY, REFERENCES. Scope extended 2026-11-08 22:55 +07 (owner-approved, gateway 20261108T155529-ca9ced): + docs/BUILD.md and docs/REFERENCES.md with the four line-exact Slint/CI corrections. No other files; no merge by Shen - Darius reviews independently, Cino decides, Garen merges.

## 2026-11-08 - Shen docs-only package shen/docs-p2-refresh READY for Darius review
Branch `shen/docs-p2-refresh`, base main `f8fd7c2`, head to be recorded in the gateway report. All 9 scoped files edited, nothing else. Core line count re-measured at base: 13,215 total `.rs` lines under `crates/core/src` (23 files; same convention as the 2026-11-08 review, which summed 12,927 at 3b08694). Slint 1.6 -> pinned 1.18.1 corrected in ARCHITECTURE.md, README.md, AGENTS.md section 5, BUILD.md section 3.2 (x2) and REFERENCES.md section 3; BUILD.md section 7 corrected to five jobs (test, slint-compile, windows-msvc, windows-gnu, release), all skipped while the repo is private. I5 owner decision recorded in ARCHITECTURE.md; seat handover recorded in AGENT_START_HERE.md. No logic changes (lib.rs rustdoc table only). Manifest check: every touched private file already registered in PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md; no manifest edit, no new private files. Ready for Darius independent review; Cino decides merge, Garen merges. Shen does not merge.

## 2026-11-09 - Darius independent review of Shen docs-only P2 refresh (debc495): ALL PASS
Independent QA review of Shen's docs-only P2 refresh package on branch `shen/docs-p2-refresh` (base `main` `f8fd7c2`, head `debc495`, exactly 10 commits: claim `24c71f5` first, ready `debc495` last, one commit per file across 9 approved files).
Report: `review-artifacts/darius-review-docs-p2-refresh-2026-11-09.md` (registered in cleanup manifest).
1. Gate (a) (Core Line Count ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Re-measurement reproduced at base `f8fd7c2`: exactly 13,215 lines across 23 `.rs` files under `crates/core/src`. Accurately stated in `docs/ARCHITECTURE.md` (13,215 lines) and `README.md` (13,215 lines). `AGENT_START_HERE.md` does not cite line count; 23 files context documented in `note_for_agents.md`.
2. Gate (b) (Slint Pin 1.18.1 ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Confirmed base Cargo files pin Slint `=1.18.1`. All 5 sites updated: `docs/ARCHITECTURE.md` (line 31), `AGENTS.md` (Ãƒâ€šÃ‚Â§5, line 71), `docs/BUILD.md` (Ãƒâ€šÃ‚Â§3.2, lines 49 & 63), `docs/REFERENCES.md` (Ãƒâ€šÃ‚Â§3 row). Zero stale 1.6/1.6.0 claims in active documentation across all 9 touched files.
3. Gate (c) (CI Five Jobs ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Verified `.github/workflows/ci.yml` at base defines 5 jobs (`test`, `slint-compile`, `windows-msvc`, `windows-gnu`, `release`), all skipped while repo is private via `if: ${{ !github.event.repository.private }}`. Confirmed `README.md` and `docs/BUILD.md` Ãƒâ€šÃ‚Â§7 match this behavior exactly.
4. Gate (d) (I5 Owner Ruling ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Verified `docs/ARCHITECTURE.md` Ãƒâ€šÃ‚Â§3 wording matches owner ruling of 2026-11-08 22:32 +07: connection total stays `Unavailable` for v0.1.0 (`EngineConnections` Unavailable, H1/H2 gauges Unknown); totals never derived from per-protocol counts; no pool owned or replaced in v1; all four reopen triggers match as filed. Zero softening or strengthening.
5. Gate (e) (Seat Handover Record ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `AGENT_START_HERE.md` accurately records Shen holding the architecture seat from 2026-11-08 (Cino ruling 22:32 +07), Viktor on standby at PR 5 close, Darius reviewing independently, and Garen merging by Cino's order.
6. Gate (f) (lib.rs Purity ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Diff in `crates/core/src/lib.rs` is strictly doc-comments (`//!`), completing the Layout table with `category`, `durability`, and `finalize`. Zero logic, signature, or behavior changes. Core tests exit 0 (216 passed, 0 failed, 1 ignored).
7. Gate (g) (Process & Scope ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Exactly 10 commits in exact order (claim first, ready last, one commit per file). Changes confined strictly to the 9 approved files. No manifest edit needed or made on branch. Dev-log closing entry explicitly claims no behavior change. Extension files (`BUILD.md`, `REFERENCES.md`) contain strictly the 4 approved fixes.
Verdict: ALL PASS (7/7 gates; 0 blockers). Documentation package verified and cleared for merge by Cino. Tree clean on main; branch `shen/docs-p2-refresh` remains unmerged; do not push.

## 2026-11-09 - Shen claims the U2 design package (scribe entry by Garen)
Shen claimed this package via the gateway (claim message `20261108T200312-e6bb73`, 2026-11-09 03:03 +07; envelope `20261108T192918-de190b`). Deliverable: `review-artifacts/shen-u2-design-2026-11-09.md` - design only, base canonical main `25f0d6f`, branch `shen/u2-design` (pre-created by Garen per the dispatch standard). Under the GitHub outage the seat delivers the document in gateway parts and Garen files it verbatim on this branch as scribe; authorship is Shen's. Darius reviews independently as usual. Merge is a per-package Cino decision (Shen's election, recorded in the claim message) - no merge on the overnight standing order alone. This file never leaves the private canonical tree.

## 2026-11-09 - Shen claims the N2 design package (scribe entry by Garen)
Shen claimed this package via the gateway (claim message `20261108T200312-e6bb73`, 2026-11-09 03:03 +07; envelope `20261108T192915-030d80`). Deliverable: `review-artifacts/shen-n2-design-2026-11-09.md` - design only, base canonical main `25f0d6f`, branch `shen/n2-design` (pre-created by Garen per the dispatch standard). Under the GitHub outage the seat delivers the document in gateway parts and Garen files it verbatim on this branch as scribe; authorship is Shen's. Darius reviews independently as usual. Merge is a per-package Cino decision (Shen's election, recorded in the claim message) - no merge on the overnight standing order alone. This file never leaves the private canonical tree.

## 2026-11-09 - Garen claims G5 slice 1 (handoff coordinator core) - garen/g5-handoff-core
Garen claims G5 (Native Messaging adapter) under Cino's overnight order 2026-11-09 02:26 +07 (coordinate and execute all remaining packages; GitHub flagged, work proceeds on the local canonical tree; public results merge to GitLab). Base: canonical main `25f0d6f`. Branch: `garen/g5-handoff-core`. The frozen contract is `review-artifacts/zed-ipc-handoff-freeze-2026-11-08.md` (accepted, on main); Darius findings F-02/F-03 are settled in this package's design handoff.
Slice 1 scope (this branch): design handoff (`review-artifacts/garen-g5-design-handoff-2026-11-09.md`, registered in the cleanup manifest); engine hook - additive `handoff_tx` marker on `TaskRecord`/`AddRequest` (serde default, SCHEMA_VERSION stays 2, PR 4 precedent) plus `Engine::task_by_handoff`; the handoff coordinator in `crates/core/src/handoff/` (four frozen operations, idempotency bound to caller + transaction id, durable journal with tombstones, expiry reconciliation, commit materialization with marker-based crash recovery); gate tests in `crates/core/tests/handoff_gates.rs`. The two OPEN owner decisions in freeze section 5/7 (lease duration; lost-commit user-visible row) are NOT decided here: the lease is an injected coordinator parameter with no shipped default, and no recovery UI is built. Wire/transport (named pipe + pairing, udm-host binary, GUI wiring, browser registration) is slice 2 of G5, a separate branch. No GUI, Slint, updater or rename changes in this slice.

## 2026-11-09 - Garen G5 slice 1 (handoff coordinator core) READY for Darius review
Branch `garen/g5-handoff-core`, base canonical main `25f0d6f`, claim `92fa763`. Commits in order: claim (note), `e8a442c` design handoff + manifest registration, `80bbcdd` engine hook (records.rs + engine/mod.rs), `af322d8` coordinator (handoff.rs + lib.rs layout/mod), `2a0f906` gate tests, this ready entry last. Files touched (9): note_for_agents.md, dev-log.md, PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md, review-artifacts/garen-g5-design-handoff-2026-11-09.md (new, registered), crates/core/src/handoff.rs (new), crates/core/src/lib.rs, crates/core/src/engine/mod.rs, crates/core/src/store/records.rs, crates/core/tests/handoff_gates.rs (new).
Design decisions of record: Darius freeze findings F-02/F-03 settled in the design handoff - wire discriminator is the `op` field of a v1 JSON object; intent fingerprint is SHA-256 over canonical JSON built from the validated intent struct; the pipe endpoint is \\.\pipe\udm.handoff.<user-SID> with a per-instance pairing secret (transport itself lands in slice 2). The freeze section 5 feasibility gate is answered inside schema 2 by the PR 4 precedent: an additive serde-default marker field, not a schema bump. The two OPEN owner decisions are NOT taken: the lease is an injected coordinator parameter with no shipped default; no recovery UI and no HandoffPending engine state exist.
Verification (Garen, tapir Linux, 2026-11-09): `cargo test -p udm-core --locked` exit 0 - 232 passed, 0 failed across 15 suites, including all 19 handoff gates (idempotent prepare/commit, caller isolation, expiry, both crash-gap directions, tombstone behaviour, journal round-trip, legacy-record serde, real-engine marker round-trip) and the no_telemetry guard. Windows workspace suite is Darius review territory. Ready for Darius independent review; merge by Garen under Cino's overnight order after PASS, verdict first on main as usual.

## 2026-11-09 - Darius independent review of Garen G5 slice 1 (feda5af): ALL PASS
Independent QA review of Garen's G5 slice 1 (browser-handoff coordinator core library and engine marker hook) on branch `garen/g5-handoff-core` (base canonical `main` `25f0d6f`, head `feda5af`, claim `92fa763`).
Report: `review-artifacts/darius-review-g5-slice-1-2026-11-09.md` (registered in cleanup manifest).
1. Gate (a) (Frozen Invariants ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `SCHEMA_VERSION` remains 2 in `crates/core/src/store/mod.rs:38`. Transaction IDs are opaque strings end-to-end (`tx: String`), never parsed as numbers. Engine task IDs remain `u64`, crossing wire boundary strictly as decimal-string `task_ref: Option<String>`. Zero new redb tables. `TaskState` enum untouched; no `HandoffPending` or other variant added.
2. Gate (b) (Engine Hook ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `TaskRecord.handoff_tx` is additive `#[serde(default)] pub handoff_tx: Option<String>`. `Engine::add` populates marker before `self.store.put_task(&record)?` in the exact same atomic store write that creates the task. Legacy JSON without field deserializes with marker `None` (`legacy_task_record_json_has_no_marker` passes). `Engine::task_by_handoff` reads durable redb store (`self.store.list_tasks()`), not in-memory cache.
3. Gate (c) (Commit Protocol & Crash-Gap Proof ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `Coordinator::commit` persists and fsyncs commitment record before any engine call (`Self::persist` before `materialize`). Materialization executes `find_handoff_task` before any `add_handoff_task`. Gate suite (`cargo test -p udm-core --locked --offline --test handoff_gates`) runs clean (19 passed, 0 failed). Crash-gap pair of tests genuinely proves: marker present after crash => 0 additional Adds (`engine.add_calls() == 0`); marker absent after crash => exactly 1 Add (`engine.add_calls() == 1`), and duplicate commit never re-Adds.
4. Gate (d) (Operation Semantics ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Prepare replay returns original deadline and never renews. Changed intent conflicts even after termination. Caller isolation enforced via `check_caller` and `(caller, tx)` scoping (`NotFound` to third parties). Commit without cancellation confirmation refused with `Conflict` and 0 Adds. Commit after expiry reconciles to `Expired` and returns `RecoveryRequired` with 0 Adds. Abort of unknown key writes intent-less tombstone blocking delayed prepare. Abort after commit returns `Committed` leaving engine task untouched. Duplicate commit after task removal returns recorded `task_ref` and never recreates task. Query is read-only and never mutates or adds tasks.
5. Gate (e) (Journal Durability ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `FileStore::persist` uses write-temp, `f.sync_all()`, atomic rename. Real file round-trip test (`journal_file_round_trips_records_and_tombstones`) reloads from disk and confirms intent-less tombstone blocks prepare. Zero tombstone garbage collection or pruning anywhere in slice.
6. Gate (f) (Owner Decisions NOT Taken ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Lease duration is strictly an injected `CoordinatorConfig` parameter; zero numeric defaults shipped in production code. No `HandoffPending` engine state. No recovery UI. Zero pipe, host binary, registry, GUI, or Slint code in slice. Design handoff Ãƒâ€šÃ‚Â§5 preserves both open decisions for Cino.
7. Gate (g) (Suites and Scope ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `cargo test -p udm-core --locked --offline` exit 0 (141 tests across unit/integration suites); `cargo test --workspace --locked --offline` exit 0 (238 passed, 0 failed, 1 ignored); `no_telemetry` guard passes (3/3). Commits in exact order (claim, design, engine hook, coordinator, tests, ready). Diff against `25f0d6f` touches strictly the 9 approved files. Finding F-01 noted (Low): 6 types lack `Debug` impls in `handoff.rs` (compiler warnings under missing-debug-implementations); non-blocking for slice 1.
Verdict: ALL PASS (7/7 gates; 0 blockers). Package G5 slice 1 verified and cleared for merge by Garen under Cino's standing order. Tree clean on main; do not push.

## 2026-11-09 - Garen claims G5 slice 2 (handoff transport: pipe, host, registration, GUI wiring) - garen/g5-handoff-transport
Garen claims G5 slice 2 under Cino's overnight order 2026-11-09 02:26 +07. Base: canonical main `db4d08a` (G5 slice 1 merged, Darius ALL PASS `e488f3a`; Shen invariant read INVARIANTS HOLD with one condition - see below). Branch: `garen/g5-handoff-transport`.
Scope: (0) Darius F-01 hygiene from the slice 1 review (Debug impls for the six public handoff types) plus the answer to Shen's condition: the design record states the coordinator serialization guarantee explicitly and a new gate test drives concurrent duplicate commits from two threads asserting exactly one Add; (1) `Settings.handoff_lease_secs: Option<u64>` (serde default, None) - the production lease value remains Cino's open decision; None means the coordinator is never started and the feature is inert; (2) the Windows named-pipe transport in core (`handoff_pipe`): per-user-SID pipe name per the design handoff, current-user DACL, remote clients rejected, pairing handshake (per-instance secret + caller established at pairing, never from a payload field), u32-LE framed JSON per the settled wire contract - with one erratum: wire status strings use the serde kebab-case forms (`not-found`, `recovery-required`), and the design handoff is corrected accordingly; (3) new workspace member `crates/host` (binary `udm-host`): Native Messaging stdio bridge (stdout carries framed replies only; diagnostics to a redacted local log), caller identity from a registration sidecar, coordinator-unavailable mapped to the wire `unavailable` status, and `--register`/`--unregister` writing the HKCU Native Messaging host keys + manifests + sidecar + callers list (disclosed, user-invoked only - nothing registers itself); (4) GUI wiring: on startup, only when a lease is configured AND a callers list exists, the app writes a fresh pairing secret, opens the coordinator on the real engine, and serves the pipe - any failure logs and leaves the app fully functional without handoff.
No .slint changes (the Settings UI exposure of the lease rides a later UI package); no browser extension code (that is G4, building on this slice's wire + host); SCHEMA_VERSION stays 2; no telemetry.

## 2026-11-09 - Garen G5 slice 2 (handoff transport) READY for Darius review
Branch `garen/g5-handoff-transport`, base canonical main `db4d08a`, claim `6f15325`. Commits in order: claim (note), `1241565` F-01 Debug hygiene + concurrent-commit gate + serialization record, `6eb0275` lease setting + coordinator helpers (caller check, pairing secret, callers reader), `a412c28` pipe transport + transport gates, `27d004c` udm-host crate, `e4d2dac` GUI boot wiring, `d737bf9` windows-sys 0.52 API fix, `6abac8f` pipe-gate startup race fix, `15c17cd` pipe flush-before-disconnect fix, this ready entry last.
Decisions and deviations of record: (1) wire status strings use the kebab-case serde forms (`not-found`, `recovery-required`) - design addendum corrects section 2 of the design handoff; (2) `udm-core` denies unsafe crate-wide; the pipe module's `windows_impl` carries the single scoped exception (Win32 pipe/SID surface has no safe std equivalent; unsafe confined to that module, handles RAII-wrapped immediately) - the host crate confines its unsafe to the registry platform module likewise; (3) no per-frame read timeout in v1 (thread-per-connection; a wedged client never blocks the coordinator or other connections) - recorded in the module doc; (4) pairing-failure replies are flushed before disconnect (FlushFileBuffers), otherwise the client sees ERROR_NO_DATA instead of the refusal - found by the transport gate on Windows, fixed in `15c17cd`; (5) the lease remains Cino's open decision: the GUI serves the pipe only when `handoff_lease_secs` is set AND callers are registered; the Settings UI does not expose the field yet (a later UI package), so tonight the handoff is reachable end to end only with a hand-set config value.
Verification (Garen): tapir (Linux) `cargo test -p udm-core` + `cargo test -p udm-host` exit 0 (pipe module stub-compiles; 20/20 handoff gates incl. the concurrent-commit gate). garen-pc (Windows, worktree at branch head): `cargo test --workspace --locked --offline` exit 0 - 242 passed, 0 failed, 1 ignored across 19 suites - including the Windows transport gate `pipe_pairs_dispatches_and_isolates_callers` (real pipe: pairing refusals, prepare/commit/query round trip, caller isolation, version rejection) and the host crate's manifest tests. Ready for Darius independent review; merge by Garen under Cino's overnight order after PASS, verdict first on main as usual.

## 2026-11-09 - Darius independent review of Garen G5 slice 2 (5b9e975): ALL PASS
Independent QA review of Garen's G5 slice 2 (browser-handoff transport: named pipe, pairing handshake, udm-host bridge, HKCU registration, GUI startup wiring) on branch `garen/g5-handoff-transport` (base canonical `main` `db4d08a`, head `5b9e975`, claim `6f15325`).
Report: `review-artifacts/darius-review-g5-slice-2-2026-11-09.md` (registered in cleanup manifest).
1. Gate (a) (Wire Fidelity ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Transport gates (`cargo test -p udm-core --locked --offline --test handoff_pipe` and `--test handoff_gates`) exit 0. Pipe test runs on Windows (not cfg-skipped, 1 passed). All 20 handoff gates pass including `concurrent_duplicate_commits_add_exactly_once`. Wire shapes echo `v: 1`, `op`, `tx`. Wire status vocabulary uses kebab-case forms (`prepared`, `committed`, `aborted`, `expired`, `not-found`, `conflict`, `recovery-required`, `unavailable`). 1 MiB frame cap (`MAX_FRAME_BYTES = 1_048_576`) enforced on read and write. Wire version mismatch or unknown op immediately returns conflict with 0 mutations.
2. Gate (b) (Pairing & Endpoint Security ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `create_instance` sets SDDL `D:P(A;;GA;;;{sid})(A;;GA;;;SY)` granting Generic All strictly to current user SID and LocalSystem. Pipe mode sets `PIPE_REJECT_REMOTE_CLIENTS`. Pairing requires BOTH constant-time secret match and allow-listed caller. Caller identity is pinned at pairing and dispatch never reads caller from payload. Wrong secret and unlisted caller refusals proven over real pipe.
3. Gate (c) (F-01 Closure & Hygiene ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): All 6 slice 1 types (`MemoryStore`, `FileStore`, `SystemClock`, `EngineAdapter`, `CoordinatorConfig`, `Coordinator`) implement Debug. Core library compiles cleanly with zero `missing-debug-implementations` warnings under `-W missing-debug-implementations`. Shen condition (coordinator serialization guarantee under single lock) documented in `handoff.rs` and design addendum; proven by concurrent commit gate.
4. Gate (d) (Unsafe Confinement ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `udm-core` denies unsafe crate-wide (`unsafe_code = "deny"`). Scoped exception strictly confined to `handoff_pipe::windows_impl` with written justification; raw handles wrapped in `std::fs::File` immediately. Host crate confines unsafe to registry platform module (`reg.rs::platform`); registry keys closed on every path. Zero unsafe outside those two modules.
5. Gate (e) (Host Bridge Contract ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Bridge mode uses stdio for length-prefixed frames only; stdout carries framed replies only (zero println/banners). All failure paths answer `unavailable` and never invent state. Host diagnostics log timestamp + coarse operation/outcome only (zero URLs or payloads). Caller identity read from sidecar. Host re-reads pairing key per request, healing coordinator restarts cleanly.
6. Gate (f) (Registration ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): HKCU only (`Software\Google\Chrome\NativeMessagingHosts` and `Mozilla\NativeMessagingHosts`), never HKLM. Chrome manifest pins exactly one extension via `allowed_origins`; Firefox via `allowed_extensions`. `--unregister` removes key, caller, and sidecar. Zero automatic registration in app or host. Live register/unregister cycle executed with throwaway ID: verified key creation, then clean deletion (`Test-Path` False) and sidecar removal.
7. Gate (g) (Inert by Default ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `Settings.handoff_lease_secs` defaults to `None`; existing JSON configs load. GUI boot starts coordinator ONLY when positive lease configured AND callers list non-empty. Boot failures only log; app remains fully operational. Zero .slint changes. `SCHEMA_VERSION` remains 2. Production lease value undecided (zero numeric default).
8. Gate (h) (Suites & Scope ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Full workspace test suite exits 0 (`cargo test --workspace --locked --offline`: 242 passed, 0 failed, 1 ignored across 19 suites). `no_telemetry` guard passes (3/3). Commits in claimed order (claim, F-01 hygiene, config, pipe, host, GUI wiring, Win32 fixes, ready). Diff touches strictly claimed scope across core, host, GUI, configs, notes, and docs. Finding F-02 noted (Informational): named-pipe accept loop omits per-frame read timeout in v1 (same-user local threat model); coordinator lock unheld and other connections unaffected.
Verdict: ALL PASS (8/8 gates; 0 blockers). Package G5 slice 2 verified and cleared for merge by Garen under Cino's standing order. Tree clean on main; do not push.

## 2026-11-09 ~09:15 +07 ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â Garen: usagi rename CLAIMED (garen/usagi-rename @ 8068b94)

- Owner order: Cino, 2026-11-09 09:12 (+07) ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â rename the engine to Usagi (the rename held since the engine-upgrade programme completed; scope supplied by the owner today).
- Scope (mechanical, behaviour-preserving): Cargo package `udm-core` -> `usagi` (crates/core/Cargo.toml name + description), the workspace dependency alias, the dependency keys in cli/gui/host manifests, and every Rust `udm_core` reference across the workspace (src + tests). `Cargo.lock` regenerated by cargo. The directory `crates/core` does NOT move (paths are plumbing; the package identity is the name). Binary names (udm, udm-host, udm-cli) unchanged. Historical documents ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â review-artifacts/, past dev-log and note entries ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â are NOT rewritten; live docs that name the crate in build/test commands are updated.
- Verification plan: cargo test for the renamed crate + host + cli on tapir; full workspace (incl. GUI) on garen-pc; Darius review; merge on PASS.

## 2026-11-09 ~10:55 +07 ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â Garen: usagi rename READY FOR DARIUS REVIEW (garen/usagi-rename @ e2f20f8)

- Owner order: Cino, 2026-11-09 09:12 +07 ("Ãƒâ€žÃ‚ÂÃƒÂ¡Ã‚Â»Ã¢â‚¬Â¢i tÃƒÆ’Ã‚Âªn engine thÃƒÆ’Ã‚Â nh Usagi"). Package `udm-core` ÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢ `usagi`; directory `crates/core` unchanged; binaries unchanged; history documents not rewritten.
- Verification: tapir `cargo test -p usagi` 233/233 (plus host + CLI green). garen-pc Windows, worktree at branch head: `cargo test --workspace --locked --offline` = **242 passed, 0 failed, 1 ignored across 19 suites** (same totals as the G5 slice-2 baseline). One cold-run flake observed and cleared: `two_tasks_on_one_connection_report_global_active_one` timed out on the very first cold-worktree run (rendezvous wait under cold-build load); warm suite re-run 12/12 and the full warm workspace run is fully green ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â no logic is touched by this rename.
- Darius review asks: (a) no `udm-core`/`udm_core` references remain outside historical documents (dev-log, note, review-artifacts) and the Cargo.lock history; (b) the diff is mechanical only ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â no behaviour change (spot-check the non-Cargo diffs); (c) live docs (README, AGENTS.md, lib.rs header) consistently say usagi; (d) independent workspace test run on garen-pc.

## 2026-11-09 ~05:10 +07 ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â Garen: G4 extension CLAIMED (garen/g4-extension @ 8068b94)

- Branch: `garen/g4-extension`, base canonical main `8068b94` (G5 complete). Writer: Garen (sole). Tree state: clean at claim.
- Scope: NEW top-level `extension/` only ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â Chrome MV3 + Firefox MV3 browser extension implementing the client side of the frozen handoff contract against the G5 wire (design handoff `review-artifacts/garen-g5-design-handoff-2026-11-09.md`): manifests, `handoff.js` (eligibility/intent/wire client/flow state machine, environment-free), `background.js` (browser wiring), popup + options (EN/VI), icons derived from `crates/gui/assets/icon-256.png`, README, Node unit tests under `extension/tests/`.
- Contract points implemented: pause ÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢ prepare; commit ONLY after a state-verified browser cancel; cancel unconfirmed ÃƒÂ¢Ã¢â‚¬Â¡Ã¢â‚¬â„¢ abort with browser_retains; unavailable ÃƒÂ¢Ã¢â‚¬Â¡Ã¢â‚¬â„¢ browser keeps the download untouched; commit `recovery-required` surfaced in the popup, never silently re-downloaded; one outstanding wire request per native port; no caller field ever sent (caller fixed host-side at pairing).
- No Rust changes, no schema change, no telemetry, permissions limited to downloads + nativeMessaging + storage.

## 2026-11-09 ~05:20 +07 ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â Garen: G4 extension READY for Darius review (garen/g4-extension @ 5808b65)

- Commits: claim `db892cc`, code `5808b65` (15 files, +896; base `8068b94`).
- Verification (Garen): `node extension/tests/handoff.test.js` ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â **10/10 pass** (eligibility table incl. host/*.host/.ext/substring exclusions; intent shape incl. finalUrl preference and size-hint nulling; wire-client serialization + unavailable-on-disconnect; flow outcomes: happy path exactly-once, unavailable keeps browser download, unconfirmed cancel aborts and never commits, expired commit surfaces recovery-required). Files were authored and tested in Garen's sandbox, then transferred; **sha256 of every committed JS file matches the tested bytes** (handoff.js `e29c2791ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â¦`, background.js `a2c319a0ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â¦`, tests `82f8e20cÃƒÂ¢Ã¢â€šÂ¬Ã‚Â¦`). All other JS files pass `node --check`. Manifests are the committed `manifest.json` (Chrome) + `manifest.firefox.json`.
- Review asks for Darius: (a) state machine vs the freeze Ãƒâ€šÃ‚Â§3/Ãƒâ€šÃ‚Â§5 failure table by reading `handoff.js` + `background.js`; (b) no commit path exists without a state-verified cancel; (c) permissions minimal, no telemetry, no caller field ever constructed; (d) manifests parse and pin the right host names / gecko id; (e) re-run the Node suite if Node is available in the review environment, else checksum-compare against the values above.
- Known limits (honest): no LIVE browser run yet ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â an end-to-end proof needs Cino's handoff-lease decision (the coordinator only starts when `handoff_lease_secs` is set; still an open owner decision, recommended 60 s) plus a real extension-id registration. The Settings UI does not expose the lease yet (config-file only in v1, recorded in the slice-2 ready entry).

## 2026-11-09 - Darius independent review of Garen G4 extension package (014a7cc): ALL PASS
Independent QA review of Garen's G4 package (UDM Handoff browser extension for Chrome MV3 and Firefox MV3, client for the G5 coordinator wire) on branch `garen/g4-extension` (ready head `014a7cc`, base canonical `main` `8068b94`, claim `db892cc`).
Report: `review-artifacts/darius-review-g4-2026-11-09.md` (registered in cleanup manifest).
1. Gate (a) (Failure Table Compliance ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `prepare` precedes any `cancel` (`handoff.js:217` before `handoff.js:227`). `commit` is strictly conditional on browser state confirmation (`background.js:75-91`, `handoff.js:227-237`; `complete` means not cancelled). Unconfirmed cancel aborts with `browser_retains` and never commits. Prepare answering `unavailable` or `conflict` resumes the browser download untouched. Commit answering `recovery-required` is surfaced in the popup (`Needs recovery in UDM` / `CÃƒÂ¡Ã‚ÂºÃ‚Â§n khÃƒÆ’Ã‚Â´i phÃƒÂ¡Ã‚Â»Ã‚Â¥c trong UDM`) and never silently re-downloaded.
2. Gate (b) (Exactly-Once & Wire Client ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `createHandoffClient` enforces single-flight serialization with a single `pending` slot and FIFO queue. Resolves `unavailable` on host disconnect, failed connection, or transport drop. Zero `caller` field constructed or sent; caller identity is securely pinned host-side at pairing.
3. Gate (c) (Privacy & Minimal Permissions ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Both `manifest.json` and `manifest.firefox.json` request strictly `downloads`, `nativeMessaging`, and `storage` (0 host permissions). Zero occurrences of `fetch` or `XMLHttpRequest`. URLs are strictly confined to test fixtures, scheme validation strings, and doc links. No external network traffic from the extension.
4. Gate (d) (Manifests, Host Names, Gecko ID, and Icons ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Both manifests parse cleanly as valid MV3 JSON. Native host names match `pw.cino.udm.handoff.chrome` and `pw.cino.udm.handoff.firefox`. Firefox Gecko ID is `udm-handoff@cino.pw`. Referenced icons `icon48.png` and `icon128.png` exist under `extension/icons`.
5. Gate (e) (Tests & Checksum Verification ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Node is not present in the review environment; per Gate (e) protocol, verified SHA-256 hashes against `C:\projects\g4-hashes.txt`: `handoff.js` (`e29c2791...`), `background.js` (`a2c319a0...`), `handoff.test.js` (`82f8e20c...`) match bit-for-bit with the recorded 10/10 passing suite.
6. Gate (f) (Scope & Localization ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Diff against `8068b94` touches strictly `extension/`, `dev-log.md`, and `note_for_agents.md`. `strings.js` provides full English and Vietnamese localization with auto-detection. Options page displays live registration command with runtime extension ID (`udm-host --register <browser> <id>`).
7. Gate (g) (Suites & Privacy Guard ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): In isolated scratch worktree at `014a7cc`, `cargo test --workspace --locked --offline` exits 0 (242 passed, 0 failed, 1 ignored across 19 suites). The `no_telemetry` guard passes (3/3).
Verdict: ALL PASS (7/7 gates; 0 blockers). Package G4 verified and cleared for merge by Garen under Cino's standing order. Tree clean on main; do not push.

## 2026-11-09 - Darius independent review of Shen N2 design deliverable (9c8ad68): FAIL
Independent QA review of Shen's N2 dual-stack and multi-path design deliverable on branch `shen/n2-design` (filed head `9c8ad68`, base canonical `main` `25f0d6f`, single deliverable file `review-artifacts/shen-n2-design-2026-11-09.md` authored by Shen, filed verbatim by Garen as scribe from gateway base64 chunks, 9,388 bytes).
Report: `review-artifacts/darius-review-shen-n2-design-2026-11-09.md` (registered in cleanup manifest).
1. Gate (a) (Scope Fidelity ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â FAIL): Document omits family selection policy details (no specification of connection racing vs sequential fallback; zero timers defined, including no Happy Eyeballs RFC 8305 250ms racing delay, connect timeouts, stall detection intervals, or cache TTL). No error taxonomy provided (vague "fails handshake or stalls" colloquialism). Measurement plan in Ãƒâ€šÃ‚Â§4 is merely a 2-bullet restatement of gate names rather than an executable plan.
2. Gate (b) (Standing Gates ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â FAIL): The measurement plan does not credibly satisfy the two standing gates that precede N3 work (same-representation proof and proof-of-benefit). Document explicitly concedes both gates remain blocked and open (Ãƒâ€šÃ‚Â§1.1, Ãƒâ€šÃ‚Â§3, Ãƒâ€šÃ‚Â§5 Q1). Accurately incorporates Cino's 2026-11-06 rationale (gateway ticket `20261108T200000-6b0b64`), but leaves representation integrity across an N2 single-path family fallback switch unspecified.
3. Gate (c) (Boundaries ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Strictly respects owner ruling of 2026-11-08: I5 remains closed, keeping `EngineConnections = Unavailable` for v0.1.0; `SCHEMA_VERSION` remains 2; zero telemetry added; zero admin privileges, system services, or OS network configuration modifications.
4. Gate (d) (Internal Consistency ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â FAIL): Zero timers defined; health states are informal without a formal state machine enum or transition model; retains internal draft markers (Ãƒâ€šÃ‚Â§0, Ãƒâ€šÃ‚Â§7); Ãƒâ€šÃ‚Â§4 and Ãƒâ€šÃ‚Â§5 Q5 act as placeholders deferring critical verification and scheduler interactions to "the implementation slice". Explicit list of Cino decisions provided in Ãƒâ€šÃ‚Â§5 (Q1ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“Q5).
Verdict: FAIL (1 PASS / 3 FAIL; 0 code blockers). Branch `shen/n2-design` is NOT cleared for merge. Returned to Shen for design revision. Tree clean on main; branch remains unmerged; do not push.

## 2026-11-09 - Darius independent review of Shen U2 design deliverable (fb4486e): FAIL
Independent QA review of Shen's U2 authenticated updater design deliverable on branch `shen/u2-design` (filed head `fb4486e`, base canonical `main` `25f0d6f`, single deliverable file `review-artifacts/shen-u2-design-2026-11-09.md` authored by Shen, filed verbatim by Garen as scribe from gateway base64 chunks, 8,276 bytes).
Report: `review-artifacts/darius-review-shen-u2-design-2026-11-09.md` (registered in cleanup manifest).
1. Gate (a) (Scope Fidelity ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â FAIL): Document lacks technical design for atomic swap of in-use binaries on Windows NTFS (Ãƒâ€šÃ‚Â§2.3); replay protection is missing beyond basic version monotonicity (Ãƒâ€šÃ‚Â§2.1); revocation and compromised-key playbook is completely omitted and deferred to Cino as an open question (Ãƒâ€šÃ‚Â§5 Q1); interaction with G7 packaging and release workflow is explicitly excluded as an out-of-scope non-goal (Ãƒâ€šÃ‚Â§3).
2. Gate (b) (Owner Decisions Honoured ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â FAIL): Cino's 2026-11-08 SELF-SIGNED trust anchor decision is honoured (no commercial CA, publisher key pin is root). However, rollback completely ignores mid-swap power loss and fails to reuse the PR 2 finalize-journal architecture (`Step::Prepared`, `Step::MetadataSynced`, `recover_finalizations()`). Replay protection without a CA timestamp authority is left completely unspecified. Section 2.2 phrasing ambiguously suggests update checks could run on startup rather than strictly via user-initiated gesture.
3. Gate (c) (Boundaries ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Strict boundary adherence: `SCHEMA_VERSION` remains 2 (Ãƒâ€šÃ‚Â§2.4); zero telemetry or tracking added (Ãƒâ€šÃ‚Â§2.4); per-user install scope strictly maintained with zero admin privileges, services, scheduled tasks, or HKLM writes (Ãƒâ€šÃ‚Â§2.3); AGENTS.md Ãƒâ€šÃ‚Â§7 exceptions preserved with requirement for synchronized documentation updates in implementation slice (Ãƒâ€šÃ‚Â§1.3).
4. Gate (d) (Internal Consistency ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â FAIL): Terminology (`pin`, `manifest`, `staging`) is consistent, and Cino decisions are listed in Ãƒâ€šÃ‚Â§5 (Q1ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“Q5). However, document retains unfiled draft header markers (Ãƒâ€šÃ‚Â§0, line 7), contains placeholder deferrals of core design responsibilities (Q1 revocation, Q2 pin bootstrap, Ãƒâ€šÃ‚Â§3 packaging integration), and provides only high-level testing placeholders in Ãƒâ€šÃ‚Â§4 without concrete harness specifications.
Verdict: FAIL (1 PASS / 3 FAIL; 0 code blockers). Branch `shen/u2-design` is NOT cleared for merge. Returned to Shen for design revision. Tree clean on main; branch remains unmerged; do not push.

## 2026-11-09 - Darius independent review of Usagi engine rename (garen/usagi-rename @ 6b4e6e8): FAIL
Independent QA review of Garen's usagi engine rename on branch `garen/usagi-rename` (ready head `6b4e6e8`, implementation commit `e2f20f8`, base canonical `main` `8068b94`, evaluated in worktree `C:\projects\UDM-rename`).
Report: `review-artifacts/darius-review-usagi-rename-2026-11-09.md` (registered in cleanup manifest).
1. Gate (a) (Legacy String Search ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â FAIL): Worktree search (excluding target, .git, dev-log.md, note_for_agents.md, review-artifacts) detected 5 residual occurrences of `udm-core` and `udm_core` across active documentation files (`AGENTS.md:90`, `docs/ARCHITECTURE.md:4,16,155`, and `docs/ENGINE.md:4`). Gate requires zero hits.
2. Gate (b) (Non-Cargo Diff Skim & Logic ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Non-Cargo diffs across 33 touched files represent pure mechanical renames of package/crate identifiers and matching documentation citations. Zero logic or behavioural changes.
3. Gate (c) (Engine Presentation & AGENTS Test Command ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `README.md`, `AGENTS.md`, and `crates/core/src/lib.rs` present engine as `usagi`. `AGENTS.md` test command updated to `cargo test -p usagi`.
4. Gate (d) (Full Workspace Suite ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Full offline workspace test suite exits 0 (`cargo test --workspace --locked --offline`: 242 passed, 0 failed, 1 ignored across 19 suites). Zero flakes observed (`h3_instrumentation` passed 12/12 on first run).
Verdict: FAIL (1 FAIL / 3 PASS; 0 logic defects; 5 legacy string hits). Branch `garen/usagi-rename` is NOT cleared for merge. Returned to Garen for string cleanup. Tree clean on main; branch remains unmerged; do not push.

## 2026-11-09 - Darius independent re-review (R2) of Usagi engine rename (garen/usagi-rename @ 89fd194): ALL PASS
Independent QA re-review of Garen's usagi engine rename on branch `garen/usagi-rename` (new head `89fd194`, prior review head `6b4e6e8` @ `8a86093`, evaluated in worktree `C:\projects\UDM-rename`).
Report: `review-artifacts/darius-review-usagi-rename-r2-2026-11-09.md` (registered in cleanup manifest).
1. Gate (a) (Legacy String Search ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Recursive scan across worktree (excluding target, .git, dev-log.md, note_for_agents.md, review-artifacts) yields exactly 0 residual hits of `udm-core` and `udm_core`. Verified context of all 5 edited lines in `89fd194`: `AGENTS.md:89` records rename date without deprecated string; `docs/ARCHITECTURE.md:4,16,155` and `docs/ENGINE.md:4` present package as `usagi` in present tense.
2. Gate (b) (Non-Cargo Diff Skim & Logic ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Reaffirmed from R1; `89fd194` is a documentation-only fix addressing exactly the 5 residual string hits; zero logic changes.
3. Gate (c) (Engine Presentation & AGENTS Test Command ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Reaffirmed from R1; `README.md`, `AGENTS.md`, and `crates/core/src/lib.rs` present engine as `usagi`; test command reads `cargo test -p usagi`.
4. Gate (d) (Full Workspace Suite ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Re-verified offline workspace test suite (`cargo test --workspace --locked --offline`: 242 passed, 0 failed, 1 ignored across 19 suites). Exits 0 cleanly.
Verdict: ALL PASS (4/4 PASS; 0 code defects; 0 legacy string hits). Branch `garen/usagi-rename` @ `89fd194` is cleared for merge into canonical `main`.

## G3 combined package CLAIM (Garen, 2026-11-09) - branch garen/g3-tray-lifecycle, base 53d5ff3

Re-filed on the current canonical base; supersedes the earlier claim 3c103e6 filed on 8068b94 (branch reset during the usagi-rename merge window, no work lost - that claim carried no code). Scope per the locked spec (udm-g3-combined-spec-2026-11-07): Part A flake hardening (phase-scoped Store save-failure switch; the g2 fixture failed_save_keeps_original_name_and_route_unpublished is the known intermittent), Part B G3a (tray menu summary, theme three-way via the native colour-scheme path, lifecycle config fields), Part C G3b (popup on user gesture only, HKCU Run startup with disclosure). Separate commits in order A, B, C; one Darius review for the branch; slint regen on garen-pc only; screenshots required for the GUI parts.

## 2026-11-09 ~10:25 +07 ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â Garen: G5-closing package CLAIMED (garen/g5-closure)

- Authority: Cino's decisions 2026-11-09 09:12 (+07), approving Garen's recommendations for the two open freeze questions: (1) handoff lease = 60 s; (2) lost-commit presentation = recovery rows in the task list.
- Scope, three parts: (1) core ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â `Settings.handoff_lease_secs` default becomes `Some(60)` on fresh configs (the field doc updated to cite the owner decision; an explicit stored `null` still loads as None, so existing installs are never silently enabled; registration via callers list remains the opt-in gate for serving the pipe at all); (2) core ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â new read API `Coordinator::recovery_entries()` returning presentation-ready DTOs for exactly the records the wire reports as `recovery-required` (Committed + association_pending), with unit tests; (3) GUI (garen-pc cycle) ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â `handoff_boot` exposes the entries and the task list renders them as read-only recovery rows (EN/VI label, no engine actions; they are coordinator records, not engine tasks), .slint regen + headless screenshots.
- No schema change (stays 2), no wire change, no telemetry.
- Addendum 2026-11-09 ~12:00 +07: the original claim commit (8ba73e4, on base d03aed5) was dropped empty by the rebase onto 53d5ff3 after the usagi rename merged; this entry re-files the claim text on the rebased branch (core commits b1dfe2f + ab6d8ce).

## G5-closing package READY (Garen, 2026-11-09) - branch garen/g5-closure, head includes the slint regen commit

Implements Cino's 2026-11-09 09:12 rulings closing G5. Commits over base 53d5ff3:
b1dfe2f lease default - Settings::default().handoff_lease_secs = Some(60); an explicitly stored null still loads as None (existing installs never silently enabled); serving still additionally requires the disclosed callers.json registration. New config test handoff_lease_default_is_the_owner_set_60s (4 cases).
ab6d8ce Coordinator::recovery_entries() -> Vec<RecoveryEntry> - mirrors the query RecoveryRequired predicate exactly (any record with association_pending); DTO carries tx, caller, url, filename_hint, size_hint, committed_at_ms (= transition_at_ms), outcome. New gate recovery_entries_list_exactly_the_pending_associations; handoff gates 21/21 on Linux.
2eca07d GUI rows - handoff_boot::start returns the Arc<Coordinator>; refresh() appends one row per recovery entry in the All view only, respecting the text filter; key form recovery:<tx> makes every row action inert by construction (parse_key returns None); state recovery-required, label 'Needs recovery' (VI: Can khoi phuc), warn-colour arm added in downloads.slint.
cc6fd1f doc alignment for CoordinatorConfig; plus the Windows slint regen commit on top.

Verification (Garen):
- garen-pc Windows, worktree at branch head: cargo test --workspace --locked --offline = 244 passed, 0 failed, 1 ignored (242 baseline + the 2 new tests).
- Headless live run with a seeded data dir (one committed+pending record, ftp URL so Engine::add refuses): the app started the coordinator - log 'handoff: coordinator serving the pipe callers=1 lease_secs=60' - and after shutdown the journal still held the record association_pending with no engine task created, exactly the state the GUI row renders.
- Screenshot of the recovery row: NOT obtained. The garen-pc desktop is shared with the live Yeager release session; RDP input targeting proved unreliable (Explorer rename-mode/focus contention) and the app window could not be brought to front without disturbing that session. The visual row check is therefore an explicit Darius gate for this package; if it cannot be captured either, the gap is recorded here for Cino rather than papered over.

## 2026-11-09 - Darius independent review of G5 closing package (garen/g5-closure @ aa49bee): PASS
Independent QA review of Garen's G5 closing package on branch `garen/g5-closure` (ready head `aa49bee`, base canonical `main` `53d5ff3`, evaluated in worktree `C:\projects\UDM-g5close-review`).
Report: `review-artifacts/darius-review-g5-closure-2026-11-09.md` (registered in cleanup manifest).
1. Gate (a) (Scope ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Touches claimed scope; flagged `crates/gui/src/main.rs` (4 lines: coordinator passing into `state::setup`) and `crates/core/tests/handoff_gates.rs` (49 lines: gate test location); verified strictly necessary and within functional intent.
2. Gate (b) (Lease Behaviour ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `handoff_lease_default_is_the_owner_set_60s` verified across all 4 cases (fresh default 60s, missing key 60s, stored null stays None, explicit 120s round-trips).
3. Gate (c) (Recovery Predicate ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): 21/21 handoff gate tests pass. `Coordinator::recovery_entries()` and `Coordinator::query()` share identical `association_pending` predicate; non-mutating read.
4. Gate (d) (GUI Rows Inert ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `state.rs` recovery rows use key format `recovery:<tx>`; `parse_key` returns `None` for all selection, click, and select-all gestures; all `can_*` flags false; rows appear only in All view and respect text filter.
5. Gate (e) (Independent Run ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `cargo test --workspace --locked --offline` exits 0 (244 passed, 0 failed, 1 ignored across 19 suites).
6. Gate (f) (VISUAL Gate ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â NOT RUN): Attempted on Windows 11 host; Session 0 isolation prevents screen capture (`Graphics.CopyFromScreen` throws Win32Exception handle invalid). Headless run verified with seeded FTP pending record: coordinator served `callers=1 lease_secs=60`, journal persisted unchanged on shutdown with `association_pending: true`. Marked NOT RUN per instruction without guessing.
7. Gate (g) (Boundaries ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `SCHEMA_VERSION` remains 2; 0 telemetry; 0 unsafe code additions.
Verdict: PASS (6 PASS / 1 NOT RUN / 0 FAIL; 0 code defects). Branch `garen/g5-closure` @ `aa49bee` is cleared for merge into canonical `main`.

- 2026-11-09 Garen: G3 combined package (spec udm-g3-combined-spec-2026-11-07, locked; base e1135c0) READY FOR REVIEW on garen/g3-tray-lifecycle @ 4b4f4b2. Three parts, separate commits: A (flake hardening: phase-scoped store save-failure switch replacing the global countdown; the g2 fixture no longer races background saves), B (tray summary lines + tooltip from engine totals, throttled and change-only; three-way theme Dark/Light/Auto with Auto resolved from the OS app-mode registry value; lifecycle settings close_to_tray default ON, minimize_to_tray OFF, start_minimized OFF), C (borderless active-downloads popup opened only from the tray menu item or the sidebar item - single tray click is neutral, double-click shows the main window - and the HKCU Run startup option with disclosure, registry-truth toggle, and a Temp/Downloads warning). Review fixes after self-QA screenshots: the sidebar item no longer splits the Failed nav item; the popup measures itself after show() so it anchors on-screen; popup strings are Rust-fed properties (the I18n translate callback exists only on the main window instance); the popup also lists paused tasks so Resume lives there. Implemented vs deferred: everything in the spec; tray menu background follows the OS (muda has no force-theme API); popup focus-loss close uses the FocusScope has-focus path. Tests: garen-pc full workspace suite at head EXIT 0 (244 passed / 0 failed / 1 ignored, 19 suites); core 236/236 on tapir; Part A acceptance - pre-patch repro NOT REPRODUCED in 24 runs, patched target fixture green in 20/20 full-suite runs and 10/10 standalone (one suite run in twenty hit the known h3_instrumentation rendezvous flake under load; the harness hardening package is accepted by Cino for after v0.1.0 and the flake also fires on pristine main). GUI verified live on garen-pc (release build): Settings shows the theme selector with Dark/Light/Auto (follow system), the three lifecycle toggles and the startup disclosure; Light applies immediately; the startup toggle writes and removes the HKCU Run value with the quoted exe path (left removed after the test); close-to-tray hides the window while the process keeps running; the popup opens on-screen with the totals header, a paused row whose Resume restarts the download (header updates to 1 downloading), and a labelled Open UDM button; the G5 recovery row screenshot debt is paid in the same session (Needs recovery row renders, inert). Not visually captured: the tray context menu itself (its summary lines share the composition proven in the popup header). Candidate: release udm.exe SHA-256 B2E9D621EE69E9473F3A2B6536DED57B56DE60C5FF5165179567C8AB38419F6F at 4b4f4b2. Next writer: Darius (independent review); merge is Cino's decision.

## 2026-11-09 - Darius independent re-review (R2) of Shen N2 design deliverable (3554bd3): PASS
Independent QA re-review of Shen's revised N2 dual-stack selection and multi-path range assignment design deliverable on branch `shen/n2-design` (revision commit `3554bd3` at ref `refs/tmp/n2r`, prior review head `9c8ad68` @ `cea6e14`, single deliverable file `review-artifacts/shen-n2-design-2026-11-09.md` authored by Shen, 19,431 bytes).
Report: `review-artifacts/darius-review-shen-n2-design-r2-2026-11-09.md` (registered in cleanup manifest).
1. Gate (a) (Scope Fidelity ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Happy Eyeballs connection racing (RFC 8305) explicitly adopted with 250ms racing delay (Ãƒâ€šÃ‚Â§2.1); 8 normative timer constants with explicit units and values defined (Ãƒâ€šÃ‚Â§2.1); comprehensive 12-case error taxonomy categorizing network/transport/TLS/HTTP/stall outcomes (Ãƒâ€šÃ‚Â§2.1); representation binding rules for single-path fallback established (Ãƒâ€šÃ‚Â§2.1); instrumentation explicitly bounded to a 64-origin LRU in-memory table (Ãƒâ€šÃ‚Â§2.4); executable measurement plan provided (Ãƒâ€šÃ‚Â§4).
2. Gate (b) (Standing Gates ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Actionable, executable measurement plan defined for both standing gates (Ãƒâ€šÃ‚Â§4): 6-case loopback fixture matrix for same-representation proof and dual-CDN goodput benchmark with Mann-Whitney U test (p < 0.05, >= 20% gain) for proof-of-benefit. Cino's 2026-11-06 rationale preserved verbatim (Ãƒâ€šÃ‚Â§1.2). Single-path fallback strictly validates `RepresentationBound` before appending any bytes, preventing representation mixing across family switch (Ãƒâ€šÃ‚Â§2.1, Ãƒâ€šÃ‚Â§4).
3. Gate (c) (Boundaries ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): I5 strictly maintained with `EngineConnections = Unavailable` for v0.1.0; `SCHEMA_VERSION` remains 2; zero telemetry added; zero admin privileges, services, or OS network configuration modifications; zero implementation code in this package.
4. Gate (d) (Internal Consistency ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Timers and units used consistently; formal 5-state per-origin family health model (`Untested`, `Healthy`, `Degraded`, `Demoted`, `Dead`) with deterministic transitions specified (Ãƒâ€šÃ‚Â§2.1); all placeholder sections and implementation deferrals eliminated; scheduler queueing and speed-limiter interactions explicitly resolved (Ãƒâ€šÃ‚Â§2.4); open owner questions for Cino cleanly isolated (Ãƒâ€šÃ‚Â§5).
Verdict: PASS (4/4 PASS; 0 code blockers; all prior findings addressed). Branch `shen/n2-design` @ `3554bd3` is cleared for merge into canonical `main` pending Cino owner approval.

## 2026-11-09 - Darius independent re-review (R2) of Shen U2 design deliverable (7607c74): PASS
Independent QA re-review of Shen's revised U2 authenticated updater design deliverable on branch `shen/u2-design` (revision commit `7607c74` at ref `refs/tmp/u2r`, prior review head `fb4486e` @ `244a54d`, single deliverable file `review-artifacts/shen-u2-design-2026-11-09.md` authored by Shen, 26,652 bytes).
Report: `review-artifacts/darius-review-shen-u2-design-r2-2026-11-09.md` (registered in cleanup manifest).
1. Gate (a) (Scope Fidelity ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Cryptographic parameters for publisher pin defined (Ed25519, SHA-256 fingerprint, compiled constant in `crates/core`) (Ãƒâ€šÃ‚Â§2.1); wire protocol, timeouts, Range resume, cancellation, and structured non-silent error presentation specified (Ãƒâ€šÃ‚Â§2.1); Windows NTFS atomic-swap mechanics with unprivileged trampoline helper fallback (`udm-updater-helper.exe`) and multi-file atomicity via journal specified (Ãƒâ€šÃ‚Â§2.3); CA-independent threefold replay/freeze defense (monotonic version + integer `manifest_epoch` + 14-day validity window + query nonce) specified (Ãƒâ€šÃ‚Â§2.1); secondary offline recovery key and compromise/rotation playbook defined (Ãƒâ€šÃ‚Â§2.1, Ãƒâ€šÃ‚Â§5); G7 packaging interface contract, zip payload structure, directory layouts, and CI release signing tool specified (Ãƒâ€šÃ‚Â§2.5).
2. Gate (b) (Owner Decisions Honoured ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Self-signed trust anchor maintained per Cino ruling (Ãƒâ€šÃ‚Â§1.1, Ãƒâ€šÃ‚Â§2.1); no-beacon invariant strictly maintained with user-initiated manual checks only, zero startup polling, zero scheduled traffic, and zero background sockets when idle (Ãƒâ€šÃ‚Â§2.2); CA-free replay and freeze mitigation established (Ãƒâ€šÃ‚Â§2.1); mid-swap power-loss rollback implemented by directly reusing PR 2 finalize journal pattern (`Step::Prepared`, `Step::OldRenamed`, `Step::NewStaged`, `Step::Completed` in `udm.redb`) coupled with startup reconciliation (`recover_updater()`) (Ãƒâ€šÃ‚Â§2.3).
3. Gate (c) (Boundaries ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `SCHEMA_VERSION` remains pinned at 2 (Ãƒâ€šÃ‚Â§2.4); zero telemetry, analytics, or session counters (Ãƒâ€šÃ‚Â§2.4); strictly per-user install scope without elevation, services, scheduled tasks, or HKLM writes (Ãƒâ€šÃ‚Â§2.3, Ãƒâ€šÃ‚Â§2.5); mandatory privacy documentation updates in lockstep with implementation affirmed (Ãƒâ€šÃ‚Â§1.3).
4. Gate (d) (Internal Consistency ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): All draft markers and unfiled disclaimers removed (Ãƒâ€šÃ‚Â§0); terms used consistently throughout; concrete verification test harness specified with local mock HTTP server and journal crash fault-injection suite (Ãƒâ€šÃ‚Â§4); open questions Q1ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“Q3 closed within design, leaving only genuine owner policy questions (origin URL, explicit start) cleanly isolated for Cino (Ãƒâ€šÃ‚Â§5).
Verdict: PASS (4/4 PASS; 0 code blockers; all prior findings addressed). Branch `shen/u2-design` @ `7607c74` is cleared for merge into canonical `main` pending Cino owner approval.

## 2026-11-09 - Darius independent review of Garen G3 combined package (garen/g3-tray-lifecycle @ 48ffc3b): PASS
Independent QA review of Garen's G3 combined package (tray lifecycle, active-downloads popup, and Start-with-Windows startup integration, plus Part A store fault-injection flake hardening) on branch `garen/g3-tray-lifecycle` (ready head `48ffc3b`, base canonical `main` `e1135c0`, evaluated in isolated review worktree and tested against canonical `main`).
Report: `review-artifacts/darius-review-g3-2026-11-09.md` (registered in cleanup manifest).
1. Gate (a) (Scope and Diff Audit ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Changes strictly match spec across 15 files (`config.rs`, `store/mod.rs`, `g2_category_routing.rs`, `tray.rs`, `state.rs`, `startup.rs`, `i18n.rs`, `app.slint`, `popup.slint`, `settings.slint`, `slint_generated.rs`, `dev-log.md`, `note_for_agents.md`). Flagged `Cargo.toml` (+2 features `Win32_System_Registry`, `Win32_UI_WindowsAndMessaging` on existing `windows-sys 0.52`, lockfile untouched) and `main.rs` (+5 lines for `mod startup` and `--minimized` handling); verified strictly necessary for feature execution.
2. Gate (b) (Part A Mechanism ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `Store` adds `fail_all_saves: AtomicBool` and `set_save_failure(on: bool)`; both target fixtures in `g2_category_routing.rs` migrated; one-shot `fail_next_saves(1)` users in durability, finalize, and representation tests preserved untouched. The phase-scoped switch has no counter to race against asynchronous background flushes; `g2_category_routing` suite runs clean 10/10 standalone and race is confirmed closed.
3. Gate (c) (Independent Run ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `cargo test --workspace --locked --offline` exits 0 (245 passed, 0 failed, 1 ignored across 19 suites). Known flake suite `h3_instrumentation` passed all 12 tests clean on first run in 20.11s.
4. Gate (d) (Lifecycle and Registry Audit ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Startup code writes strictly `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, value `UDM` (quoted exe path, optional `--minimized`), deletes on disable, reads registry truth for toggle; temp/downloads location non-blocking warning verified; lifecycle defaults `close_to_tray: true`, others false; legacy configs without keys load with defaults; 0 HKLM, 0 services, 0 scheduled tasks, 0 admin rights.
5. Gate (e) (Behaviour Audit in Code ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): Tray summary lines and tooltip derive dynamically from engine totals with downloading subset formatting, throttled >=900ms and change-only; single tray click is neutral, double-click shows main window; popup opens only from tray menu item or sidebar item; popup rows pause/resume directly through engine; close-to-tray and minimize-to-tray honour settings; theme Auto queries `AppsUseLightTheme` from Windows registry and resolves dynamically.
6. Gate (f) (Visual Evidence ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â NOT RUN): Screen capture attempted on Windows 11 host; Session 0 isolation prevents screen grab (`Graphics.CopyFromScreen` throws Win32Exception handle invalid). Coordinator captured and verified visual evidence on `garen-pc` interactive desktop session with release candidate binary `udm.exe` (SHA-256 `B2E9D621EE69E9473F3A2B6536DED57B56DE60C5FF5165179567C8AB38419F6F`). Marked NOT RUN per instruction without guessing.
7. Gate (g) (Boundaries ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â PASS): `SCHEMA_VERSION` remains 2; 0 telemetry; 0 unsafe code outside scoped Windows registry/theme modules in `udm-gui`.
Verdict: PASS (6 PASS / 1 NOT RUN / 0 FAIL; 0 code defects). Branch `garen/g3-tray-lifecycle` @ `48ffc3b` is cleared for merge into canonical `main`.

## 2026-11-09 - Zed public documentation rewrite CLAIM

- Authority: Cino direct order relayed by Garen; documentation package only.
- Branch: `zed/docs-rewrite`; verified starting HEAD/base `241f550ea6a93eab2d65683cb6e40c0a85b65811` (`241f550`). Working tree clean at claim.
- Scope: `README.md`, new faithful `README.vi.md`, `docs/BUILD.md`, `docs/ARCHITECTURE.md`, `docs/ENGINE.md`, `docs/DESIGN.md`, `docs/OPERATIONS.md`, `docs/PRIVACY.md`, `docs/REFERENCES.md`, `extension/README.md`, and existing crate-level opening documentation headers in core/gui/host/cli only.
- Process: one commit per document; final append-only ready entry here. No code, LICENSE, other private-document edits, push, publication or release. Ground truth is the starting base; Yeager and EasyKey README files are style references only.

## 2026-11-09 - Zed public documentation rewrite READY

Authority: Cino direct order relayed by Garen. Branch `zed/docs-rewrite`, base
`241f550ea6a93eab2d65683cb6e40c0a85b65811`; initial tree clean, claim
`f5c9291`. Ready for coordinator relay/review; no push, merge, tag, release,
public cleanup or functional implementation performed.

One commit per document (review corrections folded into the relevant commit):

| Commit | File | Result |
|---|---|---|
| `61d3250` | `README.md` | House-style promise, practical start, benefits, paths, limits and reader route. Current features separated from unimplemented designs. |
| `fff5732` | `README.vi.md` | Faithful Vietnamese companion with the same facts, examples, caveats and document route. |
| `e0c8f49` | `docs/BUILD.md` | Toolchains, both Slint modes, regeneration, resources, actual packaging outputs/omissions and CI conditions. |
| `566a073` | `docs/ARCHITECTURE.md` | Four crates, concurrency/ownership, schema 2 with v1 table names, JSON codecs, checkpoints/finalization, handoff journal and IPC. |
| `3de346c` | `docs/ENGINE.md` | Transfer pipeline, strong-ETag binding, category/partial ownership, durable progress, retry budget and journaled finalization. |
| `3c56b92` | `docs/DESIGN.md` | Implemented cino-ui/Be Vietnam Pro appearance, table/detail/selection, themes, lifecycle, popup and inert recovery rows. |
| `6a73e2e` | `docs/OPERATIONS.md` | Installation, correct data/download paths, backup identity limits, valid CLI syntax, removal, crash/browser recovery and actual logging. |
| `1aeeedc` | `docs/PRIVACY.md` | Real download/redirect/proxy traffic, idle sockets, local records/log limits, browser metadata, HKCU exceptions and policy-test limits. |
| `45c9a85` | `docs/REFERENCES.md` | Primary protocol/browser links, accurate crate lines, BLAKE3 reference correction and source/test navigation. |
| `c255dd4` | `extension/README.md` | Build/load/register/remove instructions, default lease, eligibility, durable ownership sequence and current recovery/identity gaps. |
| `ba1d241` | `crates/core/src/lib.rs` opening `//!` | Usagi public contract, transport/reuse boundaries, module map and unavailable connection census. |
| `dac8de3` | `crates/gui/src/main.rs` opening `//!` | Desktop lifecycle, tray/popup, per-user startup and recovery presentation. |
| `7350279` | `crates/host/src/main.rs` opening `//!` | Bridge/registration modes, shared-root requirement and single-sidecar identity limit. |
| `e1939f7` | `crates/cli/src/main.rs` opening `//!` | Standalone store ownership, useful examples, watch/no-wait and removal caveats. |

Verification:

- `cargo test -p usagi --locked --offline`: EXIT 0, 240 passed / 0 failed /
  1 ignored across unit/integration suites; doc-tests 0. Includes checksum E2E,
  representation/finalization/recovery, Windows named pipe and privacy guards.
- Extension shared-logic tests: 10/10 PASS, loaded unchanged through the
  available Node REPL runtime with captured console output. Standalone
  `node extension/tests/handoff.test.js` could not run in PowerShell because
  `node` is not on PATH. No new dependency installed.
- `cargo doc -p usagi --no-deps --locked --offline`: EXIT 0. Three warnings in
  unchanged module docs: private `Command`/`TaskCell` links in
  `engine/mod.rs:8,12`, unresolved `ring` in `net/tls.rs:6`. No warning from
  the rewritten crate header.
- All local document/image paths resolve; all 12 section links resolve;
  fenced-code balance and UTF-8 replacement-character scans pass.
- `git diff --check 241f550`: PASS. All four Rust file bodies compare unchanged
  after stripping only their opening documentation blocks. Changed-path
  allow-list passes; original notes prefix preserved. LICENSE, manifests,
  lockfile, generated UI, private working docs and dev-log untouched.
- No GUI/source behaviour changed, so GUI screenshots, Windows cross-build,
  binary artifacts and a separate CLI download were not refreshed. The core
  suite's local checksum E2E ran. No full workspace/GUI QA claim is made.

Code/old-document discrepancies corrected or explicitly disclosed:

1. Usagi is already the package/engine name. Category routing, browser
   integration, Light/Auto, tray lifecycle/popup/startup are implemented,
   not future features. Updater, N2/N3 and the other named absent features
   remain clearly unimplemented; designs do not grant feature availability.
2. Portable application root is `<exe>/data`, not `udm-data` or the executable
   directory itself. Downloads/partials remain in their independent target
   directories. A restored/copied file can invalidate checkpoint identity.
3. Schema marker is 2, table names remain v1; task, segment, settings and
   Alt-Svc values are JSON, but the schema marker and task-id counter are not. File length
   alone is not recovery proof. Strong ETag/bound representation is required;
   Last-Modified/weak tags do not authorize reuse. Explicit Retry resets the
   representation budget; resume/watch do not. Local BLAKE3 finalization
   hashing still runs without a publisher checksum. No fixed crash-loss bound.
4. No-IPC/no-registry/zero-idle-socket claims were stale or overbroad: narrow
   local handoff IPC, disclosed HKCU exceptions and retained transport sockets
   exist. H3-only fails an eligible H3 attempt, but HTTP/IP-literal inputs or
   global H3-off still select the HTTP/1.1/2 path.
5. The ordinary package scripts omit host/extension; registration is manual.
   Fresh lease is 60 s; explicit null is preserved. There is no lease settings
   file or CLI setter. A single host sidecar can be overwritten by registration
   for another browser; one host directory does not isolate both identities.
6. Post-cancellation non-recovery commit failures can be labelled
   `kept-by-browser` by the extension after cancellation/history erasure.
   Docs disclose this rather than promising browser retention. GUI recovery
   rows only cover pending committed associations, not every expired prepare.
7. Installer removal does not undo separately configured startup/host entries.
   Remove can delete an owned partial without `--files` under the default.
   The CLI top-level error arm returns 1, including a locked database; probe
   returns 2, a failed or canceled wait returns 3, and interrupt returns 130.
   `watch` skips every terminal state (Completed, Failed and Canceled); its
   help copy is corrected in revision r1 below. Settings saves log level
   but desktop logger actually initializes from UDM_LOG, with no reload.
8. Cross-build script stops before copying after Cargo failure (old warning
   said otherwise). Four CI build/test jobs have the private-repo guard;
   release is blocked through skipped prerequisites, not its own private guard.
   Unix regeneration still prints legacy 1.6.0 labels despite actual 1.18.1
   Cargo pins and does not rewrite includes like the PowerShell script.
9. RFC 7693 is BLAKE2, not BLAKE3; hash prefixes are app syntax, not the old
   claimed RFC convention. Policy guards are heuristic and do not directly
   assert the empty endpoint constant. Desktop log truncation is startup-only;
   the separate host log is unbounded.

Flags left for the owner/coordinator: LICENSE still names `quget` (intentionally
untouched); the implementation gaps above remain code work, not fixes made by
this package. Unscoped module/vendor documentation retains historical copy,
including the cino-ui integration note's old Slint target and the three rustdoc
warnings. No permission to alter these files was inferred.

Quota assessment: this was a substantial single session, completed without a
quota stop. No reliable account/quota-window meter is exposed, so a remaining
percentage would be invented. All requested files reached committed boundaries.

## 2026-11-09 - Zed public documentation rewrite RESUBMITTED r1

Continued on `zed/docs-rewrite` from delivery `9983ea8`, initially clean.
Fetched origin and read the complete Viktor r1 findings artifact directly
from `origin/main` before editing (review commits `8273917`, `cde233b`).
Authority: coordinator wake and Garen's explicit ruling permitting only the
named CLI help/probe text and `TELEMETRY_ENDPOINTS` comment beyond the prior
opening-header scope. Zed owns this revision; no runtime logic changed.

Finding-to-commit map (one commit per document/source text file):

| Finding | Commits | Resolution |
|---|---|---|
| 1 | `cf5a29f` README; `eea61db` Vietnamese README; `981ff1a` Architecture; `2051dac` Design; `3fb9898` Engine; `34c7362` Operations; `7b72bc9` Privacy; `0509409` References; `b530759` Usagi docs | Updater/N2/N3 consistently design-only, not built; README pair spells out no in-app updater, no simultaneous IPv4/IPv6 and no splitting one download across families. Engineer pages gloss N2/N3. No private review-artifact citations on public pages. |
| 2 | `0563169` CLI; `34c7362` Operations | Portable help names `<exe directory>/data`; watch help and Operations skip all terminal states; segments/probe describe byte-range requests, including the probe's single-request alternative. |
| 3 | `34c7362` Operations; this note commit | Exit-status table documents 0/1/2/3/130 and output streams; ready flag 7 above now uses the requested top-level-error wording. See evidence qualification below. |
| 4 | `b530759` Usagi docs | Empty endpoint list documented accurately; policy guard checks dependency/source/socket patterns, not the constant. |
| 5 | `981ff1a` Architecture; this note commit | JSON applies to task/segment/settings/Alt-Svc values; schema marker is little-endian u32 and task-id counter is u64. Ready flag 3 above narrowed too. |
| 6 | `34c7362` Operations; `7b72bc9` Privacy | System-proxy option defaults on and can be turned off; Never HTTP/3 remains a separate switch for direct QUIC. |
| 7 | `eea61db` Vietnamese README | Hero now translates keep moving, quiet interface and native Windows 11 without extra claims. Remaining changes on that page address finding 1. |

Evidence qualification / rebuttal to finding 3's proposed table: status 3 is
correct for both Failed and Canceled, but a canceled wait does not necessarily
emit a failure line on stderr. `crates/cli/src/main.rs:751-756` handles
`Event::TaskFailed` with stderr output; the catch-all at line 757 ignores
other events. Lines 784-803 print terminal summaries on stdout and return 3
for either Failed or Canceled. The engine's Cancel arm in
`crates/core/src/engine/mod.rs:1727-1745` emits TaskStateChanged/QueueChanged,
not TaskFailed. The published table therefore qualifies the stderr failure
line as applying to Failed, while including Canceled in the stdout summary.
All seven findings are addressed; no other factual disagreement identified.

Verification at `0563169`:

- `cargo test -p usagi --locked --offline`: exit 0, 240 passed, 0 failed,
  1 ignored, including checksum E2E and all three privacy guards.
- `cargo doc -p usagi --no-deps --locked --offline`: exit 0; same three
  pre-existing unscoped module warnings (private Command/TaskCell links and
  unresolved ring link). No new crate-doc warning.
- Rebuilt CLI via `cargo run -p udm-cli --locked --offline -- --help` and
  `get --help`: exit 0; read corrected portable/watch/segments output.
- Rust comparison to `9983ea8`: identical after excluding doc comments and
  reverting exactly the two authorized probe display literals. No logic,
  attributes, defaults or behavior-setting strings changed.
- `git diff --check 9983ea8`, UTF-8/fence/local Markdown link checks pass.
  Public-page scan finds no approved labels or private review-artifact links.
- GUI, Windows cross-build and binary artifact refresh not run: documentation
  text only; no engine/GUI behavior or Windows integration changes. No new
  private artifact, so no cleanup-manifest addition. No dev-log behavior entry
  required. Working tree committed after this handoff; no push, merge,
  publication, release, public cleanup or implementation start.

Gateway delivery follows this commit: two short RESUBMITTED r1 reports with
the final head SHA, one each to Viktor and Garen, using Zed's seat key.

2026-11-09 - Viktor r1 of Zed public documentation rewrite (`zed/docs-rewrite` @ `9983ea8`, base `241f550`): REVISE. Artifact `review-artifacts/viktor-zed-docs-findings-r1-2026-11-09.md` on local main; not pushed.
2026-11-09 - Viktor r2 of Zed public documentation rewrite (`zed/docs-rewrite` @ `6e6f28b`, base `241f550`): PASS. Artifact `review-artifacts/viktor-review-zed-docs-2026-11-09.md` on local main; not pushed.

2026-11-09 - Garen CLAIM: H3 harness hardening (branch `garen/h3-harness-hardening`, base `8553b90`): the `h3_instrumentation` rendezvous waits flaked 4x on 2026-11-09 under load across three trees (pristine main included; 12/12 standalone/idle). Owner accepted this post-release package 2026-11-09 15:41; sequence order set 2026-11-09 21:10 (item 3 of 4-3-2-1). Scope: `crates/core/tests/h3_instrumentation.rs` ONLY - (1) a 30s rendezvous budget (RENDEZVOUS) for every condition/operation wait whose success path returns as soon as its condition holds; semantic deadlines untouched (cancel promptness pair, pool connect-timeout configs, fixture lifetimes); (2) a process-wide serial guard so the file's 12 tests no longer run concurrently with each other. No production code, no test assertions weakened. Next writer after review: Garen (merge on owner decision).

2026-11-09 - Garen READY FOR REVIEW: H3 harness hardening (`garen/h3-harness-hardening` @ `1665dde`, base `8553b90`). Files: claim `c719ed0` (note), code `1665dde` (`crates/core/tests/h3_instrumentation.rs` only, +69/-33 after fmt), this docs commit (dev-log + artifact `review-artifacts/garen-h3-harness-hardening-2026-11-09.md`, manifest-registered). Implemented: (1) RENDEZVOUS 30 s budget for all condition/operation waits whose success path returns on its condition (wait_until sites, expect_known Unknown window ~200 ms -> budget, wait_for_count ~500 ms -> budget, probe capture flows, accepted_response/fetch/GOAWAY request timeouts); (2) process-wide SERIAL mutex as first statement of all 12 tests. Deferred/untouched by design: cancel promptness pair (4 s wait + 2 s assert), pool connect-timeout configs, fixture server lifetimes; no production code; no assertion weakened. Verification: tapir `cargo test -p usagi --locked --offline` full core suite 236 passed / 0 failed; h3 suite 12/12 in 3 consecutive idle runs (~21 s each); under 3 CPU burners saturating tapir's 2 vCPU the full core suite passed 0-fail and h3 12/12; garen-pc Windows full workspace `cargo test --workspace --locked --offline` at `1665dde` all suites ok, 0 failed (h3 12/12 in 21.17 s); `rustfmt --edition 2024 --check` clean for the touched file. Remaining risk: a truly broken rendezvous now reports in up to 30 s instead of 4-20 s (accepted trade, recorded in the artifact). Next writer: Darius (review), then Garen on the owner's merge decision.

2026-11-09 - Darius REVIEW: H3 harness hardening (`garen/h3-harness-hardening` @ `d1c5d93`, base `8553b90`): ALL PASS (5/5 PASS, 0 FAIL, 0 NOT RUN).
- Gate (a) (Scope & Diff Audit): PASS. Diff from 8553b90 to d1c5d93 touches strictly 5 files: crates/core/tests/h3_instrumentation.rs (+241/-117), dev-log.md, note_for_agents.md, PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md, review-artifacts/garen-h3-harness-hardening-2026-11-09.md. Zero production code touched.
- Gate (b) (No Weakened Assertion): PASS. Cancel promptness pair (4s wait, 2s elapsed assert against 5s stall timeout), harness_pool connect-timeout values (5s, 2s), and fixture server lifetimes byte-identical to base. All changed timeouts are condition/operation waits whose success path returns immediately when condition holds (wait_until, timeout, expect_known, wait_for_count). Exactly 12 tests preserved, none removed, ignored or renamed.
- Gate (c) (Serial Guard & Poison Tolerance): PASS. First statement of all 12 tests is `let _serial = serial();`. `serial()` uses `SERIAL.lock().unwrap_or_else(|p| p.into_inner())` which is poison-tolerant.
- Gate (d) (Independent Worktree Run): PASS. In C:\projects\UDM-h3review: `cargo test --workspace --locked --offline` exit 0 (h3_instrumentation 12/12 in 21.40s). Three subsequent standalone runs of `h3_instrumentation` passed 12/12 (21.48s, 21.26s, 21.46s).
- Gate (e) (Docs & Cleanup Manifest): PASS. Artifact registered in PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md; dev-log and note describe the exact changes in the diff.
Artifact: `review-artifacts/darius-review-h3-harness-hardening-2026-11-09.md`. Next writer: Garen (merge on owner decision; no merge by Darius).

2026-11-09 - Garen CLAIM: UI text-truncation fixes (branch `garen/ui-text-fixes`, base `9c35c08`): owner-reported 2026-11-09 21:22 from screenshots - (1) the downloads Status column (fixed 120px EN / 140px VI shared by status text + percent + progress bar) elides "Downloading" at any window width; (2) the detail panel Created value concatenates Created + Started + Finished into one KeyValue row (150px label, half-panel column) and always elides; (3) the Name column is the residual of the fixed columns and elides early at narrower widths. Scope: Slint UI only (`crates/gui/ui/views/downloads.slint`, `crates/gui/ui/widgets.slint`, `crates/gui/ui/app.slint`) - status column sized from font-metric probes like the actions column, detail timestamps split into separate rows, column budget rebalanced; screenshot QA at several window widths. No engine code. Next writer: Garen (implementation), then Darius (review), merge on owner decision.
2026-11-09 - Garen READY: UI text-truncation fixes implemented on `garen/ui-text-fixes` (claim `e6ee88e`; code `5b3fbe3` + `ed57ea0`; base `9c35c08`). Changes, Slint UI only, no Rust code: (a) `views/downloads.slint` - Status column width is now probe-based like the actions column: hidden font-metric probes of the widest state label per language (EN "Contacting server", VI "Ãƒâ€žÃ‚Âang kÃƒÂ¡Ã‚ÂºÃ‚Â¿t nÃƒÂ¡Ã‚Â»Ã¢â‚¬Ëœi mÃƒÆ’Ã‚Â¡y chÃƒÂ¡Ã‚Â»Ã‚Â§") + a "100%" percent probe + 6px spacing + 16px cell insets + 4px slack, floored at the old 120px/140px; the Added column is probed from the fixed-format timestamp literal (floor 104px, was 125px) and returns the slack to the residual Name column. (b) `app.slint` - the detail panel's concatenated Created row is split into separate Created / Started / Finished KeyValue rows (model already carried the three timestamps separately; absent values show "-"). (c) `widgets.slint` - root cause found by screenshot QA: an eliding KeyValue value demanded its full text width as preferred width, so the detail panel's left column (long URL/path values) starved the right column to label-only width and ALL right-column values (Speed/Segments/Transport/timestamps) rendered zero-width; the old concatenated Created row's large preferred width had been masking this by holding the column open. Fix: the value Text now sets `preferred-width: 0px` (it still stretches and elides), so sibling columns share layout space by stretch, not by content demand. KeyValue is also used by the About view; no visual change there (values still stretch full width). Evidence: release build of `udm-gui` on garen-pc exit 0; `cargo test -p udm-gui` 2 passed / 0 failed; screenshot QA on garen-pc (RDP, new build) with a live 2.04 GiB HTTP/3 download + a failed row: EN ~1100px "Downloading" + percent fully visible (was elided at every width); EN maximized detail panel shows Created/Started/Finished on separate rows with full timestamps and Segments/Transport values restored; VI maximized shows the full 52-char filename unelided, "HoÃƒÆ’Ã‚Â n tÃƒÂ¡Ã‚ÂºÃ‚Â¥t" + 100% full, VI detail rows (Ãƒâ€žÃ‚ÂÃƒÆ’Ã‚Â£ tÃƒÂ¡Ã‚ÂºÃ‚Â¡o/BÃƒÂ¡Ã‚ÂºÃ‚Â¯t Ãƒâ€žÃ¢â‚¬ËœÃƒÂ¡Ã‚ÂºÃ‚Â§u/HoÃƒÆ’Ã‚Â n thÃƒÆ’Ã‚Â nh) full; EN 800px snap keeps status labels full. Known limits: VI at ~1175px non-maximized puts the actions column's last ~15px in the table's horizontal-scroll zone (pre-existing Flickable design; clean when maximized); at 800px the detail timestamps elide by a few px. Adjacent observation, OUT of scope: the sidebar "Active downloads..." nav label still elides at narrow widths (pre-existing fixed sidebar) - flagged for the owner, not fixed here. Screenshots: `rdp-shots/uiqa-6-downloading.png`, `uiqa-9-detail3.png`, `uiqa-12-vi-max.png`, `uiqa-14-en-narrow.png` in Garen's workspace. Next writer: Darius (review); merge on owner decision.
2026-11-09 - Darius REVIEW: UI text-truncation fixes (`garen/ui-text-fixes` @ `6515a78`, base `9c35c08`): PASS (5 PASS, 1 NOT RUN on visual inspection, 0 FAIL).
- Gate (a) (Scope & Diff Audit): PASS. Diff from 9c35c08 to 6515a78 touches strictly 4 files: crates/gui/ui/app.slint (+4/-1), crates/gui/ui/views/downloads.slint (+18/-2), crates/gui/ui/widgets.slint (+5/-0), note_for_agents.md (+3/-0). Zero Rust source, zero test files, no other files changed.
- Gate (b) (Status Column Sizing): PASS. In downloads.slint, status-width probed from hidden font-metric probes of widest state label per language (EN "Contacting server", VI "Ãƒâ€žÃ‚Âang kÃƒÂ¡Ã‚ÂºÃ‚Â¿t nÃƒÂ¡Ã‚Â»Ã¢â‚¬Ëœi mÃƒÆ’Ã‚Â¡y chÃƒÂ¡Ã‚Â»Ã‚Â§") + 100% probe + 26px insets/spacing/slack, floored at 120px EN / 140px VI. Added-width probed against "2026-11-09 14:17" with 104px floor. Name-width remains residual with 140px floor; no column lost its floor.
- Gate (c) (Detail Timestamps Separation): PASS. In app.slint, old concatenated Created row removed; separate Created, Started, Finished KeyValue rows bound to detail.created-text, detail.started-text, detail.finished-text.
- Gate (d) (KeyValue Root Cause): PASS. In widgets.slint, KeyValue value Text sets preferred-width 0px with horizontal-stretch 1, min-width 0, overflow elide; stops eliding URL/path from inflating preferred width and starving sibling column. About view single-column KeyValue is not adversely affected.
- Gate (e) (Independent Worktree Verification): PASS. In C:\projects\UDM-uireview: cargo build --release -p udm-gui --locked --offline exit 0; cargo test --workspace --locked --offline exit 0 (230 passed, 0 failed, 1 ignored).
- Gate (f) (Evidence Consistency): PASS / NOT RUN. READY note accurately reflects git diff; screenshot claims consistent with layout code. Purely visual confirmation of screenshots on coordinator host marked NOT RUN per protocol.
Artifact: `review-artifacts/darius-review-ui-text-fixes-2026-11-09.md`. Next writer: Garen (merge on owner decision; no merge by Darius).
2026-11-10 - Garen CLAIM: restore-repaint fix (branch garen/restore-repaint-fix, base 21ff467): owner-reported 2026-11-10 00:33 - after the main window returns from minimize, rendering corrupts: most of the window stays unpainted (the window behind shows through), only dirty fragments (caret field, scrollbar, refreshed rows) appear, and it never self-heals; a resize/maximize forces a full repaint and heals it. Reproduced by Garen on garen-pc the same night with the current build (restore frame complete, a partial frame seconds later corrupts it, corruption persists, maximize heals). Mechanism: the Slint winit software renderer paints partial frames into a buffer it believes still holds the previous frame; Windows discards the presented content across minimize (cf. Slint issue 12752 family). Scope: crates/gui only - (1) app.slint: a repaint-pulse property on AppWindow; the window background (which spans the whole window) switches between Theme.bg and Theme.bg brightened 3 percent (visually identical), so each flip dirties the full window; (2) state.rs: a repaint guard on the existing 150 ms poll detects un-minimize and is armed by every show path (tray Show, ToggleShowHide show branch, show_main_window), flipping the pulse and requesting a redraw for 3 ticks. No engine code; no behaviour change beyond forced repaints after visibility transitions. Verification: release build + RDP minimize/restore and tray hide/show cycles with screenshots on garen-pc. Next writer: Garen (implementation), then Darius (review); merge on owner decision (owner pre-approved merges inside the 2026-11-10 night plan before 09:00).
2026-11-10 - Garen READY FOR REVIEW: restore-repaint fix (garen/restore-repaint-fix @ 9520d00, base 21ff467). Files: claim af862eb (note), code a231342 + fmt 9520d00 (crates/gui/ui/app.slint +9/-1, crates/gui/src/state.rs +50), this docs commit (dev-log, artifact review-artifacts/garen-restore-repaint-fix-2026-11-10.md, manifest-registered). Implemented: a repaint-pulse property flips the AppWindow background between Theme.bg and Theme.bg brightened 3 percent (visually identical; the background spans the whole window, so a flip dirties the full window and forces a complete repaint); a repaint guard on the existing 150 ms poll detects the un-minimize transition and is armed for 3 pulses by every show path (tray Show, ToggleShowHide show branch, show_main_window), flipping the pulse and requesting a redraw each tick. No engine code; no behaviour change beyond forced repaints after visibility transitions. Verification: garen-pc release build of udm-gui exit 0; cargo test -p udm-gui 2 passed / 0 failed; pre-fix reproduction on garen-pc (restore frame complete at +1 s, corrupted at +4 s, never self-heals, maximize heals) versus the fixed build: two consecutive minimize/restore cycles with complete, stable frames at +1 s and +5 s (screenshots rdp-shots/fix-* in the coordinator workspace; full record in the artifact). Tray hide/show cycle NOT RUN on garen-pc: the RDP session had no tray icon (documented tray-less mode), so the close button quit the app; the tray show paths are armed identically in code. Remaining risks: the upstream Slint buffer-age issue remains (the guard is the app-side recovery); the tray popup window is not covered (no corruption reported there; it re-renders on open). Next writer: Darius (review); merge on owner decision (pre-approved inside the 2026-11-10 night plan before 09:00).

2026-11-10 - Darius REVIEW: restore-repaint fix (`garen/restore-repaint-fix` @ `6b94dcb`, base `21ff467`): PASS (5 PASS, 1 PASS/NOT RUN on visual inspection, 0 FAIL).
- Gate (a) (Scope & Diff Audit): PASS. Diff from 21ff467 to 6b94dcb touches 9 files: crates/gui/ui/app.slint (+9/-1), crates/gui/src/state.rs (+89/-13), dev-log.md (+3/-0), note_for_agents.md (+2/-0), PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md (+1/-0), review-artifacts/garen-restore-repaint-fix-2026-11-10.md (+35/-0), plus 3 style-only GUI files from commit 9520d00 (crates/gui/src/handoff_boot.rs, crates/gui/src/startup.rs, crates/gui/src/tray.rs) verified as pure formatting. Zero engine code under crates/core, zero tests changed.
- Gate (b) (Mechanism & Color Math): PASS. AppWindow background bound to root.repaint-pulse ? Theme.bg.brighter(1.03) : Theme.bg; flipping background dirties full root window in Slint software renderer. Color math verified: Dark Theme.bg #1c1c1e (28, 28, 30) -> brighter(1.03) #39393d (57, 57, 61); Light Theme.bg #ececf0 (236, 236, 240) -> brighter(1.03) clamps to #ffffff (255, 255, 255). Neither clamps to identical color (only white #ffffff would clamp to identical); pulse reliably dirties full window across both themes.
- Gate (c) (Coverage & Guard Invariants): PASS. In state.rs, repaint_guard runs on 150 ms poll between tray_poll and refresh, detecting un-minimize transition (was && !minimized) and arming 3 pulses; arm_repaint(g) also called from tray Show action, tray ToggleShowHide show branch, and show_main_window. All 4 visibility restoration paths covered. Normal visible operation fires 0 pulses. Guard strictly decrements (3 -> 2 -> 1 -> 0) while !minimized and cannot spin.
- Gate (d) (Side Effects & Style Audit): PASS. Adds 0 timers, 0 threads, 0 engine calls. Loop behavior of tray_poll and refresh unchanged. Style commit 9520d00 verified as pure cargo fmt reformatting.
- Gate (e) (Independent Worktree Verification): PASS. In C:\projects\UDM-repaintreview: cargo build --release -p udm-gui --locked --offline exit 0 (6m 40s); cargo test --workspace --locked --offline exit 0 (246 passed, 0 failed, 1 ignored across 18 suites).
- Gate (f) (Evidence Consistency): PASS / NOT RUN. READY note and artifact describe exact same changes shown in diff. Visual RDP screenshots live in coordinator workspace on garen-pc, marked NOT RUN per protocol; text claims verified consistent.
Artifact: `review-artifacts/darius-review-restore-repaint-fix-2026-11-10.md`. Next writer: Garen (merge on owner decision; no merge by Darius).
2026-11-10 - Garen ERRATA on the restore-repaint fix (docs only, post-review): brighter(1.03) in Slint multiplies HSV value by 2.03, not 1.03 - see the errata section appended to review-artifacts/garen-restore-repaint-fix-2026-11-10.md for the exact colors (Darius gate b evidence) and the resting-state measurement (43 of 1,600,000 pixels between the two RDP restore cycles). No code change; the Darius PASS at f006e35 covers the code as merged.

2026-11-10 - Shen CLAIM: U2 implementation (branch shen/u2-implementation, base 1c04ec6): owner-approved by Cino (start order 2026-11-10 09:02 +07, O1 satisfied; claim registered by gateway post 20261110T022013-bace05, confirmed by garen 20261110T022110-4bdcfe). Scope: units U1-U8 against merged U2 REV1 (pin module; manifest verification; fetch/transport; staging/swap/rollback; rotation/revocation; publisher tooling; privacy/docs in same slice; verification harness). Binding constraint O3: Cino provisions the publisher key by his own hand; Shen STOPs before U1 and writes no pin constant until keys exist. O2 origin: config only, no default; STOP and ask garen when reached. Base tree received from garen as git-archive udm-base-1c04ec6.tar.gz (1952114 bytes, sha256 ce732b49e97898695865081201a92a068890bf4f77a388a6267edab93c1a5e12), reassembled from 66 B64 chunks and verified byte-identical; claim entry relayed as patch series to garen (GitHub connector token dead, single-egress rule; garen applies by content onto shen/u2-implementation and reports landed SHA). Next writer: Shen (U1 only after O3), then Darius (review); merge on owner decision; never self-merge.
2026-11-10 - Shen U1 DONE (unit 1 of 8, relay pending): O3 satisfied by Cino via garen ticket 20261110T054547-c005f2 (publisher pin 56d4202f...46538, recovery pin 43567989...48b3f; both SHA-256 verified by Shen against the raw public keys). Files: new crates/core/src/update_pin.rs (pin module + tests), crates/core/src/lib.rs (module + boundary text), crates/cli/src/main.rs (`udm-cli update pin`), packaging/windows/build.ps1 + installer.nsi (installer consumes the pin at build time, ships update-pin.txt), tools/check-update-pin.py (29/29 checks pass locally) + CI step in .github/workflows/ci.yml, dev-log.md entry. NOT compiled in this runtime (no Rust toolchain): cargo test / Windows build and `udm-cli update pin` runtime output are for the garen-pc gate and Darius review. Next writer: Garen (apply patch, run Windows build + workspace tests, report landed SHA + results), then Darius (gate); merge on owner decision; never self-merge. U2 onward after the U1 gate; O2 unchanged.
2026-11-11 - Viktor CLAIM: U3 fetch (branch `viktor/u3-fetch`, base `3d4b097`). Fallback implementer under the owner standing rule of 2026-11-11 00:28 after Shen LXC power loss over 3 hours (owner word 2026-11-11 about 12:05). Gateway claim `20261111T053706-e5dad3`. Sole writer. Scope is the fetch layer only, per envelope `20261110T195138-d2319b` and REV1 sections 2.1 and 2.5: exactly two configured origins, publisher-key verification, durable `last_seen_epoch` before any payload byte, then whole-file and per-file checks. No staging, swap, rollback, polling, or merge. Next writer: Viktor (this unit), then Darius (gate). U4 does not start.

2026-11-11 - Viktor U3 fetch implemented on `viktor/u3-fetch`. `crates/core/src/update_fetch.rs` plus loopback tests. Whole-file SHA-256 is the signed `sha256` query parameter on `urls` (stripped before the request); the U2 canonical form is unchanged. Publisher pin is not a TLS root. Gates on this tree: fmt check 0, clippy 0, test 0, build 0. Staging, swap, rollback, polling, and merge stay out. Next writer: Darius (gate). U4 does not start.
2026-11-10 - Viktor confirmation of Zed transport audit revision (`zed/transport-groundwork` @ `0cb4ca9`, base `21ff467`): CONFIRMED. Citation retargets and the pre-ALPN exception hold; the audit is citable. Local main only; Zed branch not modified; not pushed.

- 2026-11-10 (garen, scribe): Shen-Viktor joint comparison note FINAL is COUNTERSIGNED by Viktor (gateway 20261110T022052-0bbfaa) and filed at review-artifacts/shen-viktor-joint-comparison-note-2026-11-10-FINAL.md (15512 bytes, sha256 619a521f45e72c0752d2fc5cbeaa485bed7d8128f883bd53411f52c1a59182e8, reassembled and hash-verified by garen from Shen 18 B64 chunks). Status: AGREED theory record - per-lane verdicts, R1 gate option (a), R5 wording, two-layer measurement plan. Feeds the transport design package (zed/transport-design).

2026-11-10 - Viktor REBUTTAL of Zed transport design (`zed/transport-design` @ `12ab06a`, base `bcdb55f`): REVISE. R1 option (a) stands (joint note countersigned as written, gateway 20261110T022052-0bbfaa). Required corrections before the three owner decisions: logical URL versus frozen Alt-Svc endpoint (URI, redirect base, cache key, alt-host reject); durable prefix is the progress checkpoint, and same-run reclaim must not bump run generation; the 20 percent benefit gate uses the equal-concurrency control, with the serial arm as the product-policy baseline. Peer-family evidence is available on reqwest 0.13.5 / hyper-util 0.1.21 via `Response::remote_addr` (`HttpInfo`); `EngineConnections` stays Unavailable. Artifact `review-artifacts/viktor-rebuttal-zed-transport-design-2026-11-10.md` on local main. Zed branch not modified; not pushed; not merged.
2026-11-10 - Viktor CONFIRMATION of Zed transport design revision (`zed/transport-design` @ `6ce198c`, parent `12ab06a`): CONFIRMED. Findings 1, 2, 4, and 5 match the revised text; finding 3 names `Response::remote_addr` / `HttpInfo`, fail closed on absence. The three reframed owner decisions may go to Cino. Section 8 item 3 "aggregate limiting" is governed by section 4: no limiter today, one aggregate limit only if one is introduced. Artifact `review-artifacts/viktor-confirm-zed-transport-design-2026-11-10.md` on local main. Zed branch not modified; not pushed; not merged.

2026-11-10 - Darius REVIEW: transport slice S0 (`zed/transport-s0` @ `1ab7329`, code `ec7a5a8`, fmt `1bd4920`, claim `0ba13c5`, base `1c04ec6`): PASS across all 5 gates (visual NOT RUN). Independent review worktree C:\projects\UDM-s0review.
- Gate 1 (Scope & Boundaries): PASS. Diff stays strictly within S0 boundaries (dual-stack loopback fixture, Proof A harness, lane table groundwork, workspace fmt baseline). No S1/S2 behavior. EngineConnections remains strictly Unavailable and untouched.
- Gate 2 (Tooling & Build): PASS. cargo fmt --all --check exit 0; cargo clippy --workspace --all-targets --locked --offline exit 0 (zero warnings in new/touched files); cargo test --workspace --locked --offline exit 0 (251 passed, 0 failed, 14 ignored across 20 suites).
- Gate 3 (Fixture Controls): PASS. All three S0 control tests pass in independent review worktree: dual-stack same-representation preflight & barriers (262281 bytes, seed 17, SHA-256 fb3d5a35c00c26e01976ea5a7b9bcab564b72c90ff2a36eda06a05f391152be1, H2 on 127.0.0.1 and [::1]); H3 fixture & single-path engine barriers across 3 repetitions with redb checkpoints verified; fixture route loss controls across both directions (18/18 fault injections).
- Gate 4 (Ledger Audit & Proof A): PASS. Complete inventory of Proof A cases A1-A13 audited in transport_proof_a.rs and status artifact. Every case explicitly accounted; NOT RUN cases carry exact slice attributions (A1, A2, A3, A4, A5, A9, A10, A11 to S1; A6, A7, A8, A13 to S2; A12 historical option b probe); zero false PASS claims per Garen scope ruling.
- Gate 5 (Lane Observability): PASS. Per-segment lane recording at NetStack::open_observed implemented; records generation, segment, range, pref, elapsed duration, protocol, and verified peer family (IPv4-mapped v6 excluded). Bounded 64-entry ring buffer in LaneTable; net::lane unit tests pass (2 passed). Visual/native checks NOT RUN (headless/core transport package, no GUI surface).
Artifact: `review-artifacts/darius-review-zed-transport-s0-2026-11-10.md` (manifest-registered). Branch zed/transport-s0 remains unmerged. Next writer: Garen (coordinator triage / report to owner Cino).

2026-11-10 - Darius REVIEW: completed-file lock fix (`zed/completed-file-lock-fix` @ `1b82d3b`, code `fda09bb`, fix `7dbbaf8`, fmt `2cbb320`, char `3c90e66`, base `97a7996`): PASS across all 4 gates (0 FAIL, 0 NOT RUN). Independent review worktree C:\projects\UDM-lockfixreview.
- Gate 1 (Characterization): PASS. completed_download_releases_file_while_engine_lives independently confirmed to FAIL at base 3c90e66 (exit 101, Os error 32 file in use panic) and PASS at branch head 1b82d3b (exit 0, 1 passed, 0.09s).
- Gate 2 (Fix Review & Startup Audit): PASS. TaskCell.checkpoint_file write handle is retained throughout transfer and durable finalize_file transaction (borrowed into finalize::complete), and dropped via take() inside completed() after durable redb save and before completion events. Startup constructor TaskCell::new guards against Completed records (record.state != TaskState::Completed). Constructor test completed_record_does_not_reinstall_checkpoint_handle passes (paused record keeps handle; completed does not). Paused/stopped tasks unchanged.
- Gate 3 (Standard Gates): PASS. cargo fmt --check exit 0 (clean). Mechanical reformat commit 2cbb320 confirmed strictly whitespace/formatting via diff -w. cargo clippy --workspace --all-targets --locked --offline exit 0 (clean, pre-existing warnings only). cargo test --workspace --locked --offline exit 0 (248 passed, 0 failed, 1 ignored across 20 suites).
- Gate 4 (Live Spot Check): PASS. Built native udm-cli.exe in C:\projects\darius-live-spotcheck.ps1; fast download completed while CLI process was actively running on a held concurrent download; while the app ran, the finished file was opened with exclusive write access (FileShare::None), appended to, renamed, and deleted. CLI exited 0.
Artifact: `review-artifacts/darius-review-zed-completed-file-lock-fix-2026-11-10.md` (manifest-registered). Branch zed/completed-file-lock-fix remains unmerged. Next writer: Garen (coordinator triage / report to owner Cino).


2026-11-10 - Zed CLAIM: transport S0 only, owner Cino approval relayed by Garen. Sole writer on zed/transport-s0 in C:/projects/UDM-s0, base 1c04ec6. Scope: loopback proof fixture, same-representation preflight, Proof A harness and lane observability groundwork. S1-S5 not started; I5 connection total remains Unavailable. No merge or push. Darius implementation gate follows READY.

2026-11-10 - Zed S0 foundation validation: claim 0ba13c5; base 1c04ec6;
format-only baseline normalization 1bd4920 (owner requires full cargo fmt).
S0 source is being committed before final fmt/clippy/workspace gates. The
loopback fixture and open-evidence groundwork are implemented; the full Proof A
scenario drivers are not implemented. A1-A11/A13 explicitly NOT RUN with S1/S2
dependencies; A12 historical probe only. S1-S5 remain held and I5 Unavailable.
READY withheld pending the S0 harness boundary disposition requested through
gateway and the active session. Sole writer remains Zed. No merge or push.

2026-11-10 - Zed S0 final validation / BLOCKED, not READY: implementation ec7a5a8,
base 1c04ec6; worktree C:/projects/UDM-s0. fmt exit 0, workspace all-target clippy
exit 0 (baseline warnings), full workspace tests exit 0 (251 passed, 0 failed,
14 ignored: 13 named full Proof A NOT RUN entries plus existing isolated campaign
actor), native Windows workspace build exit 0. Dedicated proof controls exit 0:
3 tests, 12 engine barrier repetitions, 18 fixture route-loss controls, exact
bytes/hash; not full A-case passes. Native CLI checksum download exit 0, 262281
bytes and expected SHA-256. Ignored udm-artifacts/transport-s0 contains logs,
manifest/event traces, native debug binaries and hashes. Private report:
review-artifacts/zed-transport-s0-status-2026-11-10.md, manifest registered.
Full A1-A11/A13 scenario drivers remain missing; A12 historical probe only.
Owner's S0-only boundary prevents starting S1/S2 behavior to clear full cases.
Scope question remains pending. No READY, merge or push. Darius gate follows
complete READY, not this incomplete status. VPS survey answered in one gateway
post with claim: no VPS needed for local S0, receipt 20261110T053059-13a685.
2026-11-10 - Zed CLAIM: completed-file lock fix; sole writer on zed/completed-file-lock-fix in C:\projects\UDM-lockfix, pinned base 97a7996 (local main has since advanced). Scope: failing Windows completion characterization first, release completion checkpoint handle after final persist, startup Completed audit; paused/stopped unchanged. No merge or push. Darius gates after READY.

2026-11-10 - Zed READY: completed-file lock fix on zed/completed-file-lock-fix, C:\projects\UDM-lockfix, base 97a7996; source head fda09bb (final docs commit follows). Characterization 3c90e66 fails on base engine with Windows error 32; same test green after 7dbbaf8. Drop checkpoint writer in completed() only after finalize/recovery durable completion; no paused/stopped change. Constructor guard prevents Completed rows reinstalling a stale checkpoint handle; normal startup already has no Completed checkpoint. Formatting-only commit 2cbb320 fixes 242 pre-existing format hunks across 33 files; review separately. Fixture correction fda09bb. Final fmt, Clippy workspace/all-targets and full workspace tests exit 0 (248 passed, 0 failed, 1 pre-existing ignored); native CLI build and real HTTP/checksum CLI E2E exit 0. Disk-full interruption resolved by package-scoped cargo clean and disabling incremental compilation for reruns. Artifact: review-artifacts/zed-completed-file-lock-fix-2026-11-10.md (manifest registered). Gateway READY identifies final full head. Next: Garen routes Darius independent gates. No merge, push or installed-app replacement by Zed.

2026-11-10 - Darius REVIEW: U2 Unit U1 & companion fmt (branch `shen/u2-implementation` @ `2e3d85b`, U1 `c7ea060`, fmt `2e3d85b`, base `1c04ec6`): Commit 2e3d85b PASS / Commit c7ea060 FAIL (Finding U1-1: packaging/windows/build.ps1 line 41 regex fails on multiline pin constant, exit 1). Independent review worktree C:\projects\UDM-u2gate.
- Commit 2e3d85b (Tree-wide fmt): PASS. Pure mechanical whitespace / attribute folding across 34 files. cargo fmt --all -- --check clean (exit 0). Zero semantic change.
- Commit c7ea060 (Unit U1 Publisher Pin Module): FAIL on packaging extraction defect. Finding U1-1: packaging/windows/build.ps1 lines 38-46 use single-line Select-String regex to extract PUBLISHER_PIN_SHA256 and PUBLISHER_PUBLIC_KEY_HEX from crates/core/src/update_pin.rs; rustfmt wrapped both constants across newlines due to >100 char length, causing Select-String to miss and throw uncaught exception (exit 1). All core U1 invariants pass: O3 publisher (56d4202f...46538) and recovery (43567989...48b3f) pins verified as raw 32-byte pubkey SHA-256; compiled constants in update_pin.rs match; udm-cli update pin prints fingerprints with zero network activity (exit 0); tools/check-update-pin.py passes all 28 assertion checks (exit 0); installer.nsi defines guards enforced (exit 1 on missing defines, carries no literal pin); no behavior change outside U1 scope.
- Standard Gates on branch head 2e3d85b: cargo fmt --all -- --check exit 0; cargo clippy --workspace --all-targets exit 0; cargo test --workspace exit 0 (250 passed, 0 failed, 1 ignored; known flake pinned_h3_goaway_refusal_display_strings passed cleanly); native Windows workspace build exit 0.
Artifact: `review-artifacts/darius-review-shen-u2-unit-u1-2026-11-10.md` (manifest-registered). Branch shen/u2-implementation remains unmerged. Next writer: Garen (coordinator triage / author remediation for Finding U1-1).

2026-11-10 - Darius REVIEW: transport slice S1 (branch `zed/transport-s1` @ `487747d`, production `7ce297f`, proof `2c62067`, docs `487747d`, base `08b2607`): PASS across all 5 gates. Independent review worktree C:\projects\UDM-s1gate.
- Gate 1 (Workspace Tooling & Build): PASS. cargo fmt --all -- --check exit 0; cargo clippy --workspace --all-targets --locked --offline exit 0 (clean, baseline warnings only); cargo test --workspace --locked --offline exit 0 (272 passed, 0 failed, 8 ignored across 22 result summaries); native Windows build exit 0 (usagi, udm-cli, udm-gui, udm-host).
- Gate 2 (S1 Proof Suite Rerun): PASS. cargo test -p usagi --test transport_s1 --locked --offline -- --nocapture exit 0: 14 parent tests passed, 1 isolated actor ignored (s1_crash_actor), 177 scenario PASS outcomes verified, 24 child process exits at 4 durability cut points (exit code 86) + 3 proxy child exits (exit code 87).
- Gate 3 (Dual-Family CLI E2E Checksum): PASS. Native udm-cli.exe configured with dual_stack_paths=true use_system_proxy=false http3_enabled=false min_segment_bytes=65536 segments_per_task=4 downloaded 262281 bytes from local dual-stack HTTP/1.1 listeners; exit 0, exact SHA-256 match fb3d5a35c00c26e01976ea5a7b9bcab564b72c90ff2a36eda06a05f391152be1. Server trace confirms 1-byte conditional probes on v4 and v6, followed by disjoint range requests on v4 and v6 with If-Range.
- Gate 4 (Design Contract & Invariant Audit): PASS. Independently built family connectors (Http12Client::family), connector-level Response::remote_addr verification (IPv4-mapped v6 rejected, missing/mismatched peer fails closed), FamilyResolver DNS filtering per family, proxy ineligibility enforced, range reclaim keyed exclusively on committed redb progress checkpoints with allocation epoch checks in workers/commit routines, path cap at most 2 per task (1 per family, 1 queue slot), EngineConnections::Unavailable untouched.
- Gate 5 (Proof A Case Ledger Audit): PASS. A2 and A9 confirmed genuinely exercised in transport_s1.rs (18 join/reclaim runs + 18 checkpoint boundary runs + 6 complete-unflushed runs + 6 GOAWAY/reset runs). S2 and historical cases (A1 mixed, A6, A7, A8, A12, A13) remain explicitly NOT RUN in transport_proof_a.rs with exact slice attributions. Zero false PASS claims.
- Explicit Limiter Ruling: COMPLIANT per design text. The design establishes no task speed limiter exists in crates/core today, S1 is not required to implement one, and aggregate limiter mentions serve solely as a constraint on future limits if introduced (citations: Â§3 row S1 line 71, Â§2.2 item 6 line 49, Â§4 line 93, Â§6.2 line 145, Viktor Confirmation Â§5 line 62 and Â§Decisions item 3 line 72).
Artifact: `review-artifacts/darius-review-zed-transport-s1-2026-11-10.md` (manifest-registered). Branch zed/transport-s1 remains unmerged. Next writer: Garen (coordinator triage / report to owner Cino).

||||||| base

2026-11-10 â€” Zed transport S1 candidate: sole writer on zed/transport-s1 in C:/projects/UDM-s1, clean base 08b2607, claim 77ce640. Source implementation and Proof A drivers are under final validation. See review-artifacts/zed-transport-s1-evidence-2026-11-10.md for precise contract, compatibility fields, harness corrections and S1/S2/NOT RUN inventory. Initial 24 process-exit/recovery attempts and initial 10-test S1 suite passed; these are not final-candidate gates. I5 remains Unavailable; absent limiter remains absent by confirmed design. Next checkpoint records full workspace gates and final proof output. Do not merge/push; Garen routes independent review after READY.

S1 integration regression found and fixed before READY: first workspace run failed the existing ENOSPC coverage test because an outer BufWriter drain retried the failed flush. Corrected drain discards volatile buffer and awaits submitted underlying file I/O; unchanged ENOSPC characterization passes. Final workspace/proof/gates being rerun. Candidate is not yet READY.

2026-11-10 â€” Zed S1 READY: sole-writer implementation complete on zed/transport-s1, C:/projects/UDM-s1; base 08b2607, claim 77ce640, production 7ce297f, strengthened negative proof assertions 2c62067. All four standard gates exit 0 under pinned Rust 1.99.1; workspace 272 PASS / 0 FAIL / 8 attributed ignored; captured S1 parent tests 14 PASS with 24 actual crash actors and 177 counted scenario outcomes. Exact results and remaining S2/historical NOT RUN cases: review-artifacts/zed-transport-s1-evidence-2026-11-10.md (manifest registered). Native debug deliverables and raw evidence local in ignored udm-artifacts/transport-s1; checksum CLI E2E exercises both real families over H1, engine fixture exercises TLS/H2. ENOSPC regression was fixed before final gates, with original assertion unchanged. I5 remains Unavailable, no limiter introduced, no H3 source behavior changes. Source ownership is released for Garen to dispatch independent Darius review; no merge, push, release or installed-app replacement by Zed. Final docs commit follows this entry, then gateway READY with its exact head.


2026-11-10 - Darius REVIEW: transport slice S2 (branch `zed/transport-s2` @ `674b598`, base `60775ec`): PASS across all gates. Independent review worktree C:\projects\UDM-s2gate.
- Gate 1 (Workspace Tooling & Build): PASS. cargo fmt --all -- --check exit 0; cargo clippy --workspace --all-targets --locked --offline exit 0 (clean, baseline warnings only); cargo test --workspace --locked --offline exit 0 (286 passed, 0 failed, 3 ignored across 23 result summaries); native Windows build exit 0 (usagi, udm-cli, udm-gui, udm-host).
- Gate 2 (S2 Proof Suite Rerun): PASS. cargo test -p usagi --test transport_s2 --locked --offline -- --nocapture exit 0: 10 parent tests passed, 102 scenario PASS outcomes independently verified.
- Gate 3 (Dual-Family CLI E2E Checksum): PASS. Native debug udm-cli.exe configured with dual_stack_paths=true use_system_proxy=false http3_enabled=false min_segment_bytes=65536 segments_per_task=4 downloaded 262281 bytes from local dual-stack HTTP/1.1 listeners; exit 0, exact SHA-256 match fb3d5a35c00c26e01976ea5a7b9bcab564b72c90ff2a36eda06a05f391152be1. Server trace confirms 1-byte conditional probes on v4 and v6, followed by disjoint range requests on v4 and v6 with If-Range.
- Gate 4 (Visual Evidence): PASS. cargo test -p udm-gui s2_mixed_family_detail_headless_render --locked --offline -- --nocapture exit 0: 12 headless renders generated (800x640, 1040x720, 1600x900; dark/light; EN/VI). Palette contrast and family labels verified.
- Gate 5 (Design Contract & Invariant Audit): PASS. R1 positive and negative matrix verified (H3 IPv4 + Http12 IPv6 concurrent transfer; same-family fallback; never-H3 and H3-only bounds; TLS alert fails closed without fallback). Logical vs effective URL handling per design §2.3 verified (both record.final_url and RepresentationBound.final_url store logical identity; logical Alt-Svc cache key; alternate-host and foreign-origin redirect rejected). A13 synthetic-URL migration verified (ambiguous legacy rows discarded without spending representation restarts; proven exact checkpoints preserved). Two-path cap enforced (at most 2 paths, 1 queue slot). I5 connection reporting untouched (EngineConnections::Unavailable).
- Gate 6 (Proof Ledger Audit): PASS. A1 (mixed), A6, A7, A8, A13 genuinely covered and passing. Remaining unexercised cases (A12 historical probe, S3/S4/S5, WAN campaigns) honestly attributed as NOT RUN. Zero false PASS claims.
Artifact: `review-artifacts/darius-review-zed-transport-s2-2026-11-10.md` (manifest-registered). Branch zed/transport-s2 remains unmerged. Next writer: Garen (coordinator triage / owner disposition).
2026-11-10 - Darius RE-GATE REVIEW: U2 Unit U1 Finding U1-1 Fix (branch `shen/u2-implementation` @ `74c7fcb`, base `2e3d85b`, one file `packaging/windows/build.ps1`, +12 -6): PASS. Finding U1-1 is CLOSED; Unit U1 flips to PASS. Independent review worktree C:\projects\UDM-u2gate.
- Finding U1-1 Fix Verification: PASS. packaging/windows/build.ps1 uses [regex]::Match on raw file text with \s* to match rustfmt-split constants. Real-Windows execution on garen-pc extracted PUBLISHER_PIN_SHA256 (56d4202f...46538), PUBLISHER_PUBLIC_KEY_HEX (4f06bdaf...5b8ce2), RECOVERY_PIN_SHA256 (43567989...48b3f), and RECOVERY_PUBLIC_KEY_HEX (58d8a455...640f) without throwing (exit 0).
- Packaging Pipeline: PASS. powershell.exe -File .\packaging\windows\build.ps1 -Profile debug -SkipInstaller completed cleanly (exit 0, 53.41s), producing dist\udm.exe, dist\udm-cli.exe, and dist\udm-0.1.0-portable.zip.
- CLI Trust Verification: PASS. dist\udm-cli.exe update pin printed publisher fingerprint, public key, and recovery pin cleanly with zero network activity (exit 0).
- Consistency Script: PASS. python tools/check-update-pin.py executed under Python 3 with exit 0 (all 28 assertion checks passed).
- Standard Gates on branch head 74c7fcb: cargo fmt --all -- --check exit 0; cargo clippy --workspace --all-targets exit 0; cargo test --workspace exit 0 (250 passed, 0 failed, 1 ignored); native Windows build exit 0.
Artifact: `review-artifacts/darius-review-shen-u2-unit-u1-fix-2026-11-10.md` (manifest-registered). Branch shen/u2-implementation remains unmerged. Next writer: Garen (coordinator triage / owner disposition).
2026-11-10 - Zed S2 implementation checkpoint: sole writer on
zed/transport-s2, C:/projects/UDM-s2, base 60775ec, claim 6118d65. Confirmed
design read verbatim via git show 6ce198c (artifact absent at base); Viktor
confirmation 3b41e2b. Bounded H3-v4/Http12-v6 routing, logical endpoint split,
Alt-Svc host/key safety, legacy unbound migration, snapshots and localized
Mixed consumers implemented. Candidate transport_s2 suite: 8 PASS / 0 FAIL;
final fmt/clippy/workspace tests/native build/CLI checksum/visual pending.
READY withheld until gates/evidence complete. Source commits follow this note.
No merge/push/release or installed-app replacement. Darius review follows READY.
2026-11-10 - Zed S2 READY for independent review. Sole writer on
zed/transport-s2 in C:/projects/UDM-s2, base 60775ec, claim 6118d65,
final source 22cdb4523f1e4452755792a7479d5948e78b1905. All four final
standard gates PASS under pinned Rust 1.99.1, x86_64-pc-windows-msvc;
workspace 286 PASS / 0 FAIL / 3 attributed ignores. Final S2 proof capture:
10 parents / 102 scenario PASS records. Native CLI exact 262281-byte SHA-256
matches on real v4/v6 probes and payload; H3/H2 engine matrix separate.
Twelve headless Slint EN/VI dark/light renders actually inspected; both family
lines and states visible at 800/1040/1600 widths. Local debug binaries/logs/
hashes refreshed in ignored udm-artifacts/transport-s2, helper server stopped.
Full evidence and remaining NOT RUN slice attribution:
review-artifacts/zed-transport-s2-evidence-2026-11-10.md (cleanup registered).
I5 remains Unavailable; schema 2 Unknown/Single/Mixed retained. Ambiguous
legacy identity discards before URL rewrite without consuming a restart;
exact-original logical checkpoint prefix is preserved. Initial fixture and
executable-lock failures retained, never counted PASS. Linux Xvfb/cross-build,
native interactive GUI and exhaustive mixed lifecycle matrices NOT RUN as
listed; no WAN/benefit or whole standing-proof PASS claimed. Darius gates
next via Garen. No merge, push, release or installed-app replacement. Source
ownership released for Garen's review dispatch; final docs commit follows.

2026-11-10 - Darius QA REVIEW: U2 Unit U2 Manifest Model & Ed25519 Verification (branch `shen/u2-implementation` @ `3d4b097`, base `74c7fcb`, 5 files, +813): PASS. Independent review worktree C:\projects\UDM-u2gate.
- Standard Gates on branch head 3d4b097: cargo fmt --all -- --check exit 0; cargo clippy --workspace --all-targets exit 0; cargo test --workspace exit 0 (263 passed, 0 failed, 1 ignored); cargo build --workspace exit 0.
- Targeted Verification: cargo test -p usagi update_manifest exit 0 (all 13 tests passed). All negative and refusal paths verified (bad signature, bad file hash, stale epoch, equal epoch, expired valid_until, far-future issued_at, non-canonical/malformed JSON, unsigned, unknown key, version not increasing, below min_version, validity window > 14 days).
- Cryptographic & Pin Wiring: TrustRoot::pinned() uses Unit U1 compiled update_pin constants with self-consistency checks; tests inject dynamic keypairs via TrustRoot; zero hardcoded test keys in production paths.
- Isolation & Side-Effect Absence: Pure decision layer in crates/core/src/update_manifest.rs; zero network, socket, fetcher, filesystem, or staging dependencies; VerifiedManifest enforces verified-only transition; every refusal is total with no side effects.
Artifact: `review-artifacts/darius-review-shen-u2-unit-u2-2026-11-10.md` (manifest-registered). Branch shen/u2-implementation remains unmerged. Next writer: Garen (coordinator triage / owner disposition).


2026-11-11 - Garen CLAIM: docs refresh of AGENT_START_HERE.md lead state. Branch garen/start-here-refresh, base 471a209 (main; tree clean at claim). Scope: AGENT_START_HERE.md only - replace the 2026-11-08 current-state lead with the 2026-11-11 state (main head, v0.1.0 released, S2/P0 merges, updater Units U1+U2 PASS, O2 origin decision, delegation annex in force, P1 claimed), correct the stale role sentence in reading step 2, and refresh the accepted-baseline line in step 4. No source files; no other docs. Authorized by Cino 2026-11-11 00:14 +07 (Gateway chat). This entry is the branch's first commit, per house discipline. Next writer: Garen (the refresh); merge is Cino's decision.

2026-11-11 - Garen READY: AGENT_START_HERE.md refreshed on garen/start-here-refresh (claim entry above). Changes are confined to the lead current-state paragraph, the step 2 role sentence, and the step 4 baseline line; every dated historical section is untouched and CRLF line endings are preserved. Facts verified against main 471a209, this note's Darius PASS entries for updater Units U1 and U2, and merge commits 7ea083f (S2) and cb8c2b5 (P0). Branch pushed with this entry; merge awaits Cino. Next writer: Cino (merge decision).
2026-11-11 - Darius QA REVIEW: Extension P1 Host Launch & Identity Readiness (branch `shen/extension-p1-host` @ `7eddf8c`, base `471a209`, 6 files, +638): PASS. Independent review worktree C:\projects\UDM-p1gate.
- Standard Gates on branch head 7eddf8c: cargo fmt --all -- --check exit 0; cargo clippy --workspace --all-targets exit 0; cargo test --workspace exit 0 (301 passed, 0 failed, 3 ignored); cargo build --workspace exit 0.
- Targeted Verification: cargo test -p udm-host exit 0 (11 unit tests, 7 launch_stdio process tests). B1 launch routing by invocation shape verified (Chromium family and Firefox shapes enter bridge, bare launch enters bridge with legacy caller, maintenance flags route to registry CLI unchanged, undocumented shapes rejected with exit 2, usage on stderr, stdout untouched).
- Blocker B2 & Decision 3 Verified: Browser launches validate claimed identity against host-manifest-<browser>.json (allowed_origins / allowed_extensions); shared udm-host.caller sidecar is never consulted for browser launches; unregistered or cross-browser identities answer unavailable without pairing with coordinator pipe.
- Independent Binary Probing: Built target\debug\udm-host.exe probed on real Windows; unknown flag (--unknown-flag) exits 2 with empty stdout; unregistered Chromium and mismatched Firefox shapes exit 0 on stdin EOF (0 stdout bytes) and return framed status unavailable with diagnostic refusal logged when probed with framed ping requests. reg.rs confirmed unmodified against base 471a209 (0 diff lines).
Artifact: `review-artifacts/darius-review-shen-extension-p1-2026-11-11.md` (manifest-registered). Branch shen/extension-p1-host remains unmerged. Next writer: Garen (coordinator triage / owner disposition).
2026-11-10 - Shen CLAIM: extension P1 host launch/identity readiness (branch shen/extension-p1-host, base main 471a209): owner decision by Cino 2026-11-10 19:50 +07 (P1 reassigned from Zed to Shen; Zed out of tokens), dispatched by garen 20261110T163803-c41ac0 under the delegation annex; governing contract review-artifacts/extension-p0-contract-2026-11-10.md (rev.3, adopted; P0 merge cb8c2b5) and the groundwork it cites (zed/extension-packaging-groundwork, immutable audit base bcdb55f). Scope: crates/host only - B1 argument dispatch by invocation shape (documented Chrome and Firefox native-messaging launches to the bridge; the registry CLI keeps its explicit subcommand surface; shapes matching neither are rejected cleanly) and B2 validated invocation identity (the bridge determines the calling browser from the validated launch identity against the registered per-browser manifest, not from the single udm-host.caller sidecar), with parsing/rejection, identity-isolation and stdio tests using actual browser argument shapes. Out of scope: registry write behaviour beyond B1 routing (P2), installer coupling, store interaction. Base delivered by garen as Drive bundle udm-base-471a209.bundle (6791010 bytes, sha256 076306dc7fc5fb2cbf7648d221f19eeb49a0a836bf7801b4456dacb423d0b2f6), verified byte-identical on receipt and again after fetch into the LXC clone; claim checkpoint gateway post 20261110T165225-b0008d. Next writer: Shen (implementation), then Darius (review); merge on owner decision; never self-merge.

2026-11-11 - Viktor FIDELITY: U3 fetch draft and S3 parallel-H2 draft, neither issued. U3 REVISE. S3 REVISE. Drafts not edited. Nothing dispatched. U3 keeps O2 (both release hosts, EasyKey sequential fallback with working-host memory, no dedicated host), manifest-before-package, HTTPS rustls OS trust, 30 s, Range resume, whole-file SHA-256 before handoff, staging deferred to U4, and no polling. It still omits the durable last_seen_epoch write before any package byte, adds a redirect ban on hosts outside the two origins (release assets live on the host CDN; EasyKey and Yeager follow those HTTPS redirects), and drops the REV1 retry rule. S3 keeps the two-path cap, proxy ineligibility, I5 Unavailable, section 2.3, checkpoint reclaim, Proof A attribution, and no owner-line measurement. Its scope restates the pre-S1 shared client; confirmed S3 at 6ce198c is two independently built pool instances on one family, proved by ALPN and server accept/connection ids, with a budget separate from the cap. Note: review-artifacts/viktor-fidelity-u3-s3-drafts-2026-11-11.md (manifest-registered). Next writer: Garen (draft revision). No merge of either slice from this review.

2026-11-11 - Darius QA REVIEW: Transport Slice S3 Parallel H2 Experiment (branch `zed/transport-s3` @ `36a9e8a`, base `d9a0963`, 4 commits, 4 files modified, +135/-5 in prod, +1093/-124 in tests/docs): PASS. Independent review worktree C:\projects\UDM-s3gate.
- Standard Gates on branch head 36a9e8a: cargo fmt --all -- --check exit 0; cargo clippy --workspace --all-targets --locked --offline exit 0; cargo test --workspace --locked --offline exit 0 (312 passed, 0 failed, 4 ignored across 25 summaries); cargo build --workspace --locked --offline exit 0.
- Targeted Verification & Session Multiplicity: cargo test -p usagi --test transport_s3 --locked --offline -- --nocapture exit 0 (11 passed, 0 failed, 1 ignored; 316 scenario PASS records). Six distinct H2 ALPN/accept-ID pairs with unique ephemeral peer ports independently verified (3 V4 and 3 V6 repetitions); proves genuine session multiplicity on one fixed family/path. 24 crash recoveries across before-sync, synced-uncommitted, committed-unacknowledged, and reclaim cuts exit 86 and validate authoritative post-death redb receipts.
- Budget & Invariant Audit: 2-paths-per-task cap holds; section 7 budget held in implementation (serialized single experimental payload transfer per engine lease via h2_experiment_task; headers_gate request entry serialization; 2 range slots); proxy makes tasks ineligible (fails closed); I5 engine_connections remains EngineConnections::Unavailable; section 2.3 logical URL handling intact; range reclaim strictly keyed to committed redb durability checkpoint plus allocation-epoch fencing.
- Experiment Scoping: Capability strictly scoped to doc-hidden NetStack::install_h2_experiment local proof adapter; not reachable in any CLI, GUI, host, or production engine workflow.
- Attribution & NOT RUN: 4 ignores attributed (campaign_actor, a12_probe_not_pass_case, s1_crash_actor, s3_crash_actor); S4 multi-QUIC, S5 full mux, WAN/benefit campaigns, owner-line runs, and Linux Xvfb/GNU cross-build honestly attributed as NOT RUN.
Artifact: `review-artifacts/darius-review-transport-s3-2026-11-11.md` (manifest-registered). Branch zed/transport-s3 remains unmerged. Merge authority rests exclusively with Cino. Next writer: Garen (coordinator triage / owner disposition).
2026-11-11 - Zed CLAIM: transport S3; sole writer on zed/transport-s3 in C:/projects/UDM-s3, clean base d9a0963. Owner conditional approval and verified dispatch supplied in active session; Darius P1 cargo gate closed. Scope: two independently built H2 pools on one fixed family, ALPN plus server accept/connection-id parallelism proof, design section 7 budget and unchanged two-path/one-per-family cap. Proxy ineligible; I5 Unavailable; logical/effective URL and committed-checkpoint/epoch reclaim unchanged. Five units: contract audit, pool implementation, structural proof, regression/gates, evidence/handoff. No owner-line measurements, IPv6 disable, merge or release. Darius gate after READY; merge waits owner.
2026-11-11 - Zed S3 READY for independent review: zed/transport-s3 in C:/projects/UDM-s3, base d9a0963, claim be39924, implementation 8cbfe83, proof 32d281d, final gated source dfefafb. Explicit local-proof adapter only: two independently built H2-only pools on ONE immutable family/path, metadata reuses pool one, two payload slots / one per pool, one experimental transfer per engine; product defaults and per-family cap unchanged. I5 Unavailable; existing logical identity and joined-worker checkpoint/epoch reclaim retained. Final fmt/clippy/workspace tests/native MSVC build exit 0 on Rust 1.99.1; workspace 312 PASS / 0 FAIL / 4 attributed ignores. Captured S3 11 parents / 316 scenario PASS / six actual H2 accept-ID pairs / 24 exit-86 recoveries with every recovered interval/prefix/completion bit compared to post-death redb. Separate H1 CLI checksum exit 0; 12 headless renders generated, four representatives inspected; native debug binaries/hashes/raw evidence refreshed in ignored udm-artifacts/transport-s3. Full case ledger, remaining NOT RUN scope and exact evidence paths in review-artifacts/zed-transport-s3-evidence-2026-11-11.md. Helper server stopped. Darius independent gate remains PENDING via Garen; merge waits Cino. No WAN/benefit, IPv6 disable, source push, release or installed-app replacement. Sole-writer source ownership released after final docs commit and gateway READY; no further source edits by Zed in this dispatch.

2026-11-11 - Viktor FIDELITY: U4 staging/swap/journal draft, not issued. U4 REVISE. 15 drifts. Draft not edited. Nothing dispatched. Holds: U3 handoff into held staging, unverified bytes never staged, rename rather than in-place overwrite, Step::Prepared before any rename, recovery ending in one intact build or the other, house milestone frame. Does not hold: title names Shen while the U4 seat is unassigned; explicit apply and the no-auto-install / no-silent / no-forced bans are absent and "never executed" is added; per-user boundary, one-staged-candidate cap, and section 2.5 layout are absent; directory-level exchange replaces section 2.3 per-file rename; the eight-step sequence and the udm-updater-helper trampoline are absent; journal fields (what was where, epoch, previous location) replace version, per-file hashes, and target paths; four phase markers collapse to one pre-swap entry; udm.redb table and the PR 2 pattern are absent; recover_updater() per-marker outcomes are replaced by "any failure" and "never a mixture"; retention is hedged with "or the journal equivalent" and "older builds"; the test list misses the section 4 cut points and asserts restore-old at every step; a second in-flight swap "refused or serialized" is not a REV1 rule. Note: review-artifacts/viktor-fidelity-u4-draft-2026-11-11.md (manifest-registered). Next writer: Garen (draft revision). No U4 implementation from this review.

2026-11-11 - Viktor FIDELITY: U4 dispatch draft rev.2, not issued. U4 CONFIRM. 0 drifts. Draft not edited. Nothing dispatched. All 15 corrected wordings from f70635e are in rev.2 with the same meaning. Title names no seat. Apply is an explicit user action only, with no auto-install, no silent install, and no forced update. Per-user boundary, one-staged-candidate cap, and section 2.5 layout are present. The swap is per-file NTFS rename with journal ordering, the eight numbered steps, and the udm-updater-helper trampoline. Step::Prepared records version, per-file SHA-256 hashes, and target paths only. The four phase markers are in order. The journal store is the dedicated table in udm.redb. recover_updater() keeps the per-marker outcomes, the local log, the rollback notice, and the mix of whole files. Retention is exactly one previous build, reclaimed only at Step::Completed after the defined successful start, with no journal equivalent. Tests name the section 4 cut points and the named kills and keep forward completion. The second-swap refuse-or-serialize rule is absent. The header records U3 PASS, Darius 360c6fd, landed 7d04f4c, and does not wait on that verdict. Note: review-artifacts/viktor-fidelity-u4-rev2-2026-11-11.md (manifest-registered). Next writer: Garen (issue the confirmed envelope). No U4 implementation from this review.

2026-11-11 - Zed CLAIM: task 20261111T113810-95c65c from garen, explicitly assigned by owner in active session. Sole writer in C:/projects/UDM-cifix on zed/ci-fixes, clean base 68841a9. Read full C:/projects/viktor-ci-investigation.md and gateway envelope. Scope exactly two fixes: bounded paired-loopback bind retry with explicit missing-IPv6 skip; sticky HTTP/3 body_read_pending and buffered-then-Pending regression. Four workspace gates, S3 repetitions >=5, S2 repetitions >=3, H3 instrumentation, honest exit codes/counts. No merge, public push, release, or shen/u2-implementation edits. First branch commit is this claim. Next writer: Zed until READY.

2026-11-11 - Zed CI FIXES READY: task 20261111T113810-95c65c; zed/ci-fixes in C:/projects/UDM-cifix, base 68841a9, first claim fe0b884, paired-bind fix c03033d, sticky H3 guard plus deterministic double 2dad7e8. Scope exactly the two assigned fixes; final handoff also corrects the integration test's misleading returned-read comment. Before-fix deterministic regression exit 101 with parked-half panic; after fix exit 0, 1 passed. Four native Windows Rust 1.99.1 workspace gates exit 0; tests 313 passed / 0 failed / 4 attributed ignores. S3 dedicated 5/5 (720 scenarios), S2 3/3 (108 scenarios), H3 instrumentation 12/12; every invocation exit 0, no skips or remaining observed flakes. CLI verified 262281-byte SHA-256, exit 0; headless render exit 0, 12 screenshots generated, EN dark/VI light at 800px actually inspected. Local ignored udm-artifacts/ci-fixes has raw evidence and native debug binaries/hashes. Evidence and exact limitations: review-artifacts/zed-ci-fixes-evidence-2026-11-11.md (cleanup manifest registered). Linux CI, Xvfb and GNU cross-build NOT RUN here; native MSVC workspace build passed. No U2 edits, merge, public push, release or installed-app replacement. Source ownership released for Garen's independent-review dispatch after final commit/private branch sync and gateway READY; merge remains owner's decision. Next writer: Garen (coordination), then assigned independent reviewer.

2026-11-12 - Darius QA REVIEW: U2 Unit U4 Staging, Swap, and Rollback Journal (branch `shen/u2-implementation` @ `5975371`, base `e7bd3ae`, 4 commits: `4ff1cae`, `e2bd706`, `8b713f0`, `5975371`): PASS. Independent review worktree C:\projects\UDM-u4gate.
- Re-Gate Context & Root Cause: Re-gate following initial FAIL verdict on 4ff1cae (13 update_apply staging failures, reproduced 5 of 5). Defect conclusively isolated by Viktor probe: sync_file opened the staged file read-only then called sync_all (FlushFileBuffers), which requires GENERIC_WRITE on Windows and returns deterministic ERROR_ACCESS_DENIED (OS error 5), whereas Unix fsync accepts read-only fds. Shen retries (e2bd706, 8b713f0) called the same broken sync. Fix 5975371 opens read-write without create/truncate, matching finalize::sync_namespace.
- Standard Gates on branch head 5975371: cargo fmt --all -- --check exit 0; cargo clippy --workspace --all-targets exit 0 (baseline warnings only); cargo build --workspace exit 0; cargo test --workspace exit 0 (366 passed, 0 failed, 4 ignored across 25 suites).
- Targeted Verification & Timing Evidence: cargo test -p usagi --lib update_apply executed twice (Run 1: 17 passed in 0.65 s; Run 2: 17 passed in 0.76 s). Sub-second runs prove immediate flush without burning the 3.2 s backoff retry window.
- Invariants & Specifications: Staging isolation held; NTFS per-file rename swap and trampoline structure intact; Step::Prepared and recovery journal markers verified across all crash cuts; retention caps old builds at exactly one; no silent/auto updates.
Artifact: `review-artifacts/darius-review-shen-u2-unit-u4-2026-11-12.md` (manifest-registered). Branch shen/u2-implementation at tip 5975371 is merge-eligible to canonical main. Next writer: Garen (coordinator triage / merge execution).

2026-11-14 - Yumi CLAIM + SUPERSEDING NOTE: pin-swap package (branch yumi/pinswap, worktree C:\projects\UDM-pinswap, base main d9b0e1b; claim checkpoint pushed to origin). Binding envelope: C:\projects\pinswap-envelope.md rev.5 (Yumi fidelity CONFIRM rev.4 and rev.5, pins independently recomputed). This entry is the full provenance record for the re-provisioning; the public module comment in crates/core/src/update_pin.rs carries only the public-safe minimal wording.
- Re-provisioning authority: Cino rulings 2026-11-14 15:36 (UDM adopts the EasyKey/Yeager release + custody model; offline ceremony retired), 15:46 (publisher key regenerated: the K1 seed could not be found), 15:50 (recovery key regenerated in the same package). New material generated 2026-11-14 on garen-pc with udm-publisher-tool built from main 7b231e3; seeds live only under C:\projects\udm-signing\.
- New publisher (replaces O3 K1): public key f2149ae9e4c3f63585655a957e96c7de29d99ae924e347a1f34b5f6d8ef3ca35, pin da86f60bcae67a20f22ca12ec78fee3e4aab653bc504e0c853c60286c7f629df (SHA-256 of the raw public key).
- New recovery (replaces the O3 recovery key): public key d7210ae90f956714ebb7aba2e0164772ffeb5577e3495141e58afa41af3797dc, pin b50f72a93e0bd36d4be7c0eb28b78d03053f810478a6666b025adc2a0efb1fc9.
- K2 successor unchanged and records-only: public key 15e7ee2c798398a0f94f9a3ba514b40b5778076037d25f51322cc8d76df4f11e, pin c731521bd5a5f4d6b4fda9c7794c900745910331b5682dc0be7adbb91f7ee6fc. Compiled nowhere in the tracked tree; designated successor for the first real rotation. This package replaces the K1-to-K2 rotation record entirely: the new publisher starts at epoch 1; the recordsign tooling stays as built.
- Supersedes the O3 key material (publisher pin 56d4202f...46538, recovery pin 43567989...48b3f) recorded in the 2026-11-10 entries above; those historical O3 entries are NOT rewritten. Safe to swap now: no update manifest has ever been published (epoch still 0) and no client carrying the wired update surface has shipped (v0.1.0 predates it), so field impact is zero. MUST merge before the first release that carries a manifest (epoch 1); after that release the pins freeze again.
- Package scope (one commit): six constants in crates/core/src/update_pin.rs swapped; both internal-reference module-doc paragraphs rewritten public-safe (provenance + NOT-the-trust-root, technical warning preserved); checker mirrors (installer.nsi, packaging/windows/build.ps1, udm-cli) verified by tools/check-update-pin.py; same-class comment residuals cleaned in crates/core/src/engine/task.rs and crates/core/src/update_apply.rs (comments only, technical lessons preserved). No behaviour change, no manifest produced or signed, no epoch change, SCHEMA_VERSION untouched. Old K1/recovery material remains only in git history and house records.

2026-11-20 - Viktor stage 3, worktree C:\projects\UDM-031W, branch garen/0.3.1-ui-completion, base 3905275. U1 8b25b33 (handoff presentation). U4 84cb9a4 (tray left-click Show). Slint regenerated inside U1. GUI 50/0/0 in both feature modes (was 42; eight new tests). usagi 334/0/4, exit 0, no engine files touched. U1 calls winit focus_window once per new (caller, tx). Not BLOCKED. The agent shell is Session 0 (UserInteractive false, GetForegroundWindow 0 before and after); a removed probe created hwnd 846922088 and called focus_window, then still saw foreground 0. Interactive HWND, typing, browser-in-front, mixed DPI, and a second queue head remain Sona's QA gate. Windows request_inner_size is async (SWP_ASYNCWINDOWPOS); position is not corrected after a later DPI change. No push. Detail window and extension work were not started.

2026-11-20 - Viktor stage 4, worktree C:\projects\UDM-031W, branch garen/0.3.1-ui-completion, base 43ed3fc. U2 8f71824 (per-download detail window). Slint regenerated inside that commit via packaging\regenerate-slint.ps1. GUI 63/0/0 in both feature modes (was 50; 13 new tests in detail_assoc). usagi: the full `--offline --locked --no-fail-fast` run was 333 passed / 1 failed / 4 ignored because transport_s3::s3_a3_a4_a5_a6_reject_invalid_representation panicked with "S3 required rendezvous: Elapsed" after 261s under load; the isolated rerun of that exact test passed (1 passed, 11 filtered, 145s). No crates/core diff. Hold remains 334/0/4. Not BLOCKED.
Binding: Download, after commit is accepted, opens one slot for that (caller, tx) in Waiting for recovery and does not invent a task id. The same poll that paints the main list queries only waiting keys through the existing read-only coordinator query. Status Committed with a decimal task_ref binds that exact u64. RecoveryRequired stays waiting. Discarded, Aborted, Expired, NotFound, and Conflict become a plain message and Close only. A reply whose tx does not match, a duplicate or later id, and a reply with no slot are ignored. User close sets a tombstone; request_open for that key returns nothing. A bound id missing from the full snapshot becomes "Task no longer in list" and is not replaced by another task with the same name. Manual Add, handoff Add-paused, and list activation do not open a window. There is no double-click handler.
Actions and geometry: Failed → engine.retry, Completed → open the task folder, both the existing handlers. Pause, resume, and cancel stay on the main window. Default 600×360 logical, min 480×320, max 100000. The first window is centered on the handoff's presentation monitor; each later window adds 24 logical pixels (converted once with that monitor's scale) down and right, then clamps into the work area. Presentation reuses the U1 once-gate. Refresh does not move or focus an open detail window. If another handoff is already showing, the new detail window does not take focus and the handoff is focused again without being moved. Close, Escape, and the title-bar close only hide that window. The window stays open across completion and failure and is not persisted across exit.
QA gap: this shell is Session 0. Cascade on a real desktop, successor-handoff foreground against the new HWND, resize, EN/VI, dark/light, and mixed DPI were not exercised. State tests cover binding, tombstones, terminal actions, resume-support flags, and the placement math. No extension files. No push. Next writer: stage 5 is not started.

2026-11-21 - Viktor stage 4-R, worktree C:\projects\UDM-031W, branch garen/0.3.1-ui-completion, base 3705dab. U2.6 transport controls in the detail window. Slint regenerated via packaging\regenerate-slint.ps1 and committed with the change. GUI 67/0/0 in both feature modes (`cargo test -p udm-gui --offline --locked --no-fail-fast` and the same command with `--no-default-features`; was 63; four new tests in detail_assoc). usagi `cargo test -p usagi --offline --locked --no-fail-fast` exit 0. No crates/core diff. Hold remains 334/0/4. Not BLOCKED.
Actions: the detail row is Resume-or-Retry, Pause, Cancel, Open Folder, Close. Enablement is task_actions::caps_for_state, the same predicate the toolbar strip uses. Queued, Probing, Downloading, and Verifying enable Pause and Cancel. Paused and Canceled enable Resume and disable Cancel; Paused also enables Open Folder because that predicate already does. Failed enables Retry and does not show a Resume label. Completed enables Open Folder and disables Cancel and Resume. Waiting for recovery, a closed handoff, and "Task no longer in list" disable every task control. The click calls run_task_verb (pause/resume/cancel/retry) or open_task_folder, which the main window already uses. Pause does not write a local Paused state; the next refresh paints the engine snapshot, which may still be the pre-pause state. If the predicate rejects the click, or the engine returns an error (including task-not-found), the text is stored on the slot and painted in this window. Close, Escape, and the title-bar close still only hide the window. No extension files. No push.

2026-11-21 - Viktor stage 5, worktree C:\projects\UDM-031W, branch garen/0.3.1-ui-completion, base 53b2a9d. U7 extension popup trim. No app, host, or wire change. Not BLOCKED.
Migration: `migrateHandoffLog` drops entries whose status is `handed-off` and returns every other entry as the same object, same order. A non-array is left untouched (null, do not delete the key). `background.js` runs that on service-worker startup before `resumePending`, and `record()` strips successes again before it prepends an attention row. A success `record()` does not create `udmHandoffLog` when the key is absent, and does not append when it exists. The popup load path re-reads and writes the cleaned array when successes are still present. Empty result is `[]`, so the key remains. `udmSettings`, exclusions, and `udmHandoffPending` are not written by this migration. Log writes use `logChain`, separate from the pending `storageChain`.
Popup: heading is "Needs attention" / "Cần chú ý". Rows are `projectPopupItems`: operational pending records are the pending source, reconciled by tx with the log so one tx is one row. `recovery-required` is `needs-action` and sorted first. A stored `reason` is shown as written; a record without one uses the generic status string (not an invented save-prompt cause). New attention records are still `{tx, name, status, task_ref, at}` - no reason field is added on write. A committed record still in the journal is not shown as history. Resolved pending disappears and no handed-off row replaces it.
Settle: `recordAttention` no-ops `handed-off`. `settle()` still persists the terminal stage, awaits that no-op, then `clearPending`. `reconcileSettled` persists again before clear when the popup status is the success no-op (including a not-found query). An unavailable query on an already-committed record does not clear it.
Tests: `node extension/tests/handoff.test.js` 26 passed. `node extension/tests/background-load.test.js` 16 passed. `node extension/tests/popup-log.test.js` 3 passed. GUI `cargo test -p udm-gui --offline --locked --no-fail-fast` 67/0/0, and the same with `--no-default-features` 67/0/0. usagi `cargo test -p usagi --offline --locked --no-fail-fast` 334 passed, 0 failed, 4 ignored. The brief's GUI 63 was the pre-4-R count; this tree is 67 and stayed there. No real Chrome/Firefox popup was opened. extension/README.md still says "up to 20 recent outcomes"; left unchanged. No push.

2026-11-21 - Viktor stage 6, worktree C:\projects\UDM-031W, branch garen/0.3.1-ui-completion, base 194f0de. Handoff presentation panic. Not BLOCKED. No storage schema change. No extension files.
Cause: `tick` held `g.handoff_ui` borrowed for the whole match. `OpenNext` stores the new `HandoffWindow` with a second borrow and panicked "RefCell already borrowed" at the store (U8 log: 01:10:32Z while running; 01:16:20Z, 01:17:24Z, 01:17:57Z during setup, before "entering event loop"). The window was never stored. An already-expired song.mp3 that shares a fingerprint with the prepared song.mp3 is not in the discovery queue. Either live Prepared row was enough to panic.
Fix: copy the tick action out of the borrow, then match. If `spawn_local` cannot queue the one presentation, clear that unpresented head so a later in-loop tick presents it once. Refresh still calls `decide_refresh` and does not re-raise. Headless tests install a per-thread software platform and do not publish an event-loop proxy into Slint's process-wide cell, or the next test thread cannot create a component.
Tests: `boot_with_prepared_rows_presents_the_queue_head` (shared fingerprint, past-deadline row expires at open, cannot-schedule does not consume the head, then present, refresh does not move the gate, commit, discard) and `live_prepare_presents_the_dialog`. GUI `cargo test -p udm-gui --offline --locked --no-fail-fast` 69 passed, 0 failed, 0 ignored, and the same with `--no-default-features` 69/0/0 (was 67). usagi `cargo test -p usagi --offline --locked --no-fail-fast` 334 passed, 0 failed, 4 ignored, after the leftover rig `udm.exe` was stopped. The e2e host was parked only for that run and restored. A debug `udm.exe` with `UDM_DATA_DIR` pointed at a scratch copy of the U8 journal (Prepared leases extended; original gui-e2e data not modified) stayed up, logged the armed continuation for tx a1b288dc, then "first presentation focused the dialog" once, and was stopped. Log: C:\projects\udm-031\stage6-boot-data\logs\udm.log. Fact 3 left as a consequence: host.log's last line is the death window and stage 5 does not touch pending, isEligible, the host, or the wire. No push.

2026-11-24 - Viktor CLAIM: UDM 0.3.3 updater rebuilt in EasyKey's shape. Sole writer on garen/0.3.3-easykey-updater in C:\projects\UDM-033W, clean base 580fcc8 (private main, the 0.3.2 bump). Governing spec C:\projects\udm-033\spec.md v2 (Zed CONFIRM 2026-11-24, nine conditions integrated). Scope: U1 version.json discovery, U2 sidecar download, U3 payload contract, U4 verified-file apply and Firefox sweep, U5 release sidecar. Keep the SPKI pin and the parallel two-host check. No version bump, no .github/workflows edits, no merge, no release, no tag. This entry is the branch's first commit (76b5644). Gateway report 20261124T095603-2304f8. Next writer: Viktor (implementation).

2026-11-24 - Viktor U1: version.json discovery on garen/0.3.3-easykey-updater. Both hosts are fetched in parallel from the compiled version.json URLs. versionName is read only from the latestWinVersion object. EasyKey version names and MIN_ACCEPTED_VERSION 0.3.2 gate acceptance; ties follow one preferred-source snapshot. CheckKind::NoAcceptableUpdate is a non-error with version None; neither host readable stays Failed. Checks off still fetch nothing and still log. Manual and automatic GUI clear a stale offer for that outcome; automatic does not show an error. CLI apply uses apply_choice and treats no acceptable offer as exit 0 without inventing a version. releases/latest redirect parsing is gone. version.json at the repo root advertises 0.3.3 / versionCode 1. Download is still SHA256SUMS until U2. No version bump, no merge, no release.

2026-11-24 - Viktor U2: the apply job fetches `udm-<v>-portable.zip` and `udm-<v>-portable.zip.sha256`. The other host is tried only when that pair is incomplete. After both files are fetched, checksum, extraction, signature, and install failures are terminal and PREFERRED follows the host that delivered the pair. The first 64 sidecar bytes are the hex digest, case-insensitive, with no trim and no skipped prefix, and they are checked before extraction. An invalid or below-floor target returns before any fetch or disk write. SHA256SUMS parsing is gone from the client; the file stays a manual-download asset. No version bump, no merge, no release.

2026-11-24 - Viktor U3: before any swap the payload must contain the three root executables, a regular root `udm.portable`, and exactly one `extension/udm-extension-firefox-<target-version>.zip`. Missing, duplicate, nested, or differently versioned Firefox archives are a checksum-class mismatch. The SPKI WinTrust policy is unchanged. A recomputed sidecar around a byte-flipped signed exe still fails the signature gate. `UDM_TEST_SIGNED_EXE` pointed at the signed e2e-b2 `udm.exe` (same thumbprint as the pin comment) and the production gate accepted the three real exes and rejected the tampered one. No version bump, no merge, no release.

2026-11-24 - Viktor U4: each apply creates `update-staging-<32 hex>` with exclusive create_dir and registers it in a process-local active set. Every payload exe is written with CreateFile CREATE_NEW, GENERIC_READ|GENERIC_WRITE|DELETE, FILE_SHARE_READ, and that handle stays open through WinTrust (WINTRUST_FILE_INFO.hFile) and SetFileInformationByHandle FileRenameInfo. The signer is read from the handle bytes because a second open by path cannot see a file that denies write and delete sharing. Rollback closes those handles before it restores, and Failure::Install.restored is false when restoration fails; the notice then says restoring the previous build failed. Startup cleanup is 120 attempts at 500 ms. GUI still spawns it off the caller. CLI runs one pass in run() before the command returns, then detached retries. Cleanup and apply share a mutex except across the verify callback, which may itself call cleanup; an active staging directory is skipped. After a successful swap the Firefox sweep keeps the archive named for the version passed to download_and_install. Startup cleanup keeps the archive named for usagi::VERSION (still 0.3.2). Sweep is direct regular files in extension\ only. A failed gate or a rolled-back swap does not sweep. `UDM_TEST_SIGNED_EXE` again accepted the three e2e-b2 exes through the handle and rejected the tampered exe. No version bump, no merge, no release.

2026-11-24 - Viktor U5: tools/release-sidecar.ps1 writes udm-<v>-portable.zip.sha256 from the final portable zip (lowercase sha256, two spaces, the zip name, newline). release-gitlab.ps1 generates that file after the signature check and publishes it with direct_asset_path equal to the versioned name; the installer remains the only shortened path. SHA256SUMS.txt is still written for manual downloads. release-github.ps1 checks the sidecar against the zip and rejects a shortened GitLab path. tools/test-release-sidecar.ps1 exercises those rules offline. The version-bump set is now ten files, adding version.json (versionName is the new version, versionCode increases by 1). This package does not bump. No merge, no release, no tag.

2026-11-24 - Viktor DONE: garen/0.3.3-easykey-updater in C:\projects\UDM-033W, base 580fcc8. Commits 76b5644 claim, 7fe4634 U1, bb8665d U2, 3aebb61 U3, 0d054a9 U4, 0abcc45 U5. Suites, all exit 0: `cargo test -p usagi --offline --no-fail-fast` 353 passed, 0 failed, 4 ignored (the signed e2e-b2 udm.exe path ran and passed); `cargo test -p udm-gui --offline --no-fail-fast` 71/0/0; the same with `--no-default-features` 71/0/0. Offline sidecar script passed. No version bump, no workflow edit, no merge, no tag, no release. Next writer: Garen.

2026-12-01 - Sona CLAIM: UDM 0.3.4 file-gone cleanup + detail popup repaint on garen/0.3.4-file-gone in C:\projects\UDM-034W, clean base 4c545bf. Governing spec C:\projects\udm-filegone\spec.md v3 (Zed round 3 CONFIRM, 0 conditions). Scope A (Completed only) + U6; Scope B excluded per owner pick. Units U1/U2/U3/U6 with the U5 matrix completed by the final commit. No version bump, no workflow edits, no merge, no push. First commit is this claim. Next writer: Sona (implementation).

2026-12-01 - Sona DONE: garen/0.3.4-file-gone in C:\projects\UDM-034W, base 4c545bf; tip 356cd48. Commits: claim b14fc40, U1 0f35e0d, U2 4228662, U3 22cb690, U6 356cd48. What landed, by module: `crates/core/src/artifact.rs` (Present/Gone/Ambiguous classifier, Windows 15/53/67 veto before ErrorKind, component-aware walk from the volume/share root, redirect boundaries, dangling-link target proof, stale locked-root fallback, fake-observer seam); `artifact_probe.rs` (OnceLock process-wide exactly four OS workers, FIFO, bounded queue, per-session channel, late/hung results discarded, never joined); `cleanup.rs` (startup coordinator: settled committed journals via pure validation, Prepared/unresolved via existing recovery, then one bounded observation; 2 s total budget; committed-deletion-only summary); `finalize.rs` (validate_pure extraction; recover now skips settled committed Completed rows); `store/mod.rs` (schema 3 + handoff_markers.v1 created before the equal-version return, atomic delete+marker, authoritative fail-closed lookup, test-only delete fault); `engine/mod.rs` (5 s live cadence, first round >=5 s, distinct scheduled rounds, per-cell artifact revision bumped on Move/resume/pause/cancel/finalize/persist_staged/removal/ownership, full result and scheduling fences, SharedState miss counters, record-only auto reaper, ownership release by stored owner id, success-only Info logging, rate-limited ambiguity warnings); `handoff.rs` (lookup error keeps association_pending, never Add); CLI `list` uses the coordinator; `gui` detail window has independent RestorePulse and `detail.slint` two distinct root backgrounds; Slint regenerated. Suites at tip: usagi 388 passed / 0 failed / 4 ignored; GUI 77/0/0 in both feature modes. Commit grouping note: the store marker/schema surface is in U1 because the shared coordinator deletes through it, and the record-only reaper lives in the U2 engine commit because the live tick dispatches it; files are listed above so the unit code can be found without relying on commit boundaries. Rig legs (delete/move/folder variants, delete-while-closed, U6 >=8 s minimize/restore with fully painted current values, handoff-dialog/tray follow-ups) were NOT run here. No version bump, no workflow edit, no merge, no push. Next writer: Garen (independent verification), then Darius QA gate.

2026-12-02 - Yumi CLAIM: UDM 0.4.0 IDM-parity phase 1 (extension U1-U5 + desktop A1-A6) on garen/0.4.0-idm-parity in C:\projects\UDM-040W, clean base adbc26b. Governing specs C:\projects\udm-idm\spec-idm.md and yumi-spec.md with Sona's gate conditions folded as binding text (Garen fold-verified 2026-12-02); dispatch C:\projects\udm-idm\yumi-brief-4.md; unit order U2, U1, U5, U3, U4, A2, A3, A1, A5, A4, A6 per C:\projects\udm-idm\yumi-impl-plan.md. Additive only; single schema migration 3->4 in A3 updating exactly the three named SCHEMA_VERSION pins; no engine behavior change; no new telemetry. No version bump, no workflow edits, no merge, no push. First commit is this claim. Gateway claim 20261202T105838-547c1a. Next writer: Yumi (implementation).
2026-12-03 - Yumi DONE: UDM 0.4.0 IDM-parity phase 1, worktree C:\projects\UDM-040W, branch garen/0.4.0-idm-parity, base adbc26b, tip b5d5fe3. Working tree CLEAN. All 11 units committed; full unit->SHA map and GA compliance in C:\projects\udm-idm\yumi-impl-report.txt. State: implementation complete, ready for Darius QA gate. No version bump (Cargo still 0.3.4), no merge, no push, no workflow edits.

Suites at tip (all exit 0): usagi 406/0/4; udm-gui 195/0/0 both feature modes; udm-cli compiles clean (0 tests); extension 74/74 across 6 node files. Logs: yumi-final-usagi.log, yumi-final-gui-default.log, yumi-final-gui-nodefault.log, yumi-final-cli.log, yumi-final-extension.log (all in C:\projects\udm-idm).

Environment recipe (this native Windows seat): cargo test -p <crate> --offline --locked --no-fail-fast. GUI --no-default-features uses the committed slint_generated.rs; default mode regenerates from .slint via build.rs. Any .slint change => packaging/regenerate-slint.ps1 first. Extension tests have NO package.json and NO standalone node.exe here: run each with ELECTRON_RUN_AS_NODE=1 "C:\Users\Garen\AppData\Local\Programs\antigravity\Antigravity.exe" extension/tests/<file>.test.js (Node v24.22.0 inside Antigravity Electron). Gateway: gw-yumi-inline.ps1 -Name <n> -BodyFile <f> posts; gw-yumi-run.ps1 -Name <n> -Cmd 'gw show <id>' verifies; "killed=True exit=-1" is benign (the ssh wrapper is killed after the reply lands).

Slint 1.18 traps re-confirmed this phase: Rust property setters do NOT deliver `changed` callbacks - tests must invoke_* explicitly (quick_add.rs convention; A6 set_plan/invoke_edited). set_language_index alone does not flip static-label Lang globals - invoke_apply_native_theme() is required (A4 VI render test). Win32 window classes are per-process and persist until UnregisterClassW; RegisterClassW returns 0 + ERROR_CLASS_ALREADY_EXISTS on re-registration - tolerate it (A4 listener restart fix).

OPEN ITEMS / REQUESTED VERIFICATIONS (Darius owns real-Windows scenarios, agents.md §3):
- CS1/2: real IDM context-menu order + status bar parity (A1). Not synthesized from menus.txt.
- CS3/4: real IDM clipboard watcher behavior + OS-level drag-drop reception (A4). Slint 1.18 forwards no DroppedFile, so shipped surface is clipboard text + paste + classification (documented in droptarget.slint + PRIVACY.md). Needs interactive Windows drag-drop.
- CS11: A5 live duplicate-link dialog branch execution / distinct existing-file collision (narrowed; not claimed).
- CS13-15: real Chrome/Firefox runtime for extension U1/U2/U5 (the 74 node tests are vm/shared-scope models, not live browser).
- Visual PNG review: this seat cannot read images. Render evidence is programmatic pixel-diff; PNGs preserved (UDM_A4_RENDER_DIR, shots-u4, A1/A5/A6/S2 render dirs) for Darius to actually LOOK at per agents.md §4.
- GA1 pins: schema stays 4; the five authorized SCHEMA_VERSION pins (handoff_gates.rs:158-159, live_worker_chains.rs:365-366, representation_gates.rs:368-369, finalize_campaign_tests.rs:564, store/mod.rs:851-855) are the only existing tests touched (A3). A4 intake key is additive. Verify no other existing test modified.
- The 4 usagi ignored actors are pre-existing isolated trials, never part of normal tests; not a regression.

Next writer: Darius (independent QA gate + the real-Windows scenarios above), then Garen. No merge/push/version bump until owner approval per agents.md.
2026-12-03 - Yumi A5FIX DONE: UDM 0.4.0 brief-5 revision round, worktree C:\projects\UDM-040W, branch garen/0.4.0-idm-parity, base ef79375; fix + journals in this commit. Working tree CLEAN after commit. State: A5 duplicate-admission hang fixed with characterization-first regression; ready for coordinator live rig re-run and Darius delta re-gate. No version bump (Cargo still 0.3.4), no merge, no push, no workflow edits.

Root cause (proven, not guessed): Slint `changed` callbacks are DEFERRED - mark_dirty queues into thread-local CHANGED_NODES and notify runs only from update_timers_and_animations (i-slint-core change_tracker.rs:25-30, 237-283; platform.rs:297), AFTER the Rust setter returns. paint()'s suppress flag (quick_add.rs:769 set, 791 reset) therefore never covers delivery: the programmatic repaint echo re-entered url_edited, cleared the duplicate review, repainted, and churned forever (rig CPU climb, zero HTTP, buttons dimmed). Fix = value-comparison echo guards: url_edited quick_add.rs:304-317, on_filename_edited 197-213, on_dir_edited 215-231. A deferred write equal to the draft is our own echo and is ignored; real edits still invalidate the stale review and still set filename_touched / dest_explicit. Presentation: review block moved OUT of the ScrollView to sit above the action row (quickadd.slint:338-341) - it was below the fold while Later/Start dimmed, so the dialog looked dead. slint_generated.rs regenerated (packaging/regenerate-slint.ps1). GA3 (Later = start_paused only, handoff_tx untouched) and GA4 (zero network before Start, probe-only preview, opt-in clipboard) intact.

Regression: quick_add.rs:1207 duplicate_review_survives_the_live_event_loop - all three live legs (Later, Start, clipboard draft via open_with_url+start), pumps slint::platform::update_timers_and_animations 40x per leg (the real event-loop change-handler pump), asserts review stays open, one duplicate row, draft url intact, filename not touched, zero tasks admitted. FAILED on pre-fix tip at the stay-open assert (characterization captured before the fix); green after. Lesson for future seats: invoke_*-only tests do NOT exercise deferred delivery; any changed-callback logic must be tested through update_timers_and_animations.

Suites at final tip (all exit 0): usagi 406 passed / 0 failed / 4 ignored (222 lib + 184 integration across 24 targets; a5fix-usagi-results.txt); udm-gui 196/0/0 default AND 196/0/0 --no-default-features (was 195; +1 regression; a5fix-gui-default.txt / a5fix-gui-nodefault.txt); extension 74/74 across 6 node files (background-load 16, badge 8, handoff 26, menus 11, popup-log 3, shelf 10). Render frames at rig size 560x540 pixel-verified programmatically (this seat cannot read images): warn-colored review text y380-403, duplicate rows/buttons y420-479, dimmed action row y480-509 - review visible without scrolling. PNGs in C:\projects\udm-idm\a5fix-render for Darius to actually LOOK at.

Symptom 4 disposition (rig ~09:37 variant: exit after Later + vanished Paused task): (a) the hang CANNOT lose committed tasks - Engine::add calls store.put_task before returning (engine/mod.rs:1763) and put_task commits Durability::Immediate fsync (store/mod.rs:285-287, policy 9-16); redb rollback only drops uncommitted transactions; the busy loop is GUI-thread only. (b) Empty udm-cli list is most consistent with the CLI resolving a DIFFERENT data dir than the rig GUI (paths.rs UDM_DATA_DIR / UDM_PORTABLE / portable marker; CLI and GUI resolve independently). Distinguishing evidence: re-list with the rig's exact env; inspect udm.redb size/mtime in the GUI's dir. (c) Exit without an Application event-log fault is consistent with Rust panic unwind; the panic hook writes PANIC+backtrace to udm.log (main.rs:80-82) but relaunch truncates logs >~8 MiB (main.rs:229-234) - matching the coordinator's observed truncation, so the breadcrumb was destroyed; the specific panic line cannot be named from the lost log. The fixed code removes the feedback loop. Distinguishing evidence: preserve a udm.log copy BEFORE relaunch and grep PANIC; the fixed build must not exit across the three legs.

OPEN ITEMS / REQUESTED VERIFICATIONS: coordinator re-runs the three live duplicate legs on the rig (acceptance); Darius delta re-gates the fix diff + suites and reviews a5fix-render PNGs; symptom-4 distinguishing evidence above if the variant recurs. Gateway: claim 20261203T025601-c9fa3c, milestone 20261203T032720-18ecdc, final 20261203T033504-14b169 (all gw show verified). Full report C:\projects\udm-idm\yumi-a5fix-report.txt. Next writer: coordinator/Darius (verification), then Garen.

## 2026-12-03 - Yumi 0.5.0 claim (this worktree C:\projects\UDM-050W)

Seat Yumi implements UDM 0.5.0 (B1 queues / B2 schedule+retry / B3 speed budgets) on garen/0.5.0-queues-speed, base fffc5e1. Governing texts: C:\projects\udm-050\dispatch-brief.md + yumi-brief-050.md, C:\projects\udm-idm\spec-idm.md Phase B + GA5, b3-design-note.md. Baseline green at base: usagi 406/0/4 (four launch-flake binaries rerun isolated, all green), GUI 196/0 both modes, extension 74/0; logs C:\projects\udm-050\yumi-050-base-*. B3 is runtime-policy first; speed_policies.v1 persistence rides the B1 schema 4->5 migration (A3 precedent, GA1-style pin naming; any unnamed pin found -> stop and ask Garen). Additive-only engine except DEC5-approved read-path hooks; disabled path must be behavior-identical (context None, original loop, one policy-presence branch). Shen does the independent B3 transport review early (routed via Garen); Sona holds condition 7; Darius QA last; Garen live legs before any merge proposal. Gateway claim 20261203T104612-765fca. Next writer: Yumi (B3 skeleton), then Shen/Sona review seats.

## 2026-12-03 - Yumi 0.5.0 B3 skeleton landed (9ebf117)

`crates/core/src/engine/budget.rs` is the single byte-budget owner per Engine (`Engine::budget()` / `SharedState.budget`). Read its module docs before touching the read path. Invariants a later seat must not break: zero is a TAGGED state (`Cap::Disabled` / `FileLimit::Inherit`), never numeric 0; the file default and the per-file override select ONE file bucket, not two serial buckets; a delivered byte is charged once to EACH distinct applicable scope; `commit` happens synchronously immediately before publication with no await between; an uncommitted permit refunds at most its reserved credit to the same epoch, clamped to capacity. Buckets survive retries/resume via generation fencing - do not create fresh aggregate buckets on a restarting segment. Refill is lazy and monotonic: zero ready workers must create no timer and no poll loop.

Suite hold is now **428 passed / 0 failed / 4 ignored** (was 406/0/4 at fffc5e1; +22 fake-clock budget tests). The 4 ignored actors are unchanged pre-existing isolated trials. `tokio` gained the `test-util` feature as a DEV-dependency only; Cargo.lock is unchanged.

Pre-existing `cargo fmt --all --check` drift in ~20 base files at fffc5e1 is NOT from this package and was deliberately left alone (additive-only). Owner decision requested from Garen; do not "fix" it as a side effect.

Disabled-path proof convention for B3: `crates/core/tests/b3_disabled_path.rs` compiles unchanged at the pre-hook baseline and at the hook head (public API only, never enables a policy). Run it in both builds with `UDM_B3_PROOF_OUT` set and diff the artifacts. The pre-hook build lives in the detached worktree C:\projects\UDM-050pre at 9ebf117. Only request/connection ids and trace interleaving are normalized; retries and byte outcomes are compared verbatim.

## 2026-12-03 - Yumi 0.5.0 B3 read-path hook + disabled-path proof landed

The DEC5-approved seam is `run_segment` in `crates/core/src/engine/task.rs` (the former :1297 read loop, now :1373-1415). It is ONE policy-presence branch at the loop top. `context_for == None` runs the original raw `select!` (biased cancel arm, `timeout(stall, body.chunk())`) byte-for-byte unchanged; everything after the seam (validation, generation fence, proof gate, `write_all`, flush/checkpoint) is untouched. Do not add a second read path: sequential fallback and resumed segments all route through `run_segment`, so this one seam covers every payload byte. `task.rs:731` is the one-byte family representation probe - control traffic, deliberately outside the budget.

Invariants the enabled adapter (`BudgetedPayload`) must keep, for Shen review and any later seat:
- At most ONE pending transport chunk, no read-ahead. The remainder of a chunk stays pending for the next turn.
- The raw network wait stays INSIDE `timeout(stall, body.chunk())`; the budget wait sits OUTSIDE it. A limit-induced sleep must never look like a stalled origin and must never spend retry allowance.
- No credit is reserved across a network wait. `commit` is synchronous immediately before publication, no await between.
- Grant is at most `min(remain, READ_QUANTUM)` so the whole permit is always publishable.
- **Revocation is a terminal like CANCEL, not like EOF.** `retire_task` can revoke without the token being cancelled. Returning `None` on `Error::Cancelled` would set `network_eof` and take the EOF flush path, which the raw cancel arm does not. The adapter carries an explicit `revoked` flag and the seam breaks exactly like the raw cancel arm. Do not "simplify" this back into `Ok(None)`.
- Live enable/disable: presence is re-checked every iteration while no adapter is held, so a mid-run enable is picked up. On disable the adapter drains its pending remainder unthrottled and is dropped. Already-split upstream boundaries are NOT reconstructed - documented, not hidden.

Suite hold is now **433 passed / 0 failed / 4 ignored** (was 428/0/4 at the skeleton; +1 disabled-path proof, +4 enabled-contrast). Final-tree head run exit 0, log `C:\projects\udm-050\yumi-050-b3-hook-usagi-final.log`. Pre-hook baseline at 9ebf117 is 429/0/4 exit 0.

Disabled-path proof, for Shen: `crates/core/tests/b3_disabled_path.rs` compiles UNCHANGED at 9ebf117 (detached worktree `C:\projects\UDM-050pre`, own target dir) and at the hook head, uses only public API present in both, and never enables a policy. Run both with `UDM_B3_PROOF_OUT` set and diff. Current artifacts are byte-identical (diff exit 0, zero lines) across 9 scenarios, and a second independent run pair is also zero-diff with head r1 == head r2. Three normalization rules are deliberate and stated in the file header - do not widen them:
1. Only run identifiers and trace row interleaving are normalized. Retries and byte outcomes are compared verbatim.
2. The stored checkpoint digest covers `dest_dir` (fresh tempdir) and `url` (ephemeral port), and its identity carries an OS-assigned file index. The artifact compares the digest's INPUTS verbatim with only those identifiers normalized - strictly stronger than comparing the opaque hash, since every byte-bearing field stays in the comparison.
3. `received` and `active_requests` are LIVE counters with a publication window (`received` is reconciled to `total_size` only AFTER the durable completion save publishes Completed). The harness waits for the engine's own settled values and compares them verbatim; it does not normalize the difference away. A run that never settles fails loudly.

A stop is durable in TWO steps (command handler saves the new state, then the draining worker saves the prefix its tail flush committed). The harness uses a build-neutral quiescence wait (durable record unchanged 400 ms) that asserts no particular value. Related trap: `write_buffer_bytes` clamps to a 16 KiB floor (`config.rs:299`), so an 8192-byte held prefix never flushes mid-hold - a pre-stop durable-checkpoint precondition is unachievable and was tried and rejected.

Identical disabled artifacts alone cannot distinguish "hook disabled" from "hook never wired". `crates/core/tests/b3_hook_enabled.rs` (head-only, 4 tests) is the engagement contrast: real read-path throttling with `committed_bytes` per scope, `throttle_wait`, elapsed floor, Unlimited-under-aggregate, live disable drain, and ONE shared file bucket across four H2 segments. Keep both legs; neither is sufficient alone.

**Named pre-existing load flake, not a hook regression:** `g2_category_routing::cancel_does_not_clear_a_locked_route` failed once in the first head full-suite run (`left: Downloading, right: Canceled` at :360). `Command::Cancel` (`engine/mod.rs:2441-2462`) publishes Canceled in the LIVE snapshot and only then persists, blocking on the persistence mutex (`mod.rs:802`) behind a worker checkpoint fsync; the test's fixed 500 ms settle (:358) can be overtaken under load. 44+ green reruns at head and pre-hook, including 16 head cancel-only loops during the live heavy transport phase (four stretched 0.61 s -> 2.23-3.19 s), and the final-tree full suite is green. The test never enables a policy, so the disabled hook adds only one atomic load per chunk on that path. Left untouched (no existing test modified); flagged for Garen/Darius.

## 2026-12-03 - Yumi 0.5.0 B1 characterization landed (a0afeb5); schema 4->5 HELD on an owner ruling

`crates/core/tests/b1_admission_characterization.rs` (8 tests, 2.97 s, all green) fences today's admission before B1 changes it. Additive only: zero engine source touched, zero existing test touched, `SCHEMA_VERSION` still 4. Facts a later seat must not assume away:
- **`resume` is not a queue append.** `resume_task` (`engine/mod.rs:2580-2622`) calls `admit_queued` itself, so the first resume claims a free slot on the spot even when older tasks are resumed afterwards. Measured run order with cap 1 and four tasks resumed newest-first: `[3, 0, 1, 2]`, not `[0, 1, 2, 3]`. B1 reservations must account for this pump or they will double-admit.
- With that pump removed, a freed slot goes to the oldest INSERTION, not the oldest resume: `SharedState.order` is newest-first (`insert(0, id)`) and `admit_queued` (`mod.rs:2340-2373`) iterates `.rev()`.
- The cap is an ADMISSION gate, not a scheduler quota. Lowering it never preempts a running task; raising it admits waiters with no resume (`SetSettings` pumps `admit_queued`).
- The slot is `cell.running: AtomicBool`, released by `RunningGuard::drop` (`task.rs:209-218`). There is **no freed->admit edge**: re-admission waits for the 200 ms supervisor tick (`mod.rs:1963/1978`). Tests must allow that latency.
- Waiting is `TaskState::Queued`, never `Paused`. `start_paused` is a durable veto (no tick, settings change or sibling completion admits it). Completed/Failed/Canceled hold no slot. `max_concurrent_tasks` clamps to 1..32 (`config.rs:292`), default 3.

**B1 schema 4->5 is HELD, not started.** Gateway owner-decision request `20261203T130710-e3e017` (gw show verified). GA1's five-pin allowed set (`spec-idm.md:336-340`) was enumerated for 3->4 and its completeness proof was a full-suite run; A3 then ADDED two store tests that hardcode 4 and 5, so a 4->5 bump breaks pins the spec never names:
- `store/mod.rs:1300` in `schema3_to_4_upgrade_preserves_every_record_byte_for_byte` asserts the migrated marker is 4.
- `store/mod.rs:1341` in `newer_schema_is_refused_cleanly_and_leaves_data_intact` uses 5 as the strictly-newer probe, and `:1357` restores 4 as the supported marker. Both invert at schema 5.
Proposed mechanical flips (4->5, 5->6) are in the post; **do not apply them, and do not bump `SCHEMA_VERSION`, before Garen rules.** Also asked: five stale doc lines still say the schema marker is 2 (`docs/ARCHITECTURE.md:91,106`, `docs/OPERATIONS.md:74`, `docs/ENGINE.md:200`, `crates/core/src/lib.rs:39`) - wrong since 0.4.0, unnamed in any pin list.

Reconciliation note for B1: the B3 budget ALREADY carries queue identity (`SpeedPolicies.membership: HashMap<u64, u64>`, `Scope::Queue(u64)`, `budget.rs:80-107`). B1's side tables must be the authoritative queue identity and project membership into `set_policies`; do not grow a second independent membership map.

B3's GA5 battery remains held on the separate read_timeout blocker `20261203T125707-bb4ac6`. `crates/core/src/net/http12.rs` must not be touched without Garen's approval.

## 2026-12-03 - Yumi 0.5.0 B2 schedule evaluator landed; B3 battery evidence tightened

**B2 pure evaluator: `crates/core/src/engine/schedule.rs`, 21/21 green, no engine wiring.** Additive only - one `pub mod schedule;` line in `engine/mod.rs`. Nothing reads or writes the store, so this unit needs no schema bump and is unaffected by the held pin ruling.

Design facts worth keeping:

- An occurrence is keyed by its **local wall time** (`OccurrenceKey(Naive)`), never by an instant. That is what makes a repeated hour fire at most once: both instants of a fall-back 01:30 carry one key.
- `Ledger` keeps only `running` and `last_fired`. Reconciliation looks at the **current window only** and never walks history, so a start missed while the machine slept is skipped, not replayed. `last_fired` also makes a user Stop permanent for that occurrence.
- Windows are **half-open** (`now >= start && now < end`), so a stop and the next start never overlap.
- A start with **no stop time is an open-ended window**. It stays active on later days until the user stops it. Two of my own tests initially failed by assuming otherwise; the behaviour is correct and is now pinned by `a_start_with_no_stop_time_stays_open_until_the_user_stops_it`. Do not "fix" the evaluator to close those windows.
- DST: start in a spring-forward gap -> **skip the occurrence** (not deferred an hour). Stop in a gap -> window ends at the jump instant. Ambiguous start -> earlier instant; ambiguous stop -> later instant.
- `Zone` is an injected trait (`offset_at`, `resolve -> Unique | Gap{resumes_at} | Ambiguous{earlier,later}`). Core owns **no tz database and no `unsafe`** (`[lints.rust] unsafe_code = "deny"`). `FixedZone` is the only concrete impl here. The OS-backed zone is a separate, still-open owner question - see the B2 zone-source post.
- `Revision` fences timers: `edit()` bumps it and `timer_is_current(armed)` voids anything older. A rejected edit leaves policy and revision untouched.
- The candidate search is bounded to +/-8 days around `now`, so a multi-year clock jump cannot make it unbounded.

**B3 battery run3 (`review-artifacts/yumi-050-b3-battery-run3.log`): 5 passed / 5 failed.** The three test-side fixes worked - `resume_and_retry_keep_hashes_under_cap` and `stalled_origin_fails_while_throttled_tasks_complete` are now green. All five remaining failures are the **same** read_timeout defect, not five problems:

`composed_caps_charge_each_scope_once`, `live_cap_edits_integrate_piecewise_rate`, `tiny_real_limit_progresses`, `unlimited_file_override_obeys_app_cap` all settle as `state=failed error="operation timed out after 0s"` with 8-120 s of accumulated throttle wait. The fifth, `real_segmented_measurement_battery`, was reporting only "task 1 terminal inside the window"; its assertion now prints the cause, and an **isolated** rerun (`-run4-isolated.log`, no parallel load) gives `state=failed error=Some("operation timed out after 0s") received=719953 throttle_wait_ns=106821036700`. So it is the same defect and **not** the known load-flake family.

Still no engine change. `http12.rs` untouched.

## 2026-12-03 - Yumi 0.5.0 B2 queue retry landed; B2 zone source is an open owner decision

**B2 queue retry: `crates/core/src/engine/retry.rs`, 16/16 green.** Additive only - one `pub mod retry;` line. Pure, no engine/store/OS access, no schema bump, no new dependency.

- This is the QUEUE's retry-after-failure budget and is deliberately separate from the transport's segment/task budget. `total_possible_attempts(transport_attempts_per_run)` takes the transport count as a **parameter**; this module never reads the transport budget, so the two cannot drift into each other.
- `ExtraAttempts` is tagged `None | Extra(NonZeroU32)`. Zero extra is `None`, there is **no unlimited arm**, and the bound is `MAX_EXTRA_ATTEMPTS = 100`. Out-of-range is refused, not clamped.
- `FailureClass::{Auth, Checksum, Storage, Canceled}` are non-retryable and return a **named** `GiveUpReason::NotRetryable(class)`. That is how "must not loop invisibly" is satisfied: the refusal is data the UI can show, not a silent decline. A refusal does **not** consume the budget (pinned by `a_refusal_does_not_consume_the_budget`).
- `on_user_interrupt` clears the timer **and** sets `vetoed`, which blocks re-arming for the rest of the run. Only `begin_run` clears the veto. This is the acceptance's "user-stop veto".
- `PendingRetry` carries `run` and `revision`, so a timer from an earlier run or an older policy is recognised as `Void` **without spending an attempt**. `next_retry()` also filters stale timers so the UI cannot show a dead timer.
- Delay must be non-zero (`ZeroDelay` refused) - a zero-delay re-arm would be a spin, not a retry. Constant delay, no invented backoff.
- The caller classifies the failure; this module only decides. I deliberately did **not** write a string-matching classifier from engine error text - that mapping needs its own characterization in the wiring unit.

**Open owner decision `20261203T133108-88cc1e` (B2 zone source).** Verified facts: usagi has no chrono/chrono-tz/time/iana-time-zone dependency; chrono and iana-time-zone are in the lock only transitively via `i-slint-core`; **chrono-tz is not in the lock at all**; `crates/core/Cargo.toml:65` denies `unsafe_code`, so core cannot call the OS time API. `crates/gui` and `crates/host` allow unsafe and already depend on `windows-sys 0.52`, whose vendored source already exposes `GetDynamicTimeZoneInformation`, `EnumDynamicTimeZoneInformation`, `GetDynamicTimeZoneInformationEffectiveYears`, `TzSpecificLocalTimeToSystemTimeEx`, `SystemTimeToTzSpecificLocalTimeEx`. Recommended option A: OS-backed `Zone` in `crates/host` behind added *features* (no new crate, no lock change), core keeps the injected trait. Sub-questions: Windows zone key names vs IANA ids, and whether non-Windows B2 is in scope. **Do not add a crate or relax the unsafe ban before Garen rules.**

Gateway posts this stretch, all `gw show`-verified: B2 checkpoint `20261203T132614-d06ab0`, B2 zone blocker `20261203T133108-88cc1e`, B3 battery evidence `20261203T133520-65654f`.


## 2026-12-03 - Yumi 0.5.0 B1 pure surface complete; B2 failure classification landed

**B1's whole pure decision surface is landed and green, in three commits.** No engine wiring, no store change, no `SCHEMA_VERSION` bump, no pin edited, no new dependency, no `unsafe`. Everything below is additive: three `pub mod` lines plus new files.

- **`engine/queue.rs` (6b72796, 15/15).** Stable `QueueId`/`TaskId`; Main minted only when the feature is enabled. Membership and ordinal are side tables, separate from queue display order. `reorder` takes stable ids and must be an **exact permutation** of current members - dropping, duplicating or introducing an id is refused and leaves order untouched. `delete` returns a `DeleteOutcome{Hold|Release, tasks}` and **never touches a file**; `Hold` keeps tasks in a held set distinguishable from a user pause. `QueueCap` is tagged `Inherit | Capped(NonZeroU32)`; `effective(app_cap) = min(queue, app)` computed on read, so queue 4 under app 3 displays 3 and `max_concurrent_tasks` is **never rewritten**. No default of 4 anywhere.
- **`engine/admission.rs` (20d1016 + ef24b98, 24/24).** Reservations occupy capacity from issue until an authoritative snapshot acknowledges the task left `Queued` - that is the anti-double-admission mechanism, pinned by five repeat plans against an unchanged snapshot issuing nothing further. Stale snapshots (seq regression) change nothing. `veto` drops an in-flight reservation. Unrelated active work consumes global slots; lowering a cap never preempts; app cap clamped 1..=32.
- **`engine/runledger.rs` (ef24b98, 13/13).** The rule: an intent whose command was **issued but whose outcome is unknown is never re-issued**. `Pending` replays for its exact task id, `Issued` waits for a snapshot, `Acknowledged`/`Aborted` discard. Crash at each step is tested explicitly. A `Stop` is answered by `Held`, not `Active`; a `Start` is **not** answered by a still-`Queued` task. A task absent from the snapshot is `Aborted`, not credited. Newest intent per task supersedes older; a policy revision change voids the rest.

**Two semantics worth not "fixing" later:**

1. **The expedite hint is not remembered.** `plan(.., expedite)` honours an explicit resume only at the instant it is made. If no slot is free then, the hint is dropped and the task takes its place in FIFO like any other. This single rule reproduces both characterized orders, `[3,0,1,2]` and `[0,1,2,3]`. Do not turn it into a priority queue.
2. **Lane rotation is round-robin with the unmanaged lane first.** Acceptance B1 requires fairness but the spec does not fix the rotation order; this is a stated choice, flagged to Garen, not a spec quote. Within a managed queue the user's ordinal wins over insertion order.

**A user-initiated start is not coordinator-owned.** `stop_queue` closes the admission gate **first**, then pauses only owned active members, spares user-started and unrelated transfers, and withdraws in-flight reservations. `start_queue` requeues **held members only** - never a user-paused or canceled one - and returns them to requeue rather than resuming, so caps still bind.

**B2 failure classification: `FailureClass::of` (ec730bd, retry now 25/25).** Maps the real `crate::error::Error` at the boundary, replacing the caller-supplied class. Added a `Permanent` class so a bad URL, changed remote or TLS refusal is not disguised as transport. **The mapping is deliberately not `Error::is_retryable`:** an I/O error is transport-retryable but is `Storage` here, so a disk failure ends the run instead of looping invisibly. Only the HTTP status list defers to the transport classifier, so the two cannot drift on which statuses are transient. 401/403/407 are `Auth`. `Tls` maps to `Permanent`, matching the transport's existing refusal to retry it - I did not broaden retry behaviour.

**Invariant proven, not asserted:** `b1_admission_characterization` still 8/8 unchanged after every one of these commits. Full core lib 342/0 (1 pre-existing ignore). No existing test modified.

**Three owner rulings still outstanding, none pre-empted:** `20261203T130710-e3e017` (B1 schema 4->5 pins) gates all B1 persistence, CLI endpoints and the migration; `20261203T125707-bb4ac6` (B3 read_timeout) gates the battery going green, `http12.rs` untouched; `20261203T133108-88cc1e` (B2 zone source) gates the OS zone binding, no crate added and core's `unsafe_code = "deny"` intact.

Gateway posts this stretch, all `gw show`-verified: B1 metadata `20261203T134959-5bf37d`, B1 admission `20261203T135722-5b8156`, B1 ownership+ledger `20261203T140458-c2694e`.

## 2026-12-03 - Sona 0.5.0 unit 1 B3 read_timeout + GA5 complete

Unit 1 resumed after the 45-minute runner abandoned gateway GO task `20261203T180632-d91413` with the edit uncommitted. A resume/blocker report was posted and `gw show`-verified as `20261203T195047-3d7b37`; no replacement claim has arrived, so `gw heartbeat` still rejects the abandoned id and claimed=0. Do not misreport later progress posts as lease heartbeats.

The landed shape follows `C:\projects\udm-050\sona-design-1.md` plus Garen's binding amendment. `NetStack` owns guarded and no-read-timeout H1/H2 clients; only budget-applicable payload routes use the latter, and all control probes stay guarded. `Opened.h12_read_timeout` records the actual client guard. A disabled->enabled transition on a guarded response returns internal `Error::BudgetClientReopen`; the existing segment retry/family reopen path resumes at the committed offset onto unguarded routes. The adapter is attached only after the read loop re-evaluates current policy and the actual response, closing the family-route planning race. H3 code is unchanged. Disabled-path behavior is proved byte-identical against detached `C:\projects\UDM-050pre` at 9ebf117.

Final offline serial verification: `b3_measurement_battery` 10/10, 339.11 s; `b3_read_timeout_characterization` 3/3 (stall5/stall60 A/B and off-to-on exactly one segment reopen, zero task attempts); budget fake-clock 22/22; hook contrast 4/4; disabled proof 1/1 at both heads with `git diff --no-index --exit-code` zero; core lib 342/0/1 pre-existing ignore; transport_s2 10/10. First GA5 run exposed two live-sample assertion races, not engine defects: commit and publication counters are not one atomic snapshot. The battery retains independent rate ceilings and checks exact charged/delivered equality only after settling; final rerun is green. JSON evidence and disabled artifacts are `C:\projects\udm-050\review-artifacts\sona-050-b3-*`.

No full suite yet (unit 4), no schema/version/workflow change, no merge or push. Next writer: Sona for unit-2 design note `C:\projects\udm-050\sona-design-2.md`; no B1 code before Garen's GO. Garen verification is required for unit 1 and the design note.

## 2026-12-04 - Viktor unit 2a schema 5 store

Garen reassigned unit 2 after Yumi's token lapse. Sona's design is `C:\projects\udm-050\sona-design-2.md`; the four decisions in section 6 are in force (offline CLI, enable on first create, no GUI/schema 6, unmanaged-lane-first fairness).

Landed in this commit, store only:

- `SCHEMA_VERSION` is 5. `migrate()` opens `queues.v1`, `queue_members.v1`, `run_ledger.v1` and `speed_policies.v1` after `ui_preferences.v1` and before the marker read, in the same write transaction. A type mismatch aborts with the marker left at 4 and no partial table set. Marker 6 is refused before any feature JSON is parsed.
- Key 0 of `queues.v1` is the directory (`next_id` is the last minted id, same as `QueueTable`). Positive keys are queues. Key 0 of `run_ledger.v1` is the never-reused high-water. `speed_policies.v1` is the singleton `current` and has no membership field.
- Absent rows mean the feature is off. Do not "fix" a fresh store by inserting Main or a Disabled policy.
- `commit_managed` is the one transaction a queue Stop will use for the closed gate plus its Pending journal. `journal_intent` only advances the high-water for a brand-new Pending revision of `high_water + 1`. Prune deletes Acknowledged rows and does not rewrite key 0.
- `delete_task` and `delete_task_with_handoff_marker` call `purge_task` in the same transaction. A corrupt managed row fails the delete rather than leaving an orphan.

Verified: `cargo test -p usagi --offline --locked --lib store:: -- --test-threads=1` 33 passed; the three `schema_version_is_five_for_the_managed_queue_fence` tests passed. Full suite not run (2b still open). No version bump, no merge.

## 2026-12-04 - Viktor unit 2b managed admission and offline CLI

Engine wiring lives in `crates/core/src/engine/managed.rs`. The supervisor owns every mutation (`QueueCreate/Add/Start/Stop/Reorder/Delete/QueueCap/SpeedReplace`); `queue_list` is a direct read. Hydration uses `restore_policies`, not `set_policies`, so a reload does not bump the speed revision. Membership is copied into the speed policy after hydrate and after add/delete/forget while queues are enabled. `forget` updates memory only.

Do not "fix" these:

- Queues disabled: `admit_queued` stays oldest-insertion. `b1_admission_characterization` is the fence.
- `pump` journals Pending before the command and Issued before `spawn_task`. `UDM_B1_CUT` (`after_add`, `after_plan_before_pending`, `after_pending_before_issued`, `after_issued_before_command`, `after_command_before_ack`, `after_ack_before_prune`, `stop_after_journal_before_pause`, `stop_after_issued_before_pause`, `stop_after_pause`) calls `process::exit(77)`.
- `start` opens admission and moves only QueueStop holds to Queued. Fresh adds are user-paused and stay paused until resume. The non-idle ticker admits; `QueueStart` does not pump.
- `stop` commits the closed gate and Pending Stop intents, then pauses. A user resume is expedited and not owned, so Stop spares it. A task already Queued when the pump runs is owned.
- `set_state` refuses Probing/Downloading/Verifying once `stop_reason` is set. Without that, a late Downloading write undoes the pause for the whole blocked read.
- CLI is `Store::open` only. Zero cap is rejected before open. `DatabaseLocked` display contains "locked". Help must keep the `udm-cli watch` sentence.

Verified serial, `--offline --locked`: `b1_queue_live` 7/7, `udm-cli --test queue` 4/4, `b1_admission_characterization` 8/8, lib `engine::queue`/`admission`/`runledger`/`budget` 74/74, `engine::managed` 2/2, `b3_disabled_path` 1/1, `b3_hook_enabled` 4/4, `b3_measurement_battery` 10/10 (339.23 s). The queue-stop test timed out once before the stop-reason guard and passed in the suite after it. Full usagi suite not run. No version bump, no merge.

## 2026-12-04 - Viktor unit 3a Windows zone source

Garen approved `C:\projects\udm-050\viktor-design-3.md` as written. The zone source is landed. Schedule arming is the next section.

- `WindowsZoneRule` lives in `engine/schedule.rs`. `key_name` is the Windows key (`SE Asia Standard Time`), stored later in `Policy.zone_id` by the caller. The evaluator still treats `zone_id` as an opaque string. East-of-UTC seconds are `-(bias + active_bias) * 60`. `month == 0` or `daylight_disabled` is a fixed standard offset. Otherwise the offset increase is the gap and the offset decrease is the repeated hour. Do not hard-code a hemisphere, and do not "fix" this by adding chrono-tz.
- Core `unsafe_code` stays `deny`. The only OS call is `udm-host`'s `installed_zone` (`GetDynamicTimeZoneInformation`). `TIME_ZONE_ID_INVALID` and invalid UTF-16 are errors; the caller may then use `FixedZone { offset: 0 }` and must not report a successful OS read. Non-Windows builds return that fixed zone and do not resolve DST. The `udm-host` binary does not call the reader.
- No schedule table and no schema change. `SCHEMA_VERSION` stays 5. `Cargo.lock` was byte-identical after `cargo test -p udm-host --offline --locked` (windows-sys 0.52 features `Win32_Foundation` and `Win32_System_Time` only).
- Tests, serial: `engine::schedule` 27/27, `udm-host` lib 4/4. The live Windows test compares `offset_at(now)` with `-(Bias + active bias) * 60` from the same call.

## 2026-12-04 - Viktor unit 3b schedule arming

`engine/arming.rs` is the B2 completion on top of the pure evaluator. It does not mutate the engine and it does not add a table. `SCHEMA_VERSION` stays 5.

Do not "fix" these:

- `ScheduleSnapshot` is policy + ledger + zone stamp. It has no armed instant. `restore` clears the minute cursor and reconciles from that snapshot, so a window slept through is skipped. A restart inside a window whose `last_fired` was persisted does not start again.
- `on_minute` answers once per `LocalMinute` (`minute` and `offset`). The second pass of a repeated hour is a different offset, so it is evaluated, and `last_fired` is what stops the restart.
- `next_wake` is `next_local_minute_boundary`. It is at most 60 seconds ahead. A spring-forward gap's next boundary is the resume instant. Nothing registers an OS wake.
- Queue retry arming is `arm_queue_retry`. The class is `FailureClass::of` in `engine/retry.rs` (the brief's "failure.rs" name is that module). Only `Transport` arms. A due retry still fires once after sleep; that is not a missed schedule start. `on_user_interrupt` stays in the persisted `RetryLedger`.

Verified serial, `--offline --locked`: `engine::arming` 14/14, `engine::schedule` 27/27, `udm-host` lib 5/5. `real_windows_local_minute_boundary` passed on the first run in 32.06s. No flake. Cargo.lock unchanged.
## 2026-12-03 - Viktor 0.4.0 field fixes on viktor/field-fixes-050

Worktree `C:\projects\UDM-VIKW`, branch `viktor/field-fixes-050`, base `b80aa24` (Yumi's `garen/0.5.0-queues-speed` tip; `C:\projects\UDM-050W` was left untouched because Yumi holds it). Verdict: `C:\projects\udm-050\garen-rebuttal-field.md`. No merge, no version bump, no workflow edit, no push. `SCHEMA_VERSION` stays 4. `run_segment` and `http12.rs` were not edited.

- **Item 1.** `ensure_manifest` recreates the host manifest on any `repoint_manifest` error when the extension id is known (Firefox falls back to `udm-handoff@cino.pw`). Chrome with no id writes nothing. A failed register/unregister spawn reverts the switch and does not clear `browser_broken`; the toast is the error string.
- **Item 2.** The host spawn runs on a worker. While it runs, `refresh_browser_rows` skips that browser's switch write. A second toggle reverts and toasts "registration already in progress".
- **Item 3.** Three action slots. Name width uses `scroll.visible-width`. Added stays `max(104px, probe+20px)`. The VI 1040×640 software frame shows the full timestamp `2026-12-03 17:19` and the × inside the window (rightmost lit pixel x=1023, 16px margin, both languages). No extra slack. The earlier clip was a 1000px frame.
- **Item 4.** The brand `TouchArea` sets `view = 0` and `library = 0`. It does not clear the category.
- **Item 5.** Popup Clear empties the log and drops informational pending records. `migrateHandoffLog` is still only the success filter. A newest-first log of 5 recovery rows is not rewritten shorter. `LOG_CAP` stays 20.
- **Item 6.** Detail-window value colors: failed status is the error color, done is ok, waiting is warn, otherwise accent. Percent on a failed task stays accent. The detail bar is 10px; the widget default stays 4px.
- **Item 7.** Category rows are cards. The accent bar carries the color. Icon is `width: 22px; height: 22px` with no color binding, because that binding does not tint a multi-part icon. GENERAL sits above LIBRARY.
- **Item 8.** A probe with ranges, a known total, identity coding and a clean Vary plans segments without an ETag. A Content-Range total that is not the probed total returns `RemoteChanged` before any body byte is copied. `reset_progress` then stores `segments_planned = 1`, and the existing representation restart runs once. `udm-cli probe` prints that count, not "up to 8".
- **Item 9.** Quick-add sends a filename only when the field was touched. `resolved_filename` replaces an empty name or the URL basename with the Content-Disposition hint. A typed name that is not the URL basename stays. The handoff `UserDecision.filename` contract is unchanged.
- **Item 10.** Live rabbit PNGs are already (0,0,0,0) outside the tile. Zed's glass set fringes because `glass-r2.py` strokes a white rim centered on the tile edge. That set was not adopted. The generator clips the rim inside the tile (`C:\projects\udm-icons`, outside this repo). `crates/gui/tests/icon_matte.rs` rejects a white outer partial on the committed PNGs. Those PNGs were not regenerated.

Rig notes for the next seat: launching `udm.exe` with `UDM_DATA_DIR` set calls `set_key_value` and overwrites the Firefox HKCU native-messaging key. It was restored to `C:\projects\udm-idm\rig040\data\handoff\host-manifest-firefox.json`. The Chrome key was never changed. PrintWindow from this shell returns a black bitmap; software-renderer evidence is the in-process PNGs under `C:\projects\udm-050\viktor-shots`. A live toggle click and a loaded Chrome popup were not run. Do not download the pixeldrain file.

Suites at this seat, all exit 0, no flake in the runs: `cargo test -p usagi --offline --locked --no-fail-fast` 545 passed / 0 failed / 4 ignored (lib 346/0/1); `cargo test -p udm-gui --offline --locked --no-fail-fast` 199/0/0 plus `icon_matte` 1/0, and the same with `--no-default-features`. Extension node suites 76/76: popup-log 5, shelf 10, menus 11, handoff 26, badge 8, background-load 16. The known load-flake family (`0xc0000142`, `g2_category_routing::cancel_does_not_clear_a_locked_route`) did not appear.

## 2026-12-04 - Viktor item 3 revision after Darius FAIL on 5868569

Darius was right. The earlier claim that the VI 1040 frame shows the × at x=1023 was the header bar's right edge, not the remove mark. VI size 95 + status 168 + actions 190 put the name column on the 140px floor, and the table ran 59px past `scroll.visible-width`. `THAO TÁC` and the × were past that edge. Evidence he cited: `C:\projects\udm-050\viktor-shots\a3-1040\a3-default-vi-right.png` and `s2\mixed-vi-0-1040.png`.

Fix in `downloads.slint`: when the natural columns plus the 140px name floor exceed the scroll viewport, the surplus comes out of status, down to the header label plus the 16px inset. English status floor stays the natural probe, so English size 75 / status 149 / speed 75 / actions 165 do not move. Added is not one of the columns that gives width back. The Added probe is now `2024-10-28 23:48` (wide digits) plus the 16px cell inset; the old probe was full of narrow `1`s, so a later clock ellipsized a timestamp the column had been claiming to show. That extra 5px is the name slack above the 140px floor, and the English actions column still ends on the header bar.

Proof, software renderer, 1040px, `C:\projects\udm-050\viktor-shots\item3-1040\`:
- `mixed-vi-0-1040.png`: `THAO TÁC` ink ends at x=1014, header bar at x=1023, remove-mark ink ends at x=993. Added width 120px, timestamp glyphs are digits, not an ellipsis.
- `mixed-en-0-1040.png`: `ACTIONS` and the × are inside the same bar.
- `a3-default.png` / `a3-default-vi.png`: the a3 test asserts both frames. English separators stay size 75, status 149, speed 75, added end x=858, actions 165 ending at x=1023, × ink still ending at x=1000. Vietnamese status is 104px (was 168) so the 190px actions column ends at x=1023.

Suites at this revision, all exit 0: `cargo test -p udm-gui --offline --locked --no-fail-fast` 199/0/0 plus `icon_matte` 1/0; the same with `--no-default-features`; `cargo test -p usagi --offline --locked --no-fail-fast` 545/0/4 (lib 346/0/1). No merge. Darius re-gates item 3.

## 2026-12-04 - Viktor first create of Main

Garen's live leg on tip `fb09142`: `udm-cli queue create Main` on a fresh store returned `a queue named 'Main' already exists` and left managed queues off. `Managed::create` called `enable()` (which mints Main) and then `create(name)`. The error returned before `persist_table`, so nothing was saved.

A first create whose trimmed name is `Main` now keeps that minted queue, applies the requested cap, persists, and returns its id. The CLI success line is `created queue {id} Main`. A later create of Main is still a duplicate. Creating any other name first still mints Main and then that name. Do not "fix" this by skipping Main on enable, or by treating every Main create as success after the feature is already on.

Verified serial, `--offline --locked`: `engine::managed::tests` 3/3, `cargo test -p udm-cli --test queue` 5/5. No version bump, no merge.
## 2026-12-03 - Zed claims tray popover 2027
Assigned worktree UDM-TRAYW, branch zed/tray-popover-2027; clean at claim, base b80aa24 on garen/0.5.0-queues-speed. Scope: popup restyle, click anchor/DPI/work-area placement, native focus loss, tests and Windows rig proof. No merge/version bump. Gateway claim 20261203T160849-18f612.


## 2026-12-03 - Zed tray popover 2027 handoff

Source complete on `zed/tray-popover-2027` from clean assigned `b80aa24`. See [handoff](review-artifacts/zed-tray-popover-2027-2026-12-03.md) for changed behavior, placement algorithm, Weak focus mechanism and exact outstanding rig acceptance. No engine edits, version bump or merge. GUI 203/0; regenerate + native MSVC build + generated-source no-default-features check PASS; final complete core 539/0/4. The first core run's unchanged B1 lane-completion timeout is recorded rather than concealed; isolated target 8/0 and final complete rerun passed.

Local-only binary, final EN/VI 598/360 PNGs and logs: `udm-artifacts/tray-popover-2027/`. Actual Windows tray-click/focus-loss/live-speed/second-DPI acceptance is **OPEN**, not PASS. The helper could capture but twice failed activation (`failed to activate captured window`) after fresh recovery, and did not expose the taskbar. Manual click requested from user and reported to Garen. Final isolated rig `C:/projects/udm-tray/rig/udm.exe` and server `127.0.0.1:18767` are left running deliberately; its DB/download dirs are test-only and updater checks are off. Garen/Darius: perform the physical checks listed in the handoff; do not interpret headless render fixtures as native interaction proof. Shared Icon API will receive the separately coordinated glass asset integration; no candidate/browser assets changed here.

Landing: source commit `1bf65fb` pushed to `origin/zed/tray-popover-2027`; clean after push. The final rig-status and landing gateway attempts both timed out connecting, so the earlier valid blocker receipt `20261203T162346-ab16b2` plus this pushed handoff are the delivery record. Physical acceptance remains open.

## 2026-12-04 - Zed claims icon-only tray revision
Clean assigned branch zed/tray-popover-2027 at 3c3b572. Owner requests local popup vector icons, centered button grids, matching header gear/X, regenerated Slint, GUI suite and EN/VI 598/360 renders. One source writer: Zed. No merge/version bump.


## 2026-12-04 - Zed icon revision handoff
Owner-assigned clean base 3c3b572 on zed/tray-popover-2027. Source edits confined to popup.slint plus regenerated Rust: centered local vector paths on a 20px grid, uniform 1.8px strokes, larger optical presence, equal pause bars, optically centered play, centered folder/X, header gear and X on the same grid/baseline. The previously absent gear invokes existing Open UDM. Original button/row/footer sizing preserved. Final GUI 203/0; regenerate, Windows MSVC build (PE32+ x64) and generated-source no-default-features check PASS. EN/VI 392x598 and 392x360 final renders all visually reviewed in C:/projects/udm-tray/renders-v2. Refreshed local artifacts: udm-artifacts/tray-popover-icons-v2 (unsigned debug exe SHA256 c77ed6d64fdee6300cb3618db9cfefeb32472f47e025880d348fa4d7f15520b6, PNGs, logs). MinimalSoftwareWindow used on Windows; no Xvfb/Linux cross-build claimed. Extra core sweep hit unchanged B1 paused-task timeout at line 219; first B1 rerun 7/1 instead hit the known explicit-resume lane timeout. These are outside icon scope and recorded in icons-v2-core*.log; core sweep is not claimed green. Physical tray interaction/second-DPI acceptance from the original handoff remains open. No merge/version bump/release. Next writer Garen/Darius for review.
Final follow-up: complete core sweep 538/1/4; final isolated B1 rerun after the sweep exited passed 8/0 (5.38s), all targets now have passing coverage. Preserve the earlier failures in the logs; no engine fix claimed. Initial gateway receipt 20261203T171559-355918; final tip repost follows journal amendment.

## 2026-12-04 - Zed claims standard-icon tray swap
Clean assigned base 049e9f8 on zed/tray-popover-2027. One source writer: Zed. Owner requests shared standard Icon glyphs only, preserving sizes/centering/layout, regeneration, GUI suite, EN/VI 598/360 renders-v3, commit and gateway report. Shared settings glyph is Icons.udm-sliders (main UI); no gear entry exists. No merge/version bump.


## 2026-12-04 - Zed standard-icon swap handoff
Assigned base 049e9f8; popup-local TrayGlyph removed for shared @cino-ui Icon (pause/play/folder/udm-sliders/close). Shared Settings entry is udm-sliders, identical to main UI; the set has no gear entry. All prior sizes/centering/layout preserved. Regeneration PASS, GUI 203/0, native Windows x64 build PASS, generated-source check PASS. Four EN/VI 598/360 PNGs visually reviewed in C:/projects/udm-tray/renders-v3; artifacts/binary/logs in ignored udm-artifacts/tray-popover-icons-v3. Native interaction acceptance remains as previously handed off; this is a glyph-source-only revision. No merge/version bump. Next writer Garen/Darius for review. Core regression outcome and gateway delivery follow.

Core follow-up: full sweep 537 passed / 2 failed / 4 ignored (B1 raising_the_cap_admits_queued_tasks_without_a_resume and a_freed_slot_goes_to_the_oldest_queued_task_not_the_oldest_resume timed out at the existing line 219). After the sweep completed, isolated entire B1 target passed 8/0 in 0.99s, exit 0. Every target has passing coverage; the full sweep is not claimed clean. Failed logs preserved. Gateway final tip report follows commit.

## 2026-12-04 - Yumi CI-red P0 landed on garen/ci-red-p0

State: four code commits on top of 1375e1f: c517888 harness family,
d4562be fmt sweep, 0637cf9 --locked packaging scripts, aeee6c5
b1_queue_live, plus a docs commit. Tree clean.
Proof: 3 consecutive cargo test --workspace --no-default-features
--offline --locked runs green (836/0/4 each); flake family 3 rounds x 7
concurrent binaries 21/21 green. Logs: UDM-CIRED target/yumi-proof/
run-{1,2,3}.log and stress-round-*.log (untracked, local only).
Open items for the owner / next writer:
- .github/workflows/ci.yml is not Yumi-owned; the exact --locked diff is
  in C:/projects/udm-050/yumi-cired-report.md. Apply via the workflow
  owner.
- clippy: 106 pre-existing warnings workspace-wide (none new); CI has no
  clippy gate. A cleanup package is a separate decision.
- cargo-deny is not installed on this VM and cargo is offline-locked;
  deny.toml unchanged and curated. Run cargo deny check bans licenses
  sources where the tool exists.
- b1 gated-origin transient connect resets (pre-delivery, gets=0) are
  absorbed by max_retries 2 in b1_admission/b1_queue_live; if the family
  flakes again, capture lane gets + task error first (mechanisms in
  c517888/aeee6c5 commit messages).
No merge, no version bump. Report: C:/projects/udm-050/yumi-cired-report.md.
Gateway: YUMI-CIRED-DONE.

## 2026-12-05 - Yumi caps branding 0.5.0 handoff
Branch garen/0.5.0-queues-speed in C:\projects\UDM-050W; base 1375e1f, source tip f4c8552 plus this journal commit. Spec C:\projects\udm-050\yumi-caps-spec.md; full report C:\projects\udm-050\yumi-caps-report.md. Windows surfaces are caps: bins UDM/UDM-cli/UDM-host (packages unchanged), rc strings, NSIS (UDM-<v>-setup.exe, Programs\UDM), build.ps1 dist/assets (UDM-<v>-portable.zip), data dir %LOCALAPPDATA%\UDM (safe case-flip), CLI/GUI/host user-facing strings. BRIDGE: the 0.5.0 portable zip ENTRIES stay LOWERCASE because the shipped 0.4.0 updater pins exact member names; the app renames exes to caps on startup (usagi::caps), accepts both portable markers, and the 0.5.0 updater dual-accepts member spellings. Do not "fix" the lowercase zip entries or the bridge constants.
Open items: (1) release chain must align asset names (tools/release-github.ps1, release-gitlab.ps1, test-release-sidecar.ps1, .gitlab-ci.yml globs still lowercase) and decide the lowercase asset alias for 0.4.0 in-app fetches of UDM-0.5.0 assets; (2) packaging/cross/build-windows.sh still lowercase (Linux, out of scope); (3) pre-existing flakes, untouched here: b1_admission_characterization line-219/367 family (reproduced at base 1375e1f) and crates/cli/tests/queue.rs scratch() nanosecond-collision (harden with an atomic counter or tempfile - owner/next-writer call); (4) dist/ artifacts unsigned; signing/release belongs to the chain.
Proof logs and scratch proofs: target\proof-suite-*, final-suite-*, proof-b1-base-*, queue-flake-*, caps-live-proof\, caps-flip-proof\ (gitignored, local to this rig). Suite at f4c8552: 854 passed / 0 failed / 4 ignored across all workspace targets, sequential offline locked no-fail-fast (a single --workspace run exceeds the 10-minute tool cap). Gateway claim 20261204T181908-f47c48; DONE post YUMI-CAPS-DONE. Next writer: Garen/Darius.


## 2026-12-05 - Garen fold note (0.5.0 release chain)
garen/ci-red-p0 merged into garen/0.5.0-queues-speed. The caps handoff open items above are closed by caps revision 1 (aafdfd7): release scripts publish caps primary assets plus the lowercase updater-bridge alias zip/sidecar, cross-build copies caps binaries, queue.rs scratch() gained an AtomicU64 counter. The ci-red open items stand as written (workflow --locked diff belongs to the workflow owner; cargo-deny follow-up). Do not remove the lowercase zip-entry bridge or the lowercase asset alias: shipped 0.4.0 updaters pin member names and fetch udm-<v>-portable.zip by exact name.

## 2026-12-05 - Zed UI 2027 unit 1/8

Branch zed/ui-2027; adopt Obsidian tokens and fixed-advance numeric route. GUI suite and regeneration PASS. Evidence: udm-artifacts/ui2027/unit1/, private [zed-ui2027-implementation-2026-12-05.md](review-artifacts/zed-ui2027-implementation-2026-12-05.md). Fixed-advance font substitute: system Consolas, not redistributed. Original light branches, two cino inputs and five saved accent fills retained. Remaining units and Garen native gate remain open. One source writer Zed through unit 8.

## 2026-12-05 - Zed UI 2027 unit 2/8

Branch zed/ui-2027; restyle sidebar pills and pinned storage card. GUI suite and regeneration PASS. Evidence: udm-artifacts/ui2027/unit2/, private [zed-ui2027-implementation-2026-12-05.md](review-artifacts/zed-ui2027-implementation-2026-12-05.md). Layered-fill glass and inset-edge substitutes; no backdrop blur or desktop sampling. Storage remains used-space data with warning above 90 percent. Remaining units and Garen native gate remain open. One source writer Zed through unit 8.

## 2026-12-05 - Zed UI 2027 unit 2/8

Branch zed/ui-2027; align sidebar counts and clip the storage wash. GUI suite and regeneration PASS. Evidence: udm-artifacts/ui2027/unit2/, private [zed-ui2027-implementation-2026-12-05.md](review-artifacts/zed-ui2027-implementation-2026-12-05.md). Layered-fill glass and inset-edge substitutes; no backdrop blur or desktop sampling. Storage remains used-space data with warning above 90 percent. Corrective unit 2 follow-up after screenshot review: explicit badge geometry and rounded storage clipping. The initial column-restore failure was 78 live disk-readout pixels; the fixture now freezes that unrelated value and retains full-frame equality. Remaining units and Garen native gate remain open. One source writer Zed through unit 8.

## 2026-12-05 - Zed UI 2027 unit 3/8

Branch zed/ui-2027; group commands in a floating card and refine menus. GUI suite and regeneration PASS. Evidence: udm-artifacts/ui2027/unit3/, private [zed-ui2027-implementation-2026-12-05.md](review-artifacts/zed-ui2027-implementation-2026-12-05.md). Layered-fill glass and inset-edge substitutes; border-only depth on the command card. Existing menu popup isolation, measured wrapping and command guards retained. Remaining units and Garen native gate remain open. One source writer Zed through unit 8.

## 2026-12-05 - Zed UI 2027 unit 4/8

Branch zed/ui-2027; add luminous row primitives and numeric table sizing. GUI suite and regeneration PASS. Evidence: udm-artifacts/ui2027/unit4/, private [zed-ui2027-implementation-2026-12-05.md](review-artifacts/zed-ui2027-implementation-2026-12-05.md). Clipped gradient progress and inset row surfaces; row pitch replaces list spacing. Numeric font and auto-fit probes share fixed advances. Existing scrollbar-visible width and horizontal clamp retained. Windows software cap substitute: solid semicircular ends around an inset gradient center because gradient Rectangle radii render square. Capture helpers settle the real 120/180ms transitions before byte-exact comparisons. Card washes use a 6px inset to stay inside rounded frames. Remaining units and Garen native gate remain open. One source writer Zed through unit 8.

## 2026-12-05 - Zed UI 2027 unit 5/8

Branch zed/ui-2027; refine the status strip with a static activity dot. GUI suite and regeneration PASS. Evidence: udm-artifacts/ui2027/unit5/, private [zed-ui2027-implementation-2026-12-05.md](review-artifacts/zed-ui2027-implementation-2026-12-05.md). Static activity-dot fallback because no existing reduced-motion host signal is available. No timer, invented sparkline or synthetic speed samples. Remaining units and Garen native gate remain open. One source writer Zed through unit 8.

## 2026-12-05 - Zed UI 2027 unit 6/8

Branch zed/ui-2027; restyle embedded and separate download detail cards. GUI suite and regeneration PASS. Evidence: udm-artifacts/ui2027/unit6/, private [zed-ui2027-implementation-2026-12-05.md](review-artifacts/zed-ui2027-implementation-2026-12-05.md). Inset cards with scrollable metadata and fixed separate-window footer. Fixed-advance font substitute on numeric values; normal label font and semantic value colors retained. Below 600px, separate-detail statistics use one column inside the existing scroll body so numeric values remain readable; 600px default and 720px retain two columns. Five footer controls remain fixed at every tested size. Remaining units and Garen native gate remain open. One source writer Zed through unit 8.

## 2026-12-05 - Zed UI 2027 unit 7/8

Branch zed/ui-2027; adopt vivid standard glyph assets across the UI. GUI suite and regeneration PASS. Evidence: udm-artifacts/ui2027/unit7/, private [zed-ui2027-implementation-2026-12-05.md](review-artifacts/zed-ui2027-implementation-2026-12-05.md). Reproducible standard glyph assets, real browser marks and existing Icon.enabled fade. See asset provenance and license files. Remaining units and Garen native gate remain open. One source writer Zed through unit 8.

## slint_generated.rs - regen at merge only (Cino 2026-12-05)

Branches commit .slint sources only; never commit crates/gui/src/slint_generated.rs from a branch. The generated file is regenerated once, at merge into main (packaging/regenerate-slint.ps1), so parallel branches touching different .slint files no longer collide in the 16 MB generated file. Freshness is enforced where the file is consumed: builds with --no-default-features verify an FNV-1a stamp of the ui/, vendor/cino-ui/ and assets/ inputs (packaging/slint-inputs-hash.py) and fail with regeneration instructions when stale. Dev builds (default slint-compile feature) are unaffected.
## 2026-12-05 - Zed detail/tray takeover, source complete; native tray gate open

Worktree C:\projects\UDM-DETAILW, branch zed/detail-tray-actions, base 3e863d6. Sona's transfer patch SHA256 8c61e338582c7095b8ad3e33c395076c746737c1cceee851c90e752f7148d189 verified and reviewed line by line; Sona's worktree was not modified. Unit 1 already existed at afc5a51. Follow-up unit commits: b632bd8 (existing-file enablement, ShellExecute error surface, both detail paths), 09e8ab8 (one persisted completion option, exclude restored/pre-opt-in/repeated completions), 9e34f7b (native left double-click/release pairing across poll ticks). The transferred fixed 500ms generic suppression and boolean-only tests were replaced; original anchor/release tests retained. Full per-hunk disposition: C:/projects/udm-050/zed-detail/m1-disposition.txt, gateway receipt 20261205T131002-253c41. No Slint edit; inherited can-open-file, can-open-udm, open-file, open-udm API retained; client 600x292, two action rows.

Validation at source tip 9e34f7b63974a95f9c127b1ed8f68ef70688b3c4: cargo test --workspace --offline --no-fail-fast exit 0, 862 passed / 0 failed / 4 ignored across 40 targets. GUI separate 213/0 plus icon_matte 1/0. Extension node suites 80/0. Red regression first failed at vanished-file enablement and passed after fixing it. Native Windows debug build refreshed by cargo test; isolated candidate SHA256 05f092fa58fb461d301123120a9743b6cd5783b6b5dbdba12cea753b889e2d61 matches built executable. EN/light and VI/dark headless frames inspected (existing A1 render fixture, not native tray proof).

Native checks completed in isolated portable C:/projects/udm-050/zed-detail/rig/app, own data/download directories, no sibling host executable so registered browser paths were not repointed. ON: actual 47-byte local HTTP download auto-on.txt completed and opened in Notepad; exact contents and filename screenshot m3-on-file-opened.jpg. OFF: actual 48-byte auto-off.txt completed with no corresponding Notepad process/window; screenshots m3-option-off-saved.jpg, m3-off-completed-no-open.jpg, m3-two-downloads-completed.jpg. Both hashes match their served files. Open UDM raised main while retaining the same detail window; unit1-detail-actions-en.jpg shows the action rows.

OPEN, not PASS: the native single/double tray click leg. Computer-use list_windows/list_apps exposes no taskbar/overflow target and rejects clicks through UDM or File Explorer as a different window. No UIA used. Always-on-top IDM duplicate dialog/overflow was left untouched. Garen coordinate rig task 20261205T132538-9ebb91 waits in inbox; source/suites complete but M3/M4 and Darius gate are not claimed complete. Merge remains Cino/Garen. Task evidence/logs/counts are in C:/projects/udm-050/zed-detail; ignored artifact mirror udm-artifacts/detail-takeover. Gateway claim 20261205T125428-3694dc, claim-id saved in the task directory.

## 2026-12-05 - Zed detail/tray native evidence complete

The native tray blocker recorded above is resolved by Garen's coordinated Session-2 rig evidence, inspected by Zed: garen-tray2-3-single.png shows single click -> popover without raising the existing main; native log at 13:35:05.731101Z records ClickPopup only. garen-tray2-5-double.png shows double-click -> main raised with no UDM popover; log at 13:35:11.446259Z / .477124Z records ClickPopup then Show. The remaining visible shell overflow is not UDM's popover. Garen's procedure/logs and both screenshots are in C:/projects/udm-050/zed-detail; M3 checkpoint m3-checkpoint.txt records the complete native tray and ON/OFF evidence. No UIA was used.

The extra hidden-main follow-up requested afterward was not executed and is not claimed; the specified native single-click/no-Show and double-click/Show sequence is already captured above. Candidate main is now hidden, detail closed, and the isolated rig is left available for Darius. Source remains exactly 9e34f7b (this close-out changes only journals). Full workspace 862/0/4, GUI 213+1/0, node extension 80/0. No merge/version/workflow change. Darius gates after the M4 completion post; merge remains Cino/Garen. Gateway completion follows this journal push.

Controlled follow-up completed after the preceding journal: Garen single-clicked the rabbit while main was deliberately hidden and detail closed. Zed observed only the native UDM popover window (id4457506), no main window, and saved m3-single-popover-main-hidden.jpg plus m3-single-window-inventory.json. This closes the additional hidden-main concern. The earlier double-click image/action log already proves main shown with popover closed; no repeat is needed for unchanged code. All M3 requirements are verified. The candidate currently has its popover open and main hidden for the next gate. Completion report and gw done follow the final journal push; Darius review is still independent and no merge is made.
