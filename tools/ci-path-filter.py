#!/usr/bin/env python3
"""Classify changed paths for the reduced per-push CI set.

Usage:
  ci-path-filter.py PATHS_FILE GITHUB_OUTPUT
  ci-path-filter.py --self-test

PATHS_FILE is a NUL-separated git diff --name-only -z output. The output file
receives GitHub Actions outputs:

- non_docs: true when at least one changed path is outside docs/**, *.md,
  and root-level README*; false for a docs-only diff
- gui: true when the diff can affect the Slint compile: crates/gui/**,
  any *.slint file, the workspace Cargo.toml, or Cargo.lock
- rust: true when the diff can affect Rust compile/test: crates/**, Cargo
  manifests/lock, rust-toolchain, .cargo/**, installer/**, *.rs/*.slint, the
  CI workflow itself, or an unknown non-docs top-level path (fail open).
  Extension-only and tools-only diffs are false, so they never burn the
  two-OS Rust battery (2026-12-18 CI failure census).
- extension: true for extension/** or the CI workflow itself
- tooling: true for tools/**, .github/workflows/**, changelog/version files,
  or docs/store/** (cheap Python contract legs)
- update: true when the diff touches version/packaging/updater surfaces or
  the journey tooling itself. The automated update journey is the
  per-release-candidate evidence, so it runs on version-bump/packaging/
  updater diffs and on workflow_dispatch, not on every ordinary PR.
  Paths: Cargo.toml, version.json, packaging/**, tools/test-update-journey.py,
  tools/test-installer-cmdline-dir.py, tools/ci-path-filter.py,
  .github/workflows/ci.yml, crates/core/src/updater.rs.

Exit 0 after writing outputs, 2 on usage or input/output errors.
"""

import sys
from pathlib import PurePosixPath


def is_docs_path(path):
    parts = PurePosixPath(path).parts
    if not parts:
        return False
    name = parts[-1]
    return parts[0] == "docs" or name.endswith(".md") or (
        len(parts) == 1 and name.startswith("README")
    )


def is_gui_path(path):
    return (
        path.startswith("crates/gui/")
        or path.endswith(".slint")
        or path == "Cargo.toml"
        or path == "Cargo.lock"
    )


KNOWN_NON_RUST_PREFIXES = ("extension/", "tools/", ".github/", "docs/")


def is_rust_path(path):
    if is_docs_path(path):
        return False
    if path == ".github/workflows/ci.yml":
        return True
    if path.startswith(KNOWN_NON_RUST_PREFIXES):
        return False
    return (
        path.startswith(("crates/", "installer/", ".cargo/"))
        or path in ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "rust-toolchain")
        or path.endswith((".rs", ".slint"))
        or "/" not in path and path.endswith(".toml")
        # Unknown non-docs surface: fail open to the Rust battery rather
        # than silently skipping the only compile evidence.
        or not path.startswith(KNOWN_NON_RUST_PREFIXES)
    )


def is_extension_path(path):
    return path.startswith("extension/") or path == ".github/workflows/ci.yml"


def is_tooling_path(path):
    return (
        path.startswith(("tools/", ".github/workflows/", "docs/store/"))
        or path in ("CHANGELOG.md", "CHANGELOG.vi.md", "Cargo.toml", "extension/manifest.json")
    )


# Updater module path (exactly): crates/core/src/updater.rs
UPDATE_PATHS = (
    "Cargo.toml",
    "version.json",
    "tools/test-update-journey.py",
    "tools/test-installer-cmdline-dir.py",
    "tools/ci-path-filter.py",
    ".github/workflows/ci.yml",
    "crates/core/src/updater.rs",
)


def is_update_path(path):
    return path in UPDATE_PATHS or path.startswith("packaging/")


def classify(paths):
    clean = [p for p in paths if p]
    non_docs = any(not is_docs_path(p) for p in clean)
    gui = any(is_gui_path(p) for p in clean) or ".github/workflows/ci.yml" in clean
    rust = any(is_rust_path(p) for p in clean)
    extension = any(is_extension_path(p) for p in clean)
    tooling = any(is_tooling_path(p) for p in clean)
    update = any(is_update_path(p) for p in clean)
    return non_docs, gui, rust, extension, tooling, update


