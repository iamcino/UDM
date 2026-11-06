# Garen — G2 handoff: category routing into subfolders

**Date**: 2026-11-07
**From**: Garen (implementation)
**Branch**: `garen/g2-category-routing`
**Base**: `main` @ `bf3fda1` (the G2 claim set; contract commit `f780f00` is in this history)
**Contract**: `review-artifacts/zed-g2-category-routing-contract-2026-11-07.md`
**Claim**: `review-artifacts/garen-g2-claim-2026-11-07.md`

## Implemented (per contract section)

- **§1 Engine owns the route.** New `crates/core/src/category.rs` (pure, shared): default rule set, `classify`, `validate_categories`, `validate_folder_name`, `prepare_category_dir`, `preview_dest`. `Engine::add` snapshots the effective config for auto-eligible tasks (`RouteState::Pending { root, rules }`, absolute root + validated rules frozen at enqueue); auto off or explicit destination keeps today's path and creates the folder as before. No network in `add`. In `task::execute`, `lock_route` runs after a successful probe and before `build_plan`: resolve filename → classify → verify/create destination → collision per existing policy → **one durable `persist(cell, true)`** fixing filename + dest_dir + `RouteState::Locked`. `build_plan` (partial claim) is only reached after that persist succeeds; a persist failure aborts the attempt with no partial claimed. A pending task skips the remote-changed discard entirely (no partial owned, no provisional path used). Cancel of a pending task drops the snapshot; pause keeps it.
- **§2 Explicit vs default.** `AddRequest` unchanged. GUI tracks destination intent separately (`add_dir_explicit`): untouched/cleared field → `None`; typed or browsed → `Some(path)` even when equal to the default. Never inferred by string comparison. CLI unchanged (its add path already sends `Some` only with the destination flag; settings keys `auto_categorize` and `categories` (strict JSON, validated) work via `apply_pair`).
- **§3 Filename order + lock timing.** User filename → probe `Content-Disposition` hint → post-redirect URL basename → `download-<id>` (existing `choose_filename`). Preview in the Add form is marked "Provisional destination", computed with the same classifier, creates nothing. After the lock, retries/resume/protocol fallback never reclassify; the finish-time collision handling stays inside the locked folder, partial ownership is held until rename + persist complete (existing `finish` order), and the locked destination is re-verified before the rename. Manual `Move` of a still-pending task is refused with a log line (Move is out of G2 scope); Move of locked/legacy tasks unchanged.
- **§4 Store compatibility.** `TaskRecord.route: RouteState` with `#[serde(default)]` → pre-G2 JSON loads as `Legacy`. Pending keeps root + full rule snapshot; Locked keeps category id + root; no rule version. Old settings default `auto_categorize = false`; an invalid stored rule set falls back to defaults in `sanitize` (downloads never break), while *setting* rules via `apply_pair` rejects invalid input strictly. Legacy tasks are never backfilled or moved (no code path touches their dest).
- **§5 Classification.** Sanitized basename, dotted suffix, case-insensitive, longest suffix wins (`.tar.gz` > `.gz`), duplicates rejected after normalization, leading-dot dotfiles and suffix-less names → `Other`. Query/fragment/MIME never enter the classifier. Category ids and folder names are fixed strings (stable across EN/VI).
- **§6 Path safety + errors.** A mapping selects exactly one direct child folder; strict rejection list implemented in `validate_folder_name` (empty, separators, `.`/`..`, absolute/drive-relative/UNC/device forms, colon/ADS, control chars, device names ± extension, trailing dot/space) — rejected, never sanitized. `verify_plain_dir` walks components, refuses reparse points/symlinks per component and requires canonical == literal. `prepare_category_dir` creates the root on demand when missing (parity with the legacy create-on-demand behaviour), verifies it, creates only the single child folder, re-verifies, and refuses reparse at the folder and at an existing final/partial file. Locked destinations are re-verified in `build_plan` (before partial open) and in `finish` (before rename). Route failures are `Error::Route` — fatal, clear message, no silent fall back to root/Other. New `Error::Route` variant added to `is_fatal`.

## Verification (garen-pc, Windows 11 Pro build 26300, cargo 1.99.1)

