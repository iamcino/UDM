# UDM 0.7.0 release infrastructure

Tag-driven, no manual uploads. Four lanes, all under `tools/`, all stdlib-only Python:

## Lanes

| Lane | Entry | Trigger |
|---|---|---|
| GitLab mirror | `tools/release-gitlab-mirror.py` (mirror), `tools/release-mirror-verify.py` (hash proof), `tools/test-release-mirror.py` (offline contract tests) | `.gitlab-ci.yml` `mirror-release` then `mirror-verify`, automatic on release and scratch tag pipelines |
| Store submit | `tools/store-submit-plan.py` (decision probe), `tools/store-submit.py` (unified submitter), `tools/test-store-submit.py` (offline contract tests) | `.github/workflows/store-submit.yml`, workflow dispatch only; dry run unless the dispatch explicitly sets `submit=true` |
| Changelog notes | `tools/changelog-tool.py` (+ `tools/test-changelog-tool.py`) | release flow when no `-NotesFile` is given, or by hand; notes are generated from the `CHANGELOG.md` / `CHANGELOG.vi.md` section, never hand-written per release |
| Update journey | `tools/test-update-journey.py` (offline contract + real Windows upgrade leg) | CI job `Automated update journey (previous release -> candidate)` on version/packaging/updater diffs; also `battery-nightly.yml` `windows-packaging` after the `/D` leg |

No lane touches product crates. No PowerShell script touches changelog text.

## Update journey

The automated update journey is the upgrade evidence for an ordinary
release: previous published GitHub release -> candidate setup, with
settings/queue sentinel preservation, native host manifest checks, a
bounded launch, and a negative verifier case. A manual upgrade journey is
required only when the diff touches the installer
(`packaging/windows/installer.nsi`, `packaging/windows/build.py`) or the
updater module (`crates/core/src/updater.rs`).

## Mirror automation

`mirror-release` runs automatically on `v*` release tags and waits for the
GitHub release to appear. Before any trust check or upload, every asset is
hashed locally and compared with the GitHub API `digest` field; a missing or
mismatched digest refuses the mirror by asset name. The release profile keeps
the existing SHA256SUMS, sidecar, Sigstore, Authenticode, alias composition,
and GitLab re-signing checks.

A rerun is idempotent: equal GitLab package hashes produce a verified no-op,
missing files or release links are repaired without touching existing notes,
and a file with different content is never overwritten. If a create or repair
run fails after an upload, rollback removes only the files uploaded by that
run and a release created by that run.

Scratch tags of the form `v0.0.0-scratch-YYYYMMDD[-suffix]` use a narrow
proof profile: the GitHub release must be a prerelease, the binary trust
chain is skipped, and the GitHub asset set is mirrored as-is. After the
automatic hash proof, `mirror-scratch-cleanup` starts after 15 minutes,
deletes the scratch release and registry package files, and prints the
404/zero-file proof. Cleanup refuses release tags.

The automatic job replaced the old manual `release` job after the scratch
pipeline proof went green. The fallback is a retry of `mirror-release`, which
is idempotent: it verifies equal files, repairs missing files or links, and
never overwrites differing content.

Scratch cleanup does not delete the scratch tag itself. On GitLab the tag is
protected and a maintainer must delete it through the web UI or API. On
GitHub a `v*` tag can be deleted only by the ruleset bypass App.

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

## Store submit

`tools/store-submit.py` is the single store lane for Chrome Web Store, Edge
Add-ons, and AMO:

```text
python tools/store-submit.py [-Base <ref>] [-Head <ref>] [-Files <a;b>]
                             [-Stores chrome,edge,amo] [-Submit]
                             [-PollMinutes 10] [-Out <dir>]
                             [-PatchNotesPlan <plan.json>]
```

Detection is shared with the notes lane through `tools/extension_change.py`.
An app-only change prints one skipped line per store and `0 store submits`,
loads no keys, and makes zero network calls. An extension change builds the
packager outputs, validates the Chromium zip and Firefox XPI manifests, then
handles each store independently: keys, auth check, current-version compare,
and either a dry-run report or upload, publish, and bounded status polling.

Each store ends in exactly one status line:

- `submitted (<extension version>, <store state>)`
- `already-current (store has <version>)`
- `dry-run-ready (would submit <extension version>, store has <version>)`
- `refused [<class>] <reason>`
- `skipped - app-only release (0 submits)`

Refusal classes are `auth`, `quota`, `review`, `package`, `transport`, and
`notes` (patch-notes plan missing or invalid; see docs/store/RUNBOOK.md).
The same statuses are written to `<Out>/store-status.json`. The exit code is
1 when any store refused, after all selected stores have been reported.
Without `-Submit` no upload or publish endpoint is called.

Version comparison is numeric dotted comparison. A newer store version is a
stale-package refusal; an equal version is already current. A Chrome pending
submission carrying the same version is also already current.

### Store keys (names only, never values)

