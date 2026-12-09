#!/usr/bin/env python3
# Blocking cino-ui drift gate for this UDM tree.
# Exit 1 means drift. Exit 2 is a config error. Neither is a clean pass.
import os
from pathlib import Path
import subprocess
import sys

repo = Path(__file__).resolve().parent.parent
cino = os.environ.get("CINO_UI_ROOT") or r"C:\projects\slint-ui"
tool = Path(cino) / "tools" / "drift_check.py"
vendor = repo / "crates" / "gui" / "vendor" / "cino-ui"
manifest = vendor / "upstream-files.sha256"
if not tool.is_file():
    print(f"drift tool missing: {tool}", file=sys.stderr)
    raise SystemExit(2)
result = subprocess.run([
    "python",
    str(tool),
    "--mode", "udm",
    "--canonical", str(cino),
    "--downstream", str(vendor),
    "--manifest", str(manifest),
])
raise SystemExit(result.returncode)
