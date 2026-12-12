# UDM 0.7.0 release infrastructure

Tag-driven, no manual uploads. Three lanes, all under `tools/`, all stdlib-only Python:

## Lanes

| Lane | Entry | Trigger |
|---|---|---|
| GitLab mirror | `tools/release-gitlab-mirror.py` (mirror), `tools/release-mirror-verify.py` (hash proof) | `.gitlab-ci.yml` `release` then `mirror-verify`, both manual on a `v*` tag pipeline |
| Store submit | `tools/store-submit-chrome.py`, `tools/store-submit-edge.py`, `tools/store-submit-amo.py` | by hand per store; dry run by default, real submit only behind `-Submit` |
| Changelog notes | `tools/changelog-tool.py` (+ `tools/test-changelog-tool.py`) | by hand or from the release flow via `-NotesFile`; notes are generated from the `CHANGELOG.md` / `CHANGELOG.vi.md` section, never hand-written per release |

No lane touches product crates. No PowerShell script touches changelog text.

## Mirror hash proof

After the mirror job publishes the GitLab asset set, `mirror-verify`
(manual, tag pipelines only) downloads that set from the GitLab package
registry and re-checks every file against the published `SHA256SUMS.txt`:

```text
python .\tools\release-mirror-verify.py -AssetsDir <dir>
```

Any missing file or hash mismatch fails loud and names the file. The same
tool proves the verification locally against scratch fixtures (see the
package DELIVERABLE.md); scratch artifacts are cleaned up afterwards and
no scratch tag ever touches GitHub.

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

## Changelog notes

```text
python tools/changelog-tool.py [-Version <x.y.z>] [-Out <dir>]
```

Default version is the first `## ` section of `CHANGELOG.md` (Unreleased).
Bullets sort into Changes / Fixes (`Thay đổi` / `Sửa lỗi`) by keyword rule
and are copied verbatim, so Vietnamese diacritics survive byte-for-byte.
Output files are strict-decoded UTF-8 after writing, and the VI draft must
contain non-ASCII characters or the run fails.
