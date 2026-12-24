#!/usr/bin/env python3
# Build + package udm on a Windows 11 machine.
# Produces the GUI, CLI, browser Native Messaging host, per-user NSIS installer,
# portable zip and standalone extension zips under dist/.
import ctypes
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import traceback
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "tools"))
from pscli import parse_ps_args

USAGE = "Usage: build.py [-Profile <release|debug>] [-SkipInstaller] [-NoSlintCompile] [-Sign] [-PfxPath <file>] [-InstallerLang <default|en-US|vi-VN>]"
STEP = "startup"


def step(name):
    global STEP
    STEP = name
    print(f"==> [{time.strftime('%H:%M:%S')}] {name}", flush=True)


def run(command, cwd=None):
    result = subprocess.run(command, cwd=cwd)
    if result.returncode != 0:
        raise RuntimeError(f"{Path(command[0]).name} failed with exit code {result.returncode}")
    return result


def write_zip(source_dir, zip_path):
    source_dir = Path(source_dir)
    zip_path = Path(zip_path)
    if zip_path.exists():
        zip_path.unlink()
    base = source_dir.resolve()
    with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        for file in sorted((p for p in source_dir.rglob("*") if p.is_file()), key=lambda p: str(p)):
            resolved = file.resolve()
            try:
                rel = resolved.relative_to(base).as_posix()
            except ValueError:
                raise RuntimeError(f"zip source file outside its root: {file}") from None
            info = zipfile.ZipInfo(rel, date_time=time.localtime(file.stat().st_mtime)[:6])
            info.compress_type = zipfile.ZIP_DEFLATED
            with open(file, "rb") as f:
                archive.writestr(info, f.read(), compresslevel=9)
    assert_zip_layout(zip_path, False)


def raw_zip_entry_names(zip_path):
    data = Path(zip_path).read_bytes()
    eocd = -1
    for i in range(len(data) - 22, -1, -1):
        if data[i:i + 4] == b"PK\x05\x06":
            eocd = i
            break
    if eocd < 0:
        raise RuntimeError(f"not a zip file: {zip_path}")
    count = struct.unpack_from("<H", data, eocd + 10)[0]
    pos = struct.unpack_from("<I", data, eocd + 16)[0]
    names = []
    for _ in range(count):
        if data[pos:pos + 4] != b"PK\x01\x02":
            raise RuntimeError(f"corrupt central directory in {zip_path}")
        name_len = struct.unpack_from("<H", data, pos + 28)[0]
        extra_len = struct.unpack_from("<H", data, pos + 30)[0]
        comment_len = struct.unpack_from("<H", data, pos + 32)[0]
        names.append(data[pos + 46:pos + 46 + name_len].decode("utf-8"))
        pos += 46 + name_len + extra_len + comment_len
    return names


def assert_zip_layout(zip_path, portable_root, version=None):
    names = raw_zip_entry_names(zip_path)
    for name in names:
        if "\\" in name:
            raise RuntimeError(f"zip entry with a backslash name in {zip_path}: {name}")
    if portable_root:
        for exe in ("udm.exe", "udm-cli.exe", "udm-host.exe"):
            if exe not in names:
                raise RuntimeError(f"portable zip is missing root entry {exe} in {zip_path}")
        for caps in ("UDM.exe", "UDM-cli.exe", "UDM-host.exe", "UDM.portable"):
            if caps in names:
                raise RuntimeError(f"portable zip carries caps entry {caps} in {zip_path}: the shipped 0.4.0 updater pins exact lowercase member names (bridge)")
        markers = [x for x in names if x == "udm.portable"]
        if len(markers) != 1:
            raise RuntimeError(f"portable zip must contain exactly one udm.portable entry in {zip_path} (found {len(markers)})")
        if version:
            ff = f"extension/udm-extension-firefox-{version}.zip"
            ff_entries = [x for x in names if x == ff]
            if len(ff_entries) != 1:
                raise RuntimeError(f"portable zip must contain exactly one {ff} entry in {zip_path} (found {len(ff_entries)})")


