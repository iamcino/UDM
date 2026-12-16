#!/usr/bin/env python3
# Regression test: installer close-running handling is wall-clock
# bounded and install-dir exact (UDM 0.7.0 installer hang, J4).
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
#
# Faulty shape this guards against: installer.nsi polled a running
# GUI by spawning powershell + Get-CimInstance Win32_Process once per
# poll (16 spawns worst case, 5-8 s each on a loaded machine), and
# the tray-hiding GUI never exits on CloseMainWindow, so an upgrade
# over a running copy took 201-285 s. UDM-host/cli were not closed
# at all. Contract checks run everywhere; the behaviour leg runs on
# Windows against disposable renamed copies in temp dirs (the live
# install is never touched).
#
# Usage: test-installer-close-running.py
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NSI = ROOT / "packaging" / "windows" / "installer.nsi"
PS1 = ROOT / "packaging" / "windows" / "close-running-udm.ps1"

failures = []


def check(cond, label):
    print(("PASS " if cond else "FAIL ") + label)
    if not cond:
        failures.append(label)


def contract():
    nsi = NSI.read_text(encoding="utf-8")
    check("Get-CimInstance" not in nsi,
          "installer.nsi has no per-poll CIM enumeration")
    check("FindTargetPid" not in nsi,
          "installer.nsi has no spawn-per-poll FindTargetPid loop")
    calls = [line.strip() for line in nsi.splitlines()
             if "-File" in line and "close-running-udm.ps1" in line]
    native = r"$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe"
    check(len(calls) == 1 and '"$R7" -NoProfile' in calls[0]
          and '/TIMEOUT=20000' in calls[0]
          and f'IfFileExists "{native}" 0 +2\n    StrCpy $R7 "{native}"' in nsi
          and 'StrCpy $R7 "powershell.exe"' in nsi,
          "one bounded Sysnative invocation with fallback, no plain-only call")
    install = nsi.split('!insertmacro CloseRunningUdmFunc "un."')[1]
    check(0 <= install.find('Call CloseRunningUdm') < install.index('Delete ')
          and 'StrCpy $CloseDir "$OtherScopeDir"' in install
          and install.count('Call CloseRunningUdm') == 2
          and '/TIMEOUT=90000' in install,
          "preflight both scopes before migration and marker removal")
    uninstall = nsi.split('Section "Uninstall"')[1].split('Delete ')[0]
    shared = nsi.split('!macro CloseRunningUdmFunc')[1].split('!macroend')[0]
    check('Call un.CloseRunningUdm' in uninstall and 'Abort' in shared
          and 'SetErrorLevel 3' in shared and '$CloseExit != "0"' in shared, "uninstall aborts before deletion")
    check(0 < install.find("--register-all") < install.find("$WasRunning == 1")
          and "IfErrors install_failed" in install and "StrCmp $R0" in install,
          "copy and registration errors guard relaunch")
    check("close-running-udm.ps1" in nsi,
          "installer.nsi runs the shipped close-running script")
    check("WAS_RUNNING=1" in nsi,
          "installer.nsi reads WAS_RUNNING for the relaunch decision")
    check("SetErrorLevel 3" in nsi,
          "installer still aborts loudly (errorlevel 3) if close fails")
    # The message text lives in the UdmMachineKeysLeft language string.
    check('"$(UdmMachineKeysLeft)" /SD IDOK' in nsi
          and 'Everything stored per-user has been removed."' in nsi,
          "silent machine-key warning has a default")
    check(PS1.is_file(), "close-running-udm.ps1 exists")
    if not PS1.is_file():
        return
    ps1 = PS1.read_text(encoding="utf-8")
    check("Get-CimInstance" not in ps1,
          "close script uses no CIM enumeration")
    check("Stopwatch" in ps1 and "$CloseCapMs" in ps1,
          "close script waits on wall-clock deadlines")
    for name in ("UDM", "UDM-host", "UDM-cli"):
        check(name in ps1, f"close script covers {name}.exe")
    check("[IO.FileShare]::None" in ps1 and "foreach ($name in $names)" in ps1
          and "Test-Replaceable" in ps1 and "while (" in ps1,
          "check all image locks on both clear paths")
    check("Call un.RemoveImages" in nsi and "SetErrorLevel 5" in nsi,
          "uninstall verifies image removal and reports failure")
    check("GetDirectoryName" in ps1,
          "close script verifies the exact image directory")


