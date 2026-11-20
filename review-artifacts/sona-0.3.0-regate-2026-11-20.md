# Sona substitute QA re-gate — UDM 0.3.0 unit 4 only (4-A, 4-B)

- Date: 2026-11-20
- Gate: Sona, substitute independent QA gate. I did not author this package.
- Object: worktree `C:\projects\UDM-030`, branch `garen/0.3.0-categories-dialog`,
  tip `a6dfb9c` (`4991b20` original verdict, `be953a8` 4-A fix, `a6dfb9c` 4-B fix).
- Scope: re-gate **only** items 4-A and 4-B of unit 4. Units 1, 2, 3, 5, 6, 7 were
  PASS and closed by the 2026-11-20 gate and were not re-gated here.
- Contract: `C:\projects\udm-categories-dialog\spec.md` v3, §3.6.
- Author reports are claims; every count and behavior below was re-run on this machine.
- No merge, no version bump, no push were performed.
- Gateway reports: claim `20261120T050050-09f108`, 4-A `20261120T052224-03ac16`,
  4-B `20261120T052231-6b25d2`; mirrored as `reports/sona-regate-1.md`..`-3.md`
  beside the task (verdict/commit here and in `sona-regate-4.md`/`-5.md`).

## Verdict summary

| Item | Verdict | One-line basis |
| --- | --- | --- |
| 4-A dialog language on first show | **PASS** | The differ-only skip is gone; first paint applies; regression test fails on the old policy and passes now; live first show titled "Browser download" in an English main window. |
| 4-B quick-add save failure surfaced | **PASS** | A failed store write reaches the dialog, adds no rule, and leaves memory and disk at the previous set; success and fire-and-forget paths are unchanged; test is sensitive both ways. |

**Unit 4 re-gate: PASS** on both items. The two blocking findings from the
2026-11-20 gate are closed. This does not reopen or re-certify the other units.

## Item 4-A — dialog language on first show: PASS

### The skip is removed

- `appearance_pending(applied, differs) = !applied || differs`
  (`crates/gui/src/handoff_dialog.rs:149`).
- `paint()` computes `differs` (language/theme/accent versus the window
  properties) and gates on `appearance_pending(g.handoff_ui.borrow().appearance_applied, differs)`;
  inside the branch it sets the three indexes, calls `invoke_apply_appearance()`, then sets
  `appearance_applied = true` (`handoff_dialog.rs:938-947`). The old code was the inline
  differ-only condition, so the first English show skipped the call.
- `appearance_applied` is a `DialogSession` field defaulting `false`
  (`handoff_dialog.rs:544,574`). `ensure_window` creates the dialog window once and reuses it via
  `ui.window` (`622-749`); it is never reset to `None`. So the first paint of that instance always
  applies, and later paints apply only when an index actually differs.
- The Slint side is unchanged: `apply-appearance` sets `Lang.english = root.language-index == 0`
  (`crates/gui/ui/handoff.slint:67-71`) and `I18n.tr` reads that flag
  (`crates/gui/ui/i18n.slint:6`).

### Regression test is sensitive

- `first_show_applies_english_labels_when_indexes_match_the_window_defaults` passes at tip.
- I reverted `appearance_pending` to differ-only (`differs`) and re-ran it: **FAILED** with
  "first English show left static labels in Vietnamese" (test line 1518). Then restored the tip;
  `git status` clean. This is the same revert-and-watch-it-fail method used for unit 6.
- Note on coverage: the test exercises the policy helper, not a live window. The live check below
  supplies the end-to-end confirmation that the policy reaches the real first paint.

### Live first show (session limitation stated)

This agent now runs in session 0 (services), not the interactive RDP desktop. The dialog is not
composited there, so `PrintWindow` returned a blank bitmap; a full pixel review of every static
label was not possible. I did drive the real rig and enumerate the actual top-level windows of the
`udm` pid for a prepared handoff record:

- main window: `Universal Download Manager` (English main, language index 0);
- first-show dialog: **`Browser download`** (English static title).

The same probe on this branch before the fix showed the dialog titled `Tải từ trình duyệt`
(Vietnamese). The window title is `I18n.tr("Browser download")` (`handoff.slint:15`), a static
label driven by the same `Lang.english` flag as "Save to", "Download", "Cancel"; with the English
main window it is now English on the first show. Evidence:
`C:\projects\e2e-030\sona-regate-live3.log` (dialog title), `sona-regate-live.log`/`live2.log`
(rig setup and sequence), `shots\sona-regate-A.png` (blank due to session 0, recorded as such).

## Item 4-B — quick-add save failure surfaced (spec §3.6): PASS