def read_nul_paths(path):
    data = open(path, "rb").read().decode("utf-8", "replace")
    return [p for p in data.split("\0") if p]


def write_outputs(paths, output_path):
    non_docs, gui, rust, extension, tooling, update = classify(paths)
    docs_count = sum(1 for p in paths if is_docs_path(p))
    print(
        "ci-path-filter: {} changed path(s), {} docs path(s); "
        "non_docs={} gui={} rust={} extension={} tooling={} update={}".format(
            len(paths), docs_count, str(non_docs).lower(), str(gui).lower(),
            str(rust).lower(), str(extension).lower(), str(tooling).lower(),
            str(update).lower(),
        )
    )
    with open(output_path, "a", encoding="utf-8") as out:
        for name, value in (
            ("non_docs", non_docs), ("gui", gui), ("rust", rust),
            ("extension", extension), ("tooling", tooling), ("update", update),
        ):
            out.write("{}={}\n".format(name, str(value).lower()))


def self_test():
    # classify() returns (non_docs, gui, rust, extension, tooling, update)
    cases = [
        ("docs markdown", ["docs/BUILD.md"], (False, False, False, False, False, False)),
        ("docs non-markdown", ["docs/assets/logo.png"], (False, False, False, False, False, False)),
        ("root readme", ["README.en.md"], (False, False, False, False, False, False)),
        ("root markdown", ["CHANGELOG.md"], (False, False, False, False, True, False)),
        ("nested markdown", ["crates/core/README-test.md"], (False, False, False, False, False, False)),
        ("code", ["crates/core/src/lib.rs"], (True, False, True, False, False, False)),
        ("gui rust", ["crates/gui/src/main.rs"], (True, True, True, False, False, False)),
        ("gui slint", ["crates/gui/ui/app.slint"], (True, True, True, False, False, False)),
        ("non-gui slint", ["crates/core/tests/probe.slint"], (True, True, True, False, False, False)),
        ("gui manifest", ["crates/gui/Cargo.toml"], (True, True, True, False, False, False)),
        ("workspace manifest", ["Cargo.toml"], (True, True, True, False, True, True)),
        ("workspace lockfile", ["Cargo.lock"], (True, True, True, False, False, False)),
        ("nested non-root readme", ["crates/core/README.txt"], (True, False, True, False, False, False)),
        ("mixed docs and code", ["docs/BUILD.md", "crates/core/src/lib.rs"], (True, False, True, False, False, False)),
        ("empty diff", [], (False, False, False, False, False, False)),
        ("extension only skips rust", ["extension/popup.js"], (True, False, False, True, False, False)),
        ("tools only skips rust", ["tools/pre-push.py"], (True, False, False, False, True, False)),
        ("ci workflow runs all", [".github/workflows/ci.yml"], (True, True, True, True, True, True)),
        ("store notes tooling only", ["docs/store/patch-notes/0.9.0.json"], (False, False, False, False, True, False)),
        ("unknown surface fails open", ["assets/new.bin"], (True, False, True, False, False, False)),
        ("updater module", ["crates/core/src/updater.rs"], (True, False, True, False, False, True)),
        ("packaging", ["packaging/windows/installer.nsi"], (True, False, True, False, False, True)),
        ("version.json", ["version.json"], (True, False, True, False, False, True)),
        ("update journey tool", ["tools/test-update-journey.py"], (True, False, False, False, True, True)),
        ("installer /D tool", ["tools/test-installer-cmdline-dir.py"], (True, False, False, False, True, True)),
        ("battery nightly workflow", [".github/workflows/battery-nightly.yml"], (True, False, False, False, True, False)),
    ]
    failures = []
    for name, paths, want in cases:
        got = classify(paths)
        if got != want:
            failures.append("{}: got {}, want {}".format(name, got, want))
    if failures:
        print("ci-path-filter self-test FAIL")
        for failure in failures:
            print("  " + failure)
        return 1
    print("ci-path-filter self-test ok - {} cases".format(len(cases)))
    return 0


def main(argv):
    if argv == ["--self-test"]:
        return self_test()
    if len(argv) != 2:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    try:
        paths = read_nul_paths(argv[0])
        write_outputs(paths, argv[1])
    except OSError as exc:
        print("ci-path-filter: {}".format(exc), file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
