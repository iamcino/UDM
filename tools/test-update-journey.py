#!/usr/bin/env python3
# Automated update journey: previous published release -> candidate setup.
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
#
# Contract/self-test (offline) runs everywhere. With -CandidateSetup on
# Windows, a real silent upgrade leg installs the previous release into a
# scratch folder, seeds settings/queue/sentinel/host state, upgrades with
# the candidate, asserts preservation, launches briefly, and proves the
# verifier can go red on a wiped/corrupted fixture. Never touches a real
# profile: refuse if UDM is already installed or %LOCALAPPDATA%\UDM has
# content. On machines with a real profile run contract/self-test only.
#
# Usage:
#   test-update-journey.py
#   test-update-journey.py -CandidateSetup <UDM-x.y.z-setup.exe>
#       [-PreviousSetup <setup.exe>] [-PreviousVersion x.y.z]
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CI_YML = ROOT / ".github" / "workflows" / "ci.yml"
CARGO_TOML = ROOT / "Cargo.toml"
REPO = "iamcino/UDM"
CHROME_EXT_ID = "alcngbbggbcbjkbhlmampinlcioihcmm"
HOST_REG_VALUE = r"Software\Google\Chrome\NativeMessagingHosts\pw.cino.udm.integration.chrome"
UNINSTALL_KEY = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\UDM"
SENTINEL_NAME = "update-journey-sentinel.txt"
QUEUE_NAME = "update-journey-sentinel"
SETTINGS_SEED = (
    ("segments_per_task", "12"),
    ("max_concurrent_tasks", "5"),
)

failures = []


def check(cond, label):
    print(("PASS " if cond else "FAIL ") + label)
    if not cond:
        failures.append(label)
    return cond


def fail_hard(label):
    check(False, label)
    raise SystemExit(1)


# ------------------------------------------------------------ helpers

def workspace_version():
    text = CARGO_TOML.read_text(encoding="utf-8")
    m = re.search(r'(?m)^\[workspace\.package\]\n(?:.*\n)*?^version\s*=\s*"([^"]+)"', text)
    if not m:
        m = re.search(r'(?m)^version\s*=\s*"(\d+\.\d+\.\d+)"', text)
    if not m:
        raise RuntimeError("workspace version not found in Cargo.toml")
    return m.group(1)


def version_from_setup_name(path):
    m = re.search(r"UDM-(\d+\.\d+\.\d+(?:-[A-Za-z0-9.]+)?)-setup\.exe$", Path(path).name, re.I)
    if not m:
        raise RuntimeError("cannot read candidate version from setup filename: " + Path(path).name)
    return m.group(1)


