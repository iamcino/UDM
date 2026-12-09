#!/usr/bin/env python3
# Build and package an immutable local review candidate from a clean commit.
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import sys
import zipfile
from datetime import datetime, timezone

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "tools"))
from pscli import parse_ps_args, exit_with_error

USAGE = "Usage: package-review.py -OutputDirectory <dir> [-CargoPath <cargo>]"


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        args = parse_ps_args(argv, {"OutputDirectory": "", "CargoPath": "cargo"}, mandatory=("OutputDirectory",), usage=USAGE)
        repo = Path(__file__).resolve().parents[2]
        commit = subprocess.run(["git", "rev-parse", "HEAD"], cwd=repo, capture_output=True, text=True)
        if commit.returncode != 0:
            raise RuntimeError("Cannot identify source commit")
        commit = commit.stdout.strip()
        status = subprocess.run(["git", "status", "--porcelain"], cwd=repo, capture_output=True, text=True)
        if status.stdout:
            raise RuntimeError("Commit source changes before packaging")
        name = f"UDM-0.2.0-review-{commit[:12]}"
        folder = Path(args["OutputDirectory"]) / name
        zip_path = Path(str(folder) + "-portable.zip")
        if folder.exists() or zip_path.exists():
            raise RuntimeError(f"Candidate already exists: {folder}; use a new output directory to repeat verification")
        build = subprocess.run([
            args["CargoPath"], "build", "--release", "--target", "x86_64-pc-windows-msvc",
            "--no-default-features", "-p", "udm-gui", "-p", "udm-cli", "--locked", "--offline",
        ], cwd=repo)
        if build.returncode != 0:
            raise RuntimeError("Windows release build failed")
        folder.mkdir(parents=True, exist_ok=True)
        metadata = [
            "UDM local review candidate; independent review pending.",
            f"Source commit: {commit}",
            "Packaged UTC: " + datetime.now(timezone.utc).isoformat().replace("+00:00", "Z"),
            "Target: x86_64-pc-windows-msvc; release; no-default-features; locked offline build.",
            "Portable mode stores data beside the executables. This is not a stable release.",
        ]
        hashes = {}
        for binary in ("UDM.exe", "UDM-cli.exe"):
            shutil.copy2(repo / "target" / "x86_64-pc-windows-msvc" / "release" / binary, folder / binary)
            hashes[binary] = sha256(folder / binary)
            metadata.append(f"{binary} SHA256 {hashes[binary]}")
        shutil.copy2(repo / "LICENSE", folder / "LICENSE.txt")
        shutil.copy2(repo / "docs" / "PRIVACY.md", folder / "PRIVACY.md")
        shutil.copy2(repo / "crates" / "gui" / "vendor" / "cino-ui" / "LICENSE", folder / "CINO-UI-LICENSE.txt")
        shutil.copy2(repo / "crates" / "gui" / "vendor" / "cino-ui" / "ui" / "fonts" / "OFL.txt", folder / "BE-VIETNAM-PRO-OFL.txt")
        (folder / "UDM.portable").touch()
        (folder / "BUILD.txt").write_text("\n".join(metadata) + "\n", encoding="utf-8")
        if zip_path.exists():
            zip_path.unlink()
        with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED) as archive:
            for file in sorted(p for p in folder.rglob("*") if p.is_file()):
                archive.write(file, file.relative_to(folder).as_posix())
        with zipfile.ZipFile(zip_path, "r") as archive:
            for binary in ("UDM.exe", "UDM-cli.exe"):
                try:
                    data = archive.read(binary)
                except KeyError:
                    raise RuntimeError(f"Archive missing {binary}") from None
                actual = hashlib.sha256(data).hexdigest()
                if actual != hashes[binary]:
                    raise RuntimeError(f"Archive hash mismatch: {binary}")
            archived_metadata = archive.read("BUILD.txt").decode("utf-8")
            for line in metadata:
                if line not in archived_metadata:
                    raise RuntimeError("Archive metadata mismatch")
        zip_hash = sha256(zip_path)
        Path(str(zip_path) + ".sha256").write_text(f"{zip_hash}  {zip_path.name}\n", encoding="utf-8")
        print(f"Verified candidate: {zip_path}")
        print(f"SHA256: {zip_hash}")
        return 0
    except SystemExit:
        raise
    except Exception as exc:
        return exit_with_error(exc)


if __name__ == "__main__":
    raise SystemExit(main())
