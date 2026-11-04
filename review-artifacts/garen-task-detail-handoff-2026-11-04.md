# Garen Handoff: Commit 2 - Bottom Task Detail Panel

- **Author**: Garen (cloud-only, Muse side chat)
- **Branch**: `garen/selection-bulk`
- **Base for Commit 2**: `85672c2` (Darius ACCEPTED Commit 1, Slint regenerated)
- **Date**: 2026-11-04
- **Disposition sought**: Darius Windows review. NOT merged to main.

## Commits (Commit 2 only)

- `d844334` feat(gui): add TaskDetail struct for bottom detail panel
- `0e94d48` feat(gui): focused Task Detail data, separate from selection, and missing-file feedback
- `3b0443c` feat(gui): bottom Task Detail panel in AppWindow
- `cff454c` fix(gui): full Vietnamese diacritics in checksum status phrases
- `a3575c7` feat(gui): VI translations for Task Detail panel labels

## Design

- Focus state is a third, separate session state in Rust:
  `Gui.focused: RefCell<Option<u64>>`, next to `selected` (bulk set) and
  `anchor` (Shift range). It is never persisted to engine/redb.
- Only a plain row click moves the focus (and therefore opens the panel).
  Ctrl click, Shift click, checkbox toggles, header select-all, Ctrl+A and
  Esc never change the focus, so the panel does not jump while
  bulk-selecting.
- `refresh()` never changes the focus. It builds the detail from the full
  engine snapshot list, not the filtered rows, so a library/filter change
  does not close the panel. It only clears the focus when the focused task
  no longer exists at all (for example after Remove).
- The close button (x) calls `close-detail`, which clears the focus. The
  panel then has height 0, returning its full area to the table. There is
  no detail subscription or per-task history; the detail is rebuilt from
  the snapshot the refresh already fetched, with no extra segment cloning.

## Data shown (snapshot fields only)

Name, state label, progress bar and progress text (received / total),
speed / ETA (with verifying speed when present), URL, final path,
destination folder (`dest_dir`), created / started / finished times,
attempts, error, transport label, and segments done/total.

Not added, because the snapshot/engine does not carry them: priority,
referer, per-segment speed or history. No proposal was needed because the
panel uses only existing fields; `dest_dir`, `started_at`, `finished_at`
and `attempts` were already in `TaskSnapshot` but unused by the rows.

## Checksum wording (deliberate)

- Both hash fields shown are **previews**: expected is the engine's
  `display()` form (`algo:first12...`), computed is truncated to 12 hex
  chars and labelled "(preview)" in EN and VI. Neither is labelled a full
  checksum.
- "Verified by engine" is shown only for State = Completed with both an
  expected and a computed hash present. Reason, from
  `crates/core/src/engine/task.rs` `finish()`: when an expected hash
  exists and `verify_checksums` is on, the engine enters Verifying,
  compares the **full** computed digest with `matches()`, a mismatch
  returns an error (task fails, file is never renamed), and only a match
  logs "checksum verified" and proceeds to completion. The GUI never
  infers "verified" from comparing the two previews.
- All other combinations say so plainly: expected present / not verified,
  digest computed / verification not confirmed, digest computed / no
  expected checksum to verify against, or no checksum provided.
  Completed alone is never labelled Verified.

## Other behaviour in scope

- Open File / Open Folder for a file or folder that no longer exists now
  reports a clear error toast ("file no longer exists: ..." /
  "folder no longer exists: ...") instead of silently opening the parent
  folder. Existing open/copy actions in the panel reuse the Rust
  callbacks by float id for compatibility; focus/selection themselves
  use the u64 string key, as in Commit 1.

## Verification by Garen: NOT RUN (Windows machine required)

Garen is GitHub-only with no Windows machine and no local checkout.
The following are NOT RUN by Garen and are requested from Darius:

1. Slint regeneration (`packaging/regenerate-slint.ps1`);
   `crates/gui/src/slint_generated.rs` is stale after the `.slint`
   changes in `d844334` / `3b0443c` until regenerated.
2. `cargo check -p udm-gui --features slint-compile` and
   `--no-default-features`.
3. `cargo test -p udm-core` and GUI tests.
4. Native Windows release build.
5. Native GUI manual checks, with a separate test DB and no real user
   downloads: plain click opens the panel for that task; Ctrl/Shift/
   checkbox selection does not move the panel; refresh and
   pause/resume progress updates do not steal or change focus; filter
   change keeps the panel; removing the focused task closes it; close
   button returns height to the table; minimum size, maximize/restore,
   dark/light x EN/VI, accents; long URL/path elision; a completed task
   whose file was deleted gives the new error toast on Open; checksum
   cases: no expected hash, expected only, completed+verified by engine,
   and a checksum-mismatch failure must never show Verified.
6. Review focus: focus/selection separation, refresh cost (one extra
   struct build per 150 ms tick for the focused task only), checksum
   wording above, panel layout and window bounds (no renderer/shrink
   regression).

No tag, release, merge to main, or visibility change is part of this
handoff.