def free_memory_mb():
    if os.name != "nt":
        return 0
    class MemoryStatus(ctypes.Structure):
        _fields_ = [
            ("length", ctypes.c_ulong), ("memory_load", ctypes.c_ulong),
            ("total_phys", ctypes.c_ulonglong), ("avail_phys", ctypes.c_ulonglong),
            ("total_page", ctypes.c_ulonglong), ("avail_page", ctypes.c_ulonglong),
            ("total_virtual", ctypes.c_ulonglong), ("avail_virtual", ctypes.c_ulonglong),
            ("avail_extended", ctypes.c_ulonglong),
        ]
    status = MemoryStatus()
    status.length = ctypes.sizeof(status)
    ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(status))
    return status.avail_phys / (1024 * 1024)


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        args = parse_ps_args(argv, {
            "Profile": "release", "SkipInstaller": False, "NoSlintCompile": False,
            "Sign": False, "PfxPath": "", "InstallerLang": "",
        }, usage=USAGE)
        if args["Profile"] not in ("release", "debug"):
            raise RuntimeError('Profile must be "release" or "debug"')
        installer_lang = args["InstallerLang"]
        if not installer_lang:
            installer_lang = os.environ.get("UDM_INSTALLER_LANG", "")
        if not installer_lang:
            installer_lang = "default"
        if installer_lang not in ("default", "en-US", "vi-VN"):
            raise RuntimeError(
                f"unknown installer language '{installer_lang}' (expected default|en-US|vi-VN)"
            )
        root = Path(__file__).resolve().parents[2]
        dist = root / "dist"
        cargo_text = (root / "Cargo.toml").read_text(encoding="utf-8")
        version_match = re.search(r'(?m)^version\s*=\s*"([^"]+)"', cargo_text)
        if not version_match:
            raise RuntimeError("could not read workspace version from Cargo.toml")
        version = version_match.group(1)
        pin_text = (root / "crates" / "core" / "src" / "updater.rs").read_text(encoding="utf-8")
        pin_match = re.search(r'pub const PINNED_SPKI_SHA256_HEX: &str\s*=\s*"([0-9a-f]{64})"', pin_text)
        if not pin_match:
            raise RuntimeError("could not read PINNED_SPKI_SHA256_HEX from crates/core/src/updater.rs")
        update_pin = pin_match.group(1)

        dist.mkdir(parents=True, exist_ok=True)
        step("environment")
        free_disk = shutil.disk_usage(dist.anchor).free / (1024 * 1024)
        print(f"  free RAM {free_memory_mb():.0f} MB, free disk {free_disk:.0f} MB")

        feature_args = ["--no-default-features"] if args["NoSlintCompile"] else []
        step(f"cargo build ({args['Profile']})")
        target_root = Path(os.environ.get("CARGO_TARGET_DIR") or root / "target")
        cargo_cmd = ["cargo", "build"]
        if args["Profile"] == "release":
            cargo_cmd.append("--release")
        cargo_cmd += ["--locked", *feature_args, "-p", "udm-gui", "-p", "udm-cli", "-p", "udm-host"]
        result = subprocess.run(cargo_cmd, cwd=root)
        if result.returncode != 0:
            raise RuntimeError("cargo build failed")
        bin_dir = target_root / args["Profile"]

        for src_name, dst_name in (
            ("UDM.exe", "UDM.exe"), ("UDM-cli.exe", "UDM-cli.exe"), ("UDM-host.exe", "UDM-host.exe"),
        ):
            shutil.copyfile(bin_dir / src_name, dist / dst_name)
        for src, dst in (
            (root / "LICENSE", dist / "LICENSE.txt"),
            (root / "docs" / "PRIVACY.md", dist / "PRIVACY.md"),
            (root / "packaging" / "licenses" / "CINO-UI-LICENSE.txt", dist / "CINO-UI-LICENSE.txt"),
            (root / "crates" / "gui" / "assets" / "glyphs" / "sources" / "LICENSE-Fluent.txt", dist / "FLUENT-ICONS-LICENSE.txt"),
            (root / "crates" / "gui" / "assets" / "glyphs" / "sources" / "BROWSER-MARKS-NOTICE.txt", dist / "BROWSER-MARKS-NOTICE.txt"),
            (root / "packaging" / "licenses" / "BE-VIETNAM-PRO-OFL.txt", dist / "BE-VIETNAM-PRO-OFL.txt"),
        ):
            shutil.copyfile(src, dst)

        ext_src = root / "extension"
        ext_files = ["background.js", "integration.js", "links.css", "links.html", "links.js", "menus.js", "news.js", "capture_rules.js", "capture.js", "media.js", "media_button.js", "options.html", "options.js", "page_links.js", "popup.css", "popup.html", "popup.js", "sent.css", "sent.html", "sent.js", "strings.js", "theme.css", "theme.js", "README.md"]
        for browser in ("chrome", "firefox"):
            dest = dist / "extension" / browser
            (dest / "icons").mkdir(parents=True, exist_ok=True)
            for filename in ext_files:
                shutil.copyfile(ext_src / filename, dest / filename)
            for icon in (ext_src / "icons").glob("*.png"):
                shutil.copyfile(icon, dest / "icons" / icon.name)
            shutil.copytree(ext_src / "icons" / "theme", dest / "icons" / "theme", dirs_exist_ok=True)
            for locale_dir in (ext_src / "_locales").glob("*"):
                if (locale_dir / "messages.json").is_file():
                    (dest / "_locales" / locale_dir.name).mkdir(parents=True, exist_ok=True)
                    shutil.copyfile(locale_dir / "messages.json", dest / "_locales" / locale_dir.name / "messages.json")
            manifest = "manifest.firefox.json" if browser == "firefox" else "manifest.json"
            shutil.copyfile(ext_src / manifest, dest / "manifest.json")
            write_zip(dest, dist / f"udm-extension-{browser}-{version}.zip")
        shutil.copyfile(dist / f"udm-extension-firefox-{version}.zip", dist / "extension" / f"udm-extension-firefox-{version}.zip")

        def sign_file(file):
            command = [sys.executable, str(root / "tools" / "signing" / "sign.py"), "-Path", str(file), "-ProjectName", "UDM"]
            if args["PfxPath"]:
                command += ["-PfxPath", args["PfxPath"]]
            result = subprocess.run(command, cwd=root)
            if result.returncode != 0:
                raise RuntimeError(f"sign.py failed with exit code {result.returncode}")

        if args["Sign"]:
            step("signing executables")
            sign_file(dist / "UDM.exe")
            sign_file(dist / "UDM-cli.exe")
            sign_file(dist / "UDM-host.exe")

        if not args["SkipInstaller"]:
            step("installer encoding check")
            check_result = subprocess.run(
                [sys.executable, str(root / "tools" / "check-installer-encoding.py")],
                cwd=root,
            )
            if check_result.returncode != 0:
                raise RuntimeError("installer encoding check failed")
            if not shutil.which("makensis"):
                for nsis_dir in (r"C:\Program Files (x86)\NSIS", r"C:\Program Files\NSIS"):
                    if (Path(nsis_dir) / "makensis.exe").exists():
                        os.environ["PATH"] = nsis_dir + os.pathsep + os.environ.get("PATH", "")
                        break
            if not shutil.which("makensis"):
                raise RuntimeError("makensis not found on PATH or in the standard NSIS install dirs")
            step("makensis")
            result = subprocess.run(["makensis", f"/V2", "/INPUTCHARSET", "UTF8", f"/DVERSION={version}", f"/DUDM_SPKI_PIN={update_pin}", f"/DUDM_INSTALLER_LANG={installer_lang}", "installer.nsi"], cwd=root / "packaging" / "windows")
            if result.returncode != 0:
                raise RuntimeError("makensis failed")
            if args["Sign"]:
                step("signing installer")
                sign_file(dist / f"UDM-{version}-setup.exe")

        step("portable zip")
        portable = Path(os.environ.get("TEMP", tempfile.gettempdir())) / "udm-portable"
        shutil.rmtree(portable, ignore_errors=True)
        portable.mkdir(parents=True, exist_ok=True)
        for src_name, dst_name in (("UDM.exe", "udm.exe"), ("UDM-cli.exe", "udm-cli.exe"), ("UDM-host.exe", "udm-host.exe")):
            shutil.copyfile(dist / src_name, portable / dst_name)
        for filename in ("LICENSE.txt", "PRIVACY.md", "CINO-UI-LICENSE.txt", "FLUENT-ICONS-LICENSE.txt", "BROWSER-MARKS-NOTICE.txt", "BE-VIETNAM-PRO-OFL.txt"):
            shutil.copyfile(dist / filename, portable / filename)
        if (portable / "extension").exists():
            shutil.rmtree(portable / "extension")
        shutil.copytree(dist / "extension", portable / "extension")
        (portable / "udm.portable").touch()
        write_zip(portable, dist / f"UDM-{version}-portable.zip")
        assert_zip_layout(dist / f"UDM-{version}-portable.zip", True, version)

        step("artifact assertion")
        expected = [
            "UDM.exe", "UDM-cli.exe", "UDM-host.exe", "LICENSE.txt", "PRIVACY.md",
            f"udm-extension-chrome-{version}.zip", f"udm-extension-firefox-{version}.zip",
            f"UDM-{version}-portable.zip",
        ]
        if not args["SkipInstaller"]:
            expected.append(f"UDM-{version}-setup.exe")
        missing = [name for name in expected if not (dist / name).is_file() or (dist / name).stat().st_size == 0]
        if missing:
            raise RuntimeError("dist is missing or empty: " + ", ".join(missing))
        print(f"  all {len(expected)} expected artifacts present and non-empty")
        step(f"done. artifacts in {dist}")
        for item in sorted(dist.iterdir(), key=lambda p: p.name):
            print(f"{item.name}\t{item.stat().st_size if item.is_file() else ''}")
        return 0
    except SystemExit:
        raise
    except Exception as exc:
        tb = traceback.extract_tb(sys.exc_info()[2])
        frame = tb[-1] if tb else None
        print(f"BUILD FAILED at step '{STEP}': {exc}")
        if frame:
            print(f"  at {frame.filename}:{frame.lineno}")
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
