#!/usr/bin/env python3
# Generates bilingual EasyKey-style release notes from the changelogs.
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
#
# This is the changelog_tool lane of the release mechanism: release notes
# are produced from the CHANGELOG.md / CHANGELOG.vi.md sections, never
# hand-written per release. New sections carry explicit Changed/Fixed and
# Thay đổi/Sửa lỗi categories. Legacy flat sections keep the keyword rule,
# classified once from the English bullet and applied to the Vietnamese
# bullet at the same index. Bullets are copied verbatim so Vietnamese
# diacritics survive byte-for-byte. No PowerShell touches changelog text.
import re
import sys
import unicodedata
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from pscli import parse_ps_args, exit_with_error
import extension_change

USAGE = "Usage: changelog-tool.py [-Version <x.y.z>] [-Out <dir>] [-Base <ref>] [-Head <ref>] [-Files <a;b>] [-ExtensionVersion <e.v>]"

EXT_VERSION_RE = re.compile(r"^(0|[1-9]\d*)(\.(0|[1-9]\d*)){1,3}$")

FIX_EN = re.compile(r"\b(fix|fixed|fixes|fixing|no longer|reliab|regression|heal|crash|leak|"
                    r"correctly|instead of (keeping|losing)|missing|wrong|broken|fail)\b", re.IGNORECASE)

VI_MARKS = set("àáảãạăằắẳẵặâầấẩẫậèéẻẽẹêềếểễệìíỉĩịòóỏõọôồốổỗộơờớởỡợùúủũụưừứửữựỳýỷỹỵđ")
VI_MARKS.update(x.upper() for x in list(VI_MARKS))
TRAP_WORDS = (
    "sua loi", "cap nhat", "tai xuong", "phien ban", "khong", "duoc",
    "cai dat", "tien ich", "giao dien", "trinh duyet", "thay doi", "nguoi dung",
)
MOJIBAKE_MARKERS = ("Ã", "Â", "á»", "Æ°", "Ä‘")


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
        if line.startswith("## ") and not line.startswith("###"):
            if found:
                break
            found = bool(pattern.match(line))
        elif found:
            section.append(line)
    return [line for line in section if line.strip()] if found else None


def split_bullets(lines):
    bullets, current = [], []
    for line in lines:
        if line.startswith("- "):
            if current:
                bullets.append(current)
            current = [line]
        elif current:
            current.append(line)
    if current:
        bullets.append(current)
    return ["\n".join(bullet) for bullet in bullets]


def parse_categorized(lines, mapping, language):
    categories = {"changes": [], "fixes": []}
    current = None
    current_lines = []
    seen_heading = False

    def finish():
        nonlocal current_lines
        if current in categories:
            categories[current].extend(split_bullets(current_lines))
        current_lines = []

    for line in lines:
        if line.startswith("###"):
            title = line[3:].strip()
            if title not in mapping:
                raise RuntimeError(f"unknown category title in {language} section: {title}")
            finish()
            current = mapping[title]
            seen_heading = True
        elif line.startswith("- ") and not seen_heading:
            raise RuntimeError(f"bullet before first category in {language} section: {line}")
        elif seen_heading:
            current_lines.append(line)
    finish()
    return categories


def read_source_sections(root, version):
    root = Path(root)
    en_lines = (root / "CHANGELOG.md").read_text(encoding="utf-8").splitlines()
    vi_lines = (root / "CHANGELOG.vi.md").read_text(encoding="utf-8").splitlines()
    en_section = get_section(en_lines, version)
    vi_section = get_section(vi_lines, version)
    if not en_section:
        raise RuntimeError(f"no '## {version}' section in CHANGELOG.md")
    if not vi_section:
        raise RuntimeError(f"no '## {version}' section in CHANGELOG.vi.md")
    en_categorized = any(line.startswith("###") for line in en_section)
    vi_categorized = any(line.startswith("###") for line in vi_section)
    if en_categorized != vi_categorized:
        raise RuntimeError(f"mixed legacy and categorized changelog sections for {version}")
    if en_categorized:
        en = parse_categorized(en_section, {"Changed": "changes", "Fixed": "fixes"}, "English")
        vi = parse_categorized(vi_section, {"Thay đổi": "changes", "Sửa lỗi": "fixes"}, "Vietnamese")
        legacy = False
    else:
        en_bullets = split_bullets(en_section)
        vi_bullets = split_bullets(vi_section)
        if not en_bullets or not vi_bullets:
            raise RuntimeError(f"section {version} has no bullets to generate notes from")
        if len(en_bullets) != len(vi_bullets):
            raise RuntimeError(f"EN/VI bullet count mismatch in legacy section {version}: {len(en_bullets)} != {len(vi_bullets)}")
        en = {"changes": [], "fixes": []}
        vi = {"changes": [], "fixes": []}
        for en_bullet, vi_bullet in zip(en_bullets, vi_bullets):
            category = "fixes" if FIX_EN.search(en_bullet) else "changes"
            en[category].append(en_bullet)
            vi[category].append(vi_bullet)
        legacy = True
    return {"version": version, "legacy": legacy, "en": en, "vi": vi}


