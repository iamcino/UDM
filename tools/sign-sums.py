# Sigstore keyless signature over SHA256SUMS.txt (DEC D1).
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
import os
from pathlib import Path
import shutil
import subprocess


def sign_sha256_sums(sums_path, interactive=False):
    bundle = str(sums_path) + ".sigstore.json"
    cosign = os.environ.get("COSIGN_PATH") or shutil.which("cosign")
    in_ci = bool(os.environ.get("SIGSTORE_ID_TOKEN") or os.environ.get("ACTIONS_ID_TOKEN_REQUEST_URL"))
    if not cosign:
        if in_ci:
            raise RuntimeError("cosign is required in CI for Sigstore signing but was not found")
        print("WARNING: cosign not found - SHA256SUMS.txt will ship UNSIGNED (local run only)")
        return False
    args = [cosign, "sign-blob", "--yes", "--bundle", bundle]
    if os.environ.get("SIGSTORE_ID_TOKEN"):
        args += ["--identity-token", os.environ["SIGSTORE_ID_TOKEN"]]
    elif not in_ci and not interactive:
        print("WARNING: no CI identity token - SHA256SUMS.txt will ship UNSIGNED (local run only; pass -Interactive to sign)")
        return False
    args.append(str(sums_path))
    result = subprocess.run(args)
    if result.returncode != 0:
        raise RuntimeError(f"cosign sign-blob failed with exit code {result.returncode}")
    if not Path(bundle).is_file():
        raise RuntimeError(f"cosign reported success but {bundle} is missing")
    print(f"  signed: {Path(bundle).name}")
    return True
