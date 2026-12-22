#!/usr/bin/env python3
"""The extension's store listing: text, notes and pictures for one version.

  store_listing.py --check       everything for the manifest's version is there
  store_listing.py --write       copy the notes into extension/news.js
  store_listing.py --pack DIR    one folder to paste and upload from

The API of Chrome Web Store and Microsoft Edge has no field for the text or
the pictures, so those two are filled in by hand from the pack. Firefox gets
the same listing through its API (store_api.AmoClient.update_listing).
"""
import argparse
import json
import shutil
import struct
import sys
from pathlib import Path

import store_api

ROOT = Path(__file__).resolve().parents[1]
LANGUAGES = ("en", "vi")
SCREEN = (1280, 800)
TILES = {"tile-440x280.png": (440, 280), "tile-1400x560.png": (1400, 560)}
# Summary: Chrome 132, Firefox 250. Description: Edge wants 250 to 10,000.
SUMMARY_MAX = 132
DESCRIPTION = (250, 10_000)
PICTURES_MAX = 5
CHROMIUM = "[chromium] "


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


class Listing:
    def __init__(self, root=ROOT):
        self.root = Path(root)
        self.store = self.root / "docs" / "store"
        self.version = read_json(self.root / "extension" / "manifest.json")["version"]
        self.info = read_json(self.store / "listing" / "listing.json")

    def notes(self):
        plan = self.store / "patch-notes" / f"{self.version}.json"
        return store_api.load_patch_notes_plan(plan)["patch_notes"]

    def news_js(self):
        notes = self.notes()
        news = {"version": self.version, **{lang: notes[lang].splitlines() for lang in LANGUAGES}}
        body = json.dumps(news, ensure_ascii=False, indent=2)
        return ('"use strict";\n/* What is new in this version. Written by tools/store_listing.py --write. */\n'
                f"globalThis.UdmNews = {body};\n")

    def description(self, lang, chromium):
        text = (self.store / "listing" / f"description.{lang}.txt").read_text(encoding="utf-8")
        lines = []
        for line in text.splitlines():
            if line.startswith(CHROMIUM):
                if not chromium:
                    continue
                line = line[len(CHROMIUM):]
            if line == "{whats_new}":
                lines += [f"• {note}" for note in self.notes()[lang].splitlines()]
            elif line or (lines and lines[-1]):
                lines.append(line.replace("{version}", self.version))
        return "\n".join(lines).strip() + "\n"

    def picture(self, lang, name):
        return self.store / "pictures" / lang / f"{name}.png"

    def problems(self):
        found = []
        try:
            plan = store_api.load_patch_notes_plan(self.store / "patch-notes" / f"{self.version}.json")
            store_api.validate_patch_notes_plan(plan, self.version, [])
        except store_api.StoreRefused as exc:
            return [f"notes for {self.version}: {exc.reason}"]
        news = self.root / "extension" / "news.js"
        if not news.is_file() or news.read_text(encoding="utf-8") != self.news_js():
            found.append("extension/news.js does not match the notes; run tools/store_listing.py --write")
        if self.info.get("reviewed_for") != self.version:
            found.append(f"listing.json was reviewed for {self.info.get('reviewed_for')}, not {self.version}; "
                         "reread the descriptions, then set reviewed_for")
        for lang in LANGUAGES:
            size = len(self.info["summary"][lang])
            if not 0 < size <= SUMMARY_MAX:
                found.append(f"summary.{lang} has {size} characters, at most {SUMMARY_MAX}")
            shipped = read_json(self.root / "extension" / "_locales" / lang / "messages.json")["appDesc"]["message"]
            if shipped != self.info["summary"][lang]:
                found.append(f"summary.{lang} differs from the package's appDesc, which Chrome shows")
            size = len(self.description(lang, chromium=True))
            if not DESCRIPTION[0] <= size <= DESCRIPTION[1]:
                found.append(f"description.{lang} has {size} characters, not {DESCRIPTION[0]} to {DESCRIPTION[1]}")
        pictures = self.info["pictures"]
        if not 0 < len(pictures) <= PICTURES_MAX:
            found.append(f"{len(pictures)} pictures; the stores take 1 to {PICTURES_MAX}")
        wanted = {self.picture(lang, item["name"]): SCREEN for item in pictures for lang in LANGUAGES}
        wanted.update({self.store / "pictures" / name: size for name, size in TILES.items()})
        for path, size in wanted.items():
            problem = png_problem(path, size)
            if problem:
                found.append(f"{path.relative_to(self.root).as_posix()} {problem}")
        stamp = self.store / "pictures" / "version.txt"
        made_for = stamp.read_text(encoding="utf-8").strip() if stamp.is_file() else "nothing"
        if made_for != self.version:
            found.append(f"pictures were made for {made_for}, not {self.version}; run node tools/store-pictures.js")
        return found

    def pack(self, out):
        """Folders in the order the two dashboards ask for things."""
        out = Path(out)
        shutil.rmtree(out, ignore_errors=True)
        for lang in LANGUAGES:
            folder = out / lang
            folder.mkdir(parents=True)
            (folder / "summary.txt").write_text(self.info["summary"][lang] + "\n", encoding="utf-8")
            (folder / "description.txt").write_text(self.description(lang, chromium=True), encoding="utf-8")
            for item in self.info["pictures"]:
                shutil.copy(self.picture(lang, item["name"]), folder / f"{item['name']}.png")
        for name in TILES:
            shutil.copy(self.store / "pictures" / name, out / name)
        return out


def png_problem(path, size):
    if not path.is_file():
        return "is missing"
    head = path.read_bytes()[:26]
    if head[:8] != b"\x89PNG\r\n\x1a\n":
        return "is not a PNG"
    if struct.unpack(">II", head[16:24]) != size:
        return f"is {struct.unpack('>II', head[16:24])}, not {size}"
    if head[25] & 4:
        return "has transparency, which Chrome refuses"
    return None


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--write", action="store_true")
    parser.add_argument("--pack", metavar="DIR")
    args = parser.parse_args(argv)
    listing = Listing()
    if args.write:
        (listing.root / "extension" / "news.js").write_text(listing.news_js(), encoding="utf-8", newline="\n")
    if args.check or args.pack:
        problems = listing.problems()
        for problem in problems:
            print(f"store-listing: {problem}")
        if problems:
            return 1
        print(f"store-listing: {listing.version} is complete")
    if args.pack:
        print(listing.pack(args.pack))
    return 0


if __name__ == "__main__":
    sys.exit(main())