def render(title, changes_head, fixes_head, changes, fixes):
    empty_changes = "- (không có)" if changes_head != "Changes" else "- (none)"
    empty_fixes = "- (không có)" if fixes_head != "Fixes" else "- (none)"
    parts = [title, "", f"## {changes_head}", ""]
    parts += changes if changes else [empty_changes]
    parts += ["", f"## {fixes_head}", ""]
    parts += fixes if fixes else [empty_fixes]
    return "\n".join(parts) + "\n"


def compose_notes(root, version, decision):
    source = read_source_sections(root, version)
    en = source["en"]
    vi = source["vi"]
    ext_version = decision.ext_version if decision.extension_release else None

    en_text = render(f"# UDM {version} release notes", "Changes", "Fixes", en["changes"], en["fixes"])
    vi_text = render(f"# Ghi chú phát hành UDM {version}", "Thay đổi", "Sửa lỗi", vi["changes"], vi["fixes"])
    if ext_version:
        en_text += (f"\n## Extension\n\n"
                    f"- Extension {ext_version} ships with this release.\n")
        vi_text += (f"\n## Tiện ích\n\n"
                    f"- Tiện ích {ext_version} đi kèm bản phát hành này.\n")

    parts = ["## Thay đổi"]
    parts += vi["changes"] if vi["changes"] else ["- (không có)"]
    parts += ["", "## Sửa lỗi"]
    parts += vi["fixes"] if vi["fixes"] else ["- (không có)"]
    if ext_version:
        parts += ["", "## Tiện ích", "", f"- Tiện ích {ext_version} đi kèm bản phát hành này."]
    parts += ["", "---", "", "## Changes"]
    parts += en["changes"] if en["changes"] else ["- (none)"]
    parts += ["", "## Fixes"]
    parts += en["fixes"] if en["fixes"] else ["- (none)"]
    if ext_version:
        parts += ["", "## Extension", "", f"- Extension {ext_version} ships with this release."]
    combined = "\n".join(parts) + "\n"
    return vi_text, en_text, combined


def extract_section_bullets(lines, heading):
    found = False
    collected = []
    marker = "## " + heading
    for line in lines:
        if line == marker:
            found = True
            continue
        if found and (line.startswith("## ") or line == "---"):
            break
        if found and line.strip():
            collected.append(line)
    bullets = split_bullets(collected)
    return [bullet for bullet in bullets if bullet not in ("- (không có)", "- (none)")]


def parse_notes(combined_text):
    lines = combined_text.splitlines()
    vi = {
        "changes": extract_section_bullets(lines, "Thay đổi"),
        "fixes": extract_section_bullets(lines, "Sửa lỗi"),
    }
    en = {
        "changes": extract_section_bullets(lines, "Changes"),
        "fixes": extract_section_bullets(lines, "Fixes"),
    }
    extension = None
    vi_extension = None
    for line in lines:
        match = re.fullmatch(r"- Extension ([0-9][0-9.]*) ships with this release\.", line)
        if match:
            extension = match.group(1)
        match = re.fullmatch(r"- Tiện ích ([0-9][0-9.]*) đi kèm bản phát hành này\.", line)
        if match:
            vi_extension = match.group(1)
    return {"vi": vi, "en": en, "extension": extension, "vi_extension": vi_extension}


def vi_part(combined_text):
    lines = []
    for line in combined_text.splitlines():
        if line == "---":
            break
        lines.append(line)
    return "\n".join(lines)


def all_vi_bullets(text):
    lines = [line for line in text.splitlines() if line.strip() and not line.startswith("## ")]
    return split_bullets(lines)


