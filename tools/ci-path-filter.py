#!/usr/bin/env python3
"""Decide what a CI run has to build and test: only what the change can break.

Usage:
  ci-path-filter.py --plan              ci.yml: write the plan to $GITHUB_OUTPUT
  ci-path-filter.py --nightly           battery-nightly.yml: engine=true|false
  ci-path-filter.py --tested COMMIT     exit 0 when CI already passed on this
                                        exact tree, 1 when it did not
  ci-path-filter.py --self-test

Two questions, in this order.

1. Changed since when? A pull request is compared with the newest commit of its
   own that already passed CI, else with its merge base. A push to main whose
   tree already passed in a pull request has nothing left to test. If GitHub
   does not answer, the full range is used: never less.

2. What can those files break? Outputs of the plan:
   engine     cargo arguments for the engine, host and CLI tests. A change to
              one test file runs that file, a change to host or cli runs that
              crate, anything else in the engine runs all three.
   gui        the app's tests. The app is built on the engine and the host, so
              a change to their code runs them too.
   compile    type check with the real .slint sources. Only for a change to
              those or to the build: the tests compile everything else.
   extension  the extension's tests
   tooling    tests of the release and installer scripts
   update     package a setup and update the last release with it
   warm       main only: the dependencies changed, so build once and leave a
              cache that every pull request can use

A version bump is not a code change: when only the version number moved in
Cargo.toml, Cargo.lock, installer.nsi or version.json, that file is left out.
The bump runs the update journey only if the installer or the updater changed
since the last release. A path nobody thought of runs all the Rust tests.
"""

import json
import os
import re
import subprocess
import sys
from pathlib import PurePosixPath

WORKFLOW = "ci.yml"
# The job that runs --plan. Skipped on drafts, so a draft never counts as passed.
PLAN_JOB = "What to run"

VERSION_FILES = (
    "Cargo.toml", "Cargo.lock", "packaging/windows/installer.nsi", "version.json",
)
RUST_ROOTS = ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml")
TOOLING_FILES = (
    "CHANGELOG.md", "CHANGELOG.vi.md", "Cargo.toml", "extension/manifest.json",
    "version.json", "crates/core/src/updater.rs",
)
UPDATE_FILES = (
    "crates/core/src/updater.rs",
    "tools/ensure-nsis.py",
    "tools/test-installer-cmdline-dir.py",
    "tools/test-update-journey.py",
)
# Nothing here is compiled, packaged or run by a test.
INERT = (".gitattributes", ".gitignore", ".gitlab-ci.yml", "LICENSE", "deny.toml")
CAPTURE_VECTORS = "crates/core/tests/data/capture_rules_vectors.json"
KEYS = ("engine", "gui", "compile", "extension", "tooling", "update", "warm")
ENGINE_CRATES = {"core": "usagi", "host": "udm-host", "cli": "udm-cli"}
ENGINE_ALL = "-p usagi -p udm-host -p udm-cli"


def is_docs(path):
    parts = PurePosixPath(path).parts
    return parts[0] == "docs" or path.endswith(".md") or (
        len(parts) == 1 and path.startswith("README")
    )


def is_update(path):
    return path in UPDATE_FILES or path.startswith("packaging/windows/")


def engine_args(paths):
    """The smallest cargo selection that covers changed engine files."""
    tests, crates = set(), set()
    for path in paths:
        crate, rest = path.split("/", 2)[1:]
        test = re.fullmatch(r"tests/([a-z0-9_]+)\.rs", rest)
        if test:
            tests.add((ENGINE_CRATES[crate], test.group(1)))
        elif crate == "core":
            return ENGINE_ALL
        else:
            crates.add(ENGINE_CRATES[crate])
    if crates:
        return " ".join("-p " + c for c in sorted(crates | {c for c, _ in tests}))
    return " ".join(
        ["-p " + c for c in sorted({c for c, _ in tests})]
        + ["--test " + t for t in sorted({t for _, t in tests})]
    )


