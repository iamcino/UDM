#!/usr/bin/env python3
"""Exercise real packaging CLI, source rebuild and failure cases (no browser mocks)."""
import hashlib
import json
import shutil
import subprocess
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / 'tools' / 'package-extension.py'


class PackageJourney(unittest.TestCase):
    def test_real_archives_rebuild_from_submitted_source(self):
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory)
            first, second = base / 'first', base / 'second'
            for out in (first, second):
                subprocess.run([sys.executable, str(SCRIPT), '--root', str(ROOT), '--out', str(out)], check=True)
            self.assertEqual((first / 'SHA256SUMS').read_bytes(), (second / 'SHA256SUMS').read_bytes())
            source = next(first.glob('*-source-*.zip'))
            extracted = base / 'source'
            with zipfile.ZipFile(source) as archive:
                archive.extractall(extracted)
                self.assertIn('BUILD.md', archive.namelist())
            rebuilt = base / 'rebuilt'
            subprocess.run([sys.executable, str(extracted / 'tools' / SCRIPT.name),
                            '--root', str(extracted), '--out', str(rebuilt)], check=True)
            self.assertEqual((first / 'SHA256SUMS').read_bytes(), (rebuilt / 'SHA256SUMS').read_bytes())
            for line in (first / 'SHA256SUMS').read_text().splitlines():
                digest, name = line.split('  ')
                self.assertEqual(hashlib.sha256((rebuilt / name).read_bytes()).hexdigest(), digest)
            for archive_path in list(first.glob('*.xpi')) + list(first.glob('*-chromium-*.zip')):
                with zipfile.ZipFile(archive_path) as archive:
                    names = archive.namelist()
                    manifest = json.loads(archive.read('manifest.json'))
                    self.assertEqual(manifest['manifest_version'], 3)
                    self.assertNotIn('manifest.firefox.json', names)
                    self.assertFalse(any('tests/' in name or name.endswith('.md') for name in names))
                    if archive_path.suffix == '.xpi':
                        self.assertEqual(manifest['browser_specific_settings']['gecko']['id'], 'udm-integration@cino.pw')
                        self.assertIn('scripts', manifest['background'])
                        self.assertNotIn('downloads.shelf', manifest['permissions'])
                    else:
                        self.assertIn('service_worker', manifest['background'])

    def test_missing_runtime_and_invalid_version_fail_closed(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / 'input'
            root.mkdir()
            shutil.copytree(ROOT / 'extension', root / 'extension')
            (root / 'Cargo.toml').write_text('[workspace.package]\nversion = "1.2.3"\n')
            (root / 'extension' / 'menus.js').unlink()
            result = subprocess.run([sys.executable, str(SCRIPT), '--root', str(root), '--out', str(root / 'out')], capture_output=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(b'missing runtime reference', result.stderr)
            self.assertFalse((root / 'out' / 'SHA256SUMS').exists())
            shutil.copyfile(ROOT / 'extension' / 'menus.js', root / 'extension' / 'menus.js')
            (root / 'Cargo.toml').write_text('[workspace.package]\nversion = "1.2.3-beta"\n')
            result = subprocess.run([sys.executable, str(SCRIPT), '--root', str(root), '--out', str(root / 'out')], capture_output=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(b'not store-compatible', result.stderr)

    def test_version_sync_crlf_and_dev_exclusion(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / 'input'
            root.mkdir()
            shutil.copytree(ROOT / 'extension', root / 'extension')
            (root / 'Cargo.toml').write_text('[workspace.package]\nversion = "9.8.7"\n')
            (root / 'extension' / 'do-not-ship.test.js').write_text('secret test sentinel')
            (root / 'extension' / 'debug.map').write_text('dev sentinel')
            for path in (root / 'extension').glob('*.js'):
                path.write_bytes(path.read_bytes().replace(b'\r\n', b'\n').replace(b'\n', b'\r\n'))
            out = root / 'out'
            subprocess.run([sys.executable, str(SCRIPT), '--root', str(root), '--out', str(out)], check=True)
            with zipfile.ZipFile(out / 'udm-extension-chromium-9.8.7.zip') as archive:
                self.assertEqual(json.loads(archive.read('manifest.json'))['version'], '9.8.7')
                self.assertNotIn('do-not-ship.test.js', archive.namelist())
                self.assertNotIn('debug.map', archive.namelist())
                self.assertNotIn(b'\r\n', archive.read('background.js'))


if __name__ == '__main__':
    unittest.main(verbosity=2)