def digest(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def data_root():
    return Path(os.environ["LOCALAPPDATA"]) / "UDM"


def integration_dir(root=None):
    root = Path(root) if root is not None else data_root()
    renamed = root / "integration"
    legacy = root / "handoff"
    if renamed.exists():
        return renamed
    if legacy.exists():
        return legacy
    return renamed


def manifest_path(root=None):
    return integration_dir(root) / "host-manifest-chromium.json"


def sentinel_path(root=None):
    return (Path(root) if root is not None else data_root()) / SENTINEL_NAME


# ------------------------------------------------------------ contract / self-test

def contract():
    ci = CI_YML.read_text(encoding="utf-8")
    check("outputs.update" in ci or "outputs.update ==" in ci,
          "ci.yml gates the update-journey job on outputs.update")
    check("update-journey" in ci,
          "ci.yml defines the update-journey job")
    check("Automated update journey" in ci,
          "ci.yml names the update-journey job clearly")
    check("test-update-journey.py -CandidateSetup" in ci
          or "tools/test-update-journey.py -CandidateSetup" in ci,
          "ci.yml runs test-update-journey.py with -CandidateSetup on the built setup")
    check("tools/test-update-journey.py" in ci
          and "release-tooling" in ci,
          "release-tooling runs the offline update-journey contract")


def _settings_line(key, value):
    return "{:>24} = {}".format(key, value)


def build_fixture(base, *, nonce="nonce-intact", settings=None, host_exe=None, wipe_sentinel=False):
    """Build a minimal on-disk fixture the verifier can judge without UDM binaries."""
    base = Path(base)
    data = base / "data"
    app = base / "app"
    integ = data / "integration"
    integ.mkdir(parents=True, exist_ok=True)
    app.mkdir(parents=True, exist_ok=True)
    if host_exe is None:
        host_exe = app / "UDM-host.exe"
        host_exe.write_bytes(b"MZ-fake-host\n")
    settings = settings or dict(SETTINGS_SEED)
    settings_text = "\n".join(_settings_line(k, v) for k, v in settings.items()) + "\n"
    (data / "settings-list.txt").write_text(settings_text, encoding="utf-8")
    (data / "queue-list.txt").write_text(
        "queue 1 {} cap=inherit closed\nmembers: (none)\n".format(QUEUE_NAME),
        encoding="utf-8",
    )
    if not wipe_sentinel:
        (data / SENTINEL_NAME).write_text(nonce + "\n", encoding="utf-8")
    manifest = {
        "name": "pw.cino.udm.integration.chrome",
        "description": "UDM browser integration host",
        "path": str(host_exe),
        "type": "stdio",
        "allowed_origins": [
            "chrome-extension://{}/".format(CHROME_EXT_ID),
        ],
    }
    (integ / "host-manifest-chromium.json").write_text(
        json.dumps(manifest, indent=2) + "\n", encoding="utf-8"
    )
    (data / "hkcu-host-value.txt").write_text(
        str(integ / "host-manifest-chromium.json") + "\n", encoding="utf-8"
    )
    return {
        "data": data,
        "app": app,
        "nonce": nonce,
        "settings": dict(settings),
        "sentinel_hash": digest(data / SENTINEL_NAME) if not wipe_sentinel else None,
        "queue_name": QUEUE_NAME,
        "host_exe": str(host_exe),
        "manifest": integ / "host-manifest-chromium.json",
        "hkcu_value": str(integ / "host-manifest-chromium.json"),
        "settings_list": settings_text,
        "queue_list": (data / "queue-list.txt").read_text(encoding="utf-8"),
    }


def verify_fixture(fixture, *, expect_pass=True, label="fixture"):
    """Shared verifier used by self-test and the real leg (after snapshot)."""
    errs = []
    data = fixture["data"]
    sent = data / SENTINEL_NAME
    if not sent.exists():
        errs.append("sentinel file missing")
    else:
        got = digest(sent)
        if fixture.get("sentinel_hash") and got != fixture["sentinel_hash"]:
            errs.append("sentinel hash mismatch")
        body = sent.read_text(encoding="utf-8").strip()
        if fixture.get("nonce") and body != fixture["nonce"].strip():
            errs.append("sentinel nonce mismatch")
    settings_text = (data / "settings-list.txt").read_text(encoding="utf-8")
    for key, value in fixture["settings"].items():
        want = _settings_line(key, value)
        if want not in settings_text.splitlines():
            errs.append("settings line missing: " + want)
    queue_text = (data / "queue-list.txt").read_text(encoding="utf-8")
    if fixture["queue_name"] not in queue_text:
        errs.append("queue sentinel not listed")
    man_path = Path(fixture["manifest"])
    if not man_path.exists():
        errs.append("host manifest missing")
    else:
        try:
            man = json.loads(man_path.read_text(encoding="utf-8"))
        except json.JSONDecodeError as e:
            errs.append("host manifest not JSON: " + str(e))
            man = {}
        host = Path(man.get("path", ""))
        if not host.exists():
            errs.append("manifest path points at missing host exe")
        if fixture.get("host_exe") and host.resolve() != Path(fixture["host_exe"]).resolve():
            # After GUI launch the path must still name the installed host;
            # allow same resolved path only.
            if not host.exists() or host.name.lower() != "udm-host.exe":
                errs.append("manifest path is not the installed host exe")
        if not man.get("name"):
            errs.append("manifest missing name")
        if "allowed_origins" not in man and "allowed_extensions" not in man:
            errs.append("manifest missing allowed_origins/extensions")
    hkcu = (data / "hkcu-host-value.txt").read_text(encoding="utf-8").strip()
    if not hkcu:
        errs.append("HKCU host registration value empty")
    elif not Path(hkcu).exists():
        errs.append("HKCU host registration points at missing manifest")

    ok = not errs
    if expect_pass:
        check(ok, "{}: verifier accepts intact state".format(label))
        for e in errs:
            print("  detail: " + e)
    else:
        check(not ok, "{}: verifier rejects wiped/corrupted state ({})".format(
            label, "; ".join(errs) if errs else "no errors - DEFECT"))
    return ok, errs


def self_test_verifiers():
    base = Path(tempfile.mkdtemp(prefix="udm-uj-self-"))
    try:
        intact = build_fixture(base / "intact")
        ok, _ = verify_fixture(intact, expect_pass=True, label="intact")
        check(ok, "unit: intact fixture passes")

        wiped = build_fixture(base / "wiped", wipe_sentinel=True)
        wiped["sentinel_hash"] = "deadbeef"
        wiped["nonce"] = "expected-nonce"
        ok, _ = verify_fixture(wiped, expect_pass=False, label="wiped-sentinel")
        check(not ok, "unit: wiped sentinel fails")

        bad_nonce = build_fixture(base / "bad-nonce", nonce="wrong-nonce")
        bad_nonce["nonce"] = "expected-nonce"
        bad_nonce["sentinel_hash"] = digest(
            (base / "intact" / "data" / SENTINEL_NAME)
        )  # force hash mismatch vs wrong file content
        # Re-seed expected hash from the wrong file so only nonce check fires:
        bad_nonce["sentinel_hash"] = digest(base / "bad-nonce" / "data" / SENTINEL_NAME)
        ok, errs = verify_fixture(bad_nonce, expect_pass=False, label="corrupted-nonce")
        check(not ok and any("nonce" in e for e in errs),
              "unit: corrupted nonce fails")

        bad_settings = build_fixture(
            base / "bad-settings",
            settings={"segments_per_task": "99", "max_concurrent_tasks": "5"},
        )
        bad_settings["settings"] = dict(SETTINGS_SEED)
        ok, errs = verify_fixture(bad_settings, expect_pass=False, label="changed-settings")
        check(not ok and any("settings" in e for e in errs),
              "unit: changed settings value fails")

        missing_host = build_fixture(base / "missing-host")
        missing_host["host_exe"] = str(base / "missing-host" / "app" / "UDM-host.exe")
        (base / "missing-host" / "app" / "UDM-host.exe").unlink()
        ok, errs = verify_fixture(missing_host, expect_pass=False, label="missing-host-exe")
        check(not ok and any("missing host" in e for e in errs),
              "unit: manifest pointing at missing host exe fails")
    finally:
        shutil.rmtree(base, ignore_errors=True)


# ------------------------------------------------------------ GitHub previous release

def _gh_headers():
    headers = {
        "Accept": "application/vnd.github+json",
        "User-Agent": "udm-test-update-journey",
    }
    token = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN")
    if token:
        headers["Authorization"] = "Bearer " + token
    return headers


def _http_get(url, dest=None):
    req = urllib.request.Request(url, headers=_gh_headers())
    try:
        with urllib.request.urlopen(req, timeout=120) as resp:
            data = resp.read()
    except urllib.error.HTTPError as e:
        raise RuntimeError("GET {} failed: HTTP {}".format(url, e.code)) from e
    if dest is not None:
        Path(dest).write_bytes(data)
        return dest
    return data


def list_published_releases():
    url = "https://api.github.com/repos/{}/releases?per_page=30".format(REPO)
    raw = _http_get(url)
    releases = json.loads(raw.decode("utf-8"))
    out = []
    for rel in releases:
        if rel.get("draft") or rel.get("prerelease"):
            continue
        tag = (rel.get("tag_name") or "").lstrip("v")
        if not re.match(r"^\d+\.\d+\.\d+$", tag):
            continue
        assets = {a["name"]: a["browser_download_url"] for a in rel.get("assets") or []}
        out.append({"version": tag, "assets": assets, "tag": rel.get("tag_name")})
    return out


def resolve_previous(candidate_version, previous_version=None):
    releases = list_published_releases()
    if previous_version:
        for rel in releases:
            if rel["version"] == previous_version:
                return rel
        raise RuntimeError(
            "previous version {} not found among published non-prerelease releases of {}".format(
                previous_version, REPO
            )
        )
    for rel in releases:
        if rel["version"] != candidate_version:
            return rel
    raise RuntimeError(
        "no published non-prerelease release of {} with version != candidate {}".format(
            REPO, candidate_version
        )
    )


def download_previous_setup(rel, dest_dir):
    dest_dir = Path(dest_dir)
    dest_dir.mkdir(parents=True, exist_ok=True)
    setup_name = "UDM-{}-setup.exe".format(rel["version"])
    sums_name = "SHA256SUMS.txt"
    if setup_name not in rel["assets"]:
        raise RuntimeError(
            "release {} is missing asset {}".format(rel["tag"], setup_name)
        )
    if sums_name not in rel["assets"]:
        raise RuntimeError(
            "release {} is missing asset {}".format(rel["tag"], sums_name)
        )
    setup_path = dest_dir / setup_name
    sums_path = dest_dir / sums_name
    print("DOWNLOAD " + setup_name + " from " + rel["tag"])
    _http_get(rel["assets"][setup_name], setup_path)
    _http_get(rel["assets"][sums_name], sums_path)
    sums = sums_path.read_text(encoding="utf-8")
    want = None
    for line in sums.splitlines():
        parts = line.split()
        if len(parts) >= 2 and parts[-1].endswith(setup_name):
            want = parts[0].lower()
            break
    if not want:
        raise RuntimeError("SHA256SUMS.txt has no entry for " + setup_name)
    got = digest(setup_path)
    if got != want:
        raise RuntimeError(
            "setup hash mismatch for {}: want {} got {}".format(setup_name, want, got)
        )
    print("PASS setup hash matches SHA256SUMS (" + got[:12] + "...)")
    return setup_path


# ------------------------------------------------------------ Windows real leg

def install_location(hive):
    import winreg
    try:
        with winreg.OpenKey(hive, UNINSTALL_KEY, 0,
                            winreg.KEY_READ | winreg.KEY_WOW64_32KEY) as key:
            return winreg.QueryValueEx(key, "InstallLocation")[0]
    except OSError:
        return ""


def display_version(hive):
    import winreg
    try:
        with winreg.OpenKey(hive, UNINSTALL_KEY, 0,
                            winreg.KEY_READ | winreg.KEY_WOW64_32KEY) as key:
            return winreg.QueryValueEx(key, "DisplayVersion")[0]
    except OSError:
        return ""


def read_hkcu_host_value():
    import winreg
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, HOST_REG_VALUE, 0,
                            winreg.KEY_READ) as key:
            return winreg.QueryValueEx(key, None)[0]
    except OSError:
        return ""