- `cargo test --workspace --locked --offline` → **exit 0, 91/91 pass** (baseline 76; +15 new). Suites: core lib 64 (incl. 6 category unit tests, 3 config G2 tests, 1 record-compat test), `g2_category_routing` 6 fixtures, e2e/integrity/regression suites unchanged and green.
- New loopback fixtures (`crates/core/tests/g2_category_routing.rs`): Content-Disposition beats URL name + SHA-256 of landed file; URL name routes (query string ignored); explicit dest == default bypasses routing; **paused enqueue → settings changed (auto off + rules replaced) → resume** still routes by the enqueue snapshot; auto off = legacy behaviour; **junction escaping the root (mklink /J) → task Failed with a routing error, nothing written outside**.
- `cargo build --workspace --release --locked --offline` → **exit 0**. Candidate `udm.exe`: 23,784,448 bytes, SHA-256 `033A6538D13513B79C74974621BF449352EEC61C9F2BE608504D894ABD4E120E`.
- Slint: `packaging/regenerate-slint.ps1` exit 0; `slint_generated.rs` regenerated (4,950,165 bytes) and included in the branch.
- GUI screenshots: **NOT RUN by Garen** (Darius's independent pass, per dispatch).

## Contract acceptance — coverage notes

- Covered by fixtures: Content-Disposition precedence + real path + SHA-256; paused-enqueue snapshot vs later settings change; explicit == default; junction escape; legacy behaviour with auto off; record-level legacy load (unit test).
- **Persist-failure-before-claim**: implemented as specified (lock persist precedes any partial claim; failure aborts the attempt) but no dedicated fixture injects a store failure — flagged for Zed's review rather than claimed as tested.
- Partial path stability across retry/restart follows from the persisted lock (route never recomputed once Locked); the resume path is exercised by the existing regression suites.

## Known limitation (stated per contract §6)

Destination verification is **path-based** (component walk + reparse checks + canonical equality), not handle-based opens. A local process racing to swap a folder for a junction between the check and the open is **not** claimed to be defended. The checks run at lock, before partial open, and before rename.

## Remaining risks / decisions

- GUI intent edge: the Add form's `changed` handler treats any non-empty field content as explicit intent, including a programmatic prefill if a future change adds one (none exists today); Browse sets intent directly.
- Category mapping editing UI is out of scope (settings keys only, per claim); the Settings view exposes just the on/off toggle.
- Branch base is `bf3fda1` (claim commits on main). The merged G1 branch `garen/g1-responsive-toolbar` still exists on the remote (housekeeping; connector cannot delete branches).

**Next writers**: Darius — independent Windows verification (seeded-DB GUI checks: Settings toggle + Add-form provisional preview in EN/VI, junction case by hand, full suite). Zed — review of persist/claim ordering and error branches. **No merge without the owner's consent.**

---

## Update 2026-11-07 — Zed review corrections (Garen)

Zed's review of `f594db6` (`review-artifacts/zed-g2-review-2026-11-07.md`, commits `6c822ed` + `c2edc98` on this branch) returned **CHANGES REQUESTED** with two P1s and one P2. Corrections, implemented by Garen on the same branch (owner approved fixing them the same night):

- **P1 — retry could bypass the durable route lock.** A failed lock persist left `RouteState::Locked` in memory, so a retry/resume skipped the lock write and could open/preallocate the partial on a RAM-only route. Fix: new `RouteState::Unpersisted { root, rules }`. When the lock persist fails, the in-memory route is demoted to `Unpersisted` and the attempt fails with `Error::Route` (fatal — routing/preparation errors no longer enter the automatic retry path at all); a retry or resume treats `Unpersisted` exactly like `Pending` and re-runs the whole lock, including a fresh durable persist. A `Store::fail_next_saves` failure-injection hook (never armed by production code) backs the new fixture `failed_route_lock_persist_cannot_be_bypassed_by_retry`: with saves failing, the task fails with a routing error, a user retry while persistence still fails fails the same way, and **zero `.udm.part` files exist anywhere under the root**; once the fault clears, the same task locks durably and completes into `Music/`.
- **P1 — root creation could follow a junction before validation.** `prepare_category_dir` created a missing root with `create_dir_all` and only validated afterwards, so a root missing *beneath an existing junction* materialised directories outside the intended tree first. Fix: before any creation, the deepest existing ancestor of the root is verified with `verify_plain_dir`; creation happens only under a verified-plain ancestor, then the full root is verified again. New unit tests (Windows): a missing root beneath a junction is refused **before** creation (nothing appears outside), and a missing root under a plain ancestor is still created on demand.
- **P2 — Cancel cleared routing metadata; preparation errors entered the retry path; pending tasks checked the provisional partial.** (a) The worker stop handler no longer rewrites route metadata on cancel — the pending snapshot / durable lock survives cancel exactly like the destination (Canceled is resumable in this engine); the supervisor's Cancel path never touched it. Fixture `cancel_does_not_clear_a_locked_route` cancels mid-download and asserts the *stored* record still holds the lock and the `Music` destination after the stop handler's final persist. (b) A persist failure during the lock now returns `Error::Route` (fatal) instead of the raw storage error, so no routing-preparation failure is auto-retried. (c) `TaskRecord::route_unlocked()` now gates every provisional-path touch: the `Previous` snapshot never stats the partial of an unlocked task, and `reset_progress` for such a task clears only in-memory progress. `Move` likewise refuses unlocked-route tasks.
- One correction to this handoff's §1 text above: "Cancel of a pending task drops the snapshot" described the pre-review implementation and is superseded by the P2 fix — cancel now preserves the snapshot/lock, and resume re-runs or honours it.

**Re-verification (garen-pc, same environment):** `cargo test --workspace --locked --offline` → exit 0, **95/95 pass** (was 91; +4: failure-injection fixture, cancel fixture, 2 category unit tests; the Unpersisted serde round-trip extends the existing record test). `cargo build --workspace --release --locked --offline` → exit 0; candidate `udm.exe` 23,795,200 bytes, SHA-256 `6F185EBF47A1DB82B1D7CEF989956997480826E4E62387DE3892FB0F63577AE8`. Slint sources untouched; `slint_generated.rs` unchanged.

**Next writers**: Zed — re-review of the three corrections (persist/claim ordering + error branches). Darius — please run the final verification against the NEW branch head (the corrections commit), not `f594db6`. **No merge without the owner's consent.**
