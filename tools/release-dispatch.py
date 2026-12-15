#!/usr/bin/env python3
"""Sanctioned UDM release entry: push the vX.Y.Z tag that triggers Release.

Root fix for 2026-12-15: dispatching Release from main created runs
(49542100579, 49542940904) that the release Environment's v*-only policy
killed in ~1s. release.yml now has no workflow_dispatch trigger at all, so
a wrong-ref run cannot be created; this tool is the only entry and refuses
branch refs by name before any effect (zero-effect: no tag, no push).

Usage:
  python tools/release-dispatch.py --ref v0.7.1 [--commit origin/main]
  python tools/release-dispatch.py --ref v0.7.1 --check-only
  python tools/release-dispatch.py --ref main        # refused, exit 10
"""
from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path

TAG_RE = re.compile(r"^v(\d+)\.(\d+)\.(\d+)$")


def refuse(reason: str, ref: str) -> int:
    print(f"RELEASE_DISPATCH_REFUSED reason={reason} ref={ref} zero-effect",
          file=sys.stderr)
    return 10


def git(repo: Path, *args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["git", "-C", str(repo), *args],
                          capture_output=True, text=True)


def cargo_version(repo: Path, commit: str) -> str | None:
    r = git(repo, "show", f"{commit}:Cargo.toml")
    if r.returncode != 0:
        return None
    m = re.search(r"(?ms)^\[workspace\.package\].*?^version\s*=\s*\"([^\"]+)\"",
                  r.stdout)
    return m.group(1) if m else None


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--ref", required=True,
                    help="release tag vX.Y.Z; branch refs are refused")
    ap.add_argument("--commit", default="origin/main",
                    help="commit to tag when the tag does not exist yet")
    ap.add_argument("--repo", default=str(Path(__file__).resolve().parent.parent))
    ap.add_argument("--check-only", action="store_true",
                    help="validate only; create and push nothing")
    args = ap.parse_args()
    repo = Path(args.repo)
    ref = args.ref.removeprefix("refs/tags/")

    if not TAG_RE.match(ref):
        return refuse("ref-not-version-tag", args.ref)

    commit = git(repo, "rev-parse", "--verify", "--quiet",
                 f"{args.commit}^{{commit}}").stdout.strip()
    if not commit:
        return refuse("commit-unknown", args.commit)

    version = cargo_version(repo, commit)
    if version is None:
        return refuse("cargo-version-unreadable", args.commit)
    if ref != f"v{version}":
        return refuse(f"tag-version-mismatch cargo={version}", ref)

    anc = git(repo, "merge-base", "--is-ancestor", commit, "origin/main")
    if anc.returncode != 0:
        return refuse("commit-not-on-main", commit)

    existing = git(repo, "rev-parse", "--verify", "--quiet",
                   f"refs/tags/{ref}^{{commit}}").stdout.strip()
    if existing and existing != commit:
        return refuse(f"tag-exists-elsewhere at={existing}", ref)

    if args.check_only:
        print(f"RELEASE_DISPATCH_OK ref={ref} commit={commit} check-only")
        return 0

    if not existing:
        r = git(repo, "tag", "-a", ref, "-m", f"UDM {ref}", commit)
        if r.returncode != 0:
            print(r.stderr, file=sys.stderr)
            return 1
    for remote in ("origin", "gitlab"):
        if git(repo, "remote", "get-url", remote).returncode != 0:
            continue
        r = git(repo, "push", remote, f"refs/tags/{ref}")
        if r.returncode != 0:
            print(r.stdout + r.stderr, file=sys.stderr)
            return 1
        print(f"pushed {ref} -> {remote} (Release triggers on the tag push)")
    print(f"RELEASE_DISPATCH_OK ref={ref} commit={commit}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
