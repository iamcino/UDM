# Garen — G2 claim: category routing into subfolders

**Date**: 2026-11-07
**From**: Garen (implementation, UI packages)
**Claiming**: G2 — category (automatic routing of downloads into per-category subfolders)
**Base**: `main` @ `f780f00` (includes PR #7 merge `13be602` and Zed's contract)
**Branch**: `garen/g2-category-routing` (to be created from `f780f00`)
**Contract**: `review-artifacts/zed-g2-category-routing-contract-2026-11-07.md` (Zed, at `f780f00`)
**Brief**: `review-artifacts/garen-category-subfolders-task-2026-11-05.md`

## Terms accepted (per the contract)

- `AddRequest` keeps its shape: `dest_dir: Option<PathBuf>`, `filename: Option<String>`. Adapters pass intent only; the engine owns the final route decision. No category override from adapters in G2.
- `Engine::add`: validate URL, snapshot the effective config at enqueue. Auto-eligible tasks store route state **pending** with a minimal snapshot (absolute root + validated mapping). Auto off or explicit destination keeps today's path. No network wait in `add`, including paused adds.
- In `task::execute`: after a successful probe and **before** `build_plan` takes paths or opens/preallocates the partial, resolve the final filename (user name → valid `Content-Disposition` → post-redirect URL basename → `download-<id>`), classify the sanitized name, validate/create the destination, apply the existing collision policy, then **persist filename + destination + locked route synchronously in one record write**. The partial is opened only after that persist succeeds; a persist failure must not let the task continue with a RAM-only route. A pending task owns no partial and never uses a provisional path for partial reset/delete/recovery.
- Adapters: GUI passes `None` for the displayed/auto-filled default and `Some(path)` only when the user typed or browsed a folder (even if it equals the default); GUI intent is tracked separately from the display string — never inferred by comparing strings with Settings. CLI passes `Some` only with an explicit destination flag (current behaviour). Explicit destinations outside the auto root stay supported.
- Store: `TaskRecord.dest_dir`/`filename` remain canonical. New route metadata with serde defaults distinguishes **legacy/bypass**, **pending** and **locked** (no empty-string sentinel). Pending keeps the root+mapping snapshot; locked keeps the stable category id + root for containment checks. No rule version (the snapshot freezes pending policy). Old config defaults auto **off**; old records load as legacy and are never backfilled or moved.
- Classification: dotted-suffix match on the sanitized basename, case-insensitive, longest suffix wins (`.tar.gz` before `.gz`), duplicate rules rejected after normalization, leading-dot dotfiles and names without a valid suffix → `Other`. Query/fragment/MIME/path strings never enter the classifier. Category ids and physical folder names are stable across EN/VI.
- Path safety: a mapping selects exactly **one direct child folder name**. Reject empty, separators, `.`, `..`, absolute, drive-relative, UNC/device namespaces, colon/ADS, control chars, Windows device names (with or without extension), trailing dots/spaces — reject the mapping, never sanitize it into a different destination. Auto applies only under the configured local root; verify the destination component-wise and refuse symlink/junction/reparse points in the auto path and at the partial/final file; verify before creating, re-verify the real folder after creation, before open/write and before rename; never open/truncate a link before checking it. If path-based checks are used without handle-based opens, the residual local-race limitation will be stated in the handoff.
- Errors: unusable auto root, detected reparse point, folder creation failure or route persist failure → a clear task error. Never silently fall back to the root or `Other` (`Other` is only for names matching no rule). Keep the old partial; open no new destination when verification fails. Auto off keeps today's manual-destination behaviour.

## Implementation scope (files)

- `crates/core/src/category.rs` (new): default category table, classifier, mapping validation, shared preview helper for adapters.
- `crates/core/src/config.rs`: `auto_categorize` (default off) + category mapping settings, serde defaults, `apply_pair` keys.
- `crates/core/src/store/records.rs`: route metadata on `TaskRecord` with serde default (missing = legacy).
- `crates/core/src/engine/mod.rs`: enqueue snapshot in `add()`; new error variant is fatal (no retry loop on route errors).
- `crates/core/src/engine/task.rs`: lock step between probe and `build_plan`; component-wise reparse verification helpers.
- `crates/core/src/lib.rs`: module + exports.
- GUI: Add form intent tracking (edited/browse → explicit; cleared/reset → `None`), provisional preview line (marked provisional, creates no folder), Settings toggle for auto-categorize; `state.rs` wiring, `app.slint`, `views/add.slint`, `views/settings.slint`, `i18n.rs`; regenerate `slint_generated.rs`.
- CLI: settings keys flow through `apply_pair` automatically; the add path already passes `Some` only with its destination flag — unchanged.
- Tests: unit tests (classifier, mapping validation, settings/record serde compat) + loopback integration fixtures (Content-Disposition beats URL, final path + SHA-256, persist-before-claim failure, settings change after enqueue, legacy records untouched).

## Acceptance (from the contract)

Brief cases plus: enqueue paused → change root/rules → restart before probe (snapshot wins); explicit destination equal to the default (no auto-routing); persist failure before claim (no partial created); junction pointing outside the root (refused). Loopback fixture proves Content-Disposition precedence, the real final path and SHA-256. Partial path never changes across retry/restart; legacy tasks are never moved.

**Verification environment**: garen-pc (Windows 11 Pro, cargo 1.99.1) — `cargo test --workspace`, release build; pixel/screenshot QA of Add/Settings (EN/VI) is Darius's independent pass, NOT RUN by Garen.

**Next writers**: Darius (independent Windows verification), Zed (review of persist/claim ordering and error branches). No merge without the owner's consent; no tag/release/visibility change.