def spawn_sleeper(exe_path):
    return subprocess.Popen(
        [str(exe_path), "-NoProfile", "-Command", "Start-Sleep -Seconds 120"],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def behaviour():
    if os.name != "nt":
        print("SKIP behaviour leg: not Windows (contract leg still ran)")
        return
    ps_exe = Path(os.environ["SystemRoot"]) / "System32" / "WindowsPowerShell" / "v1.0" / "powershell.exe"
    with tempfile.TemporaryDirectory(prefix="udm-close-test-", ignore_cleanup_errors=True) as td:
        install = Path(td) / "install"
        other = Path(td) / "other"
        install.mkdir()
        other.mkdir()
        procs = {}
        try:
            for name in ("UDM.exe", "UDM-host.exe", "UDM-cli.exe", "sleepy.exe"):
                shutil.copy(ps_exe, install / name)
            shutil.copy(ps_exe, other / "UDM.exe")
            for name in ("UDM.exe", "UDM-host.exe", "UDM-cli.exe", "sleepy.exe"):
                procs[name] = spawn_sleeper(install / name)
            procs["other"] = spawn_sleeper(other / "UDM.exe")
            time.sleep(1.0)
            for name, p in procs.items():
                check(p.poll() is None, f"fixture {name} running before close")

            start = time.monotonic()
            run = subprocess.run(
                [str(ps_exe), "-NoProfile", "-ExecutionPolicy", "Bypass",
                 "-File", str(PS1), "-InstallDir", str(install),
                 "-GracefulSeconds", "2", "-KillSeconds", "5"],
                capture_output=True, text=True, timeout=60)
            wall = time.monotonic() - start
            print(run.stdout)
            check(run.returncode == 0, f"close script exit 0 (got {run.returncode})")
            check("WAS_RUNNING=1" in run.stdout, "WAS_RUNNING=1 reported")
            check("RESULT=clear" in run.stdout, "RESULT=clear reported")
            check(wall < 20, f"close handling wall {wall:.1f}s under 20s bound")
            for name in ("UDM.exe", "UDM-host.exe", "UDM-cli.exe"):
                check(procs[name].wait(timeout=10) is not None,
                      f"install-dir {name} terminated")
            check(procs["other"].poll() is None,
                  "negative: UDM.exe outside install dir not killed")
            check(procs["sleepy.exe"].poll() is None,
                  "negative: unrelated process in install dir not killed")

            run2 = subprocess.run(
                [str(ps_exe), "-NoProfile", "-ExecutionPolicy", "Bypass",
                 "-File", str(PS1), "-InstallDir", str(install),
                 "-GracefulSeconds", "2", "-KillSeconds", "5"],
                capture_output=True, text=True, timeout=60)
            check(run2.returncode == 0 and "WAS_RUNNING=0" in run2.stdout,
                  "already-clear run exits 0 with WAS_RUNNING=0")

            # Pin the first probe until a replacement starts. A snapshot-only
            # closer will report a residual lock or miss the new PID.
            procs["first"] = spawn_sleeper(install / "UDM.exe")
            with (install / "UDM-host.exe").open("rb"):
                closer = subprocess.Popen(run2.args, stdout=subprocess.PIPE, text=True)
                procs["closer"] = closer
                procs["first"].wait(timeout=12)
                procs["replacement"] = spawn_sleeper(install / "UDM.exe")
                with (install / "UDM-cli.exe").open("rb"):
                    time.sleep(.5)
            output = closer.communicate(timeout=20)[0]
            check(closer.returncode == 0 and procs["replacement"].poll() is not None
                  and "WAS_RUNNING=1" in output, "respawn and recreated lock recover")
            if procs["replacement"].poll() is None:
                procs["replacement"].kill()
                procs["replacement"].wait()

            # An open file without a matching process must also block setup.
            with (install / "UDM-host.exe").open("rb"):
                start = time.monotonic()
                locked = subprocess.run(run2.args, capture_output=True, text=True, timeout=20)
            print(f"persistent lock exit={locked.returncode} wall={time.monotonic()-start:.2f}s")
            check(6.9 <= time.monotonic() - start < 20 and locked.returncode == 3 and "RESULT=locked" in locked.stdout,
                  "residual host lock fails closed")

            # Simulate a new lock after unregister. The running image can
            # move but cannot be overwritten while its section is mapped.
            procs["late"] = spawn_sleeper(install / "UDM.exe")
            time.sleep(.5)
            removal = subprocess.run(run2.args + ["-RemoveImages"],
                                     capture_output=True, text=True, timeout=20)
            check(removal.returncode == 0 and "RENAMED" in removal.stdout
                  and not any((install / n).exists() for n in
                              ("UDM.exe", "UDM-host.exe", "UDM-cli.exe")),
                  "uninstall moves late locked image and proves absence")
            blocked = install / "UDM-cli.exe"
            blocked.write_bytes(b"busy")
            with blocked.open("rb"):
                denied = subprocess.run(run2.args + ["-RemoveImages"],
                                        capture_output=True, text=True, timeout=20)
            check(denied.returncode == 5 and blocked.exists(),
                  "uninstall cannot succeed with an immovable image")
            run3 = subprocess.run(
                [str(ps_exe), "-NoProfile", "-ExecutionPolicy", "Bypass",
                 "-File", str(PS1), "-InstallDir", str(install),
                 "-GracefulSeconds", "99"],
                capture_output=True, text=True, timeout=60)
            check(run3.returncode == 2,
                  f"out-of-bounds wait refused exit 2 (got {run3.returncode})")
        finally:
            for p in procs.values():
                if p.poll() is None:
                    p.kill()
            for p in procs.values():
                try:
                    p.wait(timeout=10)
                except Exception:
                    pass


def main():
    contract()
    behaviour()
    if failures:
        print(f"FAILED {len(failures)} check(s)")
        return 1
    print("ALL PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
