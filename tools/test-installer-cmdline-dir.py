#!/usr/bin/env python3
# Regression test: setup always installs into the /D=<dir> folder it is
# given (UDM 0.9.1 release rig, 2026-12-19).
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
#
# Faulty shape this guards against: NSIS sets $INSTDIR from /D before
# .onInit, but .onInit then called ApplyScope, which reset $INSTDIR to
# the scope's default folder (0.9.1) or to the installed copy's folder
# (#109). A test rig that ran "setup.exe /S /D=<scratch>" on a machine
# with UDM installed therefore wrote over the real copy. The elevated
# relaunch also dropped /D, because NSIS cuts " /D=..." off $CMDLINE
# and GetParameters never sees it.
#
# Contract checks (text only) run everywhere. With -Setup <setup.exe>
# on Windows, a behaviour leg runs the real installer silently in both
# scopes: a fresh /D install, then a second /D install while a copy
# already sits in the first folder, which must stay untouched.
#
# Usage: test-installer-cmdline-dir.py [-Setup <path to UDM-x.y.z-setup.exe>]
import hashlib
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NSI = ROOT / "packaging" / "windows" / "installer.nsi"
NIGHTLY = ROOT / ".github" / "workflows" / "battery-nightly.yml"

failures = []


def check(cond, label):
    print(("PASS " if cond else "FAIL ") + label)
    if not cond:
        failures.append(label)


def body(nsi, name):
    head = "Function " + name + "\n"
    start = nsi.find(head)
    if start < 0:
        return ""
    end = nsi.find("\nFunctionEnd", start)
    return nsi[start:end]


def contract():
    nsi = NSI.read_bytes().decode("utf-8-sig").replace("\r\n", "\n")
    lines = [line.strip() for line in nsi.split("\n")]

    check(not any(line.startswith("InstallDir ") for line in lines),
          "no InstallDir default, so an empty $INSTDIR at .onInit means no /D")

    on_init = body(nsi, ".onInit")
    capture = on_init.find("StrCpy $CmdLineDir $INSTDIR")
    check(capture >= 0, ".onInit captures the /D folder from $INSTDIR")
    first_other = min(
        (i for i in (on_init.find("ReadRegStr"), on_init.find("Call DetectExisting"),
                     on_init.find("Call ApplyScope")) if i >= 0),
        default=len(on_init),
    )
    check(0 <= capture < first_other,
          ".onInit captures /D before the registry reads and ApplyScope")

    apply_scope = body(nsi, "ApplyScope")
    override = apply_scope.find("StrCpy $INSTDIR $CmdLineDir")
    check(override >= 0, "ApplyScope points $INSTDIR at the /D folder")
    check(override > apply_scope.rfind("StrCpy $INSTDIR $ExistingDir")
          and override > apply_scope.rfind("$PROGRAMFILES64")
          and override > apply_scope.rfind("$LOCALAPPDATA"),
          "the /D folder wins over the installed copy's folder and both scope defaults")

    # Only ApplyScope may assign $INSTDIR in the installer (the
    # uninstaller runs from its own folder and never calls it).
    stray = []
    for name in ("ScopePageLeave", "UpdatePageLeave", ".onInit", "DirectoryPre",
                 "UpdatePageCreate", "ScopePageCreate", "WelcomePre"):
        if "StrCpy $INSTDIR" in body(nsi, name):
            stray.append(name)
    check(not stray, "no installer function but ApplyScope assigns $INSTDIR " + str(stray))

    relaunches = [line for line in lines if line.startswith('ExecShell "runas" "$EXEPATH"')]
    check(len(relaunches) >= 2, "both elevated relaunches are found")
    check(all(line.endswith('$CmdLineDirArg" SW_SHOWNORMAL') for line in relaunches),
          "every elevated relaunch passes /D on, as the last parameter")
    check('StrCpy $CmdLineDirArg " /D=$CmdLineDir"' in on_init,
          "the relaunch argument is built from the captured /D folder")

    update = body(nsi, "UpdatePageCreate")
    check("$CmdLineDir != $ExistingDir" in update,
          "the update page is skipped when /D names another folder")

    nightly = NIGHTLY.read_text(encoding="utf-8")
    check("tools/test-installer-cmdline-dir.py -Setup" in nightly,
          "the Windows packaging leg runs the /D behaviour leg on the built setup")


# ------------------------------------------------------------ Windows leg

UNINSTALL_KEY = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\UDM"