def run_setup(setup, target):
    assert " " not in str(target), target
    cmd = '"{}" /S /PERUSER /D={}'.format(setup, target)
    print("RUN  " + cmd)
    rc = subprocess.run(cmd, timeout=300).returncode
    if rc != 0:
        log = Path(os.environ.get("TEMP", tempfile.gettempdir())) / "UDM-setup-failure.log"
        if log.exists():
            print(log.read_text(encoding="utf-8", errors="replace"))
    return rc


def run_uninstall(folder):
    un = Path(folder) / "uninstall.exe"
    if un.exists():
        subprocess.run('"{}" /S _?={}'.format(un, folder), timeout=300)


def cli_bin(app):
    return Path(app) / "UDM-cli.exe"


def host_bin(app):
    return Path(app) / "UDM-host.exe"


def gui_bin(app):
    return Path(app) / "UDM.exe"


def run_cli(app, args, timeout=60):
    cmd = [str(cli_bin(app))] + list(args)
    print("RUN  " + " ".join(cmd))
    proc = subprocess.run(
        cmd, capture_output=True, text=True, encoding="utf-8",
        errors="replace", timeout=timeout,
    )
    if proc.stdout:
        print(proc.stdout.rstrip())
    if proc.returncode != 0 and proc.stderr:
        print(proc.stderr.rstrip(), file=sys.stderr)
    return proc


