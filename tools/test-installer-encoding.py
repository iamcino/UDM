#!/usr/bin/env python3
# Regression test: installer.nsi keeps its UTF-8 BOM and the built NSIS
# installer carries the Vietnamese strings as UTF-16LE, never their cp1252
# mojibake (UDM 0.7.0 installer test r2, 2026-12-16).
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
#
# Faulty shape this guards against: makensis reads a BOM-less script in the
# ANSI code page, so UTF-8 Vietnamese text such as "Mở UDM" is compiled as
# "Má»Ÿ UDM". The source leg runs everywhere; the artifact leg compiles a
# disposable mirror with makensis and proves both the green check and the
# fail-closed negative case.
#
# Usage: test-installer-encoding.py [--artifact]
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

import installer_encoding

ROOT = Path(__file__).resolve().parent.parent
NSI = ROOT / "packaging" / "windows" / "installer.nsi"

failures = []


def check(cond, label):
    print(("PASS " if cond else "FAIL ") + label)
    if not cond:
        failures.append(label)


def raises_installer_format_error(blob):
    try:
        installer_encoding.installer_header(blob)
    except installer_encoding.InstallerFormatError:
        return True
    except Exception:
        return False
    return False


def source_leg():
    raw = NSI.read_bytes()
    text = raw.decode("utf-8-sig")
    real_failures = installer_encoding.source_failures(raw)
    print("real source failures:", real_failures)
    check(real_failures == [], "installer.nsi passes the source encoding check")

    stripped = raw[3:] if raw.startswith(installer_encoding.BOM) else raw
    stripped_failures = installer_encoding.source_failures(stripped)
    print("BOM-stripped fixture failures:", stripped_failures)
    check(bool(stripped_failures) and any("no UTF-8 BOM" in failure for failure in stripped_failures),
          "BOM-stripped fixture is refused")

    mangled = installer_encoding.mojibake("Mở UDM")
    original_line = 'LangString UdmOpen ${LANG_VIETNAMESE} "Mở UDM"'
    mangled_text = text.replace(original_line, 'LangString UdmOpen ${LANG_VIETNAMESE} "' + mangled + '"')
    mangled_failures = installer_encoding.source_failures(installer_encoding.BOM + mangled_text.encode("utf-8"))
    print("mojibake fixture failures:", mangled_failures)
    check(mangled_text != text and any("already holds mojibake" in failure for failure in mangled_failures),
          "checked-in mojibake fixture is refused")

    without_unicode = re.sub(r"(?m)^\s*Unicode\s+true\s*$(?:\r?\n)?", "", text, count=1)
    unicode_failures = installer_encoding.source_failures(installer_encoding.BOM + without_unicode.encode("utf-8"))
    print("Unicode true fixture failures:", unicode_failures)
    check(without_unicode != text and any("Unicode true" in failure for failure in unicode_failures),
          "missing Unicode true fixture is refused")

    check(installer_encoding.source_failures(b"; ascii only\nUnicode true\n") == [],
          "ASCII-only source without a BOM is accepted")

    check(installer_encoding.mojibake("Mở UDM") == "Má»Ÿ UDM",
          "mojibake model matches the field string for Mở UDM")
    check(installer_encoding.mojibake("UDM · Cino") == "UDM Â· Cino",
          "mojibake model matches the field string for branding")
    check("\x8d" in installer_encoding.mojibake("Mọi"),
          "undefined cp1252 bytes fall back to their C1 codepoint")

    check(raises_installer_format_error(b"MZ" + b"\0" * 512),
          "non-NSIS bytes raise InstallerFormatError")
    check(raises_installer_format_error(installer_encoding.NSIS_SIGNATURE + b"\0" * 128),
          "signature plus junk raises InstallerFormatError")

    strings = installer_encoding.visible_strings(text)
    check("Mở UDM" in strings and "UDM · Cino" in strings and len(strings) >= 15,
          "visible_strings covers the Vietnamese LangStrings and branding")


