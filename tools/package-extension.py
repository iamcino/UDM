#!/usr/bin/env python3
"""Deterministic, dependency-free store archives from extension/ (Python 3.11+)."""
import argparse
import hashlib
import json
import re
import sys
import zipfile
from html.parser import HTMLParser
from pathlib import Path, PurePosixPath

STAMP = (1980, 1, 1, 0, 0, 0)
RUNTIME = {'.js', '.css', '.html'}
EXCLUDED = {'tests', 'test', 'node_modules', '.git', '__pycache__'}
VERSION_RE = r'(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:\.(0|[1-9]\d*))?'
MANIFESTS = ('manifest.json', 'manifest.firefox.json')


class PackagingError(ValueError):
    """Named fail-closed packaging error: str() is '<CODE>: <detail>'."""

    def __init__(self, code, detail):
        super().__init__(f'{code}: {detail}')
        self.code = code


def read_manifest(extension, name):
    path = extension / name
    if not path.is_file():
        raise PackagingError('EXT_MANIFEST_MISSING', f'extension/{name} not found')
    try:
        data = json.loads(path.read_bytes().decode('utf-8-sig'))
    except (OSError, UnicodeDecodeError, ValueError) as error:
        raise PackagingError('EXT_MANIFEST_UNPARSEABLE', f'extension/{name}: {error}') from None
    if not isinstance(data, dict):
        raise PackagingError('EXT_MANIFEST_UNPARSEABLE', f'extension/{name}: top level is not an object')
    return data


def extension_version(root):
    """The extension version: extension/manifest.json is the single source of truth.

    Never read from Cargo.toml (the app version is independent). manifest.firefox.json
    must carry the identical version or packaging refuses.
    """
    extension = root / 'extension'
    chromium = read_manifest(extension, MANIFESTS[0])
    firefox = read_manifest(extension, MANIFESTS[1])
    version = chromium.get('version')
    if version is None or version == '':
        raise PackagingError('EXT_VERSION_MISSING', 'extension/manifest.json has no "version"')
    if not isinstance(version, str) or not re.fullmatch(VERSION_RE, version):
        raise PackagingError('EXT_VERSION_INVALID',
                             f'extension version is not store-compatible numeric version: {version!r}')
    parts = [int(part) for part in version.split('.')]
    if any(part > 65535 for part in parts) or not any(parts):
        raise PackagingError('EXT_VERSION_INVALID', f'extension version outside store bounds: {version}')
    if firefox.get('version') != version:
        raise PackagingError('EXT_VERSION_MISMATCH',
                             f'manifest.json {version!r} != manifest.firefox.json {firefox.get("version")!r}')
    return version


def canonical_json(value):
    return (json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(',', ':')) + '\n').encode('utf-8')


def write_zip(path, files):
    # STORED avoids zlib-version differences; fixed timestamps/attributes/order.
    with zipfile.ZipFile(path, 'w', compression=zipfile.ZIP_STORED) as archive:
        for name, data in sorted(files.items()):
            info = zipfile.ZipInfo(name, STAMP)
            info.create_system = 3
            info.external_attr = 0o100644 << 16
            info.compress_type = zipfile.ZIP_STORED
            archive.writestr(info, data)
    with zipfile.ZipFile(path) as archive:
        if archive.testzip() is not None or archive.namelist() != sorted(files):
            raise ValueError('archive verification failed: ' + str(path))
        for name, data in files.items():
            if archive.read(name) != data:
                raise ValueError('archive content mismatch: ' + name)


class References(HTMLParser):
    def __init__(self):
        super().__init__()
        self.refs = set()

    def handle_starttag(self, tag, attrs):
        for key, value in attrs:
            if value and (key == 'src' or (tag == 'link' and key == 'href')):
                self.refs.add(value)


def validate_references(files, manifest):
    refs = set()
    def icons(value):
        if isinstance(value, str):
            refs.add(value)
        elif isinstance(value, dict):
            for child in value.values():
                icons(child)
    icons(manifest.get('icons', {}))
    action = manifest.get('action', {})
    icons(action.get('default_icon', {}))
    refs.update(filter(None, [action.get('default_popup'), manifest.get('options_page')]))
    if manifest.get('options_ui'):
        refs.add(manifest['options_ui']['page'])
    background = manifest.get('background', {})
    refs.update(background.get('scripts', []))
    if background.get('service_worker'):
        refs.add(background['service_worker'])
    for content in manifest.get('content_scripts', []):
        refs.update(content.get('js', []))
        refs.update(content.get('css', []))
    for name, data in files.items():
        parent = PurePosixPath(name).parent
        if name.endswith('.html'):
            parser = References()
            parser.feed(data.decode('utf-8'))
            refs.update(str(parent / ref) for ref in parser.refs)
        if name.endswith('.js'):
            source = data.decode('utf-8')
            # Current sources use literal importScripts; fail closed if the form changes.
            calls = list(re.finditer(r'\bimportScripts\s*\(([^)]*)\)', source))
            for call in calls:
                arguments = call.group(1)
                literals = re.findall(r'''["']([^"']+)["']''', arguments)
                remainder = re.sub(r'''["'][^"']+["']''', '', arguments)
                if not literals or remainder.strip(' ,\t\r\n'):
                    raise ValueError('nonliteral importScripts requires packaging audit: ' + name)
                refs.update(str(parent / ref) for ref in literals)
    for ref in refs:
        p = PurePosixPath(ref)
        if p.is_absolute() or '..' in p.parts or ':' in ref or '\\' in ref:
            raise ValueError('nonlocal/unsafe runtime reference: ' + ref)
        if ref not in files:
            raise ValueError('missing runtime reference: ' + ref)


