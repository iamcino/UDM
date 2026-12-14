#!/usr/bin/env python3
"""Idempotent installer for the UDM git pre-push hook.

Works in both standard clones and git worktrees (`git rev-parse --git-path`).
"""

from __future__ import annotations

import argparse
import os
import stat
import subprocess
import sys
from pathlib import Path

MANAGED_MARKER = "# UDM-MANAGED-PRE-PUSH-HOOK"

HOOK_BODY = f"""#!/usr/bin/env sh
{MANAGED_MARKER}
# Installed by tools/install-pre-push-hook.py; re-run safely at any time.
set -eu
REPO_ROOT="$(git rev-parse --show-toplevel)"
exec "$REPO_ROOT/tools/pre-push.sh" "$@"
"""


def resolve_hook_path(repo: Path) -> Path:
    res = subprocess.run(
        ["git", "-C", str(repo), "rev-parse", "--git-path", "hooks/pre-push"],
        capture_output=True,
        text=True,
    )
    if res.returncode != 0 or not res.stdout.strip():
        raise RuntimeError(
            f"not a git repository or cannot resolve hook path: {res.stderr.strip()}"
        )
    hook = Path(res.stdout.strip())
    return hook if hook.is_absolute() else (repo / hook)


def install_hook(repo: Path, force: bool = False) -> tuple[str, Path]:
    hook_path = resolve_hook_path(repo)
    hook_path.parent.mkdir(parents=True, exist_ok=True)

    normalized_target = HOOK_BODY.replace("\r\n", "\n")
    if hook_path.exists():
        existing = hook_path.read_text(encoding="utf-8", errors="replace").replace(
            "\r\n", "\n"
        )
        if existing == normalized_target:
            return "unchanged", hook_path
        if MANAGED_MARKER not in existing and not force:
            raise RuntimeError(
                f"Existing unmanaged pre-push hook at {hook_path}; pass --force to overwrite."
            )

    with hook_path.open("w", encoding="utf-8", newline="\n") as fh:
        fh.write(normalized_target)

    if os.name != "nt":
        mode = hook_path.stat().st_mode
        hook_path.chmod(mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)

    return "installed", hook_path


def main(argv: list[str] | None = None) -> int:
    p = argparse.ArgumentParser(description="Install UDM pre-push hook idempotently.")
    p.add_argument("--repo", default=".", help="Path inside the target git repo/worktree.")
    p.add_argument("--force", action="store_true", help="Overwrite an unmanaged hook.")
    args = p.parse_args(argv)

    try:
        status, hook_path = install_hook(Path(args.repo).resolve(), force=args.force)
    except Exception as exc:
        print(f"install-pre-push-hook: {exc}", file=sys.stderr)
        return 1

    print(f"OK: pre-push hook {status} at {hook_path}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
