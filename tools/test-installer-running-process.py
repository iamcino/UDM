#!/usr/bin/env python3
"""Regression guard for UDM installer running-process handling (I1).

The 0.7.0 upgrade journey hung ~285 s over a running UDM.exe because
FindTargetPid spawned a full Win32_Process CIM enumeration on every poll
(up to 17 slow enumerations), handled only UDM.exe, and uninstall had no
running-process handling at all.

This test reads packaging/windows/installer.nsi as bytes and asserts the
mechanism invariants that close the hang class and the product rule
(a running UDM, UDM-host or UDM-cli must never block update, reinstall or
uninstall):

  - all three binaries are handled by the install and uninstall stop path;
  - no Win32_Process CIM query exists anywhere; one Get-Process -Name
    lookup max; wait polls check pid existence only (Get-Process -Id);
  - close and kill waits are hard-bounded (<= 6 s + <= 2 s, total <= 30 s);
  - every MessageBox is guarded by a not-silent condition;
  - install aborts before writing anything when a process survives, and
    renames old binaries aside before File extraction;
  - uninstall stops target-dir processes before its first delete;
  - WasRunning relaunch behavior is preserved.

Usage:
  python3 tools/test-installer-running-process.py [path/to/installer.nsi]
  UDM_INSTALLER_NSI=path python3 tools/test-installer-running-process.py
Exit 0 when every invariant holds, 1 with FAIL lines otherwise.
SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
"""

import os
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_INSTALLER = ROOT / "packaging/windows/installer.nsi"
EXPECTED_BINARIES = ("UDM.exe", "UDM-cli.exe", "UDM-host.exe")
EXE_DEFINES = ("EXE", "CLIEXE", "HOSTEXE")


def decode_nsis_string(literal: str) -> str:
    literal = literal.replace(r"$\r$\n", "\n").replace(r"$\n", "\n")
    return literal.replace("$$", "$")


def extract_stop_script(text: str):
    start = text.find("!macro UDM_STOP_RUNNING PREFIX")
    if start < 0:
        return None, "UDM_STOP_RUNNING macro missing"
    end = text.find("!macroend", start)
    if end < 0:
        return None, "UDM_STOP_RUNNING macro has no !macroend"
    block = text[start:end]
    literals = re.findall(r'FileWrite\s+\$9\s+"(.*)"\s*$', block, flags=re.M)
    if not literals:
        return None, "UDM_STOP_RUNNING macro writes no helper script"
    script = "".join(decode_nsis_string(item) for item in literals)
    defines = dict(re.findall(r'(?m)^!define\s+(\w+)\s+"([^"]*)"', text))
    for key, value in defines.items():
        script = script.replace("${%s}" % key, value)
    return script, ""


