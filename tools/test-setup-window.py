#!/usr/bin/env python3
# The real setup with its real window: install, a failing update, an update of a
# running UDM, removal, for one person and for everyone.
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
#
# /ALONE presses the button by itself and closes the window at the end. The old
# pages do not know that switch, so when the window does not open they wait for a
# click and the time limit here fails the run.
#
# Without -Setup only the text checks run, on any system.
#
# Usage: test-setup-window.py [-Setup <path to UDM-x.y.z-setup.exe>]
import hashlib
import os
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NSI = ROOT / "packaging" / "windows" / "installer.nsi"
CI_YML = ROOT / ".github" / "workflows" / "ci.yml"
PROGRAM = ROOT / "crates" / "gui" / "src" / "setup" / "program.rs"
UNINSTALL_KEY = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\UDM"
TIME_LIMIT = 180

failures = []


def check(cond, label):
    print(("PASS " if cond else "FAIL ") + label, flush=True)
    if not cond:
        failures.append(label)


def contract():
    nsi = NSI.read_bytes().decode("utf-8-sig").replace("\r\n", "\n")
    program = PROGRAM.read_text(encoding="utf-8")
    check("!define NO_WINDOW 99" in " ".join(nsi.split()) and "NO_WINDOW: i32 = 99" in program,
          "installer and window agree on the code for: no window")
    check("SetErrorLevel 10" in nsi and "WAS_RUNNING: u32 = 10" in program,
          "installer and window agree on the code for: UDM was running")
    check(nsi.count("Call ShowSetupWindow") == 1 and nsi.count("Call un.ShowSetupWindow") == 1,
          "setup and uninstaller each ask for the window once")
    for call in ("Call ShowSetupWindow", "Call un.ShowSetupWindow"):
        before = nsi[:nsi.find(call)].rstrip()
        check(before.endswith("${IfNot} ${Silent}"), "a silent run shows no window: " + call)
    check("kit_frame::select_renderer" in program,
          "the window has the CPU to fall back on where the graphics card cannot draw")
    check("tools/test-setup-window.py -Setup" in CI_YML.read_text(encoding="utf-8"),
          "CI runs this on the built setup")


# ------------------------------------------------------------ Windows leg

def installed_dir(hive):
    import winreg
    try:
        with winreg.OpenKey(hive, UNINSTALL_KEY, 0,
                            winreg.KEY_READ | winreg.KEY_WOW64_32KEY) as key:
            return winreg.QueryValueEx(key, "InstallLocation")[0].rstrip("\\")
    except OSError:
        return ""


def run(command):
    print("RUN  " + command, flush=True)
    started = time.monotonic()
    try:
        code = subprocess.run(command, timeout=TIME_LIMIT).returncode
    except subprocess.TimeoutExpired:
        code = "no end: the window did not open or did not close"
    print(f"     {code} after {time.monotonic() - started:.0f} s", flush=True)
    return code


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def udm_pids():
    out = subprocess.run(["tasklist", "/FI", "IMAGENAME eq UDM.exe", "/FO", "CSV", "/NH"],
                         capture_output=True, text=True, errors="replace", timeout=60).stdout
    return {line.split('","')[1] for line in out.splitlines() if line.startswith('"')}


def wait_for(condition, seconds):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if condition():
            return True
        time.sleep(0.5)
    return condition()


class Locked:
    """Holds a file so that nobody can replace, rename or remove it."""

    def __init__(self, path):
        self.path = path

    def __enter__(self):
        import ctypes
        from ctypes import wintypes
        self.kernel = ctypes.WinDLL("kernel32", use_last_error=True)
        self.kernel.CreateFileW.restype = wintypes.HANDLE
        self.kernel.CloseHandle.argtypes = [wintypes.HANDLE]
        # GENERIC_READ, shared for reading only, OPEN_EXISTING.
        self.handle = self.kernel.CreateFileW(str(self.path), 0x80000000, 1, None, 3, 0, None)
        assert self.handle not in (None, wintypes.HANDLE(-1).value), ctypes.get_last_error()

    def __exit__(self, *_):
        self.kernel.CloseHandle(self.handle)


def scope_leg(setup, switch, hive, folder):
    name = switch.strip("/").lower()
    udm = folder / "UDM.exe"

    check(run(f'"{setup}" {switch} /ALONE') == 0, f"{name}: the window installs")
    check(udm.exists(), f"{name}: UDM.exe is in {folder}")
    check(installed_dir(hive).lower() == str(folder).lower(), f"{name}: Windows lists UDM")
    if not udm.exists():
        return

    before = digest(udm)
    with Locked(folder / "UDM-cli.exe"):
        code = run(f'"{setup}" /ALONE')
    check(isinstance(code, int) and code != 0, f"{name}: a file in use is told as a failure")
    check(udm.exists() and digest(udm) == before, f"{name}: UDM is still there after it")

    subprocess.Popen([str(udm), "--minimized"])
    check(wait_for(udm_pids, 30), f"{name}: UDM runs")
    time.sleep(3)
    old = udm_pids()
    check(run(f'"{setup}" /ALONE') == 0, f"{name}: the window updates a running UDM")
    check(wait_for(lambda: udm_pids() - old, 30), f"{name}: UDM is open again after it")
    for pid in udm_pids():
        subprocess.run(["taskkill", "/F", "/PID", pid], capture_output=True, timeout=60)

    check(run(f'"{folder}\\uninstall.exe" /ALONE _?={folder}') == 0, f"{name}: the window removes")
    check(not udm.exists(), f"{name}: UDM.exe is gone")
    check(installed_dir(hive) == "", f"{name}: Windows no longer lists UDM")
    check(wait_for(lambda: not folder.exists(), 60), f"{name}: the folder is gone")


def windows_leg(setup):
    import winreg
    setup = Path(setup).resolve()
    check(setup.exists(), f"setup found at {setup}")
    for hive in (winreg.HKEY_CURRENT_USER, winreg.HKEY_LOCAL_MACHINE):
        check(installed_dir(hive) == "", "no UDM is installed before the run")
    if failures:
        return
    scope_leg(setup, "/PERUSER", winreg.HKEY_CURRENT_USER,
              Path(os.environ["LOCALAPPDATA"]) / "Programs" / "UDM")
    scope_leg(setup, "/PERMACHINE", winreg.HKEY_LOCAL_MACHINE,
              Path(os.environ["ProgramW6432"]) / "UDM")


def main(argv):
    contract()
    if argv[:1] == ["-Setup"] and len(argv) == 2:
        if sys.platform != "win32":
            print("SKIP the real setup runs on Windows only")
        else:
            windows_leg(argv[1])
    elif argv:
        print("usage: test-setup-window.py [-Setup <setup.exe>]")
        return 2
    print(f"{len(failures)} failed")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
