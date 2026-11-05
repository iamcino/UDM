# User-provided skill snapshot

Private source snapshot from app-release-installer.zip. User requested new work before release; ship steps do not authorize release now. See UDM contract for main/no-admin/Registry/trust adaptations.

---
name: app-release-installer
description: Release a Windows desktop app (Rust) on GitHub with an Inno Setup installer, portable zip, bare exe and SHA256SUMS, bilingual EN+VI changelog/release notes, optional Authenticode signing and an in-app updater that reads releases/latest (distilled from Yeager). Use when setting up or running a release.
---

# Release a Windows app with an installer (Yeager style)

Distilled from Yeager (Rust workspace, Inno Setup, GitHub Actions on
`windows-2022`, softprops/action-gh-release). The procedure ports to any
Windows app; the templates in `references/` assume Rust + Cargo.

## The idea in one paragraph

The version lives in exactly one place, `Cargo.toml`. The exe's VERSIONINFO,
the installer, the tag and the release name are all derived from it, and CI
refuses a tag that disagrees. The release notes are not written separately:
they are this version's section of `CHANGELOG.md` and `CHANGELOG.vi.md`,
copied verbatim by CI (English, then `## Tiếng Việt`). CI builds, signs,
packs the installer and the portable zip, hashes everything LAST into
`SHA256SUMS.txt`, and publishes. The app updates itself by following the
`releases/latest` redirect, downloading the bare `app.exe` and checking it
against `SHA256SUMS.txt`, so every release must carry those two files and
must be marked Latest.

## "Release" means all of this (do it without being reminded)

1. **Check first.** Everything for the release is merged to `master`. Fetch,
   look at open PRs/branches so you don't collide with other work.
2. **Pick the version** (SemVer: fix = patch, feature = minor, breaking =
   major). Branch `release-<version>` from `origin/master`.
3. **Bump everywhere**: `Cargo.toml` version, `Cargo.lock` (via `cargo check`),
   `installer/setup.iss` default `AppVersion`, any other hardcoded copy
   (`git grep <old>`).
4. **Changelogs = release notes.** Move `[Unreleased]` into
   `## [<version>] - <YYYY-MM-DD>` in BOTH `CHANGELOG.md` and
   `CHANGELOG.vi.md`, leave an empty `[Unreleased]`, add the tag link at the
   bottom of both. Written for end users. See `references/changelog-templates.md`.
5. **CI-equivalent tests**: run the exact Test command from the workflow
   (`cargo test --locked --workspace ...`) plus `cargo check --workspace`.
   Any failure blocks the release unless it is a known local-only one.
6. **Ship**: commit `Release <version>`, fast-forward `master` (through a PR
   if master is protected), tag `v<version>` (annotated) on that commit and
   push it. If tag pushes are refused, run the Release workflow on master
   with `publish=true`, which creates the tag itself.
7. **Verify**: the run is green; the release lists installer, portable zip,
   `app.exe`, `SHA256SUMS.txt`, LICENSE, THIRD-PARTY-NOTICES (and signature
   files if signing); it is marked Latest; the body has both languages;
   `sha256sum -c` passes; an older copy updates in-app.
8. **Report and log**: send the release link, and record what shipped
   (commit, tag, run link) in the project's hand-off notes/memory.

Full tick-list and the pitfalls Yeager hit: `references/checklist.md`.

## Files in this skill

| File | What it is |
|---|---|
| `references/release.yml` | GitHub Actions workflow: version check, test, build, sign, installer, portable zip, SHA256SUMS, bilingual notes, publish |
| `references/setup.iss` | Inno Setup script: version from CI, fixed AppId, MinVersion, uninstall cleanup, updater leftovers |
| `references/build.ps1` | Builds the release exe into `dist\` (only what ships) |
| `references/build.rs` | Embeds icon, manifest and VERSIONINFO from the Cargo version (pre-release safe) |
| `references/updater.rs` | In-app updater: `releases/latest` redirect, SHA-256 check, rename-swap of the running exe, registry DisplayVersion |
| `references/signing/*.ps1` | Authenticode with a pinned self-signed cert: `new-cert`, `sign`, `verify`, `ci-secrets`, `trust-dev` |
| `references/changelog-templates.md` | EN + VI changelog skeletons, section names, writing rules, parity check |
| `references/checklist.md` | Release tick-list + pitfalls table |

## Setting it up in a new project

1. **Names.** Pick the display name (`APP`), exe name (`app.exe`) and
   `OWNER/REPO`, and replace them in every template.
2. **Version source.** Use `[workspace.package] version` and
   `version.workspace = true` in each crate. Copy `build.rs` into the app
   crate (`embed-resource` in build-dependencies) so the exe shows the version.
3. **Installer.** Copy `setup.iss` to `installer/`. Generate ONE GUID for
   `AppId` and never change it. Set `MinVersion` to the real minimum of the
   APIs you call. If the app changes Windows settings, give it a `--cleanup`
   flag that undoes them and keep the `[UninstallRun]` lines; otherwise drop them.
4. **Build + workflow.** Copy `build.ps1` to the repo root and `release.yml`
   to `.github/workflows/`. Exclude non-shipped crates from Test and keep
   their binaries out of `dist\` (Yeager ships only the GUI exe).
5. **Changelogs.** Create `CHANGELOG.md` and `CHANGELOG.vi.md` from the
   templates. The CI section extractor matches `## [<version>]`.
6. **Updater (optional but recommended).** Port `updater.rs`: set the three
   URLs, `EXE_NAME`, and the uninstall registry key (`{AppId}_is1`). On start,
   call `finish_previous_update(updated)`; after the user agrees, call
   `download_and_install(version)` off the UI thread, undo system changes,
   then `restart(path, ...)` and exit. Requirements it puts on every release:
   bare `app.exe` + `SHA256SUMS.txt` in the assets, release marked Latest,
   repository public, tags `vX.Y.Z` with no suffix for stable releases.
7. **Signing (optional).** Copy `references/signing/` to `tools/signing/`.
   On Windows: `new-cert.ps1 -ProjectName APP` (commits only the public
   `docs/signing/APP-codesign.cer`; `.signing/` must be in `.gitignore`), then
   `ci-secrets.ps1` to paste `CODESIGN_PFX_BASE64`, `CODESIGN_PFX_PASSWORD`
   (secrets) and `CODESIGN_EXPECTED_THUMBPRINT` (variable) into the repo.
   A self-signed cert proves "same publisher as last time" and integrity; it
   does not remove SmartScreen warnings. Say so in the README.
8. **Dry run.** Run the workflow by hand with publish=false and install the
   artifact on a clean Windows (Sandbox/VM) before the first real tag.

## Rules that keep it trustworthy

- One version source; CI checks the tag against it.
- Sign first, hash last; LF line endings, `<hash>  <name>` format.
- Ship only what end users need. Internal or advanced CLI tools are not
  released unless decided explicitly; keep them out of `dist\`, the
  installer and the checksums.
- Pre-releases (`1.2.0-rc1`) are never Latest, so the updater skips them.
- Release only when the owner asks ("release" is the go-ahead for the whole
  procedure). Never on your own initiative: people download it immediately.
- User-facing wording in changelogs follows the project's wording rules.
