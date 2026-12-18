#!/usr/bin/env python3
"""One-command dev setup: install the pre-push hook (idempotent).

Git never installs hooks on clone, so a fresh clone silently had no
local preflight and CI was the first error detector. Run once per clone:

    python tools/setup-dev.py

After that every push runs tools/pre-push.py on the exact pushed diff;
a green run writes .git/udm-preflight-receipt.json bound to the SHA,
which tools/push-both.py verifies before pushing to both hosts.
"""
from __future__ import annotations

import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def main() -> int:
    res = subprocess.run(
        [sys.executable, str(ROOT / "tools" / "install-pre-push-hook.py"),
         "--repo", str(ROOT)],
    )
    if res.returncode != 0:
        return res.returncode
    print("OK: pre-push preflight armed. Verify any time with:")
    print("  python tools/pre-push.py --dry-run")
    return 0


if __name__ == "__main__":
    sys.exit(main())
