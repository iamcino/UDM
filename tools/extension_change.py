# Shared extension-change detection for store submission and release notes.
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
from dataclasses import dataclass
import json
import re
import subprocess
from pathlib import Path

EXT_VERSION_RE = re.compile(r"^(0|[1-9]\d*)(\.(0|[1-9]\d*)){1,3}$")


@dataclass
class Decision:
    app_version: str
    ext_version: str
    changed: list
    ext_changed: list
    extension_release: bool


def read_extension_version(root):
    manifest = Path(root) / "extension" / "manifest.json"
    if not manifest.is_file():
        raise RuntimeError(f"extension manifest not found: {manifest}")
    try:
        data = json.loads(manifest.read_text(encoding="utf-8-sig"))
    except (OSError, ValueError) as exc:
        raise RuntimeError(f"cannot parse {manifest}: {exc}") from None
    version = data.get("version", "")
    if not isinstance(version, str) or not EXT_VERSION_RE.match(version):
        raise RuntimeError(f"extension manifest has no numeric version: {manifest}")
    return version


def read_app_version(root):
    cargo = Path(root) / "Cargo.toml"
    if not cargo.is_file():
        raise RuntimeError(f"Cargo.toml not found: {cargo}")
    try:
        import tomllib
        data = tomllib.loads(cargo.read_bytes().decode("utf-8"))
        version = data["workspace"]["package"]["version"]
    except Exception:
        match = re.search(r'version\s*=\s*"([^"]+)"', cargo.read_text(encoding="utf-8"))
        version = match.group(1) if match else ""
    if not version:
        raise RuntimeError(f"app version not found in {cargo}")
    return version


def _git_bytes(root, args):
    try:
        result = subprocess.run(["git", "-C", str(root)] + args, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    except OSError as exc:
        raise RuntimeError(f"git {' '.join(args[:1])} failed: {exc}") from None
    if result.returncode != 0:
        raise RuntimeError("git " + args[0] + " failed: " + result.stderr.decode("utf-8", "replace").strip())
    return result.stdout


def default_base(root):
    try:
        value = _git_bytes(root, ["describe", "--tags", "--abbrev=0", "--match", "v[0-9]*"]).decode("utf-8").strip()
        if value:
            return value
    except RuntimeError:
        pass
    return "HEAD~1"


def changed_paths(root, base, head):
    return _git_bytes(root, ["diff", "--name-only", base, head]).decode("utf-8").splitlines()


def decide(root, base=None, head=None, files=None):
    root = Path(root)
    app_version = read_app_version(root)
    ext_version = read_extension_version(root)
    if files is not None:
        changed = list(files)
    else:
        changed = changed_paths(root, base or default_base(root), head or "HEAD")
    ext_changed = [path for path in changed if path == "extension" or path.startswith("extension/")]
    return Decision(app_version, ext_version, changed, ext_changed, bool(ext_changed))
