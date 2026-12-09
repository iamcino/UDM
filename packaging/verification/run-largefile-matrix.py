#!/usr/bin/env python3
# Large-file finalize/recovery matrix harness.
import ctypes
from ctypes import wintypes
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import threading
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "tools"))
from pscli import parse_ps_args, exit_with_error

USAGE = "Usage: run-largefile-matrix.py -TestExe <file> -ArtifactRoot <dir> [-SizesMiB <n[,n...]>] [-Samples <n>] [-ReclaimPassedPayload]"


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def working_set_bytes(pid):
    if os.name != "nt":
        return 0
    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    psapi = ctypes.WinDLL("psapi", use_last_error=True)
    handle = kernel32.OpenProcess(0x0400 | 0x0010, False, pid)  # QUERY_INFORMATION | VM_READ
    if not handle:
        return 0
    try:
        counters = ctypes.create_string_buffer(80)
        if not psapi.GetProcessMemoryInfo(handle, counters, ctypes.sizeof(counters)):
            return 0
        # PROCESS_MEMORY_COUNTERS: PeakWorkingSetSize is the third SIZE_T-sized
        # field after cb and PageFaultCount on x64.
        return ctypes.c_size_t.from_buffer(counters, 16).value
    finally:
        kernel32.CloseHandle(handle)


def process_cpu_ms(pid):
    if os.name != "nt":
        return 0.0
    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    handle = kernel32.OpenProcess(0x0400, False, pid)  # PROCESS_QUERY_INFORMATION
    if not handle:
        return 0.0
    try:
        times = ctypes.create_string_buffer(32)
        if not kernel32.GetProcessTimes(handle, times, ctypes.byref(times, 8), ctypes.byref(times, 16), ctypes.byref(times, 24)):
            return 0.0
        _creation, _exit, kernel, user = struct.unpack_from("<4Q", times.raw, 0)
        return (kernel + user) / 10000.0
    finally:
        kernel32.CloseHandle(handle)


