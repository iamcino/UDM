#!/usr/bin/env python3
# Fixture and gate tests for tools/changelog-tool.py (stdlib only).
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
import importlib.util
import json
import re
import subprocess
import sys
import tempfile
import unicodedata
from pathlib import Path
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
TOOL = HERE / "changelog-tool.py"
REPO = HERE.parent

spec = importlib.util.spec_from_file_location("changelog_tool", TOOL)
changelog_tool = importlib.util.module_from_spec(spec)
spec.loader.exec_module(changelog_tool)

EXT_VERSION = "1.2.3"
APP_VERSION = "9.9.9"

EN = """# Changelog

## 9.9.9 (in development)

- New shiny capture mode with extra speed.
- Fixed downloads failing at 0 B as soon as they started.
- Fixed window controls after the redesign.
"""

VI = """# Nhật ký thay đổi

## 9.9.9 (đang phát triển)

- Chế độ tiếp nhận mới nhanh hơn.
- Đã sửa lỗi tải thất bại ở 0 B ngay khi bắt đầu.
- Cửa sổ nay hoạt động ổn định sau khi thiết kế lại.
"""

CAT_EN = """# Changelog

## 9.9.9

### Changed

- New shiny capture mode with extra speed.
- Window controls have a smaller layout.

### Fixed

- Fixed downloads failing at 0 B as soon as they started.
"""

CAT_VI = """# Nhật ký thay đổi

## 9.9.9

### Thay đổi

- Chế độ tiếp nhận mới nhanh hơn.
- Cửa sổ nay có bố cục gọn hơn.

### Sửa lỗi

- Đã sửa lỗi tải thất bại ở 0 B ngay khi bắt đầu.
"""


def decision(extension_release=False, ext_version=EXT_VERSION):
    return SimpleNamespace(app_version=APP_VERSION, ext_version=ext_version,
                           changed=[], ext_changed=[], extension_release=extension_release)


def write_fixture(root, en=EN, vi=VI):
    root = Path(root)
    (root / "CHANGELOG.md").write_text(en, encoding="utf-8", newline="\n")
    (root / "CHANGELOG.vi.md").write_text(vi, encoding="utf-8", newline="\n")
    (root / "extension").mkdir(exist_ok=True)
    (root / "extension" / "manifest.json").write_text(
        json.dumps({"manifest_version": 3, "version": EXT_VERSION}), encoding="utf-8")
    (root / "Cargo.toml").write_text(f'[workspace.package]\nversion = "{APP_VERSION}"\n', encoding="utf-8")
    return root


