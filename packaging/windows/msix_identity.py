#!/usr/bin/env python3
# Build the sparse MSIX identity package for UDM.
# The package is identity-only: the ordinary installer still owns the binaries,
# while the fusion manifest inside UDM.exe names this package identity.
import argparse
import hashlib
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import xml.etree.ElementTree as ET
import zipfile

PACKAGE_NAME = "Cino.UDM"
PUBLISHER = "CN=UDM, O=Garen, C=VN"
APPLICATION_ID = "UDM"
FILES = ("appxmanifest.xml", "msix_identity.py")


def version4(version):
    parts = version.split(".")
    if len(parts) > 4 or not all(re.fullmatch(r"[0-9]+", part) for part in parts):
        raise RuntimeError(f"MSIX version must be numeric dot-separated input, got {version!r}")
    return ".".join(parts + ["0"] * (4 - len(parts)))


def makeappx_path():
    found = shutil.which("makeappx.exe") or shutil.which("makeappx")
    if found:
        return Path(found)
    root = Path(os.environ.get("ProgramFiles(x86)", r"C:\Program Files (x86)")) / "Windows Kits" / "10" / "bin"
    candidates = sorted(root.glob("10.0.*.0/x64/makeappx.exe"), key=lambda p: [int(x) for x in p.parent.parent.name.split(".")])
    if not candidates:
        raise RuntimeError("makeappx.exe not found on PATH or in the Windows 10/11 SDK")
    return candidates[-1]


def xml_identity_values(manifest_path):
    root = ET.parse(manifest_path).getroot()
    identity = root.find("{http://schemas.microsoft.com/appx/manifest/foundation/windows10}Identity")
    application = root.find("{http://schemas.microsoft.com/appx/manifest/foundation/windows10}Applications/{http://schemas.microsoft.com/appx/manifest/foundation/windows10}Application")
    if identity is None or application is None:
        raise RuntimeError(f"package manifest lacks Identity or Application: {manifest_path}")
    return {
        "packageName": identity.attrib.get("Name"),
        "publisher": identity.attrib.get("Publisher"),
        "applicationId": application.attrib.get("Id"),
    }


def fusion_identity_values(manifest_path):
    root = ET.parse(manifest_path).getroot()
    node = root.find("{urn:schemas-microsoft-com:msix.v1}msix")
    if node is None:
        raise RuntimeError(f"fusion manifest lacks the sparse msix identity element: {manifest_path}")
    return {key: node.attrib.get(key) for key in ("packageName", "publisher", "applicationId")}


def assert_identity_contract(windows_dir):
    fusion = fusion_identity_values(windows_dir / "app.manifest")
    expected = {"packageName": PACKAGE_NAME, "publisher": PUBLISHER, "applicationId": APPLICATION_ID}
    if fusion != expected:
        raise RuntimeError(f"fusion msix identity mismatch: {fusion!r} != {expected!r}")


def stage_identity(windows_dir, staging, version):
    if staging.exists():
        shutil.rmtree(staging)
    (staging / "Assets").mkdir(parents=True)
    template = (windows_dir / "appxmanifest.xml").read_text(encoding="utf-8")
    text = template.replace("{VERSION4}", version4(version))
    if "{VERSION4}" in text:
        raise RuntimeError("unexpanded MSIX version token")
    (staging / "AppxManifest.xml").write_text(text, encoding="utf-8")
    for asset in (windows_dir / "msix-assets").glob("*.png"):
        shutil.copyfile(asset, staging / "Assets" / asset.name)
    values = xml_identity_values(staging / "AppxManifest.xml")
    expected = {"packageName": PACKAGE_NAME, "publisher": PUBLISHER, "applicationId": APPLICATION_ID}
    if values != expected:
        raise RuntimeError(f"staged package identity mismatch: {values!r} != {expected!r}")


def assert_msix_artifact(path):
    if not path.is_file() or path.stat().st_size == 0:
        raise RuntimeError(f"MSIX artifact missing or empty: {path}")
    with zipfile.ZipFile(path) as package:
        names = set(package.namelist())
        required = {"AppxManifest.xml", "Assets/StoreLogo.png", "Assets/Square44x44Logo.png", "Assets/Square150x150Logo.png"}
        missing = sorted(required - names)
        if missing:
            raise RuntimeError(f"MSIX artifact missing entries: {', '.join(missing)}")
        manifest = package.read("AppxManifest.xml").decode("utf-8")
    for needle in (f'Name="{PACKAGE_NAME}"', f'Publisher="{PUBLISHER}"', f'Id="{APPLICATION_ID}"', "AllowExternalContent"):
        if needle not in manifest:
            raise RuntimeError(f"MSIX manifest lacks {needle}")
    return hashlib.sha256(path.read_bytes()).hexdigest()


def build_identity_msix(root, dist, version):
    root = Path(root)
    dist = Path(dist)
    windows_dir = root / "packaging" / "windows"
    assert_identity_contract(windows_dir)
    staging = dist / "msix-identity-staging"
    stage_identity(windows_dir, staging, version)
    output = dist / f"UDM-{version}-identity.msix"
    if output.exists():
        output.unlink()
    makeappx = makeappx_path()
    # /nv is required for the sparse shape: the manifest names UDM.exe, but
    # that payload intentionally stays outside this identity-only package.
    # The artifact assertion below still validates the manifest and payload
    # footprint bytes that MSIX does validate.
    result = subprocess.run([str(makeappx), "pack", "/o", "/h", "SHA256", "/nv", "/d", str(staging), "/p", str(output)], cwd=root)
    if result.returncode != 0:
        raise RuntimeError(f"makeappx failed with exit code {result.returncode}")
    digest = assert_msix_artifact(output)
    print(f"  sparse MSIX identity: {output} sha256 {digest}")
    return output


def main(argv=None):
    parser = argparse.ArgumentParser(description="Build the UDM sparse MSIX identity package")
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[2])
    parser.add_argument("--dist", type=Path, required=True)
    parser.add_argument("--version", required=True)
    args = parser.parse_args(argv)
    try:
        build_identity_msix(args.root, args.dist, args.version)
        return 0
    except Exception as exc:
        print(f"MSIX packaging failed: {exc}")
        return 1


if __name__ == "__main__":
    sys.exit(main())
