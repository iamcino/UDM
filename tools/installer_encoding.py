#!/usr/bin/env python3
# Guard the Vietnamese installer strings against a BOM-less installer.nsi:
# makensis reads a BOM-less script in the ANSI code page (cp1252), so the
# Vietnamese LangStrings become mojibake in the built installer (UDM 0.7.0
# installer test r2, 2026-12-16).
# SPDX-License-Identifier: PolyForm-Noncommercial-1.0.0
import hashlib
import lzma
import re
import struct
import sys
from pathlib import Path

BOM = b"\xef\xbb\xbf"
NSIS_SIGNATURE = b"\xef\xbe\xad\xdeNullsoftInst"


class InstallerFormatError(Exception):
    pass


def mojibake(s):
    out = []
    for byte in s.encode("utf-8"):
        try:
            out.append(bytes([byte]).decode("cp1252"))
        except UnicodeDecodeError:
            out.append(chr(byte))
    return "".join(out)


def visible_strings(nsi_text):
    strings = []
    seen = set()
    for line in nsi_text.splitlines():
        stripped = line.strip()
        if stripped.startswith(";") or stripped.startswith("#"):
            continue
        for value in re.findall(r'"([^"\r\n]*)"', line):
            if any(ord(ch) > 0x7F for ch in value) and value not in seen:
                seen.add(value)
                strings.append(value)
    return strings


def source_failures(nsi_bytes):
    failures = []
    if any(byte >= 0x80 for byte in nsi_bytes) and not nsi_bytes.startswith(BOM):
        failures.append("installer.nsi contains non-ASCII bytes but no UTF-8 BOM; makensis reads a BOM-less script in the ANSI code page (cp1252), so the Vietnamese strings become mojibake")
    try:
        text = nsi_bytes.decode("utf-8-sig")
    except UnicodeDecodeError as exc:
        failures.append(f"installer.nsi is not valid UTF-8: {exc}")
        return failures
    if not re.search(r"(?mi)^\s*Unicode\s+true\s*$", text):
        failures.append("installer.nsi does not declare Unicode true")
    for value in visible_strings(text):
        try:
            encoded = value.encode("cp1252")
        except UnicodeEncodeError:
            continue
        try:
            decoded = encoded.decode("utf-8")
        except UnicodeDecodeError:
            continue
        if decoded != value:
            failures.append(f"installer.nsi already holds mojibake {value!r} (looks like {decoded!r} read as cp1252)")
    return failures


