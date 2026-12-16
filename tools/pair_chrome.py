"""Register one unpacked Chrome extension for an isolated Windows UDM rig.

Start with UDM stopped. In one cmd.exe session set UDM_PORTABLE=1 and
UDM_DATA_DIR to an absolute, fresh directory BEFORE starting Chrome with
a new --user-data-dir. Load unpacked and copy its ID. Then run e.g.

  python tools/pair_chrome.py --host build/UDM-host.exe --data-dir "%UDM_DATA_DIR%" --id <id>

Start the sibling UDM.exe from that same shell and reload the extension.
Chrome launches the native host with its own environment. Changing the
shell after Chrome starts requires restarting Chrome. Registration updates
the current user's Chromium host keys (including legacy cleanup) and the
host sidecar. Use a disposable account or save and restore those keys and
use a disposable build. Never point this at an installed binary.
"""

import argparse
import json
import os
from pathlib import Path
import re
import subprocess


def register(host: Path, root: Path, extension_id: str) -> None:
    if not re.fullmatch("[a-p]{32}", extension_id):
        raise ValueError("Chrome ID must contain exactly 32 letters a-p")
    if not root.is_absolute():
        raise ValueError("an absolute data directory is required")
    root = root.resolve()
    host = host.resolve(strict=True)
    env = dict(os.environ, UDM_DATA_DIR=str(root), UDM_PORTABLE="1")
    subprocess.run([str(host), "--register", "chrome", extension_id], env=env, check=True)

    folder = root / "integration"
    callers = json.loads((folder / "callers.json").read_text(encoding="utf-8"))
    manifest = json.loads((folder / "host-manifest-chromium.json").read_text(encoding="utf-8"))
    caller = "chromium:" + extension_id
    origin = f"chrome-extension://{extension_id}/"
    if (callers["callers"].count(caller) != 1
            or origin not in manifest["allowed_origins"]
            or Path(manifest["path"]) != host):
        raise RuntimeError("registration readback failed")
    print(f"Verified {caller} in {folder} for {host}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter,
                                     allow_abbrev=False)
    parser.add_argument("--host", type=Path, required=True)
    parser.add_argument("--data-dir", type=Path, required=True)
    parser.add_argument("--id", required=True)
    args = parser.parse_args()
    try:
        register(args.host, args.data_dir, args.id)
    except (OSError, ValueError, RuntimeError, KeyError, subprocess.CalledProcessError) as error:
        parser.error(str(error))
