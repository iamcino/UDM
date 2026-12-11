#!/usr/bin/env python3
# Blocking cino-ui pin gate for this UDM tree (W4, O-2).
# The kit is consumed from crates.io at an exact pin; vendoring retired.
# Exit 1 means the pin drifted. Exit 2 is a config error.
import re
import sys
from pathlib import Path

repo = Path(__file__).resolve().parent.parent
EXPECTED_VERSION = "0.4.5"
EXPECTED_CHECKSUM = "05c06e5f854892b6e76272b657a85912d798efe20729e207408ae0e74b4dbec9"

failures = []

vendor = repo / "crates" / "gui" / "vendor" / "cino-ui"
if vendor.exists():
    failures.append(f"vendored kit is back: {vendor}")

gui_toml = (repo / "crates" / "gui" / "Cargo.toml").read_text(encoding="utf-8")
pins = re.findall(r'cino-ui\s*=\s*\{[^}]*version\s*=\s*"([^"]+)"', gui_toml)
if pins != [f"={EXPECTED_VERSION}"] * 2:
    failures.append(f"crates/gui/Cargo.toml cino-ui pins {pins}, want two =\"={EXPECTED_VERSION}\"")

lock = (repo / "Cargo.lock").read_text(encoding="utf-8")
entry = re.search(
    r'\[\[package\]\]\nname = "cino-ui"\nversion = "([^"]+)"\n'
    r'source = "registry\+https://github\.com/rust-lang/crates\.io-index"\n'
    r'checksum = "([0-9a-f]{64})"',
    lock,
)
if not entry:
    failures.append("Cargo.lock has no crates.io cino-ui entry")
elif entry.groups() != (EXPECTED_VERSION, EXPECTED_CHECKSUM):
    failures.append(f"Cargo.lock cino-ui {entry.groups()}, want {(EXPECTED_VERSION, EXPECTED_CHECKSUM)}")

if failures:
    for failure in failures:
        print(f"cino-ui pin gate: {failure}", file=sys.stderr)
    raise SystemExit(1)
print(f"cino-ui pin gate: OK (crates.io ={EXPECTED_VERSION}, checksum {EXPECTED_CHECKSUM[:8]})")
