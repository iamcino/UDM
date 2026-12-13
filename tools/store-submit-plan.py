#!/usr/bin/env python3
# Decides whether a release triggers store submits: only an extension
# change does, never an app-only change.
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
#
# The extension keeps its own release version (extension/manifest.json),
# decoupled from the app version (workspace Cargo.toml). An app-only
# release produces zero store submits; an extension change produces one
# separate extension release plan (all three stores) keyed by the
# extension version, never by the app version. Real submits stay manual
# per store behind -Submit in tools/store-submit-*.py (dry run default);
# this tool only prints the plan and never touches the network or keys.
#
# Usage: store-submit-plan.py [-Base <ref>] [-Head <ref>]
#                             [-Files <a;b;...>] [-Root <dir>]
#   -Files overrides git (explicit changed-path list, ;-separated).
#   Otherwise the changed paths come from: git diff --name-only Base Head
#   (defaults: Base HEAD~1, Head HEAD) run under -Root (default: repo root).
import json
import re
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from pscli import parse_ps_args, exit_with_error

USAGE = ("Usage: store-submit-plan.py [-Base <ref>] [-Head <ref>] "
         "[-Files <a;b;...>] [-Root <dir>]")

STORES = ("chrome-store", "edge-store", "amo-store")

EXT_VERSION_RE = re.compile(r"^(0|[1-9]\d*)(\.(0|[1-9]\d*)){1,3}$")


def repo_root():
    return Path(__file__).resolve().parent.parent


def read_extension_version(root):
    manifest = root / "extension" / "manifest.json"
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
    cargo = root / "Cargo.toml"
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


def changed_from_git(root, base, head):
    try:
        result = subprocess.run(["git", "-C", str(root), "diff", "--name-only",
                                 base, head],
                                stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    except OSError as exc:
        raise RuntimeError(f"git diff failed: {exc}") from None
    if result.returncode != 0:
        raise RuntimeError("git diff failed: "
                           + result.stderr.decode("utf-8", "replace").strip())
    return result.stdout.decode("utf-8").split()


def package_name(store, ext_version):
    if store == "amo-store":
        return f"udm-extension-firefox-{ext_version}.xpi"
    return f"udm-extension-chromium-{ext_version}.zip"


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        sys.stdout.reconfigure(encoding="utf-8")
    except Exception:
        pass
    try:
        args = parse_ps_args(argv, {"Base": "HEAD~1", "Head": "HEAD",
                                    "Files": "", "Root": ""}, usage=USAGE)
        root = Path(args["Root"]) if args["Root"] else repo_root()
        ext_version = read_extension_version(root)
        app_version = read_app_version(root)
        print(f"store-submit-plan: app {app_version}, extension {ext_version} "
              f"(versions are independent)")
        if args["Files"]:
            changed = [p for p in args["Files"].split(";") if p]
        else:
            changed = changed_from_git(root, args["Base"], args["Head"])
        ext_changed = [p for p in changed
                       if p == "extension" or p.startswith("extension/")]
        print(f"store-submit-plan: {len(changed)} changed file(s), "
              f"{len(ext_changed)} under extension/")
        if not ext_changed:
            print("store-submit-plan: app-only release -> 0 store submits")
            print("store-submit-plan: leave the extension version out of "
                  "the release notes")
            return 0
        print(f"store-submit-plan: extension release {ext_version} -> "
              f"{len(STORES)} store submit(s), one per store, at the "
              f"extension version (never the app version)")
        for store in STORES:
            print(f"store-submit-plan: {store} would submit "
                  f"{package_name(store, ext_version)} at extension "
                  f"version {ext_version}")
        return 0
    except SystemExit:
        raise
    except Exception as exc:
        return exit_with_error(exc)


if __name__ == "__main__":
    raise SystemExit(main())