def check_notes(source_sections, combined_text, decision):
    if unicodedata.normalize("NFC", combined_text) != combined_text:
        raise RuntimeError("combined notes are not NFC")
    vi_text = vi_part(combined_text)
    for bullet in all_vi_bullets(vi_text):
        if bullet in ("- (không có)", "- (none)"):
            continue
        if not any(char in VI_MARKS for char in bullet):
            raise RuntimeError("Vietnamese bullet has no diacritics: " + bullet.splitlines()[0])
    folded = vi_text.casefold()
    for phrase in TRAP_WORDS:
        if re.search(r"(?<!\w)" + re.escape(phrase) + r"(?!\w)", folded):
            raise RuntimeError(f"Vietnamese text carries ASCII-stripped trap words: {phrase}")
    try:
        roundtrip = combined_text.encode("utf-8").decode("utf-8")
    except UnicodeError as exc:
        raise RuntimeError(f"combined notes fail strict UTF-8 round trip: {exc}") from None
    if roundtrip != combined_text:
        raise RuntimeError("combined notes fail strict UTF-8 round trip")
    if "\ufffd" in combined_text:
        raise RuntimeError("combined notes contain U+FFFD replacement characters")
    for marker in MOJIBAKE_MARKERS:
        if marker in combined_text:
            raise RuntimeError(f"combined notes contain mojibake marker {marker}")

    parsed = parse_notes(combined_text)
    mirror_parts = combined_text.split("\n---\n", 1)
    has_en_mirror = (len(mirror_parts) == 2
                     and re.search(r"^## Changes$", mirror_parts[1], re.MULTILINE) is not None
                     and re.search(r"^## Fixes$", mirror_parts[1], re.MULTILINE) is not None)
    if not has_en_mirror:
        raise RuntimeError(f"missing English mirror for {source_sections.get('version', 'release')}")
    for category in ("changes", "fixes"):
        if len(parsed["vi"][category]) != len(parsed["en"][category]):
            raise RuntimeError(
                f"EN/VI parity mismatch in {category}: "
                f"{len(parsed['en'][category])} EN != {len(parsed['vi'][category])} VI"
            )

    has_extension = bool(parsed["extension"] or parsed["vi_extension"])
    if has_extension and not decision.extension_release:
        raise RuntimeError("extension mention on app-only change")
    if decision.extension_release and not has_extension:
        raise RuntimeError("missing extension mention for extension change")
    if decision.extension_release and (parsed["extension"] != decision.ext_version or parsed["vi_extension"] != decision.ext_version):
        raise RuntimeError("extension mention version does not match the extension release")

    for language in ("vi", "en"):
        for category in ("changes", "fixes"):
            if parsed[language][category] != source_sections[language][category]:
                raise RuntimeError(f"two-way derivation mismatch in {language} {category}")
    return True


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        sys.stdout.reconfigure(encoding="utf-8")
    except Exception:
        pass
    try:
        args = parse_ps_args(argv, {"Version": "", "Out": "", "Base": "", "Head": "HEAD",
                                    "Files": "", "ExtensionVersion": ""}, usage=USAGE)
        ext_flag = args["ExtensionVersion"]
        if ext_flag and not EXT_VERSION_RE.match(ext_flag):
            raise RuntimeError(f"bad -ExtensionVersion (want numeric dotted): {ext_flag}")
        root = repo_root()
        en_lines = (root / "CHANGELOG.md").read_text(encoding="utf-8").splitlines()
        version = args["Version"] or first_heading_version(en_lines)
        if not version:
            raise RuntimeError("no version section found in CHANGELOG.md")
        files = [x for x in args["Files"].split(";") if x] if args["Files"] else None
        decision = extension_change.decide(root, base=args["Base"] or None, head=args["Head"], files=files)
        if ext_flag and not decision.extension_release:
            raise RuntimeError("extension mention on app-only change")
        if ext_flag and ext_flag != decision.ext_version:
            raise RuntimeError(f"-ExtensionVersion {ext_flag} does not match extension/manifest.json {decision.ext_version}")
        source = read_source_sections(root, version)
        en = source["en"]
        vi = source["vi"]
        if source["legacy"]:
            print("legacy flat section (keyword classification)")
        vi_text, en_text, combined = compose_notes(root, version, decision)
        check_notes(source, combined, decision)
        out = Path(args["Out"]) if args["Out"] else root / "target" / "changelog-tool"
        out.mkdir(parents=True, exist_ok=True)
        en_path = out / f"release-notes-{version}.en.md"
        vi_path = out / f"release-notes-{version}.vi.md"
        combined_path = out / f"release-notes-{version}.md"
        en_path.write_text(en_text, encoding="utf-8", newline="\n")
        vi_path.write_text(vi_text, encoding="utf-8", newline="\n")
        combined_path.write_text(combined, encoding="utf-8", newline="\n")
        en_back = en_path.read_bytes().decode("utf-8")
        vi_back = vi_path.read_bytes().decode("utf-8")
        combined_back = combined_path.read_bytes().decode("utf-8")
        if en_back != en_text or vi_back != vi_text or combined_back != combined:
            raise RuntimeError("UTF-8 read-back mismatch after writing notes")
        print(f"changelog-tool: version {version}"
              + (f" + extension {decision.ext_version}" if decision.extension_release else " (no extension change)"))
        print(f"  EN: {len(en['changes'])} change(s), {len(en['fixes'])} fix(es) -> {en_path.name}")
        print(f"  VI: {len(vi['changes'])} thay đổi, {len(vi['fixes'])} sửa lỗi -> {vi_path.name}")
        print(f"  combined: {combined_path.name}")
        print("  UTF-8 ok (strict decode, notes gates green)")
        return 0
    except SystemExit:
        raise
    except Exception as exc:
        return exit_with_error(exc)


if __name__ == "__main__":
    raise SystemExit(main())