def run(script, args, cwd=None):
    result = subprocess.run([sys.executable, str(script)] + args, cwd=cwd,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    try:
        text = result.stdout.decode("utf-8")
    except UnicodeDecodeError:
        text = result.stdout.decode("utf-8", errors="replace")
    return result.returncode, text


def main():
    try:
        sys.stdout.reconfigure(encoding="utf-8")
    except Exception:
        pass
    failures = []

    def check(name, condition, detail=""):
        print(("PASS " if condition else "FAIL ") + name + (f" ({detail})" if detail and not condition else ""))
        if not condition:
            failures.append(name)

    def expect_error(name, fn, needle):
        try:
            fn()
        except Exception as exc:
            check(name, needle in str(exc), str(exc))
            return
        check(name, False, "expected red, got success")

    with tempfile.TemporaryDirectory() as tmp:
        root = write_fixture(Path(tmp))
        (root / "tools").mkdir(exist_ok=True)
        shim = root / "tools" / "changelog-tool.py"
        shim.write_bytes(TOOL.read_bytes())
        for name in ("pscli.py", "extension_change.py"):
            (root / "tools" / name).write_bytes((HERE / name).read_bytes())

        out = root / "out"
        rc, text = run(shim, ["-Out", str(out), "-Files", "crates/core/src/lib.rs"], cwd=root)
        check("exit 0 on legacy fixture section", rc == 0, text)
        check("legacy stdout classification", "legacy flat section (keyword classification)" in text, text)
        en_path = out / "release-notes-9.9.9.en.md"
        vi_path = out / "release-notes-9.9.9.vi.md"
        combined_path = out / "release-notes-9.9.9.md"
        check("EN draft written", en_path.is_file())
        check("VI draft written", vi_path.is_file())
        check("combined draft written", combined_path.is_file())
        if en_path.is_file() and vi_path.is_file() and combined_path.is_file():
            en = en_path.read_bytes().decode("utf-8")
            vi = vi_path.read_bytes().decode("utf-8")
            combined = combined_path.read_bytes().decode("utf-8")
            check("EN has Changes + Fixes sections", "## Changes" in en and "## Fixes" in en)
            check("VI has Thay đổi + Sửa lỗi sections", "## Thay đổi" in vi and "## Sửa lỗi" in vi)
            check("EN fix bullet classified", "Fixed downloads failing" in en.split("## Fixes")[1])
            check("EN change bullet classified", "New shiny capture mode" in en.split("## Fixes")[0])
            check("VI fix follows EN index", "Đã sửa lỗi" in vi.split("## Sửa lỗi")[1])
            check("VI index-classified bullet follows EN", "Cửa sổ nay hoạt động" in vi.split("## Sửa lỗi")[1])
            check("VI diacritics intact", "Chế độ tiếp nhận mới" in vi)
            check("combined is VI primary then EN mirror", combined.index("## Thay đổi") < combined.index("## Changes"))
            check("combined has exact separator", "\n---\n" in combined)
            check("app-only combined omits extension", "## Extension" not in combined and "## Tiện ích" not in combined)

        rc2, text2 = run(shim, ["-Version", "8.8.8", "-Out", str(out), "-Files", "crates/core/src/lib.rs"], cwd=root)
        check("missing section fails loud", rc2 != 0 and "no '## 8.8.8' section" in text2, text2)

    with tempfile.TemporaryDirectory() as tmp:
        root = write_fixture(Path(tmp), CAT_EN, CAT_VI)
        source = changelog_tool.read_source_sections(root, "9.9.9")
        vi_text, en_text, combined = changelog_tool.compose_notes(root, "9.9.9", decision(False))
        parsed = changelog_tool.parse_notes(combined)
        check("categorized two-way VI exact", parsed["vi"] == source["vi"])
        check("categorized two-way EN exact", parsed["en"] == source["en"])
        try:
            changelog_tool.check_notes(source, combined, decision(False))
            ok = True
        except Exception as exc:
            ok = False
            detail = str(exc)
        check("categorized gates green", ok, detail if not ok else "")

    # The real section for the CURRENT workspace version must parse and
    # compose cleanly. This is the gate that was missing when the 0.9.0
    # bump shipped a Vietnamese category title the release tool rejects
    # ("Đã sửa" instead of "Sửa lỗi"): fixtures and a pinned old section
    # were green, so the first parse of the new section happened inside
    # the tag-triggered release build, minutes in. Deriving the version
    # from Cargo.toml makes every version-bump PR prove its own section
    # here, in pre-push and in CI, before any tag exists.
    cargo = (REPO / "Cargo.toml").read_text(encoding="utf-8")
    match = re.search(r"(?ms)^\[workspace\.package\].*?^version = \"([^\"]+)\"", cargo)
    check("workspace version readable from Cargo.toml", match is not None)
    if match:
        current = match.group(1)
        try:
            source = changelog_tool.read_source_sections(REPO, current)
            _vi_text, _en_text, combined = changelog_tool.compose_notes(
                REPO, current, decision(False))
            changelog_tool.check_notes(source, combined, decision(False))
            parsed = changelog_tool.parse_notes(combined)
            ok = parsed["vi"] == source["vi"] and parsed["en"] == source["en"]
            detail = ""
        except Exception as exc:
            ok = False
            detail = str(exc)
        check(f"real current-version ({current}) changelog section parses, "
              "composes and passes notes gates", ok, detail)

    with tempfile.TemporaryDirectory() as tmp:
        root = write_fixture(Path(tmp), CAT_EN, CAT_VI)
        source = changelog_tool.read_source_sections(root, "9.9.9")
        _vi_text, _en_text, combined = changelog_tool.compose_notes(root, "9.9.9", decision(False))
        vi_only = combined.split("\n---\n", 1)[0] + "\n"
        expect_error("missing EN mirror red", lambda: changelog_tool.check_notes(source, vi_only, decision(False)),
                     "missing English mirror for 9.9.9")
        app_only_decision = decision(False)
        ext_combined = changelog_tool.compose_notes(root, "9.9.9", decision(True))[2]
        expect_error("extension mention on app-only red", lambda: changelog_tool.check_notes(source, ext_combined, app_only_decision),
                     "extension mention on app-only change")
        expect_error("missing mention on extension change red", lambda: changelog_tool.check_notes(source, combined, decision(True)),
                     "missing extension mention")
        decomposed = unicodedata.normalize("NFD", combined)
        expect_error("decomposed VI red", lambda: changelog_tool.check_notes(source, decomposed, decision(False)), "not NFC")

    with tempfile.TemporaryDirectory() as tmp:
        stripped_vi = VI.replace("Chế độ tiếp nhận mới nhanh hơn", "Che do tiep nhan moi nhanh hon")
        root = write_fixture(Path(tmp), EN, stripped_vi)
        source = changelog_tool.read_source_sections(root, "9.9.9")
        combined = changelog_tool.compose_notes(root, "9.9.9", decision(False))[2]
        expect_error("diacritics-stripped VI bullet red", lambda: changelog_tool.check_notes(source, combined, decision(False)),
                     "no diacritics")

    stray_en = CAT_EN.replace("### Changed", "- Stray uncategorized bullet.\n\n### Changed", 1)
    stray_vi = CAT_VI.replace("### Thay đổi", "- Bản tin lạc loại.\n\n### Thay đổi", 1)
    with tempfile.TemporaryDirectory() as tmp:
        root = write_fixture(Path(tmp), stray_en, stray_vi)
        expect_error("stray bullet before category red", lambda: changelog_tool.read_source_sections(root, "9.9.9"),
                     "bullet before first category")
    unknown_en = CAT_EN.replace("### Fixed", "### Maintenance", 1)
    with tempfile.TemporaryDirectory() as tmp:
        root = write_fixture(Path(tmp), unknown_en, CAT_VI)
        expect_error("unknown category title red", lambda: changelog_tool.read_source_sections(root, "9.9.9"),
                     "unknown category title")

    if failures:
        print(f"test-changelog-tool: {len(failures)} failure(s)")
        return 1
    print("test-changelog-tool: all green")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