def invoke_campaign_actor(actor, action, trial, mib, log_stem):
    env = os.environ.copy()
    env.update({
        "UDM_CAMPAIGN_ACTION": action,
        "UDM_CAMPAIGN_ROOT": str(trial),
        "UDM_CAMPAIGN_MIB": str(mib),
        "UDM_CAMPAIGN_CUT": "Renamed",
        "UDM_CAMPAIGN_MODE": "exit",
    })
    process = subprocess.Popen([
        str(actor), "--exact", "finalize::campaign_tests::campaign_actor", "--ignored", "--nocapture",
    ], stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env)
    lines = []
    errors = []

    def read_stdout():
        for raw in iter(process.stdout.readline, b""):
            lines.append(raw.decode("utf-8", errors="replace").rstrip("\r\n"))

    def read_stderr():
        errors.append(process.stderr.read().decode("utf-8", errors="replace"))

    out_thread = threading.Thread(target=read_stdout, daemon=True)
    err_thread = threading.Thread(target=read_stderr, daemon=True)
    out_thread.start()
    err_thread.start()
    start = time.monotonic()
    peak = 0
    cpu_ms = 0.0
    metric_samples = 0
    try:
        while process.poll() is None:
            try:
                peak = max(peak, working_set_bytes(process.pid))
                cpu_ms = process_cpu_ms(process.pid)
                metric_samples += 1
            except Exception:
                pass
            if time.monotonic() - start > 20 * 60:
                raise RuntimeError("Actor timed out; preserve trial for diagnosis.")
            time.sleep(0.1)
        out_thread.join(timeout=5)
        err_thread.join(timeout=5)
        exit_code = process.returncode
    finally:
        if process.poll() is None:
            process.kill()
            process.wait()
        Path(str(log_stem) + ".stdout.log").write_text("\n".join(lines) + ("\n" if lines else ""), encoding="utf-8")
    Path(str(log_stem) + ".stderr.log").write_text(errors[0] if errors else "", encoding="utf-8")
    wall_ms = (time.monotonic() - start) * 1000
    expected = 86 if action == "run" else 0
    if exit_code != expected:
        raise RuntimeError(f"{action} exit {exit_code}, expected {expected}; see {log_stem}")
    events = []
    for line in lines:
        marker = line.find("UDM_CAMPAIGN ")
        if marker >= 0:
            events.append(json.loads(line[marker + 13:]))
    return {
        "exit_code": exit_code,
        "wall_ms": wall_ms,
        "cpu_ms": cpu_ms,
        "sampled_peak_working_set_bytes": peak,
        "metric_samples": metric_samples,
        "events": events,
    }


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        args = parse_ps_args(argv, {
            "TestExe": "", "ArtifactRoot": "", "SizesMiB": [], "Samples": 5, "ReclaimPassedPayload": False,
        }, mandatory=("TestExe", "ArtifactRoot"), usage=USAGE)
        actor = Path(args["TestExe"]).resolve(strict=True)
        artifact_root = Path(args["ArtifactRoot"])
        if not artifact_root.is_absolute():
            raise RuntimeError("ArtifactRoot must be absolute.")
        campaign_root = Path(str(artifact_root).rstrip("\\/"))
        if campaign_root.exists():
            raise RuntimeError("Choose a fresh artifact root; trials are never overwritten.")
        sizes = args["SizesMiB"] or [4096, 16384]
        sizes = [int(x) for raw in sizes for x in str(raw).split(",") if str(x).strip()]
        samples = int(args["Samples"])
        if any(x < 1 or x > 16384 for x in sizes):
            raise RuntimeError("SizesMiB entries must be in the range 1..16384")
        if samples < 1 or samples > 20:
            raise RuntimeError("Samples must be in the range 1..20")
        campaign_root.mkdir(parents=True)
        actor_hash = sha256(actor).upper()
        (campaign_root / "actor-sha256.txt").write_text(actor_hash, encoding="utf-8")
        environment = {
            "actor": str(actor), "sha256": actor_hash, "os": os.environ.get("OS", ""),
            "powershell": "python-converted", "utc_started": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
            "sizes_mib": sizes, "samples": samples, "reclaim_passed": bool(args["ReclaimPassedPayload"]),
            "note": "Cached synthetic finalize/recovery measurements; no VM power-off or disk-read counters.",
        }
        (campaign_root / "environment.json").write_text(json.dumps(environment, indent=2) + "\n", encoding="utf-8")
        results = []
        for mib in sizes:
            for sample in range(1, samples + 1):
                free = shutil.disk_usage(campaign_root.anchor).free
                if free < mib * 1024 * 1024 + 2 * 1024 ** 3:
                    raise RuntimeError("Insufficient free space; completed raw samples retained.")
                name = f"mib-{mib}-sample-{sample}"
                trial = campaign_root / name
                print(f"START {name}")
                setup = invoke_campaign_actor(actor, "setup", trial, mib, campaign_root / f"{name}-setup")
                run = invoke_campaign_actor(actor, "run", trial, mib, campaign_root / f"{name}-run")
                pending = invoke_campaign_actor(actor, "recover", trial, mib, campaign_root / f"{name}-pending")
                committed = invoke_campaign_actor(actor, "recover", trial, mib, campaign_root / f"{name}-committed")
                manifest = json.loads((trial / "manifest.json").read_text(encoding="utf-8"))
                payload = trial / "payload.bin"
                info = payload.stat()
                if info.st_size != manifest["bytes"]:
                    raise RuntimeError("Independent length oracle failed.")
                actual = sha256(payload)
                if actual != manifest["new_sha256"].lower():
                    raise RuntimeError("Independent SHA256 oracle failed; payload retained.")
                pending_event = [e for e in pending["events"] if e.get("event") == "RecoveryVerified"]
                committed_event = [e for e in committed["events"] if e.get("event") == "RecoveryVerified"]
                hash_event = [e for e in run["events"] if e.get("event") == "IntegrityVerified"]
                if len(pending_event) != 1 or len(committed_event) != 1 or len(hash_event) != 1:
                    raise RuntimeError("Missing or duplicate phase event; raw logs retained.")
                row = {
                    "size_mib": mib, "sample": sample, "sha256": actual, "bytes": info.st_size,
                    "pre_finalize_check_us": hash_event[0].get("elapsed_us"),
                    "pending_recovery_us": pending_event[0].get("recovery_us"),
                    "committed_recovery_us": committed_event[0].get("recovery_us"),
                    "setup": setup, "run": run, "pending": pending, "committed": committed,
                    "independent_sha256_pass": True, "payload_reclaimed": False,
                }
                results.append(row)
                (campaign_root / "samples.json").write_text(json.dumps(results, indent=2) + "\n", encoding="utf-8")
                if args["ReclaimPassedPayload"]:
                    resolved = payload.resolve()
                    payload_stat = os.stat(payload, follow_symlinks=False)
                    reparse = bool(getattr(payload_stat, "st_file_attributes", 0) & 0x400)
                    if not str(resolved).lower().startswith(str(campaign_root.resolve()).lower() + os.sep) or payload.name != "payload.bin" or reparse:
                        raise RuntimeError("Refuse cleanup outside campaign or through a reparse-point payload.")
                    resolved.unlink()
                    row["payload_reclaimed"] = True
                    (campaign_root / "samples.json").write_text(json.dumps(results, indent=2) + "\n", encoding="utf-8")
                print(f"PASS {name} pending_us={row['pending_recovery_us']} committed_us={row['committed_recovery_us']} payload_reclaimed={row['payload_reclaimed']}")
        print(f"COMPLETE samples={len(results)} artifact_root={campaign_root}")
        return 0
    except SystemExit:
        raise
    except Exception as exc:
        return exit_with_error(exc)


if __name__ == "__main__":
    raise SystemExit(main())