def install_location(hive):
    # Setup is a 32-bit process and writes its uninstall entry with no
    # SetRegView, so HKLM lands in the WOW6432Node view; read that view
    # (HKCU\Software is shared by both views).
    import winreg
    try:
        with winreg.OpenKey(hive, UNINSTALL_KEY, 0,
                            winreg.KEY_READ | winreg.KEY_WOW64_32KEY) as key:
            return winreg.QueryValueEx(key, "InstallLocation")[0]
    except OSError:
        return ""


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest() if path.exists() else None


def run_setup(setup, scope_switch, target):
    # /D must be last and unquoted (NSIS), so the command line is a
    # plain string here; the scratch paths carry no spaces.
    assert " " not in str(target), target
    cmd = f'"{setup}" /S {scope_switch} /D={target}'
    print("RUN  " + cmd)
    rc = subprocess.run(cmd, timeout=300).returncode
    if rc != 0:
        log = Path(os.environ.get("TEMP", tempfile.gettempdir())) / "UDM-setup-failure.log"
        if log.exists():
            print(log.read_text(encoding="utf-8", errors="replace"))
    return rc


def run_uninstall(folder):
    un = folder / "uninstall.exe"
    if un.exists():
        subprocess.run(f'"{un}" /S _?={folder}', timeout=300)


def scope_leg(setup, scratch, scope_switch, hive, default_dir):
    tag = scope_switch.strip("/").lower()
    first = scratch / f"{tag}-first"
    second = scratch / f"{tag}-second"
    default_exe = default_dir / "UDM.exe"
    default_before = digest(default_exe)

    rc = run_setup(setup, scope_switch, first)
    check(rc == 0, f"{tag}: fresh /D install exits 0 (rc={rc})")
    check((first / "UDM.exe").exists(), f"{tag}: fresh /D install lands in the /D folder")
    check(digest(default_exe) == default_before,
          f"{tag}: fresh /D install leaves the default folder alone")
    check(install_location(hive).rstrip("\\").lower() == str(first).lower(),
          f"{tag}: the uninstall entry names the /D folder")

    # The 0.9.1 rig case: a copy is already installed (here, in the
    # first folder) and setup runs again with /D at another folder.
    # A sentinel in the installed copy must survive untouched.
    sentinel = first / "UDM-cli.exe"
    sentinel.write_bytes(b"installed copy - must not be overwritten\n")
    before = digest(sentinel)
    rc = run_setup(setup, scope_switch, second)
    check(rc == 0, f"{tag}: second /D install exits 0 (rc={rc})")
    check((second / "UDM.exe").exists(),
          f"{tag}: with a copy installed, /D still wins over the installed folder")
    check(digest(sentinel) == before, f"{tag}: the installed copy is not written over")
    check(digest(default_exe) == default_before,
          f"{tag}: the default folder is still untouched")

    run_uninstall(second)
    shutil.rmtree(first, ignore_errors=True)


def windows_leg(setup):
    import winreg
    setup = Path(setup).resolve()
    check(setup.exists(), f"setup found at {setup}")
    if not setup.exists():
        return
    for hive, label in ((winreg.HKEY_CURRENT_USER, "per-user"),
                        (winreg.HKEY_LOCAL_MACHINE, "all-users")):
        check(install_location(hive) == "", f"runner has no {label} UDM installed before the leg")
    if failures:
        return
    base = Path(os.environ.get("RUNNER_TEMP", tempfile.gettempdir()))
    scratch = Path(tempfile.mkdtemp(prefix="udm-dtest-", dir=base))
    try:
        scope_leg(setup, scratch, "/PERUSER", winreg.HKEY_CURRENT_USER,
                  Path(os.environ["LOCALAPPDATA"]) / "Programs" / "UDM")
        scope_leg(setup, scratch, "/PERMACHINE", winreg.HKEY_LOCAL_MACHINE,
                  Path(os.environ["ProgramW6432"]) / "UDM")
    finally:
        shutil.rmtree(scratch, ignore_errors=True)


def main(argv):
    setup = None
    if argv[:1] == ["-Setup"] and len(argv) == 2:
        setup = argv[1]
    elif argv:
        print("Usage: test-installer-cmdline-dir.py [-Setup <setup.exe>]")
        return 2
    contract()
    if setup:
        if sys.platform != "win32":
            print("FAIL -Setup needs Windows")
            return 1
        windows_leg(setup)
    if failures:
        print(f"{len(failures)} check(s) failed")
        return 1
    print("all checks passed")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
