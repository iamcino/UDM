"""Run the production image sections without any registry or shortcut actions."""
from contextlib import ExitStack
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / "packaging/windows"
NSIS = Path(os.environ["ProgramFiles(x86)"]) / "NSIS/makensis.exe"
PS = Path(os.environ["SystemRoot"]) / "System32/WindowsPowerShell/v1.0/powershell.exe"
NAMES = ["UDM.exe", "UDM-cli.exe", "UDM-host.exe"]


def build(root):
    text = (SRC / "installer.nsi").read_text(encoding="utf8")

    def part(start, end):
        return text[text.index(start):text.index(end, text.index(start))]

    shutil.copy(SRC / "close-running-udm.ps1", root)
    images = part('    Delete "$INSTDIR\\quget.portable"', '    File /oname=LICENSE')
    images = images.replace(r"..\..\dist", str(ROOT / "dist"))
    verify = '    StrCpy $R1 10' if 'verify_image:' in images else '    ${GetFileVersion}'
    assert verify in images
    images = images.replace(verify, '    IfFileExists "$EXEDIR\\verify" 0 +2\n    Call Inject\n' + verify, 1)
    # Substitute only the registration command. Never invoke a real host.
    register = part('        ExecWait \'"$INSTDIR\\${HOSTEXE}" --register-all', '    ${EndIf}')
    register = register.replace('"$INSTDIR\\${HOSTEXE}" --register-all', '"$SYSDIR\\cmd.exe" /d /c exit 17')
    assert '--register-all' not in register
    script = r'''
Unicode true
RequestExecutionLevel user
Name Disposable
OutFile rig.exe
!include LogicLib.nsh
!include FileFunc.nsh
!include StrFunc.nsh
${StrStr}
${UnStrStr}
Var FailureStage
Var WasRunning
Var CloseExit
Var CloseDir
Var CloseMode
''' + part('!define APPNAME', '!ifndef UDM_SPKI_PIN') + part(
        '!macro CloseRunningUdmFunc', 'Section "UDM"'
    ) + part('Function un.RemoveImages', 'Section "Uninstall"') + r'''
Function Inject
    FileOpen $0 "$EXEDIR\ready" w
    FileClose $0
    Sleep 600
FunctionEnd
Section
    StrCpy $INSTDIR "$EXEDIR\target"
    StrCpy $WasRunning 0
    StrCpy $CloseDir "$INSTDIR"
    Call CloseRunningUdm
    IfFileExists "$EXEDIR\verify" +2 0
    Call Inject
''' + images + r'''
    IfFileExists "$EXEDIR\register" 0 skip_registration
    ClearErrors
''' + register + r'''
    skip_registration:
    WriteUninstaller "$EXEDIR\un.exe"
    WriteINIStr "$EXEDIR\state.ini" run gui "$WasRunning"
    Goto install_done
''' + part('    install_failed:', 'SectionEnd') + r'''
SectionEnd
Section "Uninstall"
    StrCpy $CloseDir "$INSTDIR"
    Call un.CloseRunningUdm
    Call un.RemoveImages
SectionEnd
'''
    if "Var FailureStage" not in text:
        script = script.replace("Var FailureStage", "")
    file = root / "rig.nsi"
    file.write_text(script, encoding="utf-8-sig")
    subprocess.run([NSIS, "/WX", "/V2", file], check=True)


def run(root, case):
    verify = case != "respawn"
    diagnostic = root / "UDM-setup-failure.log"
    diagnostic.unlink(missing_ok=True)
    registration = root / "register"
    registration.unlink(missing_ok=True)
    if case == "registration":
        registration.touch()
    target = root / "target"
    target.mkdir(exist_ok=True)
    for name in NAMES:
        shutil.copy(PS, target / name)
    ready = root / "ready"
    ready.unlink(missing_ok=True)
    flag = root / "verify"
    flag.unlink(missing_ok=True)
    if verify:
        flag.touch()
    env = dict(os.environ, TEMP=str(root), TMP=str(root))
    with ExitStack() as stack:
        originals = []
        if not verify:
            for name in (NAMES[0], NAMES[2]):
                proc = stack.enter_context(subprocess.Popen(
                    [target / name, "-NoProfile", "-Command", "Start-Sleep -Seconds 45"]))
                stack.callback(proc.kill)
                originals.append(proc)
        setup = stack.enter_context(subprocess.Popen([root / "rig.exe", "/S"], env=env))
        stack.callback(setup.kill)
        deadline = time.monotonic() + 25
        while not ready.exists():
            assert setup.poll() is None and time.monotonic() < deadline
            time.sleep(.01)
        assert all(proc.poll() is not None for proc in originals)
        if originals:
            print("closed GUI and host", [proc.pid for proc in originals])
        if verify:
            import _winapi
            handle = _winapi.CreateFile(str(target / NAMES[0]), 0x80000000, 0, 0, 3, 0, 0)
            try:
                if case == "persistent":
                    setup.wait(timeout=10)
                else:
                    time.sleep(1)
            finally:
                _winapi.CloseHandle(handle)
            rc = setup.wait(timeout=25)
        else:
            with subprocess.Popen([target / NAMES[2], "-NoProfile", "-Command",
                                   "Start-Sleep -Seconds 35"]) as host:
                try:
                    rc = setup.wait(timeout=30)
                    print("respawn", host.pid, "poll", host.poll())
                    assert host.poll() is not None
                finally:
                    if host.poll() is None:
                        host.kill()
        print(case, "exit", rc)
        if case in ("persistent", "registration"):
            assert rc == 4
            reason = diagnostic.read_text().strip()
            print(reason)
            assert ("verify-image" if case == "persistent" else "register-all exit=17") in reason
            return
        assert not diagnostic.exists()
        assert rc == 0
        if originals:
            assert "gui=1" in (root / "state.ini").read_text()
    for name in NAMES:
        assert hashlib.sha256((target / name).read_bytes()).digest() == hashlib.sha256(
            (ROOT / "dist" / name).read_bytes()).digest()
    subprocess.run([root / "un.exe", "/S", "_?=" + str(target)], check=True, timeout=25)
    assert all(not (target / name).exists() for name in NAMES)
    print("three payload hashes matched, uninstall exit 0 and images absent")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        directory = Path(tmp)
        build(directory)
        run(directory, "verify-lock")
        run(directory, "persistent")
        run(directory, "registration")
        for _ in range(3):
            run(directory, "respawn")
