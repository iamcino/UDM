import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import pair_chrome


class PairChrome(unittest.TestCase):
    def test_explicit_arguments_required(self):
        for missing in ("--data-dir", "--id", "--host"):
            options = {"--data-dir": str(Path.cwd()), "--id": "a" * 32, "--host": "missing"}
            del options[missing]
            result = subprocess.run(
                [sys.executable, pair_chrome.__file__, *[arg for item in options.items() for arg in item]],
                capture_output=True, text=True,
            )
            self.assertEqual(result.returncode, 2)
            self.assertIn("required: " + missing, result.stderr)

    def test_invalid_never_registers(self):
        with tempfile.TemporaryDirectory() as tmp, patch("subprocess.run") as run:
            root = Path(tmp) / "new"
            for bad in ("", "*", "a" * 31, "q" * 32, "A" * 32, "a" * 32+"\n"):
                with self.assertRaises(ValueError):
                    pair_chrome.register(Path("host"), root, bad)
            run.assert_not_called()
            self.assertFalse(root.exists())

    def test_registration_and_readback(self):
        with tempfile.TemporaryDirectory() as tmp, patch("subprocess.run") as run:
            root = Path(tmp).resolve()
            host = root / "UDM-host.exe"
            host.touch()
            ext = "a" * 32
            folder = root / "integration"
            folder.mkdir()
            callers = folder / "callers.json"
            callers.write_text(json.dumps({"schema_version": 2, "callers": ["chromium:"+ext]}))
            manifest = folder / "host-manifest-chromium.json"
            manifest.write_text(json.dumps({"path": str(host), "allowed_origins":
                                            ["chrome-extension://"+ext+"/"]}))
            for _ in range(2):
                pair_chrome.register(host, root, ext)
            args, kwargs = run.call_args
            self.assertEqual(args[0], [str(host), "--register", "chrome", ext])
            self.assertTrue(kwargs["check"])
            self.assertEqual(kwargs["env"]["UDM_DATA_DIR"], str(root))
            self.assertEqual(kwargs["env"]["UDM_PORTABLE"], "1")
            callers.write_text('{"callers":[]}')
            with self.assertRaises(RuntimeError):
                pair_chrome.register(host, root, ext)


if __name__ == "__main__":
    unittest.main()