def classify(paths, bump_update=False):
    """Map changed paths to the plan. bump_update: this is a version bump and
    the installer or the updater changed since the last release."""
    plan = dict.fromkeys(KEYS, False)
    plan["engine"] = ""
    plan["update"] = bump_update
    engine = []
    for path in paths:
        if path == ".github/workflows/" + WORKFLOW:
            return everything()
        if path in TOOLING_FILES or path.startswith(
            ("tools/", ".github/workflows/", "docs/store/", "packaging/")
        ):
            plan["tooling"] = True
        if is_update(path):
            plan["update"] = True
        # The vectors are shared: engine and extension must decide alike.
        if path.startswith("extension/") or path == CAPTURE_VECTORS:
            plan["extension"] = True
        if (
            is_docs(path) or path in INERT or path == "version.json"
            or path.startswith(("tools/", ".github/", "extension/", "packaging/"))
        ):
            continue
        if path.startswith("crates/gui/") or path.startswith("assets/"):
            plan["gui"] = True
            name = path.rsplit("/", 1)[-1]
            if not name.endswith(".rs") or name in ("build.rs", "slint_generated.rs"):
                plan["compile"] = True
        elif re.match(r"crates/(core|host|cli)/", path):
            engine.append(path)
            if re.match(r"crates/(core|host)/(?!tests/)", path):
                plan["gui"] = True
        else:
            # Dependencies, toolchain, a new crate or an unknown path.
            engine.append("crates/core/" + path)
            plan["gui"] = plan["compile"] = True
    if engine:
        plan["engine"] = engine_args(engine)
    return plan


def everything():
    plan = dict.fromkeys(KEYS, True)
    plan["engine"] = ENGINE_ALL
    plan["warm"] = False
    return plan


# ------------------------------------------------------------------- git


def git(*args):
    return subprocess.run(
        ["git", *args], check=True, capture_output=True, text=True, encoding="utf-8"
    ).stdout


def git_ok(*args):
    return subprocess.run(["git", *args], capture_output=True).returncode == 0


def text_at(commit, path):
    out = subprocess.run(["git", "show", f"{commit}:{path}"], capture_output=True)
    return out.stdout.decode("utf-8", "replace") if out.returncode == 0 else ""


def app_version(cargo_toml):
    match = re.search(r'(?ms)^\[workspace\.package\].*?^version = "([^"]+)"', cargo_toml)
    return match.group(1) if match else ""


def without_version(path, text, version):
    if not version:
        return text
    if path == "Cargo.lock":
        return re.sub(r'(name = "(?:usagi|udm-\w+)"\r?\nversion = )"[^"]+"', r'\1"X"', text)
    if path == "version.json":
        text = re.sub(r'("versionCode": )\d+', r"\1X", text)
    return text.replace(f'"{version}"', '"X"')


def changed_paths(old, new):
    """(paths that changed for real, whether the version moved)"""
    paths = [p for p in git("diff", "--name-only", "--no-renames", "-z", old, new).split("\0") if p]
    before = app_version(text_at(old, "Cargo.toml"))
    after = app_version(text_at(new, "Cargo.toml"))
    if before == after:
        return paths, False
    real = [
        p for p in paths
        if p not in VERSION_FILES
        or without_version(p, text_at(old, p), before) != without_version(p, text_at(new, p), after)
    ]
    return real, True


def update_changed_since_release(head):
    tag = subprocess.run(
        ["git", "describe", "--tags", "--abbrev=0", "--match", "v[0-9]*", head],
        capture_output=True, text=True,
    ).stdout.strip()
    if not tag:
        return True
    return any(is_update(p) for p in changed_paths(tag, head)[0])


# ---------------------------------------------------------------- GitHub


def api(path):
    out = subprocess.run(
        ["gh", "api", f"repos/{os.environ['GITHUB_REPOSITORY']}/{path}"],
        check=True, capture_output=True, text=True, encoding="utf-8", timeout=60,
    ).stdout
    return json.loads(out)


