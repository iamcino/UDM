#!/usr/bin/env python3
"""Installer encoding contract check (UDM installer VI mojibake fix).

Verifies, with no network and no toolchain beyond Python 3:
  1. packaging/windows/installer.nsi is UTF-8 WITH BOM (makensis reads a
     BOM-less script using the local ANSI codepage, which corrupts the
     Vietnamese LangStrings - the December 2026 VI mojibake defect).
  2. The file decodes as strict UTF-8 with no U+FFFD and no literal
     "?" placeholders inside the ${LANG_VIETNAMESE} lines (the shipped
     VI strings carry full diacritics, never question marks).
  3. Known real VI strings are present byte-exact (this check goes RED
     on the pre-fix state, where the VI lines were "?" placeholders or
     the BOM was missing).
  4. packaging/windows/build.py passes /INPUTCHARSET UTF8 to makensis,
     so the scripted build path reads UTF-8 even without relying on
     BOM sniffing alone.

Run by packaging/windows/build.py before makensis, and by CI.
Exit 0 when every check passes, 1 with a message otherwise.
Usage: python3 tools/check-installer-encoding.py
"""

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
INSTALLER = ROOT / "packaging" / "windows" / "installer.nsi"
BUILD_PY = ROOT / "packaging" / "windows" / "build.py"

UTF8_BOM = b"\xef\xbb\xbf"

# Real Vietnamese strings the installer must ship. Each carries
# diacritics, so a mojibake or "?"-placeholder state fails the
# byte-exact match below (RED on the pre-fix state).
REQUIRED_VI = (
    "Mở UDM",
    "Cài cho ai",
    "Chọn ai được dùng UDM trên máy này.",
    "Mọi người dùng trên máy này (cần quyền quản trị)",
    "Chỉ mình tôi",
    "Dữ liệu của bạn",
    "Giữ hoặc xóa lượt tải, cơ sở dữ liệu và cài đặt.",
    "UDM · Cino",
)

FAILURES = []


def ascii_safe(text):
    # Console-safe logging on Windows (cp1252 console): never emit raw
    # non-ASCII to stdout; escape it so this check itself cannot crash
    # on the transport (the EasyKey 1.2.1 text=True class).
    return text.encode("ascii", "backslashreplace").decode("ascii")


def check(condition, message):
    print(ascii_safe(("ok   " if condition else "FAIL ") + message))
    if not condition:
        FAILURES.append(message)


def main():
    raw = INSTALLER.read_bytes()
    check(len(raw) > 0, "installer.nsi exists and is non-empty")
    check(
        raw[:3] == UTF8_BOM,
        "installer.nsi starts with the UTF-8 BOM (makensis reads UTF-8)",
    )
    try:
        text = raw.decode("utf-8")
    except UnicodeDecodeError as exc:
        print("FAIL installer.nsi is not strict UTF-8: %s" % exc)
        return 1
    check("\ufffd" not in text, "installer.nsi has no U+FFFD replacements")
    for needle in REQUIRED_VI:
        check(
            needle in text,
            "installer.nsi carries the VI string %r byte-exact" % needle,
        )
    vi_lines = [
        line
        for line in text.splitlines()
        if "${LANG_VIETNAMESE}" in line
    ]
    check(len(vi_lines) > 0, "installer.nsi has ${LANG_VIETNAMESE} lines")
    bad = [line for line in vi_lines if "?" in line]
    check(
        not bad,
        "no ${LANG_VIETNAMESE} line carries a ? placeholder (%d bad)"
        % len(bad),
    )
    for line in bad[:5]:
        print(ascii_safe("  bad line: %s" % line))

    build_raw = BUILD_PY.read_bytes()
    try:
        build_text = build_raw.decode("utf-8")
    except UnicodeDecodeError as exc:
        print("FAIL build.py is not strict UTF-8: %s" % exc)
        return 1
    check(
        "/INPUTCHARSET" in build_text and "UTF8" in build_text,
        "build.py passes /INPUTCHARSET UTF8 to makensis",
    )

    # The manual lane (a direct `makensis installer.nsi` run, per the
    # header comment) bypasses build.py, so the BOM above is its only
    # cover; the scripted lane gets BOM + the explicit flag. Both lanes
    # named, no silent partial coverage.
    m = re.search(
        r"subprocess\.run\(\[\"makensis\".*?\]",
        build_text,
        re.DOTALL,
    )
    check(
        m is not None and "INPUTCHARSET" in m.group(0),
        "the makensis invocation itself carries /INPUTCHARSET UTF8",
    )

    if FAILURES:
        print("\n%d check(s) failed" % len(FAILURES))
        return 1
    print("\ninstaller encoding: all checks passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
