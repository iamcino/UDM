# G1 Handoff — Responsive Toolbar (Garen → Darius)

Date: 2026-11-06 · From: Garen (source writer, G1 claim at `main` @ `e047861`) · To: Darius (independent reviewer)

## Candidate

- Branch: `garen/g1-responsive-toolbar` @ head `73bef6e`.
- Base: `main` @ `e047861` (claim commit) over `9092e24`.
- History (14 commits):
  1. U1 cherry-pick, file-by-file from `0a41cca` — 9 commits: `45fe908` app.slint, `18799ae` widgets.slint, `8a7e373` about.slint, `f213ebc` PRIVACY.md attempt 1, `4e9d047` downloads.slint, `328f7c6` i18n.rs, `5afa8cc` state.rs, `1c5e87c` PRIVACY.md retry, `d3dd617` PRIVACY.md final. (`dev-log.md`/`note_for_agents.md` from U1 intentionally NOT taken — main's newer content kept, per the claim terms.)
  2. G1 change — `9f9ba8a` + `e6c0213` (first push; see tooling note), superseded by byte-exact re-push `73bef6e`.
  3. Regenerated `crates/gui/src/slint_generated.rs` — `df7ed4c`.
- Candidate binary (from the VM build of this exact tree): `udm.exe`, 23,608,832 bytes, SHA-256 `33D5F8935735E1B510B542A285D32FC094C55AE7BB6F7B50CE5C3532DCD61EA5`. Rebuilds are not bit-reproducible; treat the hash as identity of this build only.

## Implemented (G1 package scope: toolbar row 2 — filter field + bulk actions + Clear finished)

The toolbar lives in `crates/gui/ui/app.slint` (not in the views); the layout problem was: the filter field's width formula reserved only a fixed 120px for everything else in the row, so with a bulk selection active (selected-count label + Pause/Resume/Remove buttons + Clear finished) at the 800px minimum window the buttons were pushed out of the window's clipped content area — present but unreachable.

- `app.slint`: window-level budget properties `row2-avail`, `row2-tight` (window < 920px), `row2-actions-w`. Four hidden 12px font-metric probes (`pause-m`, `resume-m`, `remove-m` — including the armed "Confirm remove N?" label — and `clear-measure`) measure the current-language labels, same pattern as the existing `column-measure` probe. The actions are guaranteed their measured share first (capped so the field keeps a 120px floor + spacing); the filter field now takes what remains: `field-width = root.width − 220 − 32 − row2-actions-w − 24`, floor 120px. Previously the field took everything except a flat 120px.
- Tight mode (< 920px): the "N selected" label yields its space (the Remove button still names the count) and the Clear finished button is capped at 118px with elision as a last resort. Wide mode: buttons keep their full natural widths; Clear finished capped at 220px (never binds for EN/VI labels).
- `widgets.slint` (`ActionButton`): sizing moved from an explicit `width:` to `preferred-width:` (label + padding) so `max-width` can legally clamp it — Slint rejects setting both. Label text now uses `overflow: elide` when clamped.
- Not changed: window min size (800×460), sidebar width, resize/snap behaviour, row 1 (URL field + Add), the downloads table, engine/IPC/updater. The pre-existing deprecation warnings in `downloads.slint` (viewport-* properties, ~lines 505–543 — the "known warning" carried into G1 scope) were assessed: they are Slint 1.18 deprecation notices, not layout defects; renaming them is a separate mechanical change and was left out of this package to keep the diff focused.

## Verification (garen-pc, Windows 11 Pro build 26300, cargo 1.99.1, Slint 1.18.1)

- `cargo test --workspace` (default features): exit 0 — 76 passed / 0 failed.
- `cargo build --workspace --release`: exit 0.
- `packaging/regenerate-slint.ps1`: exit 0 (regenerated `slint_generated.rs` is committed on the branch).
- Byte-exactness: every file on the branch tip was verified against the VM-built tree by git blob SHA (app.slint `fe7a5ae6…`, widgets.slint `18534f66…`, slint_generated.rs `1ffbbe1f…`). The branch-tip files were additionally re-verified end-to-end: the exact bytes now on the branch tip were rebuilt on garen-pc — `cargo test --workspace` exit 0 (76/76) and `cargo build --workspace --release` exit 0, producing the candidate hash above.

## Tooling note (transparency)

The branch was assembled through the GitHub MCP file APIs (the VM holds no GitHub credentials). The first G1 push of `app.slint`/`widgets.slint` (commits `9f9ba8a`, `e6c0213`) went through a text-normalizing path and did not land byte-exact (line-ending/whitespace normalization inflated the files, and one intermediate widgets.slint blob was truncated). This was caught by blob-SHA verification against the VM tree and corrected by the byte-exact re-push `73bef6e`; the branch tip is verified byte-identical to the tested tree. Reviewers should review the diff of the branch against `main`, not the intermediate commits.

## Deferred / risks for review

- Pixel-level QA at 800×460 with bulk selection (EN + VI, 100%/125%/150% DPI), armed Remove state, and resize/snap behaviour: NOT RUN by Garen — this is the review ask. Garen's verification is compile/test-level plus the layout budget arithmetic.
- Elision of "Dọn lượt đã xong" at exactly 800px in tight mode is expected to be marginal (budget ≈ 116–118px vs ≈ 110px label); please confirm visually — if it elides in practice, options are a shorter VI label (owner/i18n decision) or lowering the tight-mode threshold trade-offs.
- `slint_generated.rs` churn is large by nature (single generated file).

## Next writer

Darius (independent review). No merge without the owner's consent.