def passed_runs():
    """Newest first: runs of ci.yml that passed for a pull request or main."""
    runs = api(f"actions/workflows/{WORKFLOW}/runs?status=success&per_page=60")["workflow_runs"]
    return [r for r in runs if r["event"] in ("pull_request", "push")]


def really_planned(run):
    jobs = api(f"actions/runs/{run['id']}/jobs?per_page=50")["jobs"]
    return any(j["name"] == PLAN_JOB and j["conclusion"] == "success" for j in jobs)


def same_tree_run(commit, runs):
    tree = git("rev-parse", commit + "^{tree}").strip()
    for run in runs:
        if (run.get("head_commit") or {}).get("tree_id") == tree and really_planned(run):
            return run
    return None


def last_passed_commit(base, head, runs):
    """The newest commit between base and head that passed CI."""
    between = set(git("rev-list", f"{base}..{head}").split())
    for run in runs:
        if run["head_sha"] in between and really_planned(run):
            return run["head_sha"]
    return None


def ask_github(question, *args):
    try:
        return question(*args, passed_runs())
    except (OSError, KeyError, ValueError, subprocess.SubprocessError) as error:
        print(f"no answer from GitHub ({type(error).__name__}); using the full range")
        return None


# -------------------------------------------------------------- commands


def make_plan(env):
    event = env["EVENT_NAME"]
    head = env["HEAD"] if event == "pull_request" else env["AFTER"]
    if event == "pull_request":
        start = git("merge-base", env["BASE"], head).strip()
    elif event == "push":
        start = env.get("BEFORE", "")
        if not start.strip("0") or not git_ok("cat-file", "-e", start + "^{commit}"):
            print("the commit before this push is unknown: everything runs")
            return everything()
    else:
        print("started by hand: everything runs")
        return everything()

    done = ask_github(same_tree_run, head)
    if done:
        print(f"this exact tree passed CI: {done['html_url']}")
        plan = classify([])
        plan["warm"] = event == "push" and any(
            p in RUST_ROOTS for p in changed_paths(start, head)[0]
        )
        return plan
    if event == "pull_request":
        passed = ask_github(last_passed_commit, start, head)
        if passed:
            print(f"{passed} passed CI: only what came after it counts")
            start = passed
    paths, bump = changed_paths(start, head)
    print(f"{start}..{head}: {len(paths)} changed path(s), version bump: {bump}")
    return classify(paths, bump and update_changed_since_release(head))


def shown(value):
    return value if isinstance(value, str) else str(value).lower()


def write_outputs(plan):
    lines = [f"{key}={shown(value)}" for key, value in plan.items()]
    print("\n".join(lines))
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
        out.write("\n".join(lines) + "\n")


def nightly():
    """Did the engine change since the last scheduled run that passed?"""
    engine = True
    try:
        runs = api("actions/workflows/battery-nightly.yml/runs?status=success&event=schedule&per_page=1")
        last = runs["workflow_runs"][0]["head_sha"]
        engine = classify(changed_paths(last, "HEAD")[0])["engine"] != ""
        print(f"last passed at {last}")
    except (OSError, KeyError, IndexError, ValueError, subprocess.SubprocessError) as error:
        print(f"last run unknown ({type(error).__name__}): running")
    write_outputs({"engine": engine})


def tested(commit):
    run = ask_github(same_tree_run, commit)
    print(f"passed: {run['html_url']}" if run else "no passed CI run for this tree")
    return 0 if run else 1