def silent_guarded(lines):
    """Return line numbers of MessageBox calls not inside a not-Silent guard."""
    stack = []
    violations = []
    open_re = re.compile(
        r"\$\{(IfNot|If|ElseIfNot|ElseIf|Else|AndIfNot|AndIf|OrIfNot|OrIf|EndIf)\}(.*)"
    )

    def frame_guards(frame):
        if "${Silent}" not in frame["cond"]:
            return False
        if frame["negated"]:
            return not frame["in_else"]
        return frame["in_else"]

    for lineno, raw in enumerate(lines, 1):
        stripped = raw.strip()
        match = open_re.match(stripped)
        if match:
            token, rest = match.group(1), match.group(2).strip()
            if token == "If":
                stack.append({"cond": rest, "negated": False, "in_else": False})
            elif token == "IfNot":
                stack.append({"cond": rest, "negated": True, "in_else": False})
            elif token in ("ElseIf", "ElseIfNot"):
                if stack:
                    stack[-1]["cond"] = rest
                    stack[-1]["negated"] = token == "ElseIfNot"
                    stack[-1]["in_else"] = False
            elif token == "Else":
                if stack:
                    stack[-1]["in_else"] = True
            elif token in ("AndIf", "AndIfNot", "OrIf", "OrIfNot"):
                if stack:
                    stack[-1]["cond"] += " " + token + " " + rest
            elif token == "EndIf":
                if stack:
                    stack.pop()
        if "MessageBox" in stripped and not any(frame_guards(f) for f in stack):
            violations.append(lineno)
    return violations


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    if argv:
        target = Path(argv[0])
    else:
        env_path = os.environ.get("UDM_INSTALLER_NSI", "")
        target = Path(env_path) if env_path else DEFAULT_INSTALLER
    data = target.read_bytes()
    text = data.decode("utf-8", errors="strict")
    lines = text.splitlines()

    checks = []

    def check(name, ok, detail=""):
        checks.append((name, bool(ok), detail))
        status = "PASS" if ok else "FAIL"
        suffix = "" if ok else (" - " + detail if detail else "")
        print("%s %s%s" % (status, name, suffix))

    # --- macro expansion and lookup -------------------------------------
    script, err = extract_stop_script(text)
    check("UDM_STOP_RUNNING macro present with helper script", script is not None, err)
    if script is None:
        script = ""

    check(
        "install and uninstall both instantiate UDM_STOP_RUNNING",
        '!insertmacro UDM_STOP_RUNNING ""' in text
        and '!insertmacro UDM_STOP_RUNNING "un."' in text,
        "expected both '' and 'un.' instantiations",
    )

    names_match = re.search(r"\$names\s*=\s*@\(([^)]*)\)", script)
    names = re.findall(r"'([^']+)'", names_match.group(1)) if names_match else []
    check(
        "stop lookup handles all three binaries (UDM.exe, UDM-cli.exe, UDM-host.exe)",
        set(names) == set(EXPECTED_BINARIES),
        "found names %r" % (names,),
    )

    check(
        "no Win32_Process CIM query anywhere in installer.nsi",
        "get-ciminstance" not in text.lower() and "win32_process" not in text.lower(),
        "Get-CimInstance/Win32_Process still present",
    )
    check(
        "one initial Get-Process -Name enumeration max",
        script.count("Get-Process -Name") == 1,
        "occurrences=%d" % script.count("Get-Process -Name"),
    )
    check(
        "wait polls check pid existence only (Get-Process -Id)",
        script.count("Get-Process -Id") >= 2,
        "Get-Process -Id occurrences=%d" % script.count("Get-Process -Id"),
    )
    check(
        "64-bit lookup uses Sysnative powershell when present",
        "Sysnative" in text and "powershell.exe" in text,
        "Sysnative 64-bit powershell path missing",
    )

    # --- bounded waits ---------------------------------------------------
    loops = []
    for match in re.finditer(
        r"for \(\$i = 0; \$i -lt (\d+); \$i\+\+\) \{", script
    ):
        tail = script[match.start(): match.start() + 1200]
        stop = tail.find("Start-Sleep")
        cap = re.search(r"ElapsedMilliseconds -ge (\d+)", tail)
        sleep = re.search(r"Start-Sleep -Milliseconds (\d+)", tail)
        loops.append(
            {
                "count": int(match.group(1)),
                "cap": int(cap.group(1)) if cap else None,
                "sleep": int(sleep.group(1)) if sleep else None,
                "body": tail[: stop + 60] if stop >= 0 else tail,
            }
        )
    check("two bounded wait loops (close then kill)", len(loops) == 2, "loops=%d" % len(loops))
    if len(loops) == 2:
        close_loop, kill_loop = loops
        for label, loop in (("close", close_loop), ("kill", kill_loop)):
            check(
                "%s poll loop re-enumerates nothing (Get-Process -Id only)" % label,
                "Get-Process -Id" in loop["body"] and "Get-Process -Name" not in loop["body"],
                "loop body lacks pid-only check or re-enumerates",
            )
            check(
                "%s poll loop has finite count, sleep and stopwatch cap" % label,
                loop["count"] > 0 and loop["count"] <= 60
                and loop["sleep"] is not None and 0 < loop["sleep"] <= 1000
                and loop["cap"] is not None and loop["cap"] > 0,
                "loop=%r" % (loop,),
            )
        close_bound = min(close_loop["count"] * close_loop["sleep"], close_loop["cap"])
        kill_bound = min(kill_loop["count"] * kill_loop["sleep"], kill_loop["cap"])
        check(
            "close wait hard-bounded <= 6 s",
            close_bound <= 6000,
            "close_bound_ms=%d" % close_bound,
        )
        check(
            "kill wait hard-bounded <= 2 s",
            kill_bound <= 2000,
            "kill_bound_ms=%d" % kill_bound,
        )
        check(
            "total close+kill budget hard-bounded <= 30 s",
            close_bound + kill_bound <= 30000,
            "total_bound_ms=%d (close %d + kill %d)" % (close_bound + kill_bound, close_bound, kill_bound),
        )
        check(
            "only verified target-dir pids are killed",
            "-ieq $full" in script or "-ieq $$full" in script or "ieq $full" in script,
            "path equality check missing before process selection",
        )

    # --- silent dialog guards -------------------------------------------
    violations = silent_guarded(lines)
    check(
        "every MessageBox is guarded against silent mode",
        not violations,
        "unguarded MessageBox at line(s) %s" % ",".join(str(v) for v in violations),
    )

    # --- install ordering: stop -> abort -> rename-aside -> File ---------
    sec_main = text.find('Section "UDM" SecMain')
    uninstall_sec = text.find('Section "Uninstall"')
    check("install and uninstall sections present", sec_main >= 0 and uninstall_sec >= 0)
    stop_install = text.find("Call StopRunningUdm")
    stop_uninstall = text.find("Call un.StopRunningUdm")
    first_file = text.find("File /oname=${EXE}")
    rename_block = [text.find('Rename "$INSTDIR\\${%s}"' % key) for key in EXE_DEFINES]
    check(
        "install calls StopRunningUdm before any File extraction",
        0 <= stop_install < first_file,
        "stop=%d first_file=%d" % (stop_install, first_file),
    )
    check(
        "install abort (SetErrorLevel 3) happens before any write",
        0 <= text.find("SetErrorLevel 3") < first_file
        and text.find("SetErrorLevel 3") < min([i for i in rename_block if i >= 0] or [first_file]),
        "SetErrorLevel 3 must precede rename-aside and File",
    )
    check(
        "rename-aside present for all three binaries before File extraction",
        all(i >= 0 for i in rename_block) and max(rename_block) < first_file,
        "rename indices=%r first_file=%d" % (rename_block, first_file),
    )
    check(
        "rename-aside guard aborts if a target path survives",
        all(
            'IfFileExists "$INSTDIR\\${%s}"' % key in text for key in EXE_DEFINES
        )
        and "SetErrorLevel 5" in text
        and text.find("SetErrorLevel 5") < first_file,
        "IfFileExists guard or SetErrorLevel 5 missing before File",
    )
    check(
        "installed UDM.exe version verified after copy",
        text.find("${GetFileVersion}") > first_file
        and 'SetErrorLevel 4' in text,
        "GetFileVersion verification missing after File",
    )
    check(
        "installed CLI and host binaries verified after copy",
        '${IfNot} ${FileExists} "$INSTDIR\\${CLIEXE}"' in text
        and '${OrIfNot} ${FileExists} "$INSTDIR\\${HOSTEXE}"' in text,
        "CLI/host post-copy existence guard missing",
    )
    check(
        "WasRunning relaunch behavior preserved",
        "$WasRunning == 1" in text
        and "explorer.exe" in text
        and text.find("$WasRunning == 1") > first_file,
        "relaunch block missing or before File",
    )

    # --- uninstall ordering and coverage --------------------------------
    check(
        "uninstall calls un.StopRunningUdm before its first delete",
        uninstall_sec >= 0
        and stop_uninstall > uninstall_sec
        and stop_uninstall < text.find('Delete "$DESKTOP', uninstall_sec),
        "uninstall stop index=%d section=%d" % (stop_uninstall, uninstall_sec),
    )
    check(
        "uninstall deletes all three binaries and .old siblings",
        all('Delete "$INSTDIR\\${%s}"' % key in text for key in EXE_DEFINES)
        and all('Delete "$INSTDIR\\${%s}.old"' % key in text for key in EXE_DEFINES),
        "missing delete for one of the three binaries",
    )

    failed = [c for c in checks if not c[1]]
    print(
        "%d checks: %d passed, %d failed (%s)"
        % (len(checks), len(checks) - len(failed), len(failed), target)
    )
    return 0 if not failed else 1


if __name__ == "__main__":
    raise SystemExit(main())
