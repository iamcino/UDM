#!/usr/bin/env python3
"""Check the documentation: every local link, picture and heading anchor in
the tracked Markdown files exists, every user page has both languages, and
every picture has both themes and both languages."""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
# Preserved investigation logs quote paths from other machines.
SKIP = ("docs/transport-flake/",)
LINK = re.compile(r"\]\(([^)\s]+)\)|(?:src|srcset|href)=\"([^\"]+)\"")
USER_PAGES = ("INSTALL", "DOWNLOADS", "QUEUES", "BROWSER", "SETTINGS", "TROUBLESHOOTING")
PICTURES = ("main", "settings", "dialog", "queues", "details")


def anchors(text):
    """The heading anchors GitHub makes."""
    found = set()
    for heading in re.findall(r"(?m)^#{1,6} +(.+?) *$", re.sub(r"(?s)```.*?```", "", text)):
        slug = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", heading).strip().lower()
        slug = re.sub(r"[^\w\- ]", "", slug).replace(" ", "-")
        name, n = slug, 0
        while name in found:
            n += 1
            name = f"{slug}-{n}"
        found.add(name)
    return found


def problems(root, files):
    out = []
    for name in files:
        if not name.endswith(".md") or name.startswith(SKIP) or not (root / name).is_file():
            continue
        page = root / name
        text = re.sub(r"(?s)```.*?```", "", page.read_text(encoding="utf-8"))
        for match in LINK.finditer(text):
            link = match.group(1) or match.group(2)
            if re.match(r"[a-z]+:", link):
                continue
            path, _, anchor = link.partition("#")
            target = (page.parent / path).resolve() if path else page
            if not target.exists():
                out.append(f"{name}: {link} does not exist")
            elif anchor and target.suffix == ".md" and anchor not in anchors(target.read_text(encoding="utf-8")):
                out.append(f"{name}: {link} has no such heading")
    for page in USER_PAGES:
        for suffix in (".md", ".vi.md"):
            if not (root / "docs" / (page + suffix)).is_file():
                out.append(f"docs/{page}{suffix} is missing")
    for picture in PICTURES:
        for theme in ("light", "dark"):
            for language in ("vi", "en"):
                path = f"docs/screenshots/{picture}-{theme}-{language}.png"
                if not (root / path).is_file():
                    out.append(f"{path} is missing")
    return out


def main():
    files = subprocess.run(
        ["git", "ls-files", "--cached", "--others", "--exclude-standard"],
        cwd=ROOT, check=True, capture_output=True, text=True, encoding="utf-8",
    ).stdout.splitlines()
    found = problems(ROOT, files)
    for line in found:
        print(f"docs-check: {line}")
    if not found:
        print("docs-check: ok")
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