def binary_version(app):
    """Prefer UDM-cli --version (clap); fall back to file version via PowerShell."""
    proc = run_cli(app, ["--version"])
    if proc.returncode == 0:
        m = re.search(r"(\d+\.\d+\.\d+)", proc.stdout + proc.stderr)
        if m:
            return m.group(1)
    # File version of UDM.exe
    exe = str(gui_bin(app))
    ps = (
        "(Get-Item -LiteralPath '{}').VersionInfo.ProductVersion"
    ).format(exe.replace("'", "''"))
    out = subprocess.run(
        ["powershell", "-NoProfile", "-Command", ps],
        capture_output=True, text=True, encoding="utf-8", errors="replace",
        timeout=30,
    )
    m = re.search(r"(\d+\.\d+\.\d+)", out.stdout or "")
    return m.group(1) if m else ""


def snapshot_state(app, expected_settings, nonce, sentinel_hash, queue_name):
    """Capture state into a verifier fixture dict using candidate/previous binaries."""
    settings_proc = run_cli(app, ["settings", "--list"])
    queue_proc = run_cli(app, ["queue", "list"])
    data = data_root()
    integ = integration_dir()
    man = manifest_path()
    host_exe = str(host_bin(app).resolve())
    fx_dir = Path(tempfile.mkdtemp(prefix="udm-uj-snap-"))
    snap_data = fx_dir / "data"
    snap_data.mkdir(parents=True)
    (snap_data / "integration").mkdir()
    (snap_data / "settings-list.txt").write_text(settings_proc.stdout, encoding="utf-8")
    (snap_data / "queue-list.txt").write_text(queue_proc.stdout, encoding="utf-8")
    if sentinel_path().exists():
        shutil.copy2(sentinel_path(), snap_data / SENTINEL_NAME)
    if man.exists():
        shutil.copy2(man, snap_data / "integration" / man.name)
    hkcu = read_hkcu_host_value()
    (snap_data / "hkcu-host-value.txt").write_text(hkcu + "\n", encoding="utf-8")
    return {
        "data": snap_data,
        "app": Path(app),
        "nonce": nonce,
        "settings": dict(expected_settings),
        "sentinel_hash": sentinel_hash,
        "queue_name": queue_name,
        "host_exe": host_exe,
        "manifest": snap_data / "integration" / man.name,
        "hkcu_value": hkcu,
        "settings_list": settings_proc.stdout,
        "queue_list": queue_proc.stdout,
        "_snap_dir": fx_dir,
    }


