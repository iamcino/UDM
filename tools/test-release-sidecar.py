#!/usr/bin/env python3
# Offline checks for the portable-zip sidecars. No network, no publish.
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
import hashlib
import importlib.util
from pathlib import Path
import re
import shutil
import sys
import tempfile
import uuid


def load_sidecar():
    path = Path(__file__).resolve().with_name("release-sidecar.py")
    spec = importlib.util.spec_from_file_location("release_sidecar", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def sha256(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def expect_failure(fn, fragment, message):
    try:
        fn()
    except Exception as exc:
        if fragment in str(exc):
            return
    raise RuntimeError(message)


def main():
    sidecar = load_sidecar()
    tools = Path(__file__).resolve().parent
    root = Path(tempfile.gettempdir()) / ("udm-sidecar-test-" + uuid.uuid4().hex)
    root.mkdir(parents=True, exist_ok=True)
    try:
        for sub_name, zip_name in (("caps", "UDM-9.9.9-portable.zip"), ("alias", "udm-9.9.9-portable.zip")):
            sub = root / sub_name
            sub.mkdir(parents=True, exist_ok=True)
            zip_path = sub / zip_name
            zip_path.write_bytes(bytes((1, 2, 3, 4, 5)))
            sidecar_path = sidecar.new_portable_sidecar(zip_path, sub)
            if Path(sidecar_path).name != f"{zip_name}.sha256":
                raise RuntimeError("sidecar name is not the versioned zip name")
            sidecar.test_portable_sidecar(zip_path, sidecar_path, zip_name)
            text = Path(sidecar_path).read_text(encoding="utf-8")
            if not text.startswith(sha256(zip_path)):
                raise RuntimeError("sidecar does not start with the zip digest")
            if text[64:].strip() != zip_name:
                raise RuntimeError(f"sidecar name line does not name {zip_name}")
            digit = "1" if text[0] == "0" else "0"
            Path(sidecar_path).write_text(digit + text[1:], encoding="utf-8")
            expect_failure(
                lambda: sidecar.test_portable_sidecar(zip_path, sidecar_path, zip_name),
                "does not match", "a mismatched sidecar was accepted",
            )
            twin = "udm-9.9.9-portable.zip" if zip_name == "UDM-9.9.9-portable.zip" else "UDM-9.9.9-portable.zip"
            Path(sidecar_path).write_text(f"{sha256(zip_path)}  {twin}\n", encoding="utf-8")
            expect_failure(
                lambda: sidecar.test_portable_sidecar(zip_path, sidecar_path, zip_name),
                f"does not name {zip_name}", f"a sidecar naming the twin {twin} was accepted for {zip_name}",
            )

        names = sidecar.get_portable_zip_names("9.9.9")
        if names["Primary"] != "UDM-9.9.9-portable.zip":
            raise RuntimeError(f"canonical primary name drifted: {names['Primary']}")
        if names["Alias"] != "udm-9.9.9-portable.zip":
            raise RuntimeError(f"canonical alias name drifted: {names['Alias']}")

        tree = root / "tree"
        tree_alias = tree / "alias"
        tree_alias.mkdir(parents=True, exist_ok=True)
        (tree / "UDM-9.9.9-portable.zip.sha256").write_text("caps", encoding="utf-8")
        (tree_alias / "udm-9.9.9-portable.zip.sha256").write_text("alias", encoding="utf-8")
        if sidecar.resolve_dist_file(tree, "UDM-9.9.9-portable.zip.sha256") != str(tree / "UDM-9.9.9-portable.zip.sha256"):
            raise RuntimeError("Resolve-DistFile missed the caps sidecar in its own directory")
        if sidecar.resolve_dist_file(tree_alias, "udm-9.9.9-portable.zip.sha256") != str(tree_alias / "udm-9.9.9-portable.zip.sha256"):
            raise RuntimeError("Resolve-DistFile missed the alias sidecar in its own directory")
        if sidecar.resolve_dist_file(tree, "udm-9.9.9-portable.zip.sha256") is not None:
            raise RuntimeError("Resolve-DistFile returned the caps twin for a lowercase query")
        if sidecar.resolve_dist_file(tree_alias, "UDM-9.9.9-portable.zip.sha256") is not None:
            raise RuntimeError("Resolve-DistFile returned the alias twin for a caps query")

        identity_re = sidecar.get_github_release_identity_regexp("iamcino/udm", "v9.9.9")
        san = "https://github.com/iamcino/UDM/.github/workflows/release.yml@refs/tags/v9.9.9"
        if not re.search(identity_re, san):
            raise RuntimeError("the mirror identity rejects the real signer SAN for its own tag")
        if re.search(identity_re, "https://github.com/iamcino/UDM/.github/workflows/release.yml@refs/heads/main"):
            raise RuntimeError("the mirror identity accepts a branch-dispatched signer (the 18789963637 defect, inverted)")
        if re.search(identity_re, "https://github.com/iamcino/UDM/.github/workflows/release.yml@refs/tags/v9.9.10"):
            raise RuntimeError("the mirror identity accepts a bundle signed for a different tag")
        if re.search(identity_re, "https://github.com/iamcino/UDM/.github/workflows/ci.yml@refs/tags/v9.9.9"):
            raise RuntimeError("the mirror identity accepts a different workflow's signer")
        mirror = (tools / "release-gitlab-mirror.py").read_text(encoding="utf-8")
        if "get_github_release_identity_regexp" not in mirror:
            raise RuntimeError("the mirror does not take its signer identity from the shared constructor")
        if "refs/heads/main" in mirror:
            raise RuntimeError("the mirror still pins a branch dispatch ref")

        name = "UDM-9.9.9-portable.zip.sha256"
        sidecar.test_versioned_sidecar_link({"direct_asset_path": "/" + name}, name)
        sidecar.test_versioned_sidecar_link({"direct_asset_url": "https://gitlab.com/cino-group/udm/-/releases/v9.9.9/downloads/" + name}, name)
        alias_name = "udm-9.9.9-portable.zip.sha256"
        sidecar.test_versioned_sidecar_link({"direct_asset_path": "/" + alias_name}, alias_name)
        for short in ("/udm-setup.exe", "/UDM-setup.exe"):
            expect_failure(
                lambda short=short: sidecar.test_versioned_sidecar_link({"direct_asset_path": short}, name),
                "not the versioned path", f"a shortened GitLab path was accepted: {short}",
            )

        gitlab = (tools / "release-gitlab.py").read_text(encoding="utf-8")
        if "SHA256SUMS.txt" not in gitlab:
            raise RuntimeError("SHA256SUMS.txt is no longer published")
        core = (tools / "release-core.py").read_text(encoding="utf-8")
        if "new_portable_sidecar" not in core:
            raise RuntimeError("the GitLab release does not generate the sidecar")
        if "UDM-setup.exe" not in gitlab:
            raise RuntimeError("the GitLab release lost the UDM-setup.exe permalink")
        if "udm-setup.exe" not in gitlab:
            raise RuntimeError("the GitLab release lost the udm-setup.exe alias link")
        if "AliasFiles" not in gitlab and "alias_files" not in gitlab:
            raise RuntimeError("the GitLab release lost the lowercase alias zip")
        if "get_portable_zip_names" not in core:
            raise RuntimeError("the producer does not take the zip names from the canonical definition")
        build = (tools / "release-github-build.py").read_text(encoding="utf-8")
        if "get_portable_zip_names" not in build:
            raise RuntimeError("the verifier does not take the zip names from the canonical definition")
        if "resolve_dist_file" not in build:
            raise RuntimeError("the verifier does not resolve dist files through Resolve-DistFile")
        github = (tools / "release-github.py").read_text(encoding="utf-8")
        if "test_portable_sidecar" not in github:
            raise RuntimeError("the GitHub mirror does not verify the sidecar")
        if "test_versioned_sidecar_link" not in github:
            raise RuntimeError("the GitHub mirror does not check the versioned path")
        if "UDM-" not in github:
            raise RuntimeError("the GitHub mirror does not require the caps primary zip")
        print("sidecar rules ok")
        return 0
    finally:
        shutil.rmtree(root, ignore_errors=True)


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except Exception as exc:
        print(str(exc), file=sys.stderr)
        raise SystemExit(1)
