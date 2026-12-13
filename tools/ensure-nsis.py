#!/usr/bin/env python3
# Put NSIS 3 (makensis) on PATH for a hosted Windows build without depending on a live package feed.
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.parse
import urllib.request
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from pscli import parse_ps_args

USAGE = "Usage: ensure-nsis.py -CacheDir <dir> [-Version <version>] [-Sha256 <hex>] [-Url <url>] [-InstallDir <dir>] [-SkipPreinstalled] [-DownloadAttempts <n>] [-DownloadTimeoutSec <n>]"


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def makensis_version(exe):
    try:
        result = subprocess.run([str(exe), "/VERSION"], capture_output=True)
    except OSError:
        return None
    if result.returncode != 0:
        return None
    return result.stdout.decode("utf-8", errors="replace").strip()


def use_nsis(directory, source, detail):
    directory = str(directory)
    exe = Path(directory) / "makensis.exe"
    ver = makensis_version(exe)
    os.environ["PATH"] = directory + os.pathsep + os.environ.get("PATH", "")
    if os.environ.get("GITHUB_PATH"):
        with open(os.environ["GITHUB_PATH"], "a", encoding="utf-8") as f:
            f.write(directory + "\n")
    if os.environ.get("GITHUB_OUTPUT"):
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as f:
            f.write(f"source={source}\n")
    print(f"NSIS source: {source} ({detail}) makensis {ver} at {exe}")


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        args = parse_ps_args(argv, {
            "Version": "3.13",
            "Sha256": "ba63dffc4410ee89193e1cb5a41989991bd77c61068da17e3156d136b7b0b3d8",
            "Url": "",
            "CacheDir": "",
            "InstallDir": "",
            "SkipPreinstalled": False,
            "DownloadAttempts": 3,
            "DownloadTimeoutSec": 60,
        }, mandatory=("CacheDir",), usage=USAGE)
        version = args["Version"]
        expected_sha = args["Sha256"].lower()
        url = args["Url"] or f"https://downloads.sourceforge.net/project/nsis/NSIS%203/{version}/nsis-{version}.zip"
        install_dir = Path(args["InstallDir"]) if args["InstallDir"] else Path(os.environ.get("RUNNER_TEMP") or tempfile.gettempdir()) / f"udm-nsis-{version}"
        cache_dir = Path(args["CacheDir"])
        zip_name = f"nsis-{version}.zip"
        tried = []

        def expand_nsis(zip_path):
            if install_dir.exists():
                shutil.rmtree(install_dir)
            install_dir.mkdir(parents=True, exist_ok=True)
            with zipfile.ZipFile(zip_path) as archive:
                archive.extractall(install_dir)
            directory = install_dir / f"nsis-{version}"
            ver = makensis_version(directory / "makensis.exe")
            if ver != f"v{version}":
                raise RuntimeError(f"unpacked makensis reports '{ver}', expected v{version}")
            return directory

        # 1. preinstalled
        if args["SkipPreinstalled"]:
            tried.append("preinstalled: skipped (-SkipPreinstalled)")
        else:
            candidates = []
            on_path = shutil.which("makensis")
            if on_path:
                candidates.append(str(Path(on_path).parent))
            for pf in (os.environ.get("ProgramFiles(x86)"), os.environ.get("ProgramFiles")):
                if pf:
                    candidates.append(str(Path(pf) / "NSIS"))
            found = None
            for directory in candidates:
                ver = makensis_version(Path(directory) / "makensis.exe")
                if ver and ver.startswith("v3."):
                    found = directory
                    break
            if found:
                use_nsis(found, "preinstalled", "runner image or host install")
                return 0
            tried.append("preinstalled: no NSIS 3 makensis on PATH or in " + ", ".join(candidates))

        # 2. cache
        cache_dir.mkdir(parents=True, exist_ok=True)
        cached_zip = cache_dir / zip_name
        if cached_zip.exists():
            if sha256(cached_zip) == expected_sha:
                try:
                    directory = expand_nsis(cached_zip)
                    use_nsis(directory, "cache", f"{cached_zip}, SHA256 {expected_sha} verified")
                    return 0
                except Exception as exc:
                    tried.append(f"cache: {cached_zip} matched the pin but did not unpack to a working makensis: {exc}")
            else:
                tried.append(f"cache: {cached_zip} does not match the pinned SHA256 {expected_sha} - discarded")
            cached_zip.unlink(missing_ok=True)
        else:
            tried.append(f"cache: miss ({cached_zip} not present)")

        # 3. pinned download
        partial = Path(str(cached_zip) + ".partial")
        last_error = ""
        for attempt in range(1, args["DownloadAttempts"] + 1):
            try:
                partial.unlink(missing_ok=True)
                if url.lower().startswith("file://"):
                    source = urllib.request.url2pathname(urllib.parse.urlparse(url).path)
                    shutil.copyfile(source, partial)
                else:
                    request = urllib.request.Request(url, headers={"User-Agent": "Wget"})
                    with urllib.request.urlopen(request, timeout=args["DownloadTimeoutSec"]) as response, open(partial, "wb") as out:
                        shutil.copyfileobj(response, out)
                if sha256(partial) != expected_sha:
                    got = sha256(partial)
                    partial.unlink(missing_ok=True)
                    last_error = f"checksum mismatch (got {got}, pinned {expected_sha})"
                    break
                partial.replace(cached_zip)
                directory = expand_nsis(cached_zip)
                use_nsis(directory, "download", f"{url}, SHA256 {expected_sha} verified, kept in {cache_dir}")
                return 0
            except Exception as exc:
                last_error = str(exc)
                print(f"NSIS download attempt {attempt}/{args['DownloadAttempts']} failed: {last_error}")
                if attempt < args["DownloadAttempts"]:
                    time.sleep(5 * attempt)
        partial.unlink(missing_ok=True)
        tried.append(f"pinned download: {url} failed: {last_error}")

        msg = f"NSIS 3 toolchain (makensis {version}) is not available; the build was not started. Sources tried: " + " ".join(f"[{x}]" for x in tried)
        print(msg)
        if os.environ.get("GITHUB_ACTIONS"):
            print(f"::error title=NSIS toolchain unavailable::{msg}")
        return 1
    except SystemExit:
        raise
    except Exception as exc:
        print(str(exc), file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
