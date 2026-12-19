#!/usr/bin/env python3
# Contract test: the installer reuses the installed copy's folder and
# offers an in-place update (Cino, 2026-12-19).
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
#
# Faulty shape this guards against: .onInit read the existing
# InstallLocation only to pick the scope, then ApplyScope reset
# $INSTDIR to the scope's default folder, so an upgrade over a custom
# folder installed a second copy in the default folder and showed the
# full fresh-install flow. Text checks only (no makensis here); the
# real compile runs in the Windows packaging leg.
#
# Usage: test-installer-update-existing.py
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NSI = ROOT / "packaging" / "windows" / "installer.nsi"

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


def main():
    nsi = NSI.read_bytes().decode("utf-8-sig").replace("\r\n", "\n")

    apply_scope = body(nsi, "ApplyScope")
    check("StrCpy $INSTDIR $ExistingDir" in apply_scope,
          "ApplyScope reuses the existing copy's folder")
    check(apply_scope.find("$PROGRAMFILES64") < apply_scope.find("$ExistingDir"),
          "ApplyScope sets the scope default before the existing-folder override")
    check("$InstallScope == $ExistingScope" in apply_scope,
          "the existing folder is reused only for the same scope")

    on_init = body(nsi, ".onInit")
    check(0 <= on_init.find("Call DetectExisting") < on_init.find("scope_resolved:"),
          ".onInit detects the existing copy before the scope is resolved")
    check(on_init.rfind("Call ApplyScope") > on_init.find("Call DetectExisting"),
          ".onInit applies the scope after detection")

    detect = body(nsi, "DetectExisting")
    check("${GetFileVersion}" in detect,
          "the installed version is read from UDM.exe (the updater never rewrites DisplayVersion)")
    check("${VersionCompare}" in detect, "the installed version is compared with this setup")
    check('${FileExists} "$0\\*.*"' in detect,
          "a stale uninstall entry whose folder is gone is ignored")
    check('!include "WordFunc.nsh"' in nsi, "WordFunc.nsh is included for VersionCompare")

    pages = nsi[nsi.find("!insertmacro MUI_PAGE_WELCOME"):nsi.find("!insertmacro MUI_PAGE_INSTFILES")]
    check(0 <= pages.find("Page custom UpdatePageCreate") < pages.find("Page custom ScopePageCreate"),
          "the update page comes right after the welcome page, before the scope page")
    check(pages.find("MUI_PAGE_CUSTOMFUNCTION_PRE DirectoryPre") < pages.find("MUI_PAGE_DIRECTORY"),
          "the folder page has a pre function")

    update = body(nsi, "UpdatePageCreate")
    check("${Silent}" in update, "silent installs never see the update page")
    check("$InstallScope != $ExistingScope" in update,
          "the update page shows only for a copy of the resolved scope")
    check("${NSD_SetState} $UpdateRadio ${BST_CHECKED}" in update,
          "updating in place is the default choice")
    leave = body(nsi, "UpdatePageLeave")
    check("StrCpy $UpdateMode 1" in leave and "Call ApplyScope" in leave,
          "the update choice pins the existing scope and folder")
    check("$UpdateMode == 1" in body(nsi, "ScopePageCreate"),
          "the scope page is skipped on an update in place")
    check("$UpdateMode == 1" in body(nsi, "DirectoryPre"),
          "the folder page is skipped on an update in place")

    for key in ("UdmUpdateTitle", "UdmUpdateSub", "UdmUpdateIntro", "UdmUpdateNewer",
                "UdmUpdateSame", "UdmUpdateOlder", "UdmUpdateOther", "UdmUpdateKeep",
                "UdmUpdateOlderNote", "UdmUpdateButton"):
        check("LangString %s ${LANG_ENGLISH} " % key in nsi
              and "LangString %s ${LANG_VIETNAMESE} " % key in nsi,
              "%s has English and Vietnamese text" % key)

    # The section's running-instance close and data handling stay as they were.
    section = nsi[nsi.find('Section "UDM"'):nsi.find("SectionEnd", nsi.find('Section "UDM"'))]
    check(section.find("Call CloseRunningUdm") < section.find("SetOutPath"),
          "running UDM is still closed before any file is written")
    check("LOCALAPPDATA\\${APPNAME}" not in section,
          "the install section never touches the user data folder")

    if failures:
        print("\ninstaller update-existing: %d check(s) failed" % len(failures))
        return 1
    print("\ninstaller update-existing: all checks passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
