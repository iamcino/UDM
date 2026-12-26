#!/usr/bin/env python3
"""Decide what a CI run has to build and test: only what the change can break.

Usage:
  ci-path-filter.py --plan              ci.yml: write the plan to $GITHUB_OUTPUT
  ci-path-filter.py --nightly           battery-nightly.yml: engine=true|false
  ci-path-filter.py --run engine|gui    ci.yml: run the tests named in $TESTS
  ci-path-filter.py --tested COMMIT     exit 0 when CI already passed on this
                                        exact tree, 1 when it did not
  ci-path-filter.py --self-test

Two questions, in this order.

1. Changed since when? A pull request is compared with the newest commit of its
   own that already passed CI, else with its merge base. A push to main whose
   tree already passed in a pull request has nothing left to test. If GitHub
   does not answer, the full range is used: never less.

2. What can those files break? Outputs of the plan:
   engine     which engine, host and CLI tests, as JSON for --run
   gui        which tests of the app, the same way
              Both hold the tests of the changed files and of the code that
              uses them directly (tools/ci_related.py), not whole suites. All
              tests run for a change of dependencies or toolchain, or for a
              file nobody names.
   compile    type check of the whole workspace, real .slint sources included
   extension  the extension's tests
   tooling    tests of the release and installer scripts
   update     package a setup and update the last release with it
   warm       main only: the dependencies changed, so build once and leave a
              cache that every pull request can use

A version bump is not a code change: when only the version number moved in
Cargo.toml, Cargo.lock, installer.nsi or version.json, that file is left out.
A change to ci.yml tries the jobs it touched, each with a few quick tests.
The bump runs the update journey only if the installer or the updater changed
since the last release. A path nobody thought of runs all the Rust tests.
"""

import json
import os
import re
import subprocess
import sys
from pathlib import Path, PurePosixPath

import ci_related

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
    "crates/gui/src/setup/mod.rs",
    "crates/gui/src/setup/program.rs",
    "crates/gui/src/setup/scene.rs",
    "crates/gui/src/setup/shell.rs",
    "crates/gui/src/setup/stage.rs",
    "tools/ensure-nsis.py",
    "tools/test-installer-cmdline-dir.py",
    "tools/test-update-journey.py",
    "tools/test-setup-window.py",
)
# Nothing here is compiled, packaged or run by a test.
INERT = (".gitattributes", ".gitignore", ".gitlab-ci.yml", "LICENSE", "deny.toml")
CAPTURE_VECTORS = "crates/core/tests/data/capture_rules_vectors.json"
KEYS = ("engine", "gui", "compile", "extension", "tooling", "update", "warm")
ENGINE_CRATES = ("-p", "usagi", "-p", "udm-host", "-p", "udm-cli")
EVERY_TEST = {"unit": True, "tests": True}
# Enough to see that a changed job still works.
TRIAL = {
    "engine": {"unit": ["util::"], "tests": []},
    "gui": {"unit": ["num::"], "tests": []},
}
ROOT = Path(__file__).resolve().parent.parent


def is_docs(path):
    parts = PurePosixPath(path).parts
    return parts[0] == "docs" or path.endswith(".md") or (
        len(parts) == 1 and path.startswith("README")
    )


def is_update(path):
    return path in UPDATE_FILES or path.startswith("packaging/windows/")


def classify(paths, bump_update=False, jobs=()):
    """Map changed paths to the plan. bump_update: this is a version bump and
    the installer or the updater changed since the last release. jobs: jobs of
    ci.yml that changed."""
    plan = dict.fromkeys(KEYS, False)
    plan["engine"] = plan["gui"] = ""
    plan["update"] = bump_update
    rust, everything, whole_app = [], False, False
    for path in paths:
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
            or path.startswith((
                "tools/", ".github/", "extension/", "packaging/", "crates/gui/examples/"))
        ):
            continue
        if not re.match(r"crates/\w+/tests/", path):
            plan["compile"] = True
        if path in ("crates/gui/Cargo.toml", "crates/gui/build.rs"):
            whole_app = True
        elif re.match(r"crates/(core|host|cli|gui)/", path) and not path.endswith(
            ("/Cargo.toml", "/build.rs")
        ):
            rust.append(path)
        else:
            # Dependencies, toolchain, a new crate or an unknown path.
            everything = True
    if everything:
        chosen = {"engine": EVERY_TEST, "gui": EVERY_TEST}
    else:
        chosen = ci_related.select(ROOT, rust)
        if whole_app:
            chosen["gui"] = EVERY_TEST
    for side, tests in chosen.items():
        if tests["unit"] or tests["tests"]:
            plan[side] = tests
    for job, key in (
        ("engine", "engine"), ("windows-msvc", "gui"), ("extension-tests", "extension"),
        ("release-tooling", "tooling"), ("update-journey", "update"),
    ):
        if job in jobs:
            plan[key] = plan[key] or TRIAL.get(key, True)
            plan["compile"] = plan["compile"] or key == "gui"
    return plan