def find_makensis():
    found = shutil.which("makensis")
    if found:
        return found
    for candidate in (r"C:\Program Files (x86)\NSIS\makensis.exe", r"C:\Program Files\NSIS\makensis.exe"):
        if Path(candidate).is_file():
            return candidate
    return None


def copy_file(root, tmp, relative):
    src = root / relative
    dst = tmp / relative
    dst.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(src, dst)


def compile_installer(makensis, tmp, version):
    command = [makensis, "/V2", f"/DVERSION={version}", "/DUDM_SPKI_PIN=" + "0" * 64, "installer.nsi"]
    return subprocess.run(command, cwd=tmp / "packaging" / "windows", stdout=subprocess.PIPE,
                          stderr=subprocess.STDOUT, text=True, errors="replace")


def output_tail(output, lines=25):
    return "\n".join(output.splitlines()[-lines:])


def artifact_leg():
    makensis = find_makensis()
    check(makensis is not None, "makensis available for the artifact leg")
    if makensis is None:
        return
    cargo_text = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    version_match = re.search(r'(?m)^version\s*=\s*"([^"]+)"', cargo_text)
    check(version_match is not None, "workspace version found for the artifact leg")
    if version_match is None:
        return
    version = version_match.group(1)

    with tempfile.TemporaryDirectory(prefix="udm-installer-encoding-", ignore_cleanup_errors=True) as td:
        tmp = Path(td)
        shutil.copytree(ROOT / "packaging" / "windows", tmp / "packaging" / "windows")
        shutil.copytree(ROOT / "packaging" / "licenses", tmp / "packaging" / "licenses")
        for relative in (
            Path("crates/gui/assets/icon.ico"),
            Path("crates/gui/assets/glyphs/sources/LICENSE-Fluent.txt"),
            Path("crates/gui/assets/glyphs/sources/BROWSER-MARKS-NOTICE.txt"),
            Path("LICENSE"),
            Path("docs/PRIVACY.md"),
        ):
            copy_file(ROOT, tmp, relative)
        for relative in (
            Path("dist/UDM.exe"), Path("dist/UDM-cli.exe"), Path("dist/UDM-host.exe"),
            Path("dist/extension/chrome/manifest.json"), Path("dist/extension/firefox/manifest.json"),
            Path("dist/extension") / f"udm-extension-firefox-{version}.zip",
        ):
            target = tmp / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(b"UDM installer encoding fixture\n")

        real_text = NSI.read_bytes().decode("utf-8-sig")
        result = compile_installer(makensis, tmp, version)
        check(result.returncode == 0, "artifact fixture compiles with makensis")
        if result.returncode != 0:
            print(output_tail(result.stdout))
            return
        setup = tmp / "dist" / f"UDM-{version}-setup.exe"
        green_failures = installer_encoding.installer_failures(setup.read_bytes(), real_text)
        print("green-case installer failures:", green_failures)
        check(green_failures == [], "built installer carries every Vietnamese string correctly")

        raw = NSI.read_bytes()
        stripped = raw[3:] if raw.startswith(installer_encoding.BOM) else raw
        (tmp / "packaging" / "windows" / "installer.nsi").write_bytes(stripped)
        result = compile_installer(makensis, tmp, version)
        check(result.returncode == 0, "BOM-less negative fixture compiles with makensis")
        if result.returncode != 0:
            print(output_tail(result.stdout))
            return
        negative_failures = installer_encoding.installer_failures(setup.read_bytes(), real_text)
        print("negative-case installer failures:", negative_failures)
        expected = repr(installer_encoding.mojibake("Mở UDM"))
        check(bool(negative_failures) and any(expected in failure for failure in negative_failures),
              "guard fires on a BOM-less compile (mojibake detected)")


def main(argv=None):
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    argv = sys.argv[1:] if argv is None else argv
    if argv not in ([], ["--artifact"]):
        print("Usage: test-installer-encoding.py [--artifact]")
        return 2
    source_leg()
    if "--artifact" in argv:
        artifact_leg()
    else:
        print("SKIP artifact leg (pass --artifact; needs makensis)")
    if failures:
        print("FAILURES: " + "; ".join(failures))
        return 1
    print("ALL PASS")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
