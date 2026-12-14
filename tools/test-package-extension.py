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


def set_extension_version(root, chromium, firefox=...):
    """Rewrite the fixture manifests' version (firefox defaults to chromium; None drops the key)."""
    firefox = chromium if firefox is ... else firefox
    for name, version in (('manifest.json', chromium), ('manifest.firefox.json', firefox)):
        path = root / 'extension' / name
        manifest = json.loads(path.read_bytes().decode('utf-8-sig'))
        if version is None:
            manifest.pop('version', None)
        else:
            manifest['version'] = version
        path.write_text(json.dumps(manifest), encoding='utf-8')


def package(root, out):
    return subprocess.run([sys.executable, str(SCRIPT), '--root', str(root), '--out', str(out)],
                          capture_output=True)


def fixture(directory):
    root = Path(directory) / 'input'
    root.mkdir()
    shutil.copytree(ROOT / 'extension', root / 'extension')
    return root


def archive_versions(out):
    """Map archive name -> version stamped in its manifest.json (installable archives only)."""
    versions = {}
    for path in sorted(out.iterdir()):
        if path.suffix in ('.zip', '.xpi') and '-source-' not in path.name:
            with zipfile.ZipFile(path) as archive:
                versions[path.name] = json.loads(archive.read('manifest.json'))['version']
    return versions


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
            set_extension_version(root, '1.2.3-beta')
            result = subprocess.run([sys.executable, str(SCRIPT), '--root', str(root), '--out', str(root / 'out')], capture_output=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(b'EXT_VERSION_INVALID', result.stderr)
            self.assertIn(b'not store-compatible', result.stderr)

    def test_version_sync_crlf_and_dev_exclusion(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / 'input'
            root.mkdir()
            shutil.copytree(ROOT / 'extension', root / 'extension')
            set_extension_version(root, '9.8.7')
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


    def test_repo_archives_carry_manifest_extension_version(self):
        # extension/manifest.json is the single source of truth; nothing else is hardcoded.
        version = json.loads((ROOT / 'extension' / 'manifest.json').read_bytes().decode('utf-8-sig'))['version']
        firefox = json.loads((ROOT / 'extension' / 'manifest.firefox.json').read_bytes().decode('utf-8-sig'))['version']
        self.assertEqual(version, firefox)
        with tempfile.TemporaryDirectory() as directory:
            out = Path(directory) / 'out'
            result = package(ROOT, out)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(archive_versions(out), {
                f'udm-extension-chromium-{version}.zip': version,
                f'udm-extension-firefox-{version}.xpi': version,
            })
            self.assertTrue((out / f'udm-extension-firefox-source-{version}.zip').is_file())

    def test_app_version_bump_does_not_change_extension_version(self):
        # Fixture app (Cargo.toml) version differs from the manifest version: archives
        # and inner manifests carry the extension version, never the app version.
        with tempfile.TemporaryDirectory() as directory:
            root = fixture(directory)
            set_extension_version(root, '3.4.5')
            (root / 'Cargo.toml').write_text('[workspace.package]\nversion = "8.0.0"\n')
            out = root / 'out'
            result = package(root, out)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(archive_versions(out), {
                'udm-extension-chromium-3.4.5.zip': '3.4.5',
                'udm-extension-firefox-3.4.5.xpi': '3.4.5',
            })
            names = sorted(path.name for path in out.iterdir())
            self.assertFalse(any('8.0.0' in name for name in names), names)
            with zipfile.ZipFile(out / 'udm-extension-firefox-source-3.4.5.zip') as archive:
                self.assertNotIn('Cargo.toml', archive.namelist())
                for name in archive.namelist():
                    if name.endswith(('.json', '.md')):
                        self.assertNotIn(b'8.0.0', archive.read(name), name)
            # Bumping only the app version leaves every archive byte-identical.
            (root / 'Cargo.toml').write_text('[workspace.package]\nversion = "9.0.0"\n')
            again = root / 'again'
            self.assertEqual(package(root, again).returncode, 0)
            self.assertEqual((out / 'SHA256SUMS').read_bytes(), (again / 'SHA256SUMS').read_bytes())

    def test_extension_version_bump_does_not_touch_app_version(self):
        # Nothing reads or writes Cargo.toml: an unparseable one is ignored and stays
        # byte-identical, and packaging works with no Cargo.toml at all.
        with tempfile.TemporaryDirectory() as directory:
            root = fixture(directory)
            cargo = root / 'Cargo.toml'
            app = b'[workspace.package]\nversion = "1.0.0"\n<<not toml, must never be parsed>>\n'
            cargo.write_bytes(app)
            set_extension_version(root, '1.0.1')
            result = package(root, root / 'out')
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(cargo.read_bytes(), app)
            self.assertEqual(set(archive_versions(root / 'out').values()), {'1.0.1'})
            cargo.unlink()
            set_extension_version(root, '1.0.2')
            result = package(root, root / 'out2')
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertFalse(cargo.exists())
            self.assertEqual(set(archive_versions(root / 'out2').values()), {'1.0.2'})

    def test_manifest_version_errors_fail_closed(self):
        cases = [
            ('mismatch', lambda root: set_extension_version(root, '1.2.3', '1.2.4'), b'EXT_VERSION_MISMATCH'),
            ('firefox missing version', lambda root: set_extension_version(root, '1.2.3', None), b'EXT_VERSION_MISMATCH'),
            ('missing version', lambda root: set_extension_version(root, None, '1.2.3'), b'EXT_VERSION_MISSING'),
            ('non-numeric', lambda root: set_extension_version(root, 'banana'), b'EXT_VERSION_INVALID'),
            ('non-string', lambda root: set_extension_version(root, 7), b'EXT_VERSION_INVALID'),
            ('out of bounds', lambda root: set_extension_version(root, '1.70000.0'), b'EXT_VERSION_INVALID'),
            ('all zero', lambda root: set_extension_version(root, '0.0.0'), b'EXT_VERSION_INVALID'),
            ('chromium missing', lambda root: (root / 'extension' / 'manifest.json').unlink(), b'EXT_MANIFEST_MISSING'),
            ('firefox missing', lambda root: (root / 'extension' / 'manifest.firefox.json').unlink(), b'EXT_MANIFEST_MISSING'),
            ('unparseable', lambda root: (root / 'extension' / 'manifest.json').write_text('{"version": "1.2.3",'),
             b'EXT_MANIFEST_UNPARSEABLE'),
            ('not an object', lambda root: (root / 'extension' / 'manifest.firefox.json').write_text('[]'),
             b'EXT_MANIFEST_UNPARSEABLE'),
        ]
        for label, mutate, code in cases:
            with self.subTest(label), tempfile.TemporaryDirectory() as directory:
                root = fixture(directory)
                (root / 'Cargo.toml').write_text('[workspace.package]\nversion = "1.2.3"\n')
                mutate(root)
                out = root / 'out'
                result = package(root, out)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn(code, result.stderr)
                self.assertFalse(out.exists() and any(out.iterdir()), 'no archive may be written')


if __name__ == '__main__':
    unittest.main(verbosity=2)