Environment values win first. If an environment value is absent, the lane
tries the DPAPI escrow file in `UDM_STORE_ESCROW_DIR` (default
`~/.store-keys`): `chrome.json.dpapi`, `edge.json.dpapi`, or
`amo.json.dpapi`. Escrow is Windows-only DPAPI. Missing environment values
plus missing or unreadable escrow refuse as `auth`, naming only key names,
the escrow file, and the OS reason. Values are never printed or written to
status JSON.

| Store | Environment names | Escrow fields |
|---|---|---|
| Chrome Web Store | `CWS_CLIENT_ID`, `CWS_CLIENT_SECRET`, `CWS_REFRESH_TOKEN`, `CWS_PUBLISHER_ID`, `CWS_EXTENSION_ID` | `client_id`, `client_secret`, `refresh_token`, `publisher_id`, `item_id` |
| Edge Add-ons | `EDGE_CLIENT_ID`, `EDGE_API_KEY`, `EDGE_PRODUCT_ID` | `client_id`, `api_key`, `product_guid` |
| AMO | `AMO_API_KEY`, `AMO_API_SECRET`, `AMO_ADDON_ID_OR_SLUG` | `issuer`, `secret`, `addon_id` |

The non-secret public IDs have defaults when absent: Chrome publisher
`68316422-7b95-43ac-9a7d-a0325fe06f9e`, Chrome item
`alcngbbggbcbjkbhlmampinlcioihcmm`, Edge CRX ID
`icddgiofbkoggmmpbjobhhlgkklhdneh` (`EDGE_CRX_ID` can override it), and AMO
add-on `udm-integration@cino.pw`.

`.github/workflows/store-submit.yml` is workflow-dispatch only in the
`store-submit` environment. It maps the eleven secret names above from
GitHub secrets, always uploads `store-status.json` as a seven-day artifact,
and is a dry run unless a Cino-ordered dispatch sets `submit=true`.

The GitHub Environment `store-submit` must carry the eleven secrets
(`CWS_CLIENT_ID`, `CWS_CLIENT_SECRET`, `CWS_REFRESH_TOKEN`,
`CWS_PUBLISHER_ID`, `CWS_EXTENSION_ID`, `EDGE_CLIENT_ID`, `EDGE_API_KEY`,
`EDGE_PRODUCT_ID`, `AMO_API_KEY`, `AMO_API_SECRET`, `AMO_ADDON_ID_OR_SLUG`)
and Cino as required reviewer, so a `submit=true` dispatch cannot run
without Cino's approval; the environment does not exist yet and creating it
is an owner action.

## Extension decoupling (AC5)

The extension keeps its own release version (`extension/manifest.json`
`version`), read independently from the app version (workspace
`Cargo.toml`). `tools/extension_change.py` is the shared detector. The
default base is the newest reachable `v*` release tag, with `HEAD~1` as the
fallback; an explicit file list can override git for offline fixture use.

`store-submit-plan.py` remains the small decision probe:

```text
python tools/store-submit-plan.py [-Base <ref>] [-Head <ref>] [-Files <a;b;...>]
```

App-only change: prints `0 store submits`. Extension change: prints one plan
for all three stores keyed by the extension version, never by the app
version.

## Changelog notes

```text
python tools/changelog-tool.py [-Version <x.y.z>] [-Out <dir>] [-Base <ref>]
                               [-Head <ref>] [-Files <a;b>] [-ExtensionVersion <e.v>]
```

New changelog sections use explicit categories:

- English: `### Changed` and/or `### Fixed`
- Vietnamese: `### Thay đổi` and/or `### Sửa lỗi`

A bullet before the first category, or any other `###` title, fails loud and
is named. Existing flat sections are legacy input and are never rewritten:
the English bullet is classified by the keyword rule and the Vietnamese
bullet at the same index receives the same category, with a loud failure on
count mismatch. Legacy runs print `legacy flat section (keyword
classification)`.

The tool writes the two compatibility drafts plus the release payload:

- `release-notes-<v>.en.md`
- `release-notes-<v>.vi.md`
- `release-notes-<v>.md` (combined: Vietnamese primary, `---`, then the
  English mirror)

The combined file is gate-checked before success: NFC Unicode, Vietnamese
diacritics on every Vietnamese bullet, ASCII-stripped trap-word refusal,
strict UTF-8 round trip, no replacement characters or mojibake markers,
English mirror presence and per-category count parity, extension mention
exactly when detection says the extension changed, and byte-exact two-way
reconciliation of parsed notes against the source bullets.

Extension detection comes from `extension_change.py`. `-ExtensionVersion` is
only an assertion now: it is red on an app-only change and red when it
differs from `extension/manifest.json`. When the extension changed, both
languages gain the Extension / Tiện ích section naming the manifest version;
otherwise no extension version appears. The release flow composes and checks
the same combined notes when no `-NotesFile` is given, then appends the
existing signing and SHA256SUMS paragraph.
