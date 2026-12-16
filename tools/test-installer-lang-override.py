#!/usr/bin/env python3
"""Installer UI language override (test lane, 2026-12-16).

Contract, with no network and no toolchain beyond Python 3:
  1. installer.nsi carries a build-time UDM_INSTALLER_LANG define that
     defaults to "default" (direct-makensis lane unchanged).
  2. The default keeps the shipped behavior: setup follows the Windows
     display language (both MUI_LANGUAGE English and Vietnamese stay).
  3. "vi-VN" pins the UI to Vietnamese ($LANGUAGE = LANG_VIETNAMESE in
     .onInit, before scope/elevation logic runs); "en-US" pins English.
  4. Any other define value is refused at compile time with a named
     error (unknown UDM_INSTALLER_LANG).
  5. packaging/windows/build.py consumes the override from the
     -InstallerLang CLI arg or the UDM_INSTALLER_LANG env (CLI wins),
     allows exactly default|en-US|vi-VN, refuses anything else with the
     named error "unknown installer language" before building, and
     passes /DUDM_INSTALLER_LANG= to makensis.
  6. A .sh launcher (packaging/windows/build.sh) forwards to build.py so
     sh-only lanes need no PowerShell; no .ps1 logic is added.
  7. CI runs this test.

Run by CI (see .github/workflows/ci.yml). Exit 0 when every check
passes, 1 with a message otherwise.
Usage: python3 tools/test-installer-lang-override.py
"""

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NSI = ROOT / "packaging" / "windows" / "installer.nsi"
BUILD_PY = ROOT / "packaging" / "windows" / "build.py"
BUILD_SH = ROOT / "packaging" / "windows" / "build.sh"
CI = ROOT / ".github" / "workflows" / "ci.yml"

FAILURES = []


def check(condition, label):
    print(("PASS " if condition else "FAIL ") + label)
    if not condition:
        FAILURES.append(label)


def main():
    nsi = NSI.read_text(encoding="utf-8")
    build_py = BUILD_PY.read_text(encoding="utf-8")

    check(
        '!ifndef UDM_INSTALLER_LANG' in nsi
        and '!define UDM_INSTALLER_LANG "default"' in nsi,
        'installer.nsi defaults UDM_INSTALLER_LANG to "default"',
    )
    check(
        'unknown UDM_INSTALLER_LANG' in nsi and '!error' in nsi,
        "installer.nsi refuses an unknown UDM_INSTALLER_LANG with a named !error",
    )
    check(
        '!insertmacro MUI_LANGUAGE "English"' in nsi
        and '!insertmacro MUI_LANGUAGE "Vietnamese"' in nsi,
        "installer.nsi keeps EN+VI MUI languages (default follows Windows UI)",
    )
    on_init = nsi.split("Function .onInit", 1)
    check(len(on_init) == 2, "installer.nsi still has Function .onInit")
    body = on_init[1] if len(on_init) == 2 else ""
    end = body.find("\nFunctionEnd")
    on_init_body = body[:end] if end >= 0 else body
    check(
        "StrCpy $LANGUAGE ${LANG_VIETNAMESE}" in on_init_body,
        ".onInit pins $LANGUAGE to LANG_VIETNAMESE for the vi-VN override",
    )
    check(
        "StrCpy $LANGUAGE ${LANG_ENGLISH}" in on_init_body,
        ".onInit pins $LANGUAGE to LANG_ENGLISH for the en-US override",
    )
    pin_pos = on_init_body.find("StrCpy $LANGUAGE")
    scope_pos = on_init_body.find("scope_resolved")
    check(
        0 <= pin_pos < scope_pos,
        ".onInit applies the language pin before scope/elevation resolution",
    )

    check(
        '"InstallerLang"' in build_py or "'InstallerLang'" in build_py,
        "build.py accepts the -InstallerLang argument",
    )
    check(
        "UDM_INSTALLER_LANG" in build_py,
        "build.py reads the UDM_INSTALLER_LANG env",
    )
    check(
        "unknown installer language" in build_py,
        "build.py refuses an invalid language with the named error",
    )
    m = re.search(r"unknown installer language", build_py)
    cargo_pos = build_py.find("cargo build")
    check(
        m is not None and cargo_pos >= 0 and m.start() < cargo_pos,
        "build.py validates the language before the cargo build runs",
    )
    check(
        "/DUDM_INSTALLER_LANG=" in build_py,
        "build.py passes /DUDM_INSTALLER_LANG= to makensis",
    )

    check(BUILD_SH.is_file(), "packaging/windows/build.sh launcher exists")
    if BUILD_SH.is_file():
        sh = BUILD_SH.read_text(encoding="utf-8")
        check(
            "build.py" in sh and '"$@"' in sh,
            "build.sh forwards its args to build.py",
        )
        check(
            "UDM_INSTALLER_LANG" in sh,
            "build.sh names the UDM_INSTALLER_LANG override",
        )
    check(
        not list((ROOT / "packaging" / "windows").glob("*lang*.ps1")),
        "no .ps1 logic added for the language override",
    )

    ci = CI.read_text(encoding="utf-8")
    check(
        "tools/test-installer-lang-override.py" in ci,
        "CI runs tools/test-installer-lang-override.py",
    )

    if FAILURES:
        print("\n%d check(s) failed" % len(FAILURES))
        return 1
    print("\ninstaller lang override: all checks passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