def all_of_it():
    plan = dict.fromkeys(KEYS, True)
    plan["engine"] = plan["gui"] = EVERY_TEST
    plan["warm"] = False
    return plan


def workflow_jobs(text):
    """ci.yml cut into {job: its text}; the part above the jobs is ""."""
    head, _, body = text.replace("\r\n", "\n").partition("\njobs:\n")
    body = "\n".join(l for l in body.split("\n") if not l.lstrip().startswith("#"))
    parts = re.split(r"(?m)^  ([\w-]+):\n", body)
    return {"": head, **dict(zip(parts[1::2], parts[2::2]))}


def changed_jobs(old, new):
    before, after = workflow_jobs(old), workflow_jobs(new)
    changed = {job for job in after if after[job].strip() != before.get(job, "").strip()}
    return set(after) if "" in changed else changed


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
            return all_of_it()
    else:
        print("started by hand: everything runs")
        return all_of_it()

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
    workflow = ".github/workflows/" + WORKFLOW
    jobs = changed_jobs(text_at(start, workflow), text_at(head, workflow))
    return classify(paths, bump and update_changed_since_release(head), jobs)


def shown(value):
    return value if isinstance(value, str) else json.dumps(value)


def cargo_commands(side, tests, skips):
    """Every command names the same packages, so they share one build."""
    base = ["cargo", "test", *(ENGINE_CRATES if side == "engine" else ("-p", "udm-gui"))]
    base += ["--locked", "--no-default-features", "--no-fail-fast"]
    skipped = [arg for name in skips for arg in ("--skip", name)]
    commands = []
    if tests["unit"]:
        kinds = ["--lib", "--bins"] if side == "engine" else ["--bins"]
        filters = [] if tests["unit"] is True else tests["unit"]
        commands.append([*base, *kinds, "--", *filters, *skipped])
    if tests["tests"]:
        names = ["--test", "*"] if tests["tests"] is True else [
            arg for name in tests["tests"] for arg in ("--test", name)]
        commands.append([*base, *names, "--", *skipped])
    return commands


def run_tests(side):
    core = (ROOT / "tools" / "release-core.py").read_text(encoding="utf-8")
    listed = re.search(r"RELEASE_TEST_SKIPS = \(([^)]*)\)", core)
    skips = re.findall(r'"(\w+)"', listed.group(1))
    failed = 0
    for command in cargo_commands(side, json.loads(os.environ["TESTS"]), skips):
        print("+ " + " ".join(command), flush=True)
        failed |= subprocess.run(command, cwd=ROOT).returncode
    return 1 if failed else 0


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
        engine = any(
            re.match(r"crates/core/|Cargo\.|rust-toolchain", p)
            for p in changed_paths(last, "HEAD")[0]
        )
        print(f"last passed at {last}")
    except (OSError, KeyError, IndexError, ValueError, subprocess.SubprocessError) as error:
        print(f"last run unknown ({type(error).__name__}): running")
    write_outputs({"engine": engine})


def tested(commit):
    run = ask_github(same_tree_run, commit)
    print(f"passed: {run['html_url']}" if run else "no passed CI run for this tree")
    return 0 if run else 1