def source_files(root):
    extension = root / 'extension'
    result = {}
    for path in sorted(extension.rglob('*')):
        relative = path.relative_to(extension)
        if any(part in EXCLUDED or part.startswith('.') for part in relative.parts):
            continue
        if path.is_symlink():
            raise ValueError('symlink not permitted: ' + str(relative))
        if not path.is_file():
            continue
        # Allow runtime assets; tests, docs, maps, archives, lockfiles/dev files excluded.
        include = (len(relative.parts) == 1 and path.suffix in RUNTIME)
        include |= relative.as_posix() in {'manifest.json', 'manifest.firefox.json'}
        include |= relative.parts[0] == 'icons' and path.suffix == '.png'
        include |= relative.parts[0] == '_locales' and path.name == 'messages.json'
        if include:
            if path.name.endswith(('.test.js', '.spec.js')):
                continue
            data = path.read_bytes()
            # Text normalization makes LF/CRLF checkout choices reproduce the same archives.
            if path.suffix in RUNTIME | {'.json'}:
                data = data.decode('utf-8-sig').replace('\r\n', '\n').encode('utf-8')
            result[relative.as_posix()] = data
    return result


def build(root, out):
    root = root.resolve()
    out = out.resolve()
    if out == root or (root / 'extension') == out or (root / 'extension') in out.parents:
        raise ValueError('output must be outside extension sources and not the repository root')
    version = extension_version(root)
    sources = source_files(root)
    packages = {}
    for target, manifest_name in [('chromium', MANIFESTS[0]), ('firefox', MANIFESTS[1])]:
        manifest = json.loads(sources[manifest_name])
        if manifest.get('version') != version:
            raise PackagingError('EXT_VERSION_MISMATCH', f'{manifest_name} changed during packaging')
        manifest['version'] = version
        if manifest.get('manifest_version') != 3:
            raise ValueError('expected Manifest V3: ' + manifest_name)
        files = {name: data for name, data in sources.items()
                 if name not in MANIFESTS}
        files['manifest.json'] = canonical_json(manifest)
        validate_references(files, manifest)
        suffix = '.xpi' if target == 'firefox' else '.zip'
        packages[f'udm-extension-{target}-{version}{suffix}'] = files
    source_bundle = {'extension/' + name: data for name, data in sources.items()}
    script = Path(__file__).read_bytes().decode('utf-8-sig').replace('\r\n', '\n').encode('utf-8')
    source_bundle['tools/package-extension.py'] = script
    source_bundle['BUILD.md'] = (
        '# UDM AMO source reproduction\n\n'
        f'Version: {version}. Python 3.11+ standard library only; no network, npm, compiler or external dependencies.\n\n'
        'Extract this source ZIP into an empty directory and run from that directory:\n\n'
        '    python tools/package-extension.py --root . --out rebuilt\n\n'
        'Compare rebuilt/SHA256SUMS with the submitted SHA256SUMS. All three archive hashes must match.\n'
        'Upload udm-extension-firefox-*.xpi as the installable package; this source ZIP is the separate reviewer source upload.\n'
        'The XPI is unsigned; AMO supplies signing. No signing secrets or native app binaries are included.\n'
        'Build selects runtime JS/CSS/HTML, PNG icons and locale messages; excludes tests, docs and development files.\n'
        'The target manifest is renamed manifest.json. The extension version is read from extension/manifest.json\n'
        '(the single source of truth; manifest.firefox.json must match) and is independent of the app version.\n'
        'UTF-8 text is normalized to LF. ZIP entries are sorted, STORED, timestamp 1980-01-01, Unix mode 0644.\n'
        'No minification/transpilation occurs; source code in the XPI is human readable.\n'
        'No Cargo.toml is read; the Rust desktop app is not built for the extension package.\n'
    ).encode('utf-8')
    packages[f'udm-extension-firefox-source-{version}.zip'] = source_bundle
    out.mkdir(parents=True, exist_ok=True)
    hashes = {}
    for name, files in packages.items():
        write_zip(out / name, files)
        hashes[name] = hashlib.sha256((out / name).read_bytes()).hexdigest()
    manifest_text = ''.join(f'{digest}  {name}\n' for name, digest in sorted(hashes.items()))
    (out / 'SHA256SUMS').write_text(manifest_text, encoding='utf-8', newline='\n')
    print(manifest_text, end='')
    return hashes


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--root', type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()
    try:
        build(args.root, args.out)
    except (OSError, ValueError, KeyError, TypeError, zipfile.BadZipFile) as error:
        print('packaging failed: ' + str(error), file=sys.stderr)
        return 1
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