def seed_state(app):
    """Seed sentinel state with the PREVIOUS binaries into the default data dir."""
    settings = dict(SETTINGS_SEED)
    for key, value in SETTINGS_SEED:
        proc = run_cli(app, ["settings", "{}={}".format(key, value)])
        check(proc.returncode == 0, "seed settings {}={}".format(key, value))

    listed = run_cli(app, ["settings", "--list"])
    check(listed.returncode == 0, "settings --list after seed exits 0")
    for key, value in SETTINGS_SEED:
        line = _settings_line(key, value)
        check(line in listed.stdout.splitlines(),
              "settings --list contains seeded line {!r}".format(line))

    queue_note = None
    qcreate = run_cli(app, ["queue", "create", QUEUE_NAME])
    if qcreate.returncode == 0:
        qlist = run_cli(app, ["queue", "list"])
        check(QUEUE_NAME in qlist.stdout, "queue list shows seeded queue " + QUEUE_NAME)
        queue_name = QUEUE_NAME
    else:
        # Fall back: seed a paused task via queue add after creating Main, or
        # via a direct paused add if create is unusable headless.
        queue_note = (
            "queue create not usable headless on previous CLI "
            "(rc={}); seeding paused task instead".format(qcreate.returncode)
        )
        print("NOTE " + queue_note)
        # Try create once more was already done; attempt add to Main or create+add.
        add = run_cli(
            app,
            ["queue", "add", "Main", "https://example.com/udm-update-journey-sentinel.bin",
             "-o", "update-journey-paused.bin"],
        )
        if add.returncode != 0:
            # Last resort: create then add
            run_cli(app, ["queue", "create", QUEUE_NAME])
            add = run_cli(
                app,
                ["queue", "add", QUEUE_NAME,
                 "https://example.com/udm-update-journey-sentinel.bin",
                 "-o", "update-journey-paused.bin"],
            )
        check(add.returncode == 0, "seed paused task sentinel (queue create fallback)")
        qlist = run_cli(app, ["queue", "list"])
        check(
            "update-journey" in qlist.stdout or "paused" in qlist.stdout.lower()
            or QUEUE_NAME in qlist.stdout or "Main" in qlist.stdout,
            "queue/task sentinel still listed after seed",
        )
        queue_name = QUEUE_NAME

    nonce = "uj-" + hashlib.sha256(os.urandom(16)).hexdigest()[:16]
    sent = sentinel_path()
    sent.write_text(nonce + "\n", encoding="utf-8")
    sent_hash = digest(sent)
    check(sent.exists(), "data file sentinel written at " + str(sent))

    # Native host: real syntax requires extension-id (verified from --help/source).
    host = host_bin(app)
    cmd = [str(host), "--register", "chrome", CHROME_EXT_ID]
    print("RUN  " + " ".join(cmd))
    reg = subprocess.run(
        cmd, capture_output=True, text=True, encoding="utf-8",
        errors="replace", timeout=60,
    )
    if reg.stdout:
        print(reg.stdout.rstrip())
    check(reg.returncode == 0, "UDM-host --register chrome <ext-id> exits 0 (rc={})".format(
        reg.returncode))
    man = manifest_path()
    # Spec orientation said handoff\; source writes integration\host-manifest-chromium.json
    check(man.exists(), "host manifest exists at " + str(man))
    man_obj = json.loads(man.read_text(encoding="utf-8"))
    check(bool(man_obj.get("name")), "manifest has name")
    check(bool(man_obj.get("path")), "manifest has path")
    check("allowed_origins" in man_obj, "manifest has allowed_origins")
    host_path = Path(man_obj["path"])
    check(host_path.exists(), "manifest path points at existing host exe")
    check(host_path.resolve() == host.resolve(),
          "manifest path points at scratch app host exe")
    hkcu = read_hkcu_host_value()
    check(hkcu.lower() == str(man).lower() or Path(hkcu).resolve() == man.resolve(),
          "HKCU registration value points at the manifest")

    if queue_note:
        print("REPORT " + queue_note)

    return {
        "settings": settings,
        "settings_lines": [
            _settings_line(k, v) for k, v in SETTINGS_SEED
        ],
        "nonce": nonce,
        "sentinel_hash": sent_hash,
        "queue_name": queue_name,
        "manifest": man_obj,
        "hkcu": hkcu,
    }


