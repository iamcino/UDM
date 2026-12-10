#!/usr/bin/env python3
"""Classify changed paths for the reduced per-push CI set.

Usage:
  ci-path-filter.py PATHS_FILE GITHUB_OUTPUT
  ci-path-filter.py --self-test

PATHS_FILE is a NUL-separated git diff --name-only -z output. The output file
receives two GitHub Actions outputs:

- non_docs: true when at least one changed path is outside docs/**, *.md,
  and root-level README*; false for a docs-only diff
- gui: true when the diff can affect the Slint compile: crates/gui/**,
  any *.slint file, the workspace Cargo.toml, or Cargo.lock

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


def classify(paths):
    clean = [p for p in paths if p]
    non_docs = any(not is_docs_path(p) for p in clean)
    gui = any(is_gui_path(p) for p in clean)
    return non_docs, gui


def read_nul_paths(path):
    data = open(path, "rb").read().decode("utf-8", "replace")
    return [p for p in data.split("\0") if p]


def write_outputs(paths, output_path):
    non_docs, gui = classify(paths)
    docs_count = sum(1 for p in paths if is_docs_path(p))
    print(
        "ci-path-filter: {} changed path(s), {} docs path(s); non_docs={} gui={}".format(
            len(paths), docs_count, str(non_docs).lower(), str(gui).lower()
        )
    )
    with open(output_path, "a", encoding="utf-8") as out:
        out.write("non_docs={}\n".format(str(non_docs).lower()))
        out.write("gui={}\n".format(str(gui).lower()))


def self_test():
    cases = [
        ("docs markdown", ["docs/BUILD.md"], False, False),
        ("docs non-markdown", ["docs/assets/logo.png"], False, False),
        ("root readme", ["README.en.md"], False, False),
        ("root markdown", ["CHANGELOG.md"], False, False),
        ("nested markdown", ["crates/core/README-test.md"], False, False),
        ("code", ["crates/core/src/lib.rs"], True, False),
        ("gui rust", ["crates/gui/src/main.rs"], True, True),
        ("gui slint", ["crates/gui/ui/app.slint"], True, True),
        ("non-gui slint", ["crates/core/tests/probe.slint"], True, True),
        ("gui manifest", ["crates/gui/Cargo.toml"], True, True),
        ("workspace manifest", ["Cargo.toml"], True, True),
        ("workspace lockfile", ["Cargo.lock"], True, True),
        ("nested non-root readme", ["crates/core/README.txt"], True, False),
        ("mixed docs and code", ["docs/BUILD.md", "crates/core/src/lib.rs"], True, False),
        ("empty diff", [], False, False),
    ]
    failures = []
    for name, paths, want_non_docs, want_gui in cases:
        got_non_docs, got_gui = classify(paths)
        if (got_non_docs, got_gui) != (want_non_docs, want_gui):
            failures.append(
                "{}: got non_docs={} gui={}, want non_docs={} gui={}".format(
                    name, got_non_docs, got_gui, want_non_docs, want_gui
                )
            )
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
