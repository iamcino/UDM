#!/usr/bin/env python3
# Harness for finalize campaign actors. Explicit binary avoids picking a stale
# test executable from a wildcard.
import hashlib
import os
from pathlib import Path
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "tools"))
from pscli import parse_ps_args, exit_with_error

USAGE = "Usage: run-finalize-campaign.py -Action <setup|run|recover> -TrialRoot <dir> -TestExe <file> [-MiB <n>] [-Cut <cut>] [-Mode <exit|hold>]"


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    try:
        args = parse_ps_args(argv, {
            "Action": "", "TrialRoot": "", "TestExe": "", "MiB": 1,
            "Cut": "Prepared", "Mode": "exit",
        }, mandatory=("Action", "TrialRoot", "TestExe"), usage=USAGE)
        action = args["Action"]
        trial_root = args["TrialRoot"]
        mib = args["MiB"]
        cut = args["Cut"]
        mode = args["Mode"]
        if action not in ("setup", "run", "recover"):
            raise ValueError("Action must be one of: setup, run, recover")
        if not 1 <= mib <= 16384:
            raise ValueError("MiB must be in the range 1..16384")
        if cut not in ("Prepared", "Renamed", "MetadataSynced", "BeforeCompletion", "CompletionRecorded"):
            raise ValueError("Invalid Cut value")
        if mode not in ("exit", "hold"):
            raise ValueError("Mode must be exit or hold")
        actor = Path(args["TestExe"]).resolve(strict=True)
        if not Path(trial_root).is_absolute():
            raise RuntimeError("Use an absolute trial root.")
        trial = Path(trial_root)
        if action == "setup" and trial.exists():
            raise RuntimeError("Setup refuses an existing path. Choose a new isolated trial root.")
        if action != "setup" and not (trial / "manifest.json").exists():
            raise RuntimeError("Trial manifest missing. Do not run against daily-use UDM data.")
        actor_hash = hashlib.sha256(actor.read_bytes()).hexdigest().upper()
        print(f"actor_sha256={actor_hash}")
        print(f"action={action} trial={trial} cut={cut} mode={mode}")
        if action == "run" and mode == "hold":
            print("HOLD does not power off anything. Wait for a UDM_CAMPAIGN event with held=true.")
            print("Only the confirmed disposable VM may be powered off by its host operator.")
        env = os.environ.copy()
        env.update({
            "UDM_CAMPAIGN_ACTION": action,
            "UDM_CAMPAIGN_ROOT": str(trial),
            "UDM_CAMPAIGN_MIB": str(mib),
            "UDM_CAMPAIGN_CUT": cut,
            "UDM_CAMPAIGN_MODE": mode,
        })
        process = subprocess.Popen(
            [str(actor), "--exact", "finalize::campaign_tests::campaign_actor", "--ignored", "--nocapture"],
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env, text=False,
        )
        stdout, stderr = process.communicate()
        if stdout:
            print(stdout.decode("utf-8", errors="replace"), end="")
        if stderr:
            print(stderr.decode("utf-8", errors="replace"), end="")
        code = process.returncode
        if action == "run" and mode == "exit":
            if code != 86:
                raise RuntimeError(f"Expected abrupt-exit code 86; got {code}")
            print("PROCESS CUT ONLY: exit 86 observed; not a VM power-loss result.")
        elif code != 0:
            raise RuntimeError(f"Campaign actor failed: exit {code}")
        return 0
    except SystemExit:
        raise
    except Exception as exc:
        return exit_with_error(exc)


if __name__ == "__main__":
    raise SystemExit(main())
