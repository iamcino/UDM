#!/usr/bin/env python3
# Submits the UDM Firefox package to addons.mozilla.org (AMO).
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
#
# Dry run by default: validates the package and prints the exact API
# calls that would be made, without touching the network. A real submit
# happens only behind -Submit, and stops naming the missing key when a
# credential is absent. Secret VALUES are never printed, logged, or
# committed; only key names appear in output.
#
# Usage: store-submit-amo.py -Package <xpi> [-Submit]
import base64
import hashlib
import hmac
import json
import os
import sys
import time
import urllib.request
from pathlib import Path
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from pscli import parse_ps_args, exit_with_error

USAGE = "Usage: store-submit-amo.py -Package <xpi> [-Submit]"

# Key names only. Values come from the environment at submit time and are
# never printed. Escrow: see docs/release-infra/README.md.
NEED = ("AMO_API_KEY", "AMO_API_SECRET", "AMO_ADDON_ID_OR_SLUG")
UPLOAD_URL = "https://addons.mozilla.org/api/v5/addons/upload/"
VERSION_URL = "https://addons.mozilla.org/api/v5/addons/addon/{id}/versions/"


def check_package(path):
    if not path.is_file():
        raise RuntimeError(f"package not found: {path}")
    with zipfile.ZipFile(path) as archive:
        names = archive.namelist()
    if "manifest.json" not in names:
        raise RuntimeError(f"{path.name} has no manifest.json at its root")
    return names


def jwt_token(key, secret):
    header = base64.urlsafe_b64encode(json.dumps({"alg": "HS256", "typ": "JWT"}).encode("ascii")).rstrip(b"=").decode("ascii")
    payload = base64.urlsafe_b64encode(json.dumps({"iss": key, "jti": os.urandom(8).hex(),
                                                   "iat": int(time.time()), "exp": int(time.time()) + 300}).encode("ascii")).rstrip(b"=").decode("ascii")
    signing = f"{header}.{payload}".encode("ascii")
    signature = base64.urlsafe_b64encode(hmac.new(secret.encode("ascii"), signing, hashlib.sha256).digest()).rstrip(b"=").decode("ascii")
    return f"{header}.{payload}.{signature}"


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
        print(f"amo-store: package {package.name} ok ({len(names)} entries, manifest.json present)")
        if not args["Submit"]:
            print("amo-store: DRY RUN (default) - no network, nothing uploaded")
            print(f"  would POST {UPLOAD_URL} (multipart xpi, JWT auth)")
            print(f"  would POST {VERSION_URL.format(id='<AMO_ADDON_ID_OR_SLUG>')} (create version from upload uuid)")
            print("  keys required for -Submit: " + ", ".join(NEED))
            return 0
        missing = [key for key in NEED if not os.environ.get(key)]
        if missing:
            raise RuntimeError("real submit stopped: missing key(s): " + ", ".join(missing))
        token = jwt_token(os.environ["AMO_API_KEY"], os.environ["AMO_API_SECRET"])
        headers = {"Authorization": "JWT " + token}
        boundary = "----udm-amo-submit"
        data = package.read_bytes()
        body = (f"--{boundary}\r\nContent-Disposition: form-data; name=\"upload\"; filename=\"{package.name}\"\r\n"
                f"Content-Type: application/zip\r\n\r\n").encode("ascii") + data + f"\r\n--{boundary}--\r\n".encode("ascii")
        request = urllib.request.Request(UPLOAD_URL, data=body,
                                         headers=dict(headers, **{"Content-Type": f"multipart/form-data; boundary={boundary}"}))
        with urllib.request.urlopen(request) as response:
            upload = json.loads(response.read().decode("utf-8"))
        print("amo-store: upload uuid " + str(upload.get("uuid")))
        version_body = json.dumps({"upload": upload["uuid"]}).encode("utf-8")
        version_request = urllib.request.Request(VERSION_URL.format(id=os.environ["AMO_ADDON_ID_OR_SLUG"]),
                                                 data=version_body,
                                                 headers=dict(headers, **{"Content-Type": "application/json"}), method="POST")
        with urllib.request.urlopen(version_request) as response:
            print("amo-store: version " + response.read().decode("utf-8")[:300])
        print("amo-store: submitted")
        return 0
    except SystemExit:
        raise
    except Exception as exc:
        return exit_with_error(exc)


if __name__ == "__main__":
    raise SystemExit(main())