def self_test():
    # name, paths, engine tests, app tests, the other outputs that are on.
    # The Rust cases read the real sources: what must be in, what must not.
    none, every = ("", ""), ("ALL", "ALL")
    cases = [
        ("nothing", [], *none, ""),
        ("docs", ["docs/BUILD.md", "docs/a.png", "README.md", "crates/core/README.md"], *none, ""),
        ("changelog", ["CHANGELOG.md"], *none, "tooling"),
        ("store notes", ["docs/store/patch-notes/0.9.0.json"], *none, "tooling"),
        ("extension", ["extension/popup.js"], *none, "extension"),
        ("extension version", ["extension/manifest.json"], *none, "extension tooling"),
        ("a tool", ["tools/pre-push.py"], *none, "tooling"),
        ("a workflow", [".github/workflows/release.yml"], *none, "tooling"),
        ("inert files", [".gitignore", "deny.toml", "LICENSE"], *none, ""),
        ("installer", ["packaging/windows/installer.nsi"], *none, "tooling update"),
        ("journey", ["tools/test-update-journey.py"], *none, "tooling update"),
        ("dependencies", ["Cargo.lock"], *every, "compile"),
        ("app manifest", ["crates/gui/Cargo.toml"], "", "ALL", "compile"),
        ("toolchain", ["rust-toolchain.toml"], *every, "compile"),
        ("unknown path", ["new/thing.bin"], *every, "compile"),
        ("app code", ["crates/gui/src/lens.rs"], "", "lens:: land:: !state:: !toast::", "compile"),
        ("app screen", ["crates/gui/ui/droptarget.slint"], "", "drop_target:: !land::", "compile"),
        ("app picture data", ["crates/gui/assets/glyphs/set.tsv"], "", "glyphs:: !state::", "compile"),
        ("text a test reads", ["crates/gui/src/toast.rs"], "",
         "toast:: notification_toast_contract !icon_matte", "compile"),
        ("engine leaf", ["crates/core/src/extract.rs"], "extract:: !engine:: !media",
         "unpack:: !state::", "compile"),
        ("private module", ["crates/core/src/media/ts.rs"],
         "media:: media media_task !updater:: !transport_s1", "media_pick:: !toast::", "compile"),
        ("engine core", ["crates/core/src/engine/task.rs"], "engine:: segment_retry !updater::",
         "state:: !lens::", "compile"),
        ("updater", ["crates/core/src/updater.rs"], "updater:: !engine:: !media",
         "state:: !lens::", "compile tooling update"),
        ("one engine test", ["crates/core/tests/media.rs"], "media !media:: !media_task", "", ""),
        ("test helper", ["crates/core/tests/common/b3_origin.rs"], "u1_partial_collision !media", "", ""),
        ("shared vectors", [CAPTURE_VECTORS], "capture_rules !media", "", "extension"),
        ("host", ["crates/host/src/zone.rs"], "zone:: launch_stdio !engine::", "", "compile"),
        ("command line", ["crates/cli/src/main.rs"], "queue !engine::", "", "compile"),
    ]
    failures = []
    for name, paths, engine, app, on in cases:
        got = classify(paths)
        for key in KEYS[2:]:
            if got[key] != (key in on.split()):
                failures.append(f"{name}: {key}={got[key]}")
        for side, want in (("engine", engine), ("gui", app)):
            tests = got[side]
            if want in ("", "ALL"):
                if tests != (EVERY_TEST if want else ""):
                    failures.append(f"{name}: {side}={tests}")
                continue
            names = [*tests["unit"], *tests["tests"]] if tests and tests != EVERY_TEST else []
            for word in want.split():
                if (word.lstrip("!") in names) == word.startswith("!") or not names:
                    failures.append(f"{name}: {side} {word}: {names}")
    yml = "on: push\njobs:\n  engine:\n    a: 1\n  # note\n  update-journey:\n    b: 1\n"
    if (
        changed_jobs(yml, yml.replace("a: 1", "a: 2").replace("note", "x")) != {"engine"}
        or changed_jobs(yml, yml.replace("push", "x")) != {"", "engine", "update-journey"}
        or classify([], jobs={"engine"})["engine"] != TRIAL["engine"]
    ):
        failures.append("changed jobs")
    command = cargo_commands("engine", {"unit": ["a::"], "tests": ["b"]}, ["slow"])
    if [c[c.index("--no-fail-fast") + 1:] for c in command] != [
        ["--lib", "--bins", "--", "a::", "--skip", "slow"], ["--test", "b", "--", "--skip", "slow"],
    ]:
        failures.append(f"cargo commands: {command}")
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
    if len(argv) == 2 and argv[0] == "--run" and argv[1] in TRIAL:
        return run_tests(argv[1])
    if len(argv) == 2 and argv[0] == "--tested":
        return tested(argv[1])
    print(__doc__.strip(), file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