### Failure path reaches the dialog, memory and disk unchanged

- Engine: new `Command::SaveSettings { settings, reply }` and `Engine::save_settings`
  (`crates/core/src/engine/mod.rs:1672`) that waits on the reply. The handler calls
  `state.store.save_settings` first; on `Err` it logs, replies `Err`, and does **not** write
  `state.settings` (`engine/mod.rs:2088-2102`). A failed write leaves in-memory settings unchanged.
- Store: `fail_settings_saves` / `fail_next_settings_saves` is test-only fault injection that
  returns `Err` before `begin_write` (`crates/core/src/store/mod.rs:441-464`), so a failed write
  never touches redb. Production leaves the counter at zero.
- Dialog: `save_quick_add` calls `commit_quick_add(...)` with a write closure that applies the
  normalized set through `engine.save_settings` (`handoff_dialog.rs:1069-1103`).
  `commit_quick_add` validates first, then calls `write`; on error it returns `Rejected`, and
  `save_quick_add` sets `window.set_quick_error(error)` and returns before touching `ui.rules`, the
  draft, or the open state. The error text is rendered when non-empty
  (`crates/gui/ui/handoff.slint:211-213`).

### Success path unchanged

After `Stored`, `save_quick_add` performs the old mutations: `ui.rules = rules`, clear `rules_sig`,
`held_category = Some(id)`, clear `category_sig`, `draft.use_category = true`,
`note_category_pick(Some(id))`, `quick_open = false`, `error.clear()`, clear the quick fields, then
`paint()`. The normalized set is still built by `quick_add_rules`.

### Fire-and-forget path unchanged

`Engine::update_settings` still only queues `Command::SetSettings` and returns Ok
(`engine/mod.rs:1658-1661`); `SetSettings` is untouched by the round-wide diff. `remember_dir`
(the recent-directory save) still uses `update_settings` (`handoff_dialog.rs:1304`). The diff adds
`SaveSettings`/`save_settings` and does not modify either existing path.

### Tests, including sensitivity and on-disk checks

- `quick_add_shows_a_save_failure_and_adds_no_rule` passes at tip.
- Sensitivity to the old swallow: I made `commit_quick_add` accept the write `Err` and return
  `Stored`; the test **FAILED** at the quick-error assertion (line 1810). Restored.
- Sensitivity to the in-memory claim: I made `Command::SaveSettings` write `state.settings` on the
  error branch; the test **FAILED** with "failed write published the rule" (line 1816). Restored.
- Independent on-disk check (temporary assertions, then removed): after the injected failure
  `store.load_settings()` holds no `ebooks` rule (the row is absent, i.e. defaults); after the later
  successful add it equals the expected normalized set. So the failure did not reach the database
  and the success did persist. Tree restored clean afterward.
- Conflict path: the third scenario uses a `.pdf` conflict with a write closure that panics if
  called; it is never called, the error shows, the rules stay the previous set, and the dialog
  stays open.

## Independent suite evidence at a6dfb9c (this machine)

- `cargo test -p usagi --offline --no-fail-fast`: **331 passed / 0 failed / 4 ignored**.
- `cargo test -p udm-gui --offline --no-fail-fast`: **33 passed / 0 failed**.
- `cargo test -p udm-gui --offline --no-default-features --no-fail-fast`: **33 passed / 0 failed**.
- Logs: `C:\projects\e2e-030\regate-usagi.log`, `regate-gui-default.log`,
  `regate-gui-nodefault.log`.

I also refreshed the rig binaries from the tip with
`cargo build --offline -p udm-gui -p udm-cli -p udm-host` (exit 0, `prep-rig.ps1`) before the live
check. A stale `udm`/`udm-host` from the probe was stopped before the suites so it could not hold
the per-user handoff pipe.

## Commands used (key)

```
cargo test -p udm-gui --offline first_show_applies -- --nocapture
cargo test -p udm-gui --offline quick_add_shows_a_save_failure -- --nocapture
cargo test -p usagi --offline --no-fail-fast
cargo test -p udm-gui --offline --no-fail-fast
cargo test -p udm-gui --offline --no-default-features --no-fail-fast
```

Sensitivity reverts and the temporary on-disk assertions were applied to the working tree, run, and
then reverted with `git checkout -- <file>`; the tree is clean at `a6dfb9c` apart from this verdict
and its manifest registration.

## Conclusion

Both blocking unit-4 items are fixed and independently reproduced. **Unit 4: PASS.** No merge, no
version bump, no push. This verdict is committed only on `garen/0.3.0-categories-dialog`.
