# Browser store preparation

Prepare now, submit 0.6.2 after hotfix close. This directory is a submission packet, not a claim that the extension is accepted by stores.

| Unit | Deliverable |
|---|---|
| S1 | [Compliance audit, permission text and form mapping](COMPLIANCE.md) |
| S2 | [English privacy](PRIVACY.en.md), [Vietnamese privacy](PRIVACY.vi.md), [unpublished capture delta](CAPTURE-0.7-DRAFT.md) |
| S3 | [EN/VI listing copy](LISTINGS.md), [asset plan](ASSETS.md) |
| S4 | [Packaging script](../../tools/package-extension.py), [CLI reproduction checks](../../tools/test-package-extension.py) |
| S5 | [Owner/coordinator submission runbook](RUNBOOK.md) |

Packaging (Python 3.11+, no external dependencies):

```text
python tools/test-package-extension.py
python tools/package-extension.py --out dist/extension-store
```

The Chromium ZIP serves Chrome and Edge. Firefox has an unsigned XPI plus a separate AMO source ZIP containing BUILD.md. Version comes from extension/manifest.json (the single source of truth for the extension version, independent of the app's Cargo.toml version); manifest.firefox.json must carry the same version or packaging refuses (EXT_VERSION_MISMATCH); sources are not edited. Fixed archive metadata, sorted entries, uncompressed ZIP storage and LF-normalized UTF-8 text make reruns reproducible. No tests/dev files or native binaries go in installable archives.

Blocking submission gaps and their responsible next owner are named in the audit. In particular, do not substitute "no data" for local native-app transfers, assume storage holds settings only, or claim cookie/Authorization support in the 0.6.2 listing. Missing final screenshots and account/host identities are expected preparation dependencies.

Local evidence for this dispatch lives in `C:/projects/udm-store-prep/PROGRESS.md` with exact commit, pipeline, archive hashes and pending coordinator spot-check. Generated artifacts remain outside tracked source. No changelog or release notes were changed.
