# Shared sidecar rules for the GitLab and GitHub release scripts.
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
from __future__ import annotations

import hashlib
import os
from pathlib import Path
import re


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def get_portable_zip_names(version):
    return {"Primary": f"UDM-{version}-portable.zip", "Alias": f"udm-{version}-portable.zip"}


def get_github_release_identity_regexp(github_repo, tag):
    # Exact release workflow OIDC SAN, anchored to this release's tag ref.
    return "^https://github\\.com/(?i:" + re.escape(github_repo) + ")/\\.github/workflows/release\\.yml@refs/tags/" + re.escape(tag) + "$"


def resolve_dist_file(directory, name):
    for file in Path(directory).iterdir():
        if file.is_file() and file.name == name:
            return str(file)
    return None


def new_portable_sidecar(zip_path, out_dir):
    zip_path = Path(zip_path)
    name = zip_path.name
    digest = sha256_file(zip_path).lower()
    sidecar = Path(out_dir) / f"{name}.sha256"
    sidecar.write_text(f"{digest}  {name}\n", encoding="utf-8")
    return str(sidecar)


def test_portable_sidecar(zip_path, sidecar_path, expected_name):
    text = Path(sidecar_path).read_text(encoding="utf-8")
    if len(text) < 64 or not re.fullmatch(r"[0-9a-fA-F]{64}", text[:64]):
        raise RuntimeError("sidecar does not start with 64 hex characters")
    hex_digest = text[:64].lower()
    actual = sha256_file(zip_path).lower()
    if hex_digest != actual:
        raise RuntimeError("the sidecar does not match the portable zip")
    if text[64:].strip() != expected_name:
        raise RuntimeError(f"the sidecar name line does not name {expected_name}")


def test_versioned_sidecar_link(link, sidecar_name):
    path = None
    if isinstance(link, dict):
        path = link.get("direct_asset_path") or link.get("direct_asset_url")
    else:
        path = getattr(link, "direct_asset_path", None) or getattr(link, "direct_asset_url", None)
    if not path:
        raise RuntimeError("GitLab sidecar link has no direct path")
    leaf = str(path).rstrip("/").split("/")[-1]
    if leaf != sidecar_name:
        raise RuntimeError(f"GitLab sidecar link is not the versioned path: {path}")
