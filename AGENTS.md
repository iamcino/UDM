# agents.md — working conventions for agents in this workspace

This file defines how multiple agents (sandbox session agents, the
Windows-side reviewer agent, future maintainers) collaborate on the UDM
(Universal Download Manager) codebase without stepping on each other.
User override (2026-11-04): temporarily track agent Markdown in the private repo. Read AGENT_START_HERE.md and PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md.

## 1. Sources of truth

1. **The git repo** (`quget/`, renamed `udm/`, branch `main`) — code, docs,
   packaging. Every behavioural change lands here as a commit.
2. **`dev-log.md`** (repo root; canonical while private) — chronological engineering journal.
   Append an entry for every session that changes behaviour or fixes a bug.
3. **`note_for_agents.md`** (repo root; canonical while private) — *private* handoff notes:
   environment recipes, pending verifications, compatibility maps. Temporarily
   tracked while private; remove before public. Never quote into public release notes.
4. The user's messages override everything above.

## 2. Ownership & handoff

- One agent owns the working tree at a time. Before starting, run
  `git status` — if it is dirty with someone else's in-flight work, finish or
  stash it deliberately and say so in the commit message body.
- End-of-session checklist (the "leave the kitchen clean" rule):
  1. tests green (`cargo test -p usagi`), headless GUI screenshot reviewed;
  2. Windows cross-build exit 0 when engine/GUI code changed;
  3. deliverables refreshed in `udm-artifacts/`;
  4. `dev-log.md` entry appended;
  5. `note_for_agents.md` updated (state, open items, requested verifications);
  6. working tree committed or explicitly left dirty with a reason.
- Agents that can run real Windows (e.g. "darius") own §3 of
  `note_for_agents.md`: execute the listed scenarios, append dated results,
  and fix only what they can verify — otherwise report back instead of
  guessing.

## 3. Commit & branch conventions

- `main` stays releasable; small focused commits; imperative subject with
  scope: `fix(engine,gui): ...`, `chore: ...`, `docs: ...`.
- Commit bodies explain *why* (the sandbox/user context), not just *what*.
- Private Markdown is temporarily allowed by the user; keep it in the cleanup manifest.
- Never commit: `target/`,
  `dist/`, sandbox scratch (`/tmp` recipes belong in notes, not the repo).
- Temporary build-profile hacks for the 1 GB sandbox may enter the tree only
  with an explanatory comment and only when they also help real CI
  (e.g. `[profile.dev.package.udm-gui] codegen-units = 1024`).

## 4. Build & verification protocol

- Linux sandbox: follow the memory recipe in `note_for_agents.md` §4
  (jobs=1, jemalloc preload, `MALLOC_CONF`, OOM fallback script).
- Any `.slint` change ⇒ regenerate `crates/gui/src/slint_generated.rs`
  (driver binary or `packaging/regenerate-slint.sh`) before building with
  `--no-default-features`.
- Any UI change ⇒ headless Xvfb run + screenshot, and actually LOOK at the
  screenshot (read_file the PNG). Pixel-eyeballing caught three layout bugs
  that compiled fine.
- Any engine change ⇒ `cargo test -p usagi` (50+3 tests) plus a CLI
  end-to-end download with checksum verification.
- Any Windows-affecting change (build.rs, manifest, resources, linker args)
  ⇒ full `packaging/cross/build-windows.sh` run; check the exe with `file`
  and `strings` for the expected markers.
- Seeded-DB UI testing: create tasks via `udm-cli` (completed/paused/failed),
  then point the GUI at that data dir. Do not attempt synthetic typing —
  `xdotool type` never reaches Slint TextInputs under Xvfb.

## 5. Code style & product invariants

- Rust: idiomatic, `thiserror` errors, `tracing` logs; no `unwrap()` outside
  tests; comments explain *why*, especially around Windows/Slint quirks.
- Slint 1.18.1 traps (learned the hard way): hidden (`visible: false`) children
  keep their layout slot — use `if` conditionals or collapse `width`;
  conditional elements cannot carry names and ignore `horizontal-stretch`;
  `ListView` has no `spacing` property.
- Product invariants (non-negotiable): no telemetry of any kind; no admin
  rights, no services; all data under the user's own dirs
  (portable marker or `%LOCALAPPDATA%`); offline-first; HTTP/3 via quinn+h3
  with graceful HTTP/2→1.1 fallback; panic paths must leave breadcrumbs in
  the log (the GUI has no console).
- Branding: product name **Universal Download Manager (UDM)**; UI brand string
  `UDM`; rabbit icon in `crates/gui/assets/`; tone = quick, lively,
  greedy-for-connections, never gives up.

## 6. Naming map (post-rename)

Owner naming update 2026-11-07: product **Universal Download Manager (UDM)**,
short form **UDM** (or `udm` in technical identifiers), desktop binary `udm`,
CLI binary `udm-cli`. The upgraded core engine is **Usagi** (`usagi` in technical
identifiers). Use these names in software documentation. The engine package was renamed to `usagi` on 2026-11-09 (see dev-log).

crates `usagi` (in `crates/core`), `udm-gui`, `udm-cli`; bins `udm`, `udm-cli`; db `udm.redb`;
log `logs/udm.log`; env `UDM_PORTABLE`, `UDM_DATA_DIR`, `UDM_DOWNLOAD_DIR`,
`UDM_EMBED_RC`; marker `udm.portable`. Legacy `quget*` equivalents are
accepted as fallbacks (see `paths.rs`) — do not "clean them up" while users
still upgrade from 0.1.0-quget installs.

## 7. Owner scope update (2026-11-05)
Owner requests further features/fixes before release. See review-artifacts/pre-release-expansion-plan-2026-11-05.md. Browser auto capture is enabled when extension is enabled, with exclusions. Registry is a narrow disclosed user-level exception for installer/uninstaller and opt-in browser Native Messaging host registration; no HKLM/admin/services/Windows configuration changes, no silent portable registration. Runtime downloads still have no telemetry. Update (2026-11-12): the engine contains an authenticated updater (fetch, verify, stage, apply, rotation and revocation records). No GUI control and no CLI command other than `udm-cli update pin` invokes it, and `pin` does not use the network. The privacy documents in this slice say that. User-facing check and apply remain a later package. Existing privacy promises must change alongside corresponding implementation. Owner update 2026-11-09: tags and releases happen only through tools/release-gitlab.ps1 on the GitLab snapshot (after tools/publish-gitlab-snapshot.ps1), signed with the pinned UDM certificate, and only with the owner's explicit approval for each release. Public cleanup of this private repository (history, visibility) is still not authorized.

Owner addendum 2026-11-05: Start with Windows is now requested as an opt-in per-user logon setting, with disclosure/removal; user-level startup registration is added to the narrow exception for that feature only. Do not write it or enable it until implementation/settings approval. No HKLM, scheduled tasks/services, forced startup re-enable or changes to Windows security/privacy settings. Owner is waiting for Qwen and collecting additions; do not start new feature code from a research packet alone.

Capability update 2026-11-05: owner plans a Windows VM for Garen. Do not permanently label Garen GitHub-only after preflight proves local Windows/cargo/GUI access. Garen may run own builds/tests and implement assigned packages; Darius remains independent reviewer, Codex retains architecture/integration and critical engine/IPC/updater ownership. One source writer and explicit handoff still apply; planned VM is not a PASS or proof access exists. Current dispatch: review-artifacts/agent-work-dispatch-windows-vm-2026-11-05.md.

Naming update 2026-11-06. Use Zed for the architecture and integration agent previously named Codex. Historical notes and filenames retain their original names.
