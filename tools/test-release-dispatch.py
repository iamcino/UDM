#!/usr/bin/env python3
"""Tests for tools/release-dispatch.py + release.yml trigger shape.

Negatives: main / branch / malformed tag refuse by name exit 10 zero-effect;
tag version != Cargo version refuses; release.yml must have no
workflow_dispatch (a wrong-ref run cannot be created) and trigger on tags.
Positive: --check-only v<version> passes in a fixture repo.
"""
from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TOOL = ROOT / "tools" / "release-dispatch.py"


def run(repo: Path, *args: str):
    r = subprocess.run([sys.executable, str(TOOL), "--repo", str(repo), *args],
                       capture_output=True, text=True)
    return r.returncode, r.stdout + r.stderr


def main() -> int:
    yml = (ROOT / ".github/workflows/release.yml").read_text()
    assert "workflow_dispatch" not in yml.split("jobs:")[0].split("name: Release")[1], \
        "release.yml must not be dispatchable from a branch"
    assert "tags:" in yml, "release.yml must trigger on tag push"

    with tempfile.TemporaryDirectory() as td:
        repo = Path(td)
        subprocess.run(["git", "init", "-q", "-b", "main", str(repo)], check=True)
        (repo / "Cargo.toml").write_text(
            '[workspace.package]\nversion = "1.2.3"\n')
        for a in (["add", "-A"], ["-c", "user.name=T", "-c", "user.email=t@t",
                                  "commit", "-qm", "init"]):
            subprocess.run(["git", "-C", str(repo), *a], check=True)
        subprocess.run(["git", "-C", str(repo), "update-ref",
                        "refs/remotes/origin/main", "HEAD"], check=True)

        for bad in ("main", "refs/heads/main", "cino/x", "v1.2", "release-1.2.3"):
            rc, out = run(repo, "--ref", bad, "--check-only")
            assert rc == 10 and "reason=ref-not-version-tag" in out, (bad, rc, out)
        rc, out = run(repo, "--ref", "v9.9.9", "--check-only")
        assert rc == 10 and "tag-version-mismatch" in out, (rc, out)
        rc, out = run(repo, "--ref", "v1.2.3", "--check-only")
        assert rc == 0 and "RELEASE_DISPATCH_OK" in out, (rc, out)
        # zero-effect: no tag was created by any refused/check run
        tags = subprocess.run(["git", "-C", str(repo), "tag", "--list"],
                              capture_output=True, text=True).stdout
        assert tags.strip() == "", tags
    print("release dispatch guard ok")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
