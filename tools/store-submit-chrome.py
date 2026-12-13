#!/usr/bin/env python3
# Submits the UDM Chromium package to the Chrome Web Store.
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
#
# Dry run by default: validates the package and prints the exact API
# calls that would be made, without touching the network. A real submit
# happens only behind -Submit, and stops naming the missing key when a
# credential is absent. Secret VALUES are never printed, logged, or
# committed; only key names appear in output.
#
# Usage: store-submit-chrome.py -Package <zip> [-Submit]
import json
import os
import sys
import urllib.request
from pathlib import Path
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from pscli import parse_ps_args, exit_with_error

USAGE = "Usage: store-submit-chrome.py -Package <zip> [-Submit]"

# Key names only. Values come from the environment at submit time and are
# never printed. Escrow: see docs/release-infra/README.md.
NEED = ("CWS_CLIENT_ID", "CWS_CLIENT_SECRET", "CWS_REFRESH_TOKEN", "CWS_EXTENSION_ID")
TOKEN_URL = "https://oauth2.googleapis.com/token"
UPLOAD_URL = "https://www.googleapis.com/upload/chromewebstore/v1.1/items/{id}"
PUBLISH_URL = "https://www.googleapis.com/chromewebstore/v1.1/items/{id}/publish"


def check_package(path):
    if not path.is_file():
        raise RuntimeError(f"package not found: {path}")
    with zipfile.ZipFile(path) as archive:
        names = archive.namelist()
    if "manifest.json" not in names:
        raise RuntimeError(f"{path.name} has no manifest.json at its root")
    return names


def post_json(url, payload, headers=None):
    body = urllib.parse.urlencode(payload).encode("ascii") if isinstance(payload, dict) else json.dumps(payload).encode("utf-8")
    request = urllib.request.Request(url, data=body, headers=dict(headers or {}), method="POST")
    with urllib.request.urlopen(request) as response:
        return json.loads(response.read().decode("utf-8"))


def put_file(url, path, token):
    request = urllib.request.Request(url, data=path.read_bytes(),
                                     headers={"Authorization": "Bearer " + token,
                                              "Content-Type": "application/zip"}, method="PUT")
    with urllib.request.urlopen(request) as response:
        return json.loads(response.read().decode("utf-8"))


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        sys.stdout.reconfigure(encoding="utf-8")
    except Exception:
        pass
    try:
        import urllib.parse  # noqa: F401  (used by post_json)
        args = parse_ps_args(argv, {"Package": "", "Submit": False}, mandatory=("Package",), usage=USAGE)
        package = Path(args["Package"])
        names = check_package(package)
        print(f"chrome-store: package {package.name} ok ({len(names)} entries, manifest.json present)")
        if not args["Submit"]:
            print("chrome-store: DRY RUN (default) - no network, nothing uploaded")
            print(f"  would POST {TOKEN_URL} (OAuth2 refresh -> access token)")
            print(f"  would PUT  {UPLOAD_URL.format(id='<CWS_EXTENSION_ID>')} (package bytes)")
            print(f"  would POST {PUBLISH_URL.format(id='<CWS_EXTENSION_ID>')} (publish)")
            print("  keys required for -Submit: " + ", ".join(NEED))
            return 0
        missing = [key for key in NEED if not os.environ.get(key)]
        if missing:
            raise RuntimeError("real submit stopped: missing key(s): " + ", ".join(missing))
        extension_id = os.environ["CWS_EXTENSION_ID"]
        token = post_json(TOKEN_URL, {"client_id": os.environ["CWS_CLIENT_ID"],
                                      "client_secret": os.environ["CWS_CLIENT_SECRET"],
                                      "refresh_token": os.environ["CWS_REFRESH_TOKEN"],
                                      "grant_type": "refresh_token"},
                          {"Content-Type": "application/x-www-form-urlencoded"})["access_token"]
        upload = put_file(UPLOAD_URL.format(id=extension_id), package, token)
        print("chrome-store: upload state " + str(upload.get("uploadState")))
        if upload.get("uploadState") != "SUCCESS":
            raise RuntimeError("Chrome Web Store upload rejected: " + json.dumps(upload)[:500])
        published = post_json(PUBLISH_URL.format(id=extension_id), {},
                              {"Authorization": "Bearer " + token})
        print("chrome-store: publish status " + json.dumps(published)[:300])
        if published.get("status"):
            print("chrome-store: submitted " + str(published["status"]))
        return 0
    except SystemExit:
        raise
    except Exception as exc:
        return exit_with_error(exc)


if __name__ == "__main__":
    raise SystemExit(main())
