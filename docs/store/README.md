# UDM browser extension - store documentation

See the [0.7.0 store snapshot](COMPLIANCE.md#store-snapshot) before preparing an update.

| Unit | Deliverable |
|---|---|
| S1 | [Compliance audit, permission text and form mapping](COMPLIANCE.md) |
| S2 | [English privacy](PRIVACY.en.md), [Vietnamese privacy](PRIVACY.vi.md) |
| S3 | [EN/VI listing copy](LISTINGS.md), [asset plan](ASSETS.md) |
| S4 | [Packaging script](../../tools/package-extension.py), [CLI reproduction checks](../../tools/test-package-extension.py) |
| S5 | [Owner/coordinator submission runbook](RUNBOOK.md) |

Packaging (Python 3.11+, no external dependencies):

```text
python tools/test-package-extension.py
python tools/package-extension.py --out dist/extension-store
```

The Chromium ZIP serves Chrome and Edge. Firefox has an unsigned XPI plus a separate AMO source ZIP containing BUILD.md. Version comes from extension/manifest.json (the single source of truth for the extension version, independent of the app's Cargo.toml version); manifest.firefox.json must carry the same version or packaging refuses (EXT_VERSION_MISMATCH); sources are not edited. Fixed archive metadata, sorted entries, uncompressed ZIP storage and LF-normalized UTF-8 text make reruns reproducible. No tests/dev files or native binaries go in installable archives.

Check both policies against the next package before submission.
