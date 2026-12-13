#!/usr/bin/env python3
# Generates bilingual EasyKey-style release notes from the changelogs.
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
#
# This is the changelog_tool lane of the release mechanism: release notes
# are produced from the CHANGELOG.md / CHANGELOG.vi.md sections, never
# hand-written per release. Bullets are sorted into Changes (Thay đổi)
# and Fixes (Sửa lỗi) by keyword rule and copied verbatim, so Vietnamese
# diacritics survive byte-for-byte. Output files are UTF-8 (strict,
# verified after writing). No PowerShell touches changelog text.
#
# Usage: changelog-tool.py [-Version <x.y.z>] [-Out <dir>]
#   [-ExtensionVersion <e.v>]
#   Default version: the first "## " section of CHANGELOG.md (Unreleased).
#   -ExtensionVersion is given only when the extension changed in this
#   release; the drafts then name the extension version, otherwise they
#   omit it entirely (extension releases are versioned separately from
#   the app - see tools/store-submit-plan.py).
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from pscli import parse_ps_args, exit_with_error

USAGE = "Usage: changelog-tool.py [-Version <x.y.z>] [-Out <dir>] [-ExtensionVersion <e.v>]"

EXT_VERSION_RE = re.compile(r"^(0|[1-9]\d*)(\.(0|[1-9]\d*)){1,3}$")

FIX_EN = re.compile(r"\b(fix|fixed|fixes|fixing|no longer|reliab|regression|heal|crash|leak|"
                    r"correctly|instead of (keeping|losing)|missing|wrong|broken|fail)\b", re.IGNORECASE)
FIX_VI = re.compile(r"(sửa|lỗi|không còn|khắc phục|treo|sập|rò rỉ|sai|hỏng|thất bại|vá|"
                    r"làm mất|không trả lời)", re.IGNORECASE)


def repo_root():
    return Path(__file__).resolve().parent.parent


def first_heading_version(lines):
    for line in lines:
        if line.startswith("## "):
            head = line[3:].strip()
            match = re.match(r"\[?v?(\d+\.\d+\.\d+)", head)
            if match:
                return match.group(1)
    return None


def get_section(lines, version):
    section, found = [], False
    pattern = re.compile(r"^## \[?v?" + re.escape(version) + r"\]?(\s|$)")
    for line in lines:
        if line.startswith("## "):
            if found:
                break
            found = bool(pattern.match(line))
        elif found:
            section.append(line)
    return [line for line in section if line.strip()] if found else None


def split_bullets(lines):
    bullets, current = [], []
    for line in lines:
        if line.startswith("- ") and current:
            bullets.append(current)
            current = [line]
        elif current or line.startswith("- "):
            current.append(line)
    if current:
        bullets.append(current)
    return ["\n".join(bullet) for bullet in bullets]


def classify(bullets, pattern):
    fixes = [b for b in bullets if pattern.search(b)]
    changes = [b for b in bullets if not pattern.search(b)]
    return changes, fixes


def render(title, changes_head, fixes_head, changes, fixes):
    empty_changes = "- (không có)" if changes_head != "Changes" else "- (none)"
    empty_fixes = "- (không có)" if fixes_head != "Fixes" else "- (none)"
    parts = [title, "", f"## {changes_head}", ""]
    parts += changes if changes else [empty_changes]
    parts += ["", f"## {fixes_head}", ""]
    parts += fixes if fixes else [empty_fixes]
    return "\n".join(parts) + "\n"


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        sys.stdout.reconfigure(encoding="utf-8")
    except Exception:
        pass
    try:
        args = parse_ps_args(argv, {"Version": "", "Out": "",
                                           "ExtensionVersion": ""}, usage=USAGE)
        ext_version = args["ExtensionVersion"]
        if ext_version and not EXT_VERSION_RE.match(ext_version):
            raise RuntimeError(f"bad -ExtensionVersion (want numeric dotted): {ext_version}")
        root = repo_root()
        en_lines = (root / "CHANGELOG.md").read_text(encoding="utf-8").splitlines()
        vi_lines = (root / "CHANGELOG.vi.md").read_text(encoding="utf-8").splitlines()
        version = args["Version"] or first_heading_version(en_lines)
        if not version:
            raise RuntimeError("no version section found in CHANGELOG.md")
        en_section = get_section(en_lines, version)
        vi_section = get_section(vi_lines, version)
        if not en_section:
            raise RuntimeError(f"no '## {version}' section in CHANGELOG.md")
        if not vi_section:
            raise RuntimeError(f"no '## {version}' section in CHANGELOG.vi.md")
        en_bullets = split_bullets(en_section)
        vi_bullets = split_bullets(vi_section)
        if not en_bullets or not vi_bullets:
            raise RuntimeError(f"section {version} has no bullets to generate notes from")
        en_changes, en_fixes = classify(en_bullets, FIX_EN)
        vi_changes, vi_fixes = classify(vi_bullets, FIX_VI)
        out = Path(args["Out"]) if args["Out"] else root / "target" / "changelog-tool"
        out.mkdir(parents=True, exist_ok=True)
        en_text = render(f"# UDM {version} release notes", "Changes", "Fixes", en_changes, en_fixes)
        vi_text = render(f"# Ghi chú phát hành UDM {version}", "Thay đổi", "Sửa lỗi", vi_changes, vi_fixes)
        if ext_version:
            # Named only when the extension changed in this release.
            en_text += (f"\n## Extension\n\n"
                        f"- Extension {ext_version} ships with this release.\n")
            vi_text += (f"\n## Tiện ích\n\n"
                        f"- Tiện ích {ext_version} đi kèm bản phát hành này.\n")
        en_path = out / f"release-notes-{version}.en.md"
        vi_path = out / f"release-notes-{version}.vi.md"
        en_path.write_text(en_text, encoding="utf-8", newline="\n")
        vi_path.write_text(vi_text, encoding="utf-8", newline="\n")
        # Byte check: strict UTF-8 round-trip, and the VI draft must carry
        # real diacritics (non-ASCII), not stripped ASCII.
        en_back = en_path.read_bytes().decode("utf-8")
        vi_back = vi_path.read_bytes().decode("utf-8")
        diacritics = sum(1 for c in vi_back if ord(c) > 127)
        if not diacritics:
            raise RuntimeError("VI draft has no diacritics - encoding stripped?")
        assert en_back == en_text and vi_back == vi_text
        print(f"changelog-tool: version {version}"
              + (f" + extension {ext_version}" if ext_version else " (no extension change)"))
        print(f"  EN: {len(en_changes)} change(s), {len(en_fixes)} fix(es) -> {en_path.name}")
        print(f"  VI: {len(vi_changes)} thay đổi, {len(vi_fixes)} sửa lỗi -> {vi_path.name}")
        print(f"  UTF-8 ok (strict decode, {diacritics} non-ASCII chars in VI draft)")
        return 0
    except SystemExit:
        raise
    except Exception as exc:
        return exit_with_error(exc)


if __name__ == "__main__":
    raise SystemExit(main())
