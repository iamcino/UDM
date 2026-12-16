#!/usr/bin/env python3
# Verifies a mirrored release asset set against its SHA256SUMS manifest.
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
#
# Second-opinion lane for the GitLab mirror leg: after
# tools/release-gitlab-mirror.py composes the GitLab asset set (GitHub
# binaries, SHA256SUMS.txt and its bundle byte-for-byte, plus the
# lowercase zip twin covered by its own sidecar),
# this tool re-checks that every file listed in the manifest is present
# and byte-identical (sha256), and fails loud otherwise. Also used
# standalone to prove the verification against scratch fixtures.
#
# Usage: release-mirror-verify.py -AssetsDir <dir> [-Manifest <file>]
import hashlib
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from pscli import parse_ps_args, exit_with_error

USAGE = "Usage: release-mirror-verify.py -AssetsDir <dir> [-Manifest <file>]"


def sha256_file(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(65536), b""):
            digest.update(chunk)
    return digest.hexdigest()


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        sys.stdout.reconfigure(encoding="utf-8")
    except Exception:
        pass
    try:
        args = parse_ps_args(argv, {"AssetsDir": "", "Manifest": ""},
                             mandatory=("AssetsDir",), usage=USAGE)
        assets = Path(args["AssetsDir"])
        if not assets.is_dir():
            raise RuntimeError(f"asset directory not found: {assets}")
        manifest = Path(args["Manifest"]) if args["Manifest"] else assets / "SHA256SUMS.txt"
        if not manifest.is_file():
            raise RuntimeError(f"manifest not found: {manifest} (the mirror never publishes without SHA256SUMS.txt)")
        entries = []
        for line in manifest.read_text(encoding="utf-8").splitlines():
            if not line.strip():
                continue
            parts = line.split(None, 1)
            if len(parts) != 2:
                raise RuntimeError(f"malformed manifest line: {line!r}")
            entries.append((parts[0].lower(), parts[1].strip()))
        if not entries:
            raise RuntimeError(f"manifest lists no files: {manifest}")
        print(f"mirror-verify: {len(entries)} file(s) in {manifest.name}")
        print(f"{'file':40} {'expected':12} {'actual':12} result")
        failures = []
        for expected, name in entries:
            path = assets / name
            if not path.is_file():
                print(f"{name:40} {'missing':12} {'-':12} MISSING")
                failures.append(f"{name} is listed in SHA256SUMS.txt but missing from the asset set")
                continue
            actual = sha256_file(path).lower()
            mark = "OK" if actual == expected else "MISMATCH"
            print(f"{name:40} {expected[:12]:12} {actual[:12]:12} {mark}")
            if actual != expected:
                failures.append(f"{name} does not match SHA256SUMS.txt")
        if failures:
            print(f"mirror-verify: FAILED loud - {len(failures)} problem(s)")
            for failure in failures:
                print(f"  MISMATCH: {failure}")
            raise RuntimeError(f"hash verification failed: {'; '.join(failures)}")
        print(f"mirror-verify: all {len(entries)} hashes equal")
        return 0
    except SystemExit:
        raise
    except Exception as exc:
        return exit_with_error(exc)


if __name__ == "__main__":
    raise SystemExit(main())
