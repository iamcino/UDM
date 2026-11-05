# Garen — Slint 1.18.1 candidate proposal (Phase 3)

Date: 2026-11-05. Baseline: main `03e730e` (after PR #3/#4 merges).
Candidate branch: `garen/slint-1.18-candidate`, commit `2ea3a91`.
Status: **evaluation candidate only.** Adoption is a separate owner
decision after the parity evidence below exists. This document follows
the pre-migration checklist in
[Codex's disposition](codex-slint-evidence-disposition-2026-11-04.md).

## What the candidate changes (and nothing else)

- `crates/gui/Cargo.toml`: `slint` `=1.6.0` → `=1.18.1` (exact pin — the
  Phase 2 pass showed the resolver drifting to 1.18.x on its own when the
  pin was a range); runtime feature `compat-1-2` → `compat-1-18`;
  `slint-build` `=1.6.0` → `=1.18.1`, defaults left on as today.
- `Cargo.toml` (workspace): `rust-version` `1.85` → `1.92`.
- NOT touched on purpose: `Cargo.lock` (first local candidate build
  updates it), `slint_generated.rs` (must be regenerated with the 1.18
  compiler), all `.slint` sources, all Rust sources, edition (stays 2021).

Rollback is atomic by construction: abandoning the branch reverts
everything; if adopted and later reverted, restore the two `=1.6.0`
pins + `compat-1-2` + `rust-version 1.85`, regenerate with 1.6 and
restore the lock, as one commit set.

## Checklist evidence

1. **Toolchain / MSRV.** Upstream v1.18.1 workspace manifest declares
   `rust-version = "1.92"` (source-verified at the tag). CI uses
   `dtolnay/rust-toolchain@stable`, so CI is fine. Darius's local
   toolchain must be ≥ 1.92 — check item C1 below.
2. **API inventory at baseline.** Rust side: `slint::include_modules!`,
   `VecModel`/`ModelRc`, `Weak`/`as_weak`/`upgrade`,
   `Timer`/`TimerMode::Repeated`, `invoke_from_event_loop`,
   `quit_event_loop` (already handled as `Result`, fixed in Phase 2),
   `window().show()/hide()/set_size`, `LogicalSize`, generated
   `invoke_*`/`set_*`/`get_*` accessors, custom `I18n` global with an
   `on_translate` callback (no `@tr`/gettext anywhere). `.slint` side:
   39 imports / 20 exports, 68 callbacks, 51 in-out properties,
   2 globals, `PopupWindow` ×1, `FocusScope` ×1,
   `event.modifiers` ×3, `Key.Escape` ×2, `@image-url` ×2, fluent style,
   cino-ui imported through the `index-compat.slint` library path
   exactly as Codex described (the entry file does not select a
   runtime; the dependency graph does). Build side (`build.rs`):
   `compile_with_config` + `CompilerConfiguration`
   (`with_library_paths`, `EmbedResourcesKind::EmbedFiles`,
   `with_style("fluent")`) — all still present in 1.18. No API in use
   is known-removed; the expected churn is the generated file, not
   hand-written code.
3. **Tray.** Not a migration driver: the tray already works on 1.6 via
   `tray-icon` (Phase 2, Darius PASS). Upstream 1.18.1 adds a
   `system-tray` feature (in its default set) — deliberately **not**
   enabled in this candidate. A native-tray spike can be proposed
   separately after adoption; it is not part of this evaluation.
4. **Feature sets (deliberate, per the disposition).** Runtime:
   `std`, `compat-1-18`, `backend-winit`, `renderer-software`;
   default-features off. `compat-1-2` still exists upstream and implies
   `compat-1-18`, but also references linuxkms optional deps, so the
   candidate uses `compat-1-18` directly (the mandatory marker for
   1.18). Build crate: defaults on (`compat-1-18` +
   `renderer-software`), matching today's effective configuration.
   Note a pre-existing mismatch found during inventory: the comment
   above `slint-build` in `crates/gui/Cargo.toml` says
   default-features=false keeps the compiler lean, but the declaration
   itself never disabled defaults — behaviour is unchanged by this
   candidate; fixing the comment is cosmetic and left out.
5. **Parity checks / A-B workload.** Defined as the Darius checklist
   below (section C of the handoff note), following Codex's rule:
   common workloads only (window/minimized, data, renderer, equivalent
   tasks); the tray counts as parity acceptance because it exists at
   baseline. No invented tray-vs-no-tray comparison.
6. **License.** Upstream tag manifest: `GPL-3.0-only OR
   LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0`.
   UDM effectively ships under the royalty-free terms, which carry an
   attribution duty (a "Made with Slint"-style notice). The current
   About page lists the tech stack ("Rust + Slint UI + redb storage")
   but has no explicit attribution notice. Flagged for the owner /
   Phase 4 — not changed in this candidate, and no legal conclusion is
   drawn here beyond "verify the exact royalty-free terms before the
   first public release".

## Darius candidate check pass (single pass, report once)

On `garen/slint-1.18-candidate`:

- C1. `rustc --version` — must be ≥ 1.92; report the actual version.
- C2. First build updates `Cargo.lock` to Slint 1.18.1 — commit the lock
  on the candidate branch. Then `cargo check -p udm-gui --features
  slint-compile` and, after C3, `--no-default-features`.
- C3. Regenerate `slint_generated.rs` with the 1.18 compiler; commit it
  on the candidate branch and report the size/line drift vs the 1.6
  file (informational).
- C4. `cargo test --workspace --no-default-features` (expect core 74 +
  GUI 2, plus any growth since).
- C5. A/B against a release build of main `03e730e`, same machine:
  startup-to-first-window (3 runs), idle RAM after 60 s, one loopback
  download of a fixed file end-to-end (time + peak RAM),
  minimise/restore + resize feel. Report numbers, not adjectives.
- C6. Visual parity: one dark/100% screenshot session, EN + VI, all
  four views, compared against the baseline look; flag any layout or
  font-rendering change.
- C7. Tray regression: icon, menu labels, Show/Hide, Pause/Resume all,
  Exit, Explorer-restart recovery — same script as the Phase 2 pass.
- C8. PE headers on the candidate release build: 8 MB stack reserve,
  Common-Controls 6.0, `asInvoker` (build.rs link args must survive).
- Report once in a review-artifacts file on the candidate branch,
  PASS/FAIL per item. Adoption (merge) is Cino's decision after that.

NOT RUN by Garen: every build/runtime item above (GitHub-only side).
If C2/C3 hit a wall that needs source changes beyond regeneration
(e.g. a removed API in hand-written code), stop and report instead of
redesigning — that outcome is itself candidate evidence.