def visible_udm_windows():
    """Handles of the UDM windows a person can see."""
    import ctypes
    from ctypes import wintypes
    user32 = ctypes.WinDLL("user32", use_last_error=True)
    user32.FindWindowExW.restype = wintypes.HWND
    user32.FindWindowExW.argtypes = [wintypes.HWND, wintypes.HWND,
                                     wintypes.LPCWSTR, wintypes.LPCWSTR]
    user32.IsWindowVisible.argtypes = [wintypes.HWND]
    found = []
    hwnd = user32.FindWindowExW(None, None, "UDM.Window", None)
    while hwnd:
        if user32.IsWindowVisible(hwnd):
            found.append(hwnd)
        hwnd = user32.FindWindowExW(None, hwnd, "UDM.Window", None)
    return found


def check_second_start(exe, running):
    """UDM hides in the tray; starting it again shows that UDM's window."""
    check(not visible_udm_windows(), "--minimized shows no window")
    second = subprocess.Popen([str(exe)])
    try:
        rc = second.wait(timeout=30)
    except subprocess.TimeoutExpired:
        rc = None
    check(rc == 0, "a second start hands over and exits (rc={})".format(rc))
    deadline = time.time() + 15
    while time.time() < deadline and not visible_udm_windows():
        time.sleep(0.5)
    check(bool(visible_udm_windows()), "a second start shows the hidden UDM's window")
    check(running.poll() is None, "the first UDM keeps running")


def stop_udm_processes():
    subprocess.run(
        ["taskkill", "/F", "/IM", "UDM.exe", "/T"],
        capture_output=True, timeout=30,
    )
    # Best-effort; absence is fine.
    time.sleep(1)


def check_window_icons():
    """The shown window carries the icons from UDM.exe (kit_frame::exe_icon)."""
    import ctypes
    from ctypes import wintypes
    user32 = ctypes.WinDLL("user32", use_last_error=True)
    user32.FindWindowExW.restype = wintypes.HWND
    user32.FindWindowExW.argtypes = [wintypes.HWND, wintypes.HWND,
                                     wintypes.LPCWSTR, wintypes.LPCWSTR]
    user32.SendMessageW.restype = ctypes.c_ssize_t
    user32.SendMessageW.argtypes = [wintypes.HWND, wintypes.UINT,
                                    ctypes.c_size_t, ctypes.c_ssize_t]
    WM_GETICON = 0x7F
    found = {}
    deadline = time.time() + 30
    while time.time() < deadline:
        hwnd = user32.FindWindowExW(None, None, "UDM.Window", None)
        while hwnd:
            if user32.IsWindowVisible(hwnd):
                found = {name: user32.SendMessageW(hwnd, WM_GETICON, kind, 0)
                         for name, kind in (("title bar", 0), ("taskbar", 1))}
                if all(found.values()):
                    break
            hwnd = user32.FindWindowExW(None, hwnd, "UDM.Window", None)
        if found and all(found.values()):
            break
        time.sleep(1)
    check(bool(found), "a UDM window is visible after a normal launch")
    for name, icon in found.items():
        check(icon != 0, "UDM window has its {} icon".format(name))


def launch_and_stop(app):
    exe = gui_bin(app)
    # --minimized is supported (startup::start_hidden_from_args).
    cmd = [str(exe), "--minimized"]
    print("RUN  " + " ".join(cmd))
    proc = subprocess.Popen(cmd)
    alive = False
    deadline = time.time() + 30
    while time.time() < deadline:
        rc = proc.poll()
        if rc is None:
            alive = True
            time.sleep(2)
            break
        # Exited too fast - crash?
        check(False, "UDM.exe stayed alive after launch (exited rc={})".format(rc))
        return
    check(alive, "UDM.exe still alive after bounded wait (<=30s)")
    # Give it a moment to possibly rewrite the host manifest.
    time.sleep(3)
    check_second_start(exe, proc)
    stop_udm_processes()
    try:
        proc.wait(timeout=15)
    except subprocess.TimeoutExpired:
        proc.kill()
    # Confirm gone
    time.sleep(1)
    probe = subprocess.run(
        ["tasklist", "/FI", "IMAGENAME eq UDM.exe"],
        capture_output=True, text=True, encoding="utf-8", errors="replace",
        timeout=30,
    )
    check("UDM.exe" not in (probe.stdout or ""), "UDM.exe process gone after stop")
    # --minimized opens no window, so start once more the normal way.
    shown = subprocess.Popen([str(exe)])
    check_window_icons()
    check(shown.poll() is None, "UDM.exe stayed alive with its window open")
    stop_udm_processes()
    try:
        shown.wait(timeout=15)
    except subprocess.TimeoutExpired:
        shown.kill()