def self_test():
    # name, paths, engine arguments, the other outputs that are on
    cases = [
        ("nothing", [], "", ""),
        ("docs", ["docs/BUILD.md", "docs/a.png", "README.md", "crates/core/README.md"], "", ""),
        ("changelog", ["CHANGELOG.md"], "", "tooling"),
        ("store notes", ["docs/store/patch-notes/0.9.0.json"], "", "tooling"),
        ("extension", ["extension/popup.js"], "", "extension"),
        ("extension version", ["extension/manifest.json"], "", "extension tooling"),
        ("a tool", ["tools/pre-push.py"], "", "tooling"),
        ("another workflow", [".github/workflows/release.yml"], "", "tooling"),
        ("inert files", [".gitignore", "deny.toml", "LICENSE"], "", ""),
        ("app code", ["crates/gui/src/land.rs"], "", "gui"),
        ("app screens", ["crates/gui/ui/app.slint"], "", "gui compile"),
        ("app build script", ["crates/gui/build.rs"], "", "gui compile"),
        ("app picture", ["assets/icons/a.svg"], "", "gui compile"),
        ("engine code", ["crates/core/src/lib.rs"], ENGINE_ALL, "gui"),
        ("engine test data", ["crates/core/tests/common/mod.rs"], ENGINE_ALL, ""),
        ("shared vectors", [CAPTURE_VECTORS], ENGINE_ALL, "extension"),
        ("one engine test", ["crates/core/tests/media.rs"], "-p usagi --test media", ""),
        ("two engine tests", ["crates/core/tests/media.rs", "crates/cli/tests/queue.rs"],
         "-p udm-cli -p usagi --test media --test queue", ""),
        ("host code", ["crates/host/src/main.rs"], "-p udm-host", "gui"),
        ("command line", ["crates/cli/src/main.rs"], "-p udm-cli", ""),
        ("host code, engine test", ["crates/host/src/main.rs", "crates/core/tests/media.rs"],
         "-p udm-host -p usagi", "gui"),
        ("odd test name", ["crates/core/tests/$(x).rs"], ENGINE_ALL, ""),
        ("updater", ["crates/core/src/updater.rs"], ENGINE_ALL, "gui tooling update"),
        ("installer", ["packaging/windows/installer.nsi"], "", "tooling update"),
        ("journey", ["tools/test-update-journey.py"], "", "tooling update"),
        ("dependencies", ["Cargo.lock"], ENGINE_ALL, "gui compile"),
        ("toolchain", ["rust-toolchain.toml"], ENGINE_ALL, "gui compile"),
        ("unknown path", ["new/thing.bin"], ENGINE_ALL, "gui compile"),
        ("this workflow", [".github/workflows/ci.yml"], ENGINE_ALL,
         "gui compile extension tooling update"),
    ]
    failures = []
    for name, paths, engine, on in cases:
        got = classify(paths)
        want = {key: key in on.split() for key in KEYS}
        want["engine"] = engine
        if got != want:
            failures.append(f"{name}: got {got}")
    old = '[workspace.package]\nversion = "0.14.0"\n[deps]\na = "1"\n'
    lock = '[[package]]\nname = "usagi"\nversion = "0.14.0"\n[[package]]\nname = "b"\nversion = "0.14.0"\n'
    for path, text, change in (
        ("Cargo.toml", old, ('a = "1"', 'a = "2"')),
        ("Cargo.lock", lock, ('"b"\nversion = "0.14.0"', '"b"\nversion = "0.15.0"')),
    ):
        bumped = text.replace('"0.14.0"', '"0.15.0"', 1)
        plain = without_version(path, text, "0.14.0")
        if plain != without_version(path, bumped, "0.15.0"):
            failures.append(f"{path}: a bump alone counts as a change")
        if plain == without_version(path, bumped.replace(*change), "0.15.0"):
            failures.append(f"{path}: a real change was missed")
    if app_version(old) != "0.14.0" or not classify([], True)["update"]:
        failures.append("version bump")
    for failure in failures:
        print("FAIL " + failure)
    print(f"ci-path-filter self-test {'FAIL' if failures else 'ok'} - {len(cases)} cases")
    return 1 if failures else 0


def main(argv):
    if argv == ["--self-test"]:
        return self_test()
    if argv == ["--plan"]:
        write_outputs(make_plan(os.environ))
        return 0
    if argv == ["--nightly"]:
        nightly()
        return 0
    if len(argv) == 2 and argv[0] == "--tested":
        return tested(argv[1])
    print(__doc__.strip(), file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
