#!/usr/bin/env python3
# Submits the UDM Chromium package to Microsoft Edge Add-ons.
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
#
# Dry run by default: validates the package and prints the exact API
# calls that would be made, without touching the network. A real submit
# happens only behind -Submit, and stops naming the missing key when a
# credential is absent. Secret VALUES are never printed, logged, or
# committed; only key names appear in output.
#
# Usage: store-submit-edge.py -Package <zip> [-Submit]
import json
import os
import sys
import urllib.request
from pathlib import Path
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from pscli import parse_ps_args, exit_with_error

USAGE = "Usage: store-submit-edge.py -Package <zip> [-Submit]"

# Key names only. Values come from the environment at submit time and are
# never printed. Escrow: see docs/release-infra/README.md.
NEED = ("EDGE_PRODUCT_ID", "EDGE_API_KEY")
UPLOAD_URL = "https://api.addons.microsoftedge.microsoft.com/v1/products/{id}/submissions/draft/package"
PUBLISH_URL = "https://api.addons.microsoftedge.microsoft.com/v1/products/{id}/submissions"


def check_package(path):
    if not path.is_file():
        raise RuntimeError(f"package not found: {path}")
    with zipfile.ZipFile(path) as archive:
        names = archive.namelist()
    if "manifest.json" not in names:
        raise RuntimeError(f"{path.name} has no manifest.json at its root")
    return names


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        sys.stdout.reconfigure(encoding="utf-8")
    except Exception:
        pass
    try:
        args = parse_ps_args(argv, {"Package": "", "Submit": False}, mandatory=("Package",), usage=USAGE)
        package = Path(args["Package"])
        names = check_package(package)
        print(f"edge-store: package {package.name} ok ({len(names)} entries, manifest.json present)")
        if not args["Submit"]:
            print("edge-store: DRY RUN (default) - no network, nothing uploaded")
            print(f"  would POST {UPLOAD_URL.format(id='<EDGE_PRODUCT_ID>')} (package bytes, X-API-Key header)")
            print(f"  would POST {PUBLISH_URL.format(id='<EDGE_PRODUCT_ID>')} (publish draft submission)")
            print("  keys required for -Submit: " + ", ".join(NEED))
            return 0
        missing = [key for key in NEED if not os.environ.get(key)]
        if missing:
            raise RuntimeError("real submit stopped: missing key(s): " + ", ".join(missing))
        headers = {"Authorization": "ApiKey " + os.environ["EDGE_API_KEY"],
                   "Content-Type": "application/zip"}
        request = urllib.request.Request(UPLOAD_URL.format(id=os.environ["EDGE_PRODUCT_ID"]),
                                         data=package.read_bytes(), headers=headers, method="POST")
        with urllib.request.urlopen(request) as response:
            print("edge-store: upload " + response.read().decode("utf-8")[:300])
        publish = urllib.request.Request(PUBLISH_URL.format(id=os.environ["EDGE_PRODUCT_ID"]),
                                         data=b"{}", headers={"Authorization": headers["Authorization"],
                                                             "Content-Type": "application/json"}, method="POST")
        with urllib.request.urlopen(publish) as response:
            print("edge-store: publish " + response.read().decode("utf-8")[:300])
        print("edge-store: submitted")
        return 0
    except SystemExit:
        raise
    except Exception as exc:
        return exit_with_error(exc)


if __name__ == "__main__":
    raise SystemExit(main())