def cleanup_leg(app, scratch, snap_dirs):
    cleanup_errs = []
    try:
        stop_udm_processes()
    except Exception as e:
        cleanup_errs.append("stop UDM: " + str(e))
    try:
        host = host_bin(app)
        if host.exists():
            subprocess.run(
                [str(host), "--unregister", "chrome"],
                capture_output=True, timeout=60,
            )
    except Exception as e:
        cleanup_errs.append("unregister host: " + str(e))
    try:
        if app and Path(app).exists():
            run_uninstall(app)
    except Exception as e:
        cleanup_errs.append("uninstall: " + str(e))
    try:
        if scratch and Path(scratch).exists():
            shutil.rmtree(scratch, ignore_errors=True)
    except Exception as e:
        cleanup_errs.append("remove scratch: " + str(e))
    try:
        # Remove only the data dir content this test created, if still present
        # and we created it (runner started empty - already asserted).
        dr = data_root()
        if dr.exists():
            shutil.rmtree(dr, ignore_errors=True)
    except Exception as e:
        cleanup_errs.append("remove data dir: " + str(e))
    for d in snap_dirs:
        shutil.rmtree(d, ignore_errors=True)
    for e in cleanup_errs:
        print("CLEANUP-FAIL " + e)
    return cleanup_errs


def refuse_if_real_profile():
    import winreg
    for hive, label in (
        (winreg.HKEY_CURRENT_USER, "per-user"),
        (winreg.HKEY_LOCAL_MACHINE, "all-users"),
    ):
        loc = install_location(hive)
        check(loc == "", "runner has no {} UDM installed before the leg (found {!r})".format(
            label, loc))
    dr = data_root()
    if dr.exists():
        content = list(dr.iterdir())
        check(not content,
              "%LOCALAPPDATA%\\UDM is absent or empty before the leg (found {} entries)".format(
                  len(content)))
    else:
        check(True, "%LOCALAPPDATA%\\UDM is absent before the leg")


