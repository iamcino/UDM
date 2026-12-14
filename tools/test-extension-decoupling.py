#!/usr/bin/env python3
# Fixture test for AC5 extension decoupling (stdlib only, no repo files).
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
#
# Proves, on scratch fixtures under a temp dir:
#   1. app-only change -> store-submit-plan.py prints 0 store submits;
#   2. extension change -> plan names the extension version (from
#      extension/manifest.json, decoupled from the app Cargo.toml
#      version), one submit per store, never keyed by the app version;
#   3. changelog-tool.py omits the extension version on an app-only
#      change and names it (both languages) when detection sees an
#      extension change; -ExtensionVersion is only an assertion;
#   4. both tools fail loud on bad inputs;
#   5. the real extension version (repo extension/manifest.json, the single
#      source of truth) is named in both changelog languages on an
#      extension change, and the plan's package names are exactly what the real
#      packager (tools/package-extension.py) builds.
#
# Usage: test-extension-decoupling.py
import json
import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
PLAN = HERE / "store-submit-plan.py"
NOTES = HERE / "changelog-tool.py"
PACKAGER = HERE / "package-extension.py"
REPO = HERE.parent

APP_VERSION = "0.7.0"
EXT_VERSION = "0.6.3"

EN = """# Changelog

## 9.9.9 (in development)

- New shiny capture mode with extra speed.
- Fixed downloads failing at 0 B as soon as they started.
"""

VI = """# Nhật ký thay đổi

## 9.9.9 (đang phát triển)

- Chế độ tiếp nhận mới nhanh hơn.
- Đã sửa lỗi tải thất bại ở 0 B ngay khi bắt đầu.
"""


