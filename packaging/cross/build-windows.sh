#!/usr/bin/env bash
# Cross-build udm for Windows x64 from Linux/macOS (MinGW-w64).
#
# This produces real PE32+ executables that run on Windows 11 without
# elevation. The NSIS installer must still be built on Windows (or with the
# Linux build of makensis, which is also fine: `makensis installer.nsi`).
set -euo pipefail

cd "$(dirname "$0")/../.."

# Version comes from the workspace Cargo.toml ([workspace.package]) so a
# version bump touches exactly one place.
VERSION="$(grep -m1 '^version' Cargo.toml | sed -E 's/.*"([^"]+)".*/\1/')"

TARGET="${TARGET:-x86_64-pc-windows-gnu}"

command -v cargo >/dev/null || { echo "cargo not on PATH"; exit 1; }
if [[ "$TARGET" == *-windows-gnu ]]; then
    command -v x86_64-w64-mingw32-gcc >/dev/null || {
        echo "install mingw-w64 (apt: gcc-mingw-w64-x86-64) first"; exit 1; }
fi

echo "==> cargo build --release --locked --target $TARGET"
# --no-default-features: use the checked-in crates/gui/src/slint_generated.rs
# instead of compiling the .slint sources at build time. Compiling
# i-slint-compiler (via the default `slint-compile` feature) needs ~2 GB RAM;
# drop the flag on machines that have it. Regenerate the checked-in file with
# packaging/regenerate-slint.sh whenever ui/*.slint changes.
cargo build --release --locked --target "$TARGET" --no-default-features \
    -p udm-gui -p udm-cli -p udm-host

mkdir -p dist
cp "target/$TARGET/release/UDM.exe"      dist/
cp "target/$TARGET/release/UDM-cli.exe"  dist/
cp "target/$TARGET/release/UDM-host.exe" dist/
cp LICENSE dist/LICENSE.txt
cp docs/PRIVACY.md dist/
cp packaging/licenses/CINO-UI-LICENSE.txt dist/CINO-UI-LICENSE.txt
cp crates/gui/assets/glyphs/sources/LICENSE-Fluent.txt dist/FLUENT-ICONS-LICENSE.txt
cp crates/gui/assets/glyphs/sources/BROWSER-MARKS-NOTICE.txt dist/BROWSER-MARKS-NOTICE.txt
cp packaging/licenses/BE-VIETNAM-PRO-OFL.txt dist/BE-VIETNAM-PRO-OFL.txt

echo "==> portable zip"
# Zip members stay lowercase (udm.exe etc.): the shipped updater's
# require_payload pins those exact member names. Asset name is caps.
( cd dist && rm -rf portable && mkdir portable \
  && cp UDM.exe portable/udm.exe \
  && cp UDM-cli.exe portable/udm-cli.exe \
  && cp UDM-host.exe portable/udm-host.exe \
  && cp LICENSE.txt PRIVACY.md CINO-UI-LICENSE.txt FLUENT-ICONS-LICENSE.txt BROWSER-MARKS-NOTICE.txt BE-VIETNAM-PRO-OFL.txt portable/ \
  && : > portable/udm.portable \
  && zip -qr "UDM-$VERSION-portable.zip" portable )

echo "==> artifacts:"
ls -la dist