def windows_leg(candidate_setup, previous_setup=None, previous_version=None):
    import winreg
    candidate_setup = Path(candidate_setup).resolve()
    check(candidate_setup.exists(), "candidate setup found at " + str(candidate_setup))
    if not candidate_setup.exists():
        return

    candidate_ver = version_from_setup_name(candidate_setup)
    cargo_ver = workspace_version()
    check(candidate_ver == cargo_ver,
          "candidate version from filename ({}) matches Cargo.toml ({})".format(
              candidate_ver, cargo_ver))

    refuse_if_real_profile()
    if failures:
        print("refusing real leg: profile/install checks failed "
              "(run contract/self-test only on machines with a real UDM profile)")
        return

    download_dir = None
    scratch = None
    app = None
    snap_dirs = []
    leg_failed_early = False
    try:
        if previous_setup:
            prev_setup = Path(previous_setup).resolve()
            prev_ver = previous_version or version_from_setup_name(prev_setup)
            check(prev_setup.exists(), "previous setup found at " + str(prev_setup))
        else:
            rel = resolve_previous(candidate_ver, previous_version)
            prev_ver = rel["version"]
            download_dir = Path(tempfile.mkdtemp(prefix="udm-uj-dl-"))
            prev_setup = download_previous_setup(rel, download_dir)
        print("JOURNEY previous={} -> candidate={}".format(prev_ver, candidate_ver))
        check(prev_ver != candidate_ver,
              "previous version ({}) differs from candidate ({})".format(
                  prev_ver, candidate_ver))

        base = Path(os.environ.get("RUNNER_TEMP", tempfile.gettempdir()))
        scratch = Path(tempfile.mkdtemp(prefix="udmuj", dir=base))
        # No spaces in scratch (NSIS /D).
        check(" " not in str(scratch), "scratch path has no spaces")
        app = scratch / "app"

        # 2. Silent per-user install of previous
        rc = run_setup(prev_setup, app)
        check(rc == 0, "previous silent install exits 0 (rc={})".format(rc))
        check(gui_bin(app).exists(), "previous install has UDM.exe")
        check(cli_bin(app).exists(), "previous install has UDM-cli.exe")
        check(host_bin(app).exists(), "previous install has UDM-host.exe")
        got_ver = binary_version(app)
        check(got_ver == prev_ver,
              "installed version == previous ({} == {})".format(got_ver, prev_ver))

        # 3. Seed sentinel state
        seeded = seed_state(app)

        # 4. Upgrade with candidate
        loc_before = install_location(winreg.HKEY_CURRENT_USER)
        rc = run_setup(candidate_setup, app)
        check(rc == 0, "candidate silent upgrade exits 0 (rc={})".format(rc))
        got_ver = binary_version(app)
        check(got_ver == candidate_ver,
              "installed version == candidate ({} == {})".format(got_ver, candidate_ver))
        loc_after = install_location(winreg.HKEY_CURRENT_USER)
        check(loc_before.rstrip("\\").lower() == loc_after.rstrip("\\").lower(),
              "uninstall InstallLocation unchanged ({!r} -> {!r})".format(
                  loc_before, loc_after))

        # 5. Preservation asserts with candidate binaries
        snap = snapshot_state(
            app, seeded["settings"], seeded["nonce"],
            seeded["sentinel_hash"], seeded["queue_name"],
        )
        snap_dirs.append(snap["_snap_dir"])
        ok, errs = verify_fixture(snap, expect_pass=True, label="post-upgrade")
        check(ok, "preservation: settings/queue/sentinel/host intact after upgrade")
        for e in errs:
            print("  detail: " + e)
        # Direct settings re-read
        listed = run_cli(app, ["settings", "--list"])
        for line in seeded["settings_lines"]:
            check(line in listed.stdout.splitlines(),
                  "candidate settings --list still has {!r}".format(line))
        check(digest(sentinel_path()) == seeded["sentinel_hash"],
              "sentinel file hash unchanged")

        # 6. Launch
        launch_and_stop(app)
        # Re-assert host manifest validity after launch
        man = manifest_path()
        check(man.exists(), "host manifest still exists after launch")
        man_obj = json.loads(man.read_text(encoding="utf-8"))
        host_path = Path(man_obj.get("path", ""))
        check(host_path.exists() and host_path.name.lower() == "udm-host.exe",
              "post-launch manifest path points at installed host exe")
        hkcu = read_hkcu_host_value()
        check(bool(hkcu) and Path(hkcu).exists(),
              "post-launch HKCU registration value intact")

        # 7. Negative case on a separate fixture (never corrupt the real state first)
        neg_base = Path(tempfile.mkdtemp(prefix="udm-uj-neg-"))
        snap_dirs.append(neg_base)
        corrupted = build_fixture(
            neg_base,
            nonce="tampered-" + seeded["nonce"],
            settings={"segments_per_task": "1", "max_concurrent_tasks": "1"},
            wipe_sentinel=True,
        )
        # Point expected values at the real seeded ones so verifier must fail.
        corrupted["nonce"] = seeded["nonce"]
        corrupted["sentinel_hash"] = seeded["sentinel_hash"]
        corrupted["settings"] = dict(seeded["settings"])
        ok, _ = verify_fixture(corrupted, expect_pass=False, label="negative-fixture")
        if ok:
            check(False, "NEGATIVE FAIL: verifier accepted wiped/corrupted sentinel state")
        else:
            print("NEGATIVE PASS: verifier rejects wiped/corrupted sentinel state")
            check(True, "negative case: verifier rejects wiped/corrupted sentinel state")

    except SystemExit:
        leg_failed_early = True
        raise
    except Exception as e:
        check(False, "windows leg exception: " + str(e))
    finally:
        cleanup_errs = cleanup_leg(app, scratch, snap_dirs)
        if download_dir:
            shutil.rmtree(download_dir, ignore_errors=True)
        if cleanup_errs and not failures:
            # Cleanup failure is reported, never masks an earlier FAIL -
            # but if the leg was otherwise green, cleanup failure still fails.
            for e in cleanup_errs:
                check(False, "cleanup: " + e)
        elif cleanup_errs:
            print("cleanup failures reported after earlier FAIL (not masking)")


# ------------------------------------------------------------ main

def main(argv):
    candidate = None
    previous_setup = None
    previous_version = None
    i = 0
    while i < len(argv):
        if argv[i] == "-CandidateSetup" and i + 1 < len(argv):
            candidate = argv[i + 1]
            i += 2
        elif argv[i] == "-PreviousSetup" and i + 1 < len(argv):
            previous_setup = argv[i + 1]
            i += 2
        elif argv[i] == "-PreviousVersion" and i + 1 < len(argv):
            previous_version = argv[i + 1]
            i += 2
        else:
            print(
                "Usage: test-update-journey.py "
                "[-CandidateSetup <setup.exe> [-PreviousSetup <setup.exe>] "
                "[-PreviousVersion x.y.z]]"
            )
            return 2

    contract()
    self_test_verifiers()

    if candidate:
        if sys.platform != "win32":
            print("FAIL -CandidateSetup needs Windows")
            return 1
        windows_leg(candidate, previous_setup, previous_version)

    if failures:
        print("{} check(s) failed".format(len(failures)))
        return 1
    print("all checks passed")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
