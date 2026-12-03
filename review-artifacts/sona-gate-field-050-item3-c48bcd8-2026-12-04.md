# Sona substitute QA delta gate — UDM 0.4.0 field repairs, item 3

- **Date**: 2026-12-04
- **Gate**: Sona, substitute independent QA gate. I did not author this revision; Viktor did.
- **Object**: `viktor/field-fixes-050` @ `c48bcd88713bd3de0ae74f025e5744aa26ab5ce0` (`c48bcd8`).
- **Prior verdict**: `review-artifacts/darius-gate-field-050-2026-12-04.md` failed only item 3 at `5868569` because VI at 1040px clipped `THAO TÁC` and the remove `×`.
- **Scope**: item 3 only. Items 1, 2, and 4–10 were not re-gated and are not re-certified here.
- **Delta verdict**: **PASS**. The item 3 blocking finding is closed at `c48bcd8`.

## VI 1040px table, header, and remove button — PASS

- The width calculation now measures the natural-column surplus against `scroll.visible-width` and takes that surplus from status, without taking it from Added (`crates/gui/ui/views/downloads.slint:635-641`). The offsets end at `table-width = actions-x + actions-width` (`downloads.slint:643-650`), and the actions header is contained in that column (`downloads.slint:796-808`). The remove button remains in its fixed third slot (`downloads.slint:528-538,627-634`).
- Independent real-VI software-render evidence:
  `C:\projects\UDM-VIKW\review-artifacts\sona-field-050-item3-c48bcd8\mixed-vi-0-1040.png`.
  I visually inspected the 1040×720 PNG: `THAO TÁC` is complete, the row `×` is fully visible, and both are inside the right edge of the table.
- Pixel check on that PNG: header bar right `x=1023`, `THAO TÁC` ink right `x=1014`, remove-mark ink right `x=993`. Thus the header and button are inside the bar rather than clipped at the viewport edge.
- This VI evidence comes from `state::s2_render_tests::s2_mixed_family_detail_headless_render`, whose fixture applies the selected language through `invoke_apply_native_theme` and includes the 1040px case (`crates/gui/src/state.rs:4437-4445,4464-4478`). The targeted test passed.

## Added not elided — PASS

- The Added probe uses wide digits and a 16px cell inset (`downloads.slint:613-617`); Added is excluded from the status surplus surrender (`downloads.slint:635-640`). The row cell has that same 16px inset (`downloads.slint:425-442`). The expression is shared by EN and VI; there is no narrower VI Added path.
- Independent nonzero-timestamp render:
  `C:\projects\UDM-VIKW\review-artifacts\sona-field-050-item3-c48bcd8\a3-default.png`.
  I visually inspected all three rows: `2026-12-03 20:31` is fully rendered, with no ellipsis. The 1040px VI frame above has the same 120px Added allocation.
- The S2 fixture uses `created_at: 0` (`state.rs:4387`), so its `-` is expected and is not used as timestamp evidence. The nonzero timestamp evidence is the A3 frame named above.

## EN behavior unchanged — PASS

- English status fitting is algebraically a no-op: `status-floor = status-pref` for EN (`downloads.slint:607-611`), so the `max` at `downloads.slint:640` retains the natural status width. The EN size, speed, and actions width definitions remain 75px, 75px, and 165px (`downloads.slint:594,612,633-634`).
- Independent EN renders:
  - `review-artifacts\sona-field-050-item3-c48bcd8\mixed-en-0-1040.png` — `ACTIONS` and `×` fully visible; pixel right edges are header `x=1014`, remove `x=1000`, bar `x=1023`.
  - `review-artifacts\sona-field-050-item3-c48bcd8\a3-default.png` — full Added timestamp and complete actions column at 1040×640.
- No EN clipping or layout regression was observed in these renders.

## Independent test evidence

Targeted render tests, both exit 0:

- `state::a3_render_tests::a3_column_layout_handlers_and_headless_render`: **1 passed / 0 failed**; its item 3 assertions are at `crates/gui/src/state.rs:4865-4906`.
- `state::s2_render_tests::s2_mixed_family_detail_headless_render`: **1 passed / 0 failed**.

Suites at `c48bcd8`:

- `cargo test -p udm-gui --offline --locked --no-fail-fast`: **199 passed / 0 failed**, plus `committed_icons_have_no_white_fringe`: **1 passed / 0 failed**. This includes `task_actions::tests::each_state_shows_one_label_per_action_slot` and both render tests above.
- `cargo test -p udm-gui --offline --locked --no-default-features --no-fail-fast`: **199 passed / 0 failed**, plus `icon_matte`: **1 passed / 0 failed**.
- `cargo test -p usagi --offline --locked --no-fail-fast`: final full rerun **545 passed / 0 failed / 4 ignored** (lib **346 passed / 0 failed / 1 ignored**).
- Transparency on the first Usagi attempt: `b1_admission_characterization::terminal_tasks_occupy_no_slot` timed out at `crates/core/tests/b1_admission_characterization.rs:219` (`timed out waiting for first completes`). Its exact isolated rerun passed **1/0**, and the immediate second full suite was the green 545/0/4 result above. `c48bcd8` changes no core files.

The screenshots are local ignored QA evidence under the paths above; only this Markdown verdict and its cleanup-manifest entry are committed. No source fix, merge, version bump, or push was performed.

**Item 3: PASS.**
