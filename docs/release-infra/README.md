# UDM 0.7.0 release infrastructure

Tag-driven, no manual uploads. Three lanes, all under `tools/`, all stdlib-only Python:

## Lanes

| Lane | Entry | Trigger |
|---|---|---|
| GitLab mirror | `tools/release-gitlab-mirror.py` (mirror), `tools/release-mirror-verify.py` (hash proof), `tools/test-release-mirror.py` (offline contract tests) | `.gitlab-ci.yml` `mirror-release` then `mirror-verify`, automatic on release and scratch tag pipelines; manual `release` remains the fallback |
| Store submit | `tools/store-submit-plan.py` (gate), then `tools/store-submit-chrome.py`, `tools/store-submit-edge.py`, `tools/store-submit-amo.py` | `store-submit-plan.py` decides first: app-only change means 0 submits and the release stops there; an extension change yields one extension-release plan (all three stores, keyed by the extension version), executed by hand per store; dry run by default, real submit only behind `-Submit` |
| Changelog notes | `tools/changelog-tool.py` (+ `tools/test-changelog-tool.py`) | by hand or from the release flow via `-NotesFile`; notes are generated from the `CHANGELOG.md` / `CHANGELOG.vi.md` section, never hand-written per release |

No lane touches product crates. No PowerShell script touches changelog text.

## Mirror automation

`mirror-release` runs automatically on `v*` release tags and waits for the
GitHub release to appear. Before any trust check or upload, every asset is
hashed locally and compared with the GitHub API `digest` field; a missing or
mismatched digest refuses the mirror by asset name. The release profile keeps
the existing SHA256SUMS, sidecar, Sigstore, Authenticode, alias composition,
and GitLab re-signing checks.

A rerun is idempotent: equal GitLab package hashes produce a verified no-op,
missing files are repaired without touching the existing notes, and a file
with different content is never overwritten. If a create or repair run fails
after an upload, rollback removes only the files uploaded by that run and a
release created by that run.

Scratch tags of the form `v0.0.0-scratch-YYYYMMDD[-suffix]` use a narrow
proof profile: the GitHub release must be a prerelease, the binary trust
chain is skipped, and the GitHub asset set is mirrored as-is. After the
automatic hash proof, `mirror-scratch-cleanup` starts after 15 minutes,
deletes the scratch release and package files, and prints the 404/zero-file
proof. Cleanup refuses release tags. The manual `release` job remains present
as the fallback until the scratch proof is green.

## Mirror hash proof

After the mirror job publishes the GitLab asset set, `mirror-verify`
(automatic on tag pipelines) downloads that set from the GitLab package
registry and re-checks every file against the published `SHA256SUMS.txt`:

```text
python .\tools\release-mirror-verify.py -AssetsDir <dir>
```

Any missing file or hash mismatch fails loud and names the file. The same
tool proves the verification locally against scratch fixtures (see the
package DELIVERABLE.md); scratch mirror artifacts are cleaned up afterwards
on GitLab.

## Store submit keys (names only, never values)

Values live outside the repo and are read from the environment at submit
time only. A `-Submit` run with a missing key stops and names the key.

| Store | Keys (env names) | Source / rotation |
|---|---|---|
| Chrome Web Store | `CWS_CLIENT_ID`, `CWS_CLIENT_SECRET`, `CWS_REFRESH_TOKEN`, `CWS_EXTENSION_ID` | Google Cloud Console OAuth client + Web Store item ID; owner creates, owner rotates. Refresh token: watch for revocation (password change / consent revoke breaks it). |
| Edge Add-ons | `EDGE_PRODUCT_ID`, `EDGE_API_KEY` | Partner Center product ID + publish API key; owner creates, owner rotates on leak or staff change. |
| AMO | `AMO_API_KEY`, `AMO_API_SECRET`, `AMO_ADDON_ID_OR_SLUG` | AMO Developer Hub API credentials + add-on slug; owner creates, owner rotates. |

Escrow: owner password manager holds the live values; GitHub `store-submit`
Environment holds them as secrets for attended runs; this repo and its logs
never carry values. Expiry watch: calendar reminder owned by Cino, checked
before each release; a dry run (`-Submit` omitted) always works without keys.

## Extension decoupling (AC5)

The extension keeps its own release version (`extension/manifest.json`
`version`), read independently from the app version (workspace
`Cargo.toml`). `store-submit-plan.py` compares the two and gates on the
changed paths:

```text
python tools/store-submit-plan.py [-Base <ref>] [-Head <ref>] [-Files <a;b;...>]
```

App-only change: prints `0 store submits`, and the release must not
resubmit the extension and must not name an extension version in the
notes. Extension change: prints one plan (all three stores) keyed by the
extension version, released separately from the app release. Never
bundled: no app-release flow invokes a store submit.

## Changelog notes

```text
python tools/changelog-tool.py [-Version <x.y.z>] [-Out <dir>] [-ExtensionVersion <e.v>]
```

Default version is the first `## ` section of `CHANGELOG.md` (Unreleased).
Bullets sort into Changes / Fixes (`Thay đổi` / `Sửa lỗi`) by keyword rule
and are copied verbatim, so Vietnamese diacritics survive byte-for-byte.
Output files are strict-decoded UTF-8 after writing, and the VI draft must
contain non-ASCII characters or the run fails. `-ExtensionVersion` is
passed only when the extension changed in that release: the drafts then
gain an Extension / Tiện ích section naming that version, otherwise the
extension version is omitted entirely. Proven by
`tools/test-extension-decoupling.py`.