def _lzma_stream_parts(exe_bytes):
    signature_at = exe_bytes.find(NSIS_SIGNATURE)
    if signature_at < 0:
        raise InstallerFormatError("no NSIS firstheader signature")
    try:
        length_of_header, length_of_all = struct.unpack_from("<ii", exe_bytes, signature_at + 16)
    except struct.error as exc:
        raise InstallerFormatError(f"truncated NSIS firstheader: {exc}") from exc
    del length_of_all
    if length_of_header <= 0:
        raise InstallerFormatError("not a solid-LZMA NSIS installer (header length mismatch)")
    data = exe_bytes[signature_at + 24:]
    if len(data) < 6:
        raise InstallerFormatError("truncated solid-LZMA stream prologue")
    props = data[0]
    dict_size = struct.unpack_from("<I", data, 1)[0]
    lc = props % 9
    lp = (props // 9) % 5
    pb = (props // 9) // 5
    if props >= 225 or lc + lp > 4 or pb > 4:
        raise InstallerFormatError("not a solid-LZMA NSIS installer (invalid LZMA properties)")
    try:
        decompressor = lzma.LZMADecompressor(
            format=lzma.FORMAT_RAW,
            filters=[{"id": lzma.FILTER_LZMA1, "dict_size": dict_size, "lc": lc, "lp": lp, "pb": pb}],
        )
    except lzma.LZMAError as exc:
        raise InstallerFormatError(f"not a solid-LZMA NSIS installer ({exc})") from exc
    return length_of_header, data[5:], decompressor


def _validated_header(stream, length_of_header):
    if len(stream) < 4:
        raise InstallerFormatError("not a solid-LZMA NSIS installer (header length mismatch)")
    stream_header_length = struct.unpack_from("<I", stream, 0)[0]
    if stream_header_length != length_of_header or len(stream) < 4 + length_of_header:
        raise InstallerFormatError("not a solid-LZMA NSIS installer (header length mismatch)")
    return stream[4:4 + length_of_header]


def installer_header(exe_bytes):
    length_of_header, compressed, decompressor = _lzma_stream_parts(exe_bytes)
    try:
        stream = decompressor.decompress(compressed, max_length=4 + length_of_header)
    except lzma.LZMAError as exc:
        raise InstallerFormatError(f"not a solid-LZMA NSIS installer ({exc})") from exc
    return _validated_header(stream, length_of_header)


def _installer_headers(exe_bytes):
    length_of_header, compressed, decompressor = _lzma_stream_parts(exe_bytes)
    try:
        stream = decompressor.decompress(compressed, max_length=256 << 20)
    except lzma.LZMAError as exc:
        raise InstallerFormatError(f"not a solid-LZMA NSIS installer ({exc})") from exc
    if not decompressor.eof:
        raise InstallerFormatError("not a solid-LZMA NSIS installer (stream exceeds the 256 MiB guard cap)")
    outer = _validated_header(stream, length_of_header)
    headers = [outer]
    nested_at = stream.find(NSIS_SIGNATURE, 4 + length_of_header)
    if nested_at >= 0:
        try:
            headers.append(installer_header(stream[nested_at:]))
        except InstallerFormatError as exc:
            raise InstallerFormatError(f"embedded uninstaller header was not decoded: {exc}") from exc
    return headers


def installer_failures(exe_bytes, nsi_text):
    strings = visible_strings(nsi_text)
    if not strings:
        return ["installer.nsi has no non-ASCII visible strings; nothing to verify"]
    failures = []
    anchor = None
    for match in re.finditer(r'(?m)^\s*LangString\s+\S+\s+\$\{LANG_ENGLISH\}\s+"([^"\r\n]*)"', nsi_text):
        value = match.group(1)
        if value and all(ord(ch) < 0x80 for ch in value):
            anchor = value
            break
    if anchor is None:
        return ["installer.nsi has no ASCII English LangString anchor; the decompressed header cannot be verified"]
    headers = _installer_headers(exe_bytes)
    if anchor.encode("utf-16-le") not in headers[0]:
        return [f"anchor {anchor} not found in the decompressed header; the header was not decoded"]
    for value in strings:
        encoded = value.encode("utf-16-le")
        if not any(encoded in header for header in headers):
            failures.append(f"built installer is missing {value!r}")
        mangled = mojibake(value)
        mangled_encoded = mangled.encode("utf-16-le")
        if any(mangled_encoded in header for header in headers):
            failures.append(f"built installer carries mojibake {mangled!r} for {value!r}")
    return failures


def default_nsi():
    return Path(__file__).resolve().parents[1] / "packaging" / "windows" / "installer.nsi"


def usage():
    print("Usage: installer_encoding.py source [NSI]\n       installer_encoding.py installer EXE [NSI]")
    return 2


def main(argv=None):
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    argv = sys.argv[1:] if argv is None else argv
    if not argv:
        return usage()
    mode = argv[0]
    try:
        if mode == "source" and len(argv) in (1, 2):
            nsi = Path(argv[1]) if len(argv) == 2 else default_nsi()
            nsi_bytes = nsi.read_bytes()
            failures = source_failures(nsi_bytes)
            for failure in failures:
                print("FAIL " + failure)
            if failures:
                return 1
            count = len(visible_strings(nsi_bytes.decode("utf-8-sig")))
            print(f"OK source: {count} visible non-ASCII strings, UTF-8 BOM present")
            return 0
        if mode == "installer" and len(argv) in (2, 3):
            exe = Path(argv[1])
            nsi = Path(argv[2]) if len(argv) == 3 else default_nsi()
            exe_bytes = exe.read_bytes()
            digest = hashlib.sha256(exe_bytes).hexdigest()
            print(f"sha256={digest} {exe}")
            nsi_text = nsi.read_bytes().decode("utf-8-sig")
            failures = installer_failures(exe_bytes, nsi_text)
            count = len(visible_strings(nsi_text))
            for failure in failures:
                print("FAIL " + failure)
            if failures:
                return 1
            print(f"OK installer {exe} sha256={digest}: {count} visible strings present in UTF-16LE, no mojibake")
            return 0
        return usage()
    except (OSError, UnicodeError, InstallerFormatError) as exc:
        print("ERROR " + str(exc))
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