def run(script, args):
    result = subprocess.run([sys.executable, str(script)] + args,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    try:
        text = result.stdout.decode("utf-8")
    except UnicodeDecodeError:
        text = result.stdout.decode("utf-8", errors="replace")
    return result.returncode, text


def stage(root):
    (root / "tools").mkdir(exist_ok=True)
    for name in ("store-submit-plan.py", "changelog-tool.py", "pscli.py", "extension_change.py"):
        (root / "tools" / name).write_bytes((HERE / name).read_bytes())
    (root / "extension").mkdir(exist_ok=True)
    (root / "extension" / "manifest.json").write_text(
        json.dumps({"manifest_version": 3, "version": EXT_VERSION}),
        encoding="utf-8")
    (root / "Cargo.toml").write_text(
        f'[workspace.package]\nversion = "{APP_VERSION}"\n', encoding="utf-8")
    (root / "CHANGELOG.md").write_text(EN, encoding="utf-8", newline="\n")
    (root / "CHANGELOG.vi.md").write_text(VI, encoding="utf-8", newline="\n")


def main():
    try:
        sys.stdout.reconfigure(encoding="utf-8")
    except Exception:
        pass
    failures = []

    def check(name, condition, detail=""):
        print(("PASS " if condition else "FAIL ") + name
              + (f" ({detail})" if detail and not condition else ""))
        if not condition:
            failures.append(name)

    import tempfile
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        stage(root)
        plan = root / "tools" / "store-submit-plan.py"
        notes = root / "tools" / "changelog-tool.py"

        # 1. App-only change -> 0 store submits.
        rc, text = run(plan, ["-Root", str(root), "-Files",
                             "crates/core/src/lib.rs;CHANGELOG.md"])
        check("plan app-only exit 0", rc == 0, text)
        check("plan app-only 0 submits", "0 store submits" in text, text)
        check("plan app-only no submit lines", "would submit" not in text, text)
        check("plan shows both versions",
              APP_VERSION in text and EXT_VERSION in text, text)

        # 2. Extension change -> separate extension-version release plan.
        rc, text = run(plan, ["-Root", str(root), "-Files",
                             "extension/background.js;crates/core/src/lib.rs"])
        check("plan ext-change exit 0", rc == 0, text)
        check("plan ext-change 3 submits", "3 store submit(s)" in text, text)
        check("plan keyed by extension version",
              f"at extension version {EXT_VERSION}" in text, text)
        check("plan never keyed by app version",
              f"at extension version {APP_VERSION}" not in text, text)
        check("plan names chromium package",
              f"udm-extension-chromium-{EXT_VERSION}.zip" in text, text)
        check("plan names firefox package",
              f"udm-extension-firefox-{EXT_VERSION}.xpi" in text, text)

        # 3. Planner fails loud without an extension manifest.
        (root / "extension" / "manifest.json").unlink()
        rc, text = run(plan, ["-Root", str(root), "-Files", "extension/background.js"])
        check("plan missing manifest fails loud",
              rc != 0 and "manifest not found" in text, text)
        (root / "extension" / "manifest.json").write_text(
            json.dumps({"manifest_version": 3, "version": EXT_VERSION}),
            encoding="utf-8")

        # 4. Changelog omits the extension version by default ...
        out = root / "out-none"
        rc, text = run(notes, ["-Version", "9.9.9", "-Out", str(out),
                               "-Files", "crates/core/src/lib.rs"])
        check("notes default exit 0", rc == 0, text)
        en = (out / "release-notes-9.9.9.en.md").read_bytes().decode("utf-8")
        vi = (out / "release-notes-9.9.9.vi.md").read_bytes().decode("utf-8")
        check("notes default omits extension (EN)",
              "## Extension" not in en and EXT_VERSION not in en, en)
        check("notes default omits extension (VI)",
              "đi kèm bản phát hành này" not in vi and EXT_VERSION not in vi, vi)

        # ... and names it in both languages on an extension change.
        out = root / "out-ext"
        rc, text = run(notes, ["-Version", "9.9.9", "-Out", str(out),
                               "-Files", "extension/background.js",
                               "-ExtensionVersion", EXT_VERSION])
        check("notes ext-flag exit 0", rc == 0, text)
        en = (out / "release-notes-9.9.9.en.md").read_bytes().decode("utf-8")
        vi = (out / "release-notes-9.9.9.vi.md").read_bytes().decode("utf-8")
        check("notes ext-flag EN section",
              "## Extension" in en
              and f"Extension {EXT_VERSION} ships with this release." in en, en)
        check("notes ext-flag VI section",
              "## Tiện ích" in vi
              and f"Tiện ích {EXT_VERSION} đi kèm bản phát hành này." in vi, vi)
        check("notes ext-flag VI diacritics intact",
              "Chế độ tiếp nhận mới" in vi, vi)

        # 5. Bad extension version fails loud.
        rc, text = run(notes, ["-Version", "9.9.9", "-Out", str(out),
                               "-Files", "extension/background.js",
                               "-ExtensionVersion", "banana"])
        check("notes bad ext version fails loud",
              rc != 0 and "bad -ExtensionVersion" in text, text)

        rc, text = run(notes, ["-Version", "9.9.9", "-Out", str(out),
                               "-Files", "crates/core/src/lib.rs",
                               "-ExtensionVersion", EXT_VERSION])
        check("notes ext flag on app-only fails loud",
              rc != 0 and "extension mention on app-only change" in text, text)

        # 6. Real extension version from the repo manifest (never hardcoded):
        #    named in both languages on an extension change, omitted on app-only.
        real_ext = json.loads((REPO / "extension" / "manifest.json")
                              .read_bytes().decode("utf-8-sig"))["version"]
        (root / "extension" / "manifest.json").write_text(
            json.dumps({"manifest_version": 3, "version": real_ext}),
            encoding="utf-8")
        out = root / "out-real"
        rc, text = run(notes, ["-Version", "9.9.9", "-Out", str(out),
                               "-Files", "extension/background.js",
                               "-ExtensionVersion", real_ext])
        check("notes real ext version exit 0", rc == 0, text)
        en = (out / "release-notes-9.9.9.en.md").read_bytes().decode("utf-8")
        vi = (out / "release-notes-9.9.9.vi.md").read_bytes().decode("utf-8")
        check(f"notes names Extension {real_ext} (EN)",
              f"Extension {real_ext} ships with this release." in en, en)
        check(f"notes names Tiện ích {real_ext} (VI)",
              f"Tiện ích {real_ext} đi kèm bản phát hành này." in vi, vi)
        out = root / "out-real-none"
        rc, text = run(notes, ["-Version", "9.9.9", "-Out", str(out),
                               "-Files", "crates/core/src/lib.rs"])
        en = (out / "release-notes-9.9.9.en.md").read_bytes().decode("utf-8")
        vi = (out / "release-notes-9.9.9.vi.md").read_bytes().decode("utf-8")
        check(f"notes omit {real_ext} without flag (EN+VI)",
              rc == 0 and "## Extension" not in en and "## Tiện ích" not in vi
              and real_ext not in en and real_ext not in vi, en + vi)

        # 7. Plan package names == real packager output for the repo tree.
        rc, text = run(PLAN, ["-Root", str(REPO), "-Files", "extension/background.js"])
        check("real plan ext-change exit 0", rc == 0, text)
        planned = set(re.findall(r"udm-extension-[a-z]+-[0-9.]+[0-9]\.(?:zip|xpi)", text))
        built_dir = root / "packaged"
        rc, built_text = run(PACKAGER, ["--root", str(REPO), "--out", str(built_dir)])
        check("real packager exit 0", rc == 0, built_text)
        built = {p.name for p in built_dir.iterdir()} if built_dir.is_dir() else set()
        check("plan names real ext version packages",
              planned == {f"udm-extension-chromium-{real_ext}.zip",
                          f"udm-extension-firefox-{real_ext}.xpi"}, text)
        check("planned packages are what the packager builds",
              bool(planned) and planned <= built, f"{sorted(planned)} vs {sorted(built)}")

    if failures:
        print(f"test-extension-decoupling: {len(failures)} failure(s)")
        return 1
    print("test-extension-decoupling: all green")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
