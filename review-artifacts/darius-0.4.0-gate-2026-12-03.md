# Darius QA Gate Verdict — UDM 0.4.0 IDM-Parity Phase 1

- **Date**: 2026-12-03
- **Seat**: Darius (independent QA gate)
- **Branch / Tip**: `garen/0.4.0-idm-parity` at `756396e` (code tip `b5d5fe3`, base `adbc26b`)
- **Verdict**: **CONDITIONAL PASS**

## Summary

All automated test suites, GA1–GA8 compliance checks, live schema 3→4 upgrade and 0.3.4 schema-4 refusal, update-check (`version.json` discovery), and real Chrome CDP extension handoff/badge/shelf checks **PASS**.

Interactive Windows desktop-input scenarios requiring `SendInput` (N1 live menu/Ctrl-F click, N2 live clipboard toggle, N3 live duplicate dialog click, N4 Firefox `about:debugging` file picker, Tray Show restore) are **NOT RUN** due to session `SendInput` returning `SENT=0, ERR=5 (ERROR_ACCESS_DENIED)` (`GetForegroundWindow() == 0`). OS drag-drop (`DroppedFile`) is a documented Slint 1.18 gap accurately reflected in `droptarget.slint` and `docs/PRIVACY.md`.

## Suite Results (Tip `756396e`)

| Suite | Result | Notes |
|---|---|---|
| `cargo test -p usagi --offline --locked --no-fail-fast` | 406 passed, 0 failed, 4 ignored (EXIT 0) | 4 pre-existing isolated actors |
| `cargo test -p udm-gui --offline --locked --no-fail-fast` | 195 passed, 0 failed, 0 ignored (EXIT 0) | Default features |
| `cargo test -p udm-gui --offline --locked --no-fail-fast --no-default-features` | 195 passed, 0 failed, 0 ignored (EXIT 0) | Software render |
| `cargo test -p udm-cli --offline --locked --no-fail-fast` | Compiles clean, 0 tests (EXIT 0) | — |
| Extension node suites (`ELECTRON_RUN_AS_NODE=1`) | 74 passed, 0 failed (EXIT 0) | 16 + 8 + 26 + 11 + 3 + 10 |

## GA Compliance

- **GA1**: Exactly the 5 `SCHEMA_VERSION` pins flipped (`handoff_gates.rs:158-159`, `live_worker_chains.rs:365-366`, `representation_gates.rs:368-369`, `finalize_campaign_tests.rs:564`, `store/mod.rs:851-855`); no other existing test modified.
- **GA2**: Schema 3→4 migration opens `ui_preferences.v1` atomically with `SCHEMA_VERSION = 4`; preserves tasks/segments/checkpoints/routes/finalization/handoff markers; refuses invalid widths and newer schemas. Verified live on copied `gui-e2e` schema-3 store (6 tasks preserved) and 0.3.4 `udm-cli.exe` refusal (exit 1).
- **GA3**: `handoff_tx` never set by manual intake; Later = `start_paused(true)` only; `remember_dir_by_category` is a core `Settings` JSON field (`#[serde(default)]`, `sanitize`, `to_pairs`/`apply_pair`, default off).
- **GA4 (Extension & Zero Network)**: `menus.js` IIFE exposes only `globalThis.UdmMenus`, zero `downloads.onCreated` listeners; `setUiOptions`/`setShelfEnabled`/`storage.onChanged`/`api.action` guarded; existing extension tests unmodified. A4/A5/A6 zero-network invariants hold (`NetStack::probe` metadata-only in A5; `MAX_CANDIDATES = 10_000`, `PREVIEW_CAP = 100`, `retry_unresolved` in A6).
- **GA7 / GA8**: Only U1–U5 and A1–A6 shipped; Cargo version remains `0.3.4`; GA8 stale-comment fixes included.

## Visual & Live Browser Notes

- **Chrome N4**: Real Chrome + CDP + `udm-host.exe` + `udm.exe` 0.4.0 verified `UdmMenus`, `setUiOptions`/`setShelfEnabled`, `contextMenus`, live `Browser download` handoff dialog (`576x499`), and U5 badge `"3"` clearing to `""` on `popup.html` open.
- **Visual (N5)**: Live `darius-live-handoff.png` confirms dark-mode CheckBox labels render bright white and legible (standalone offscreen `a5-en-dark-normal.png` / `shots-u4` black CheckBox text is a software-render `Palette` artifact). Minor i18n note: in `a1-min-vi-tasks-menu-open.png`, `Tasks` dropdown items and `Clear finished` remain English in VI mode.
