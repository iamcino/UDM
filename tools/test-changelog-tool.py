#!/usr/bin/env python3
# Fixture test for tools/changelog-tool.py (stdlib only, no repo files).
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
#
# Usage: test-changelog-tool.py
import subprocess
import sys
import tempfile
from pathlib import Path

TOOL = Path(__file__).resolve().with_name("changelog-tool.py")

EN = """# Changelog

## 9.9.9 (in development)

- New shiny capture mode with extra speed.
- Fixed downloads failing at 0 B as soon as they started.
- Window controls work reliably again after the redesign.
"""

VI = """# Nhật ký thay đổi

## 9.9.9 (đang phát triển)

- Chế độ tiếp nhận mới nhanh hơn.
- Đã sửa lỗi tải thất bại ở 0 B ngay khi bắt đầu.
- Cửa sổ nay hoạt động ổn định sau khi thiết kế lại.
"""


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

    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / "CHANGELOG.md").write_text(EN, encoding="utf-8", newline="\n")
        (root / "CHANGELOG.vi.md").write_text(VI, encoding="utf-8", newline="\n")
        out = root / "out"
        # The tool resolves the repo from its own path (<repo>/tools/),
        # so stage a shim tree: <tmp>/tools/changelog-tool.py reads
        # <tmp>/CHANGELOG.md like a repo root, and run the shim.
        (root / "tools").mkdir(exist_ok=True)
        shim = root / "tools" / "changelog-tool.py"
        shim.write_bytes(TOOL.read_bytes())
        (root / "tools" / "pscli.py").write_bytes((TOOL.parent / "pscli.py").read_bytes())

        def run_shim(args):
            result = subprocess.run([sys.executable, str(shim)] + args, cwd=root,
                                    stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
            raw = result.stdout
            try:
                text = raw.decode("utf-8")
            except UnicodeDecodeError:
                text = raw.decode("utf-8", errors="replace")
            return result.returncode, text

        rc, text = run_shim(["-Out", str(out)])
        check("exit 0 on fixture section", rc == 0, text)
        en_path = out / "release-notes-9.9.9.en.md"
        vi_path = out / "release-notes-9.9.9.vi.md"
        check("EN draft written", en_path.is_file())
        check("VI draft written", vi_path.is_file())
        if en_path.is_file() and vi_path.is_file():
            en = en_path.read_bytes().decode("utf-8")
            vi = vi_path.read_bytes().decode("utf-8")
            check("EN has Changes + Fixes sections", "## Changes" in en and "## Fixes" in en)
            check("VI has Thay đổi + Sửa lỗi sections", "## Thay đổi" in vi and "## Sửa lỗi" in vi)
            check("EN fix bullet classified", "Fixed downloads failing" in en.split("## Fixes")[1])
            check("EN change bullet classified", "New shiny capture mode" in en.split("## Fixes")[0])
            check("VI fix bullet classified", "Đã sửa lỗi" in vi.split("## Sửa lỗi")[1])
            check("VI diacritics intact", "Chế độ tiếp nhận mới" in vi)
            check("VI non-ASCII present", any(ord(c) > 127 for c in vi))
        # Negative: missing section fails loud.
        (root / "CHANGELOG.md").write_text("# Changelog\n\n## 1.0.0\n\n- Old.\n", encoding="utf-8")
        rc2, text2 = run_shim(["-Version", "9.9.9", "-Out", str(out)])
        check("missing section fails loud", rc2 != 0 and "no '## 9.9.9' section" in text2, text2)
    if failures:
        print(f"test-changelog-tool: {len(failures)} failure(s)")
        return 1
    print("test-changelog-tool: all green")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
