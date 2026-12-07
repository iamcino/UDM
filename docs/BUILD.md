# Build UDM from source

Build the desktop app, CLI and browser host from the same checkout. This
guide matches the 0.5.0 packaging scripts. The scripts package the browser
host (`UDM-host.exe`) beside the app; only the extension itself is still
loaded manually (no store listing yet). For running the results, see
[Operations](OPERATIONS.md).

## What you need

| Build | Requirements |
|---|---|
| Windows 11 x64, native | Rust stable with the MSVC toolchain, MSVC C++ build tools and Windows SDK; PowerShell 5+ |
| Windows installer | The native build tools above, plus NSIS 3 (`makensis` on PATH) |
| Windows x64 from Linux | Rust with `x86_64-pc-windows-gnu`, MinGW-w64 GCC and resource compiler, Bash and `zip` |
| Engine/CLI development on Linux or macOS | Rust and the platform linker; GUI builds also need the platform's Slint/winit system dependencies |

The workspace uses Rust edition 2021. `rust-toolchain.toml` pins Rust
**1.99.1** (with rustfmt and clippy). `Cargo.toml` declares **1.92** as the
minimum `rust-version`. Use the checked-in `Cargo.lock` for reproducible
dependency selection. Product builds do not require nightly Rust.

Run the commands below from the repository root. Building and running UDM
does not require administrator rights; installing a compiler or SDK follows
your machine's own provisioning policy.

## Build on Windows

```powershell
cargo build --release --locked -p udm-gui -p udm-cli -p udm-host
```

The binaries are `target\release\UDM.exe`, `UDM-cli.exe` and `UDM-host.exe`.
To use the checked-in generated UI instead of compiling Slint sources:

```powershell
cargo build --release --locked --no-default-features -p udm-gui -p udm-cli -p udm-host
```

To build and package the desktop app, CLI and browser host:

```powershell
.\packaging\windows\build.ps1 -NoSlintCompile
```

Omit `-NoSlintCompile` for a normal source-compiled UI build. Use
`-SkipInstaller` if NSIS is unavailable, or `-Profile debug` for a debug
package. The script reads the version from the workspace manifest and
stages these outputs under `dist\`:

- `UDM.exe`, `UDM-cli.exe` and `UDM-host.exe` (signed with `-Sign`);
- `UDM-0.5.3-setup.exe` unless the installer is skipped;
- `UDM-0.5.3-portable.zip`, containing the executables, the `extension`
  folder, `udm.portable`, privacy documentation and bundled licence notices.

Dist outputs, installer and release asset names are caps, but the portable
zip's **entry names stay lowercase this release**: `udm.exe`, `udm-cli.exe`,
`udm-host.exe`, `udm.portable` and
`extension/udm-extension-firefox-<version>.zip`. The shipped 0.4.0 updater
pins those exact, case-sensitive member names, so the 0.5.0 zip keeps them;
the 0.5.0 app renames the executables to caps on first start and accepts
both `udm.portable` and `UDM.portable`. The standalone extension zips keep
their lowercase names (`udm-extension-chrome-<version>.zip`,
`udm-extension-firefox-<version>.zip`).

`build.ps1` and `installer.nsi` include `UDM-host.exe` beside the app,
signed with the same certificate when `-Sign` is used; the cross-build
script keeps the lowercase `udm-host.exe` name. The extension itself is
not packaged: load it manually and follow
[extension setup](../extension/README.md). For browser testing
with a separately built host, keep it beside the app (or in a stable
user-writable directory) so the app and host resolve the same data
directory.

The installer is per-user, under `%LOCALAPPDATA%\Programs\UDM`. It creates
shortcuts and an HKCU uninstall entry. It does not register the browser
host or enable startup. Its uninstaller removes the host registration for
both browsers (host keys, caller-list entries and the sidecar) but keeps
application data and downloads; undo optional startup first, as explained
in [Operations](OPERATIONS.md#removing-udm).

## Keep both UI build modes in step

`udm-gui` pins `slint` and `slint-build` to **1.18.1**. Its default
`slint-compile` feature compiles `crates/gui/ui/app.slint` with the Fluent
style, embedded resources and the vendored cino-ui import mapping.

With `--no-default-features`, the build uses
`crates/gui/src/slint_generated.rs`. This reduces compiler memory use, but
it makes regeneration part of every Slint source or embedded UI asset change.
Commit the generated file alongside the source change.

On Windows:

```powershell
.\packaging\regenerate-slint.ps1
```

The PowerShell script runs Cargo with `--locked --offline`, so dependencies
must already be cached. It rewrites embedded asset includes to be relative
to `CARGO_MANIFEST_DIR`, then writes strict UTF-8 output. An ordinary
feature-enabled build alone does not refresh the checked-in file.

On a Unix development machine:

```sh
./packaging/regenerate-slint.sh
```

Review the generated includes for relocatability before moving the checkout
or cross-building. The shell script still prints a legacy `1.6.0` header;
the actual compiler comes from the crate's 1.18.1 pin. Unlike the PowerShell
script, it copies output without rewriting asset includes. Check its chosen
`out/app.rs` and resulting diff carefully. Keep compiler and runtime pins identical.

## Cross-build for Windows

On a Debian/Ubuntu build machine, provision MinGW-w64 and `zip`, then run:

```sh
rustup target add x86_64-pc-windows-gnu
./packaging/cross/build-windows.sh
```

The script uses `--no-default-features`, builds the GUI, CLI and host, and
creates the portable ZIP in `dist/` (it now contains `udm-host.exe`);
unlike the Windows `build.ps1` package, the cross-build keeps lowercase
file and zip names. It does not create an NSIS installer. It uses
`set -euo pipefail`: a failed Cargo build stops the script before copying
new binaries. Existing files in `dist/` can still be stale,
so inspect exit status and output timestamps before distributing anything.

## Windows resources that must survive packaging

`crates/gui/build.rs` reads `CARGO_CFG_TARGET_OS`, so resource embedding
follows the target even when the build host is Linux. It embeds
`packaging/windows/udm.rc`, the rabbit icon and `app.manifest`.

| Resource or linker setting | Why it matters |
|---|---|
| `asInvoker` | Runs with the current user's rights without requesting elevation. |
| Common-Controls v6 dependency | Provides `TaskDialogIndirect` for native dialogs; omitting it can prevent the process from reaching `main`. |
| PerMonitorV2 and long-path declarations | Windows DPI and path behaviour. |
| 8 MiB main-thread stack | Accommodates initialization of the generated Slint window. |
| MSVC `/MANIFEST:NO` after successful embedding | Avoids a second default manifest; this flag is not sent to GNU ld. |

`UDM_EMBED_RC=0` skips resource embedding for diagnosis. Do not treat such a
build as a normal Windows deliverable. Check a candidate's PE architecture,
icon and embedded manifest, then launch it as an ordinary Windows user.
For a quick marker check on Unix:

```sh
file dist/udm.exe
strings dist/udm.exe | rg 'asInvoker|Microsoft.Windows.Common-Controls|6595b64144ccf1df'
```

Marker checks supplement a native launch; they do not prove that dialogs,
tray behaviour or startup registration work.

## Memory-constrained builds

Compiling the Slint compiler can require a few GiB of RAM. First use the
generated-code build and `CARGO_BUILD_JOBS=1`. The workspace already disables
development debug information and gives the GUI more codegen units.

The release profile uses optimization, thin LTO and one codegen unit. It can
still exceed a 1 GiB machine's memory even without Slint compilation. Prefer
a machine with enough RAM for release artifacts. Historical nightly
Cranelift/jemalloc regeneration recipes are environment workarounds, not
requirements or a portable replacement for the supported regeneration scripts.

## Verification

```powershell
cargo test -p usagi --locked
cargo test --workspace --locked --no-default-features
cargo check --workspace --all-targets --locked --no-default-features
cargo check -p udm-gui --locked --features slint-compile
node extension/tests/handoff.test.js
```

Add `--offline` only when dependencies are cached. Engine tests include local
HTTP/TLS fixtures, checksum and resume paths, durability, finalization,
generation fencing, representation checks, handoff and policy guards. Some
tests are platform-gated; a passing non-Windows run does not exercise Windows
named pipes or registry integration. Review GUI changes visually with seeded
tasks as well as compiling them.

`cargo deny check` is an additional dependency-policy check when cargo-deny
is installed. It is not invoked by the current CI workflow.

## CI and publication

UDM is published on GitLab ([cino-group/udm](https://gitlab.com/cino-group/udm))
and GitHub ([iamcino/udm](https://github.com/iamcino/udm)); both carry the same
commits and tags.

- [`.github/workflows/release.yml`](../.github/workflows/release.yml) is the
  primary release path: dispatched by hand from main for a `v*` tag, it builds,
  signs (pinned certificate `docs/signing/UDM-codesign.cer`, key held in the
  GitHub `release` Environment, which needs the owner's approval) and packages
  on a GitHub-hosted runner through `tools/release-github-build.ps1` (core
  shared in `tools/release-core.ps1`), signs `SHA256SUMS.txt` with Sigstore
  keyless signing under the workflow identity, and publishes the GitHub
  release. `UDM-<version>-portable.zip.sha256` is hashed from the final zip.
  `dry_run` builds and packages without publishing (an untagged main commit is
  also accepted) and keeps `dist/` as the run artifact.
- [`.gitlab-ci.yml`](../.gitlab-ci.yml) runs the tests and a packaged build on
  every push. Its manual `release` job on the `v*` tag pipeline is the mirror
  leg: `tools/release-gitlab-mirror.ps1` downloads the published GitHub
  release, checks the hashes, the Sigstore bundle, the sidecar and the
  signatures, adds the lowercase `udm-<version>-portable.zip` twin (GitHub
  asset names are case-insensitive), signs the GitLab listing under the GitLab
  job identity and publishes the same binaries on GitLab with the
  `UDM-setup.exe` permalink. Nothing is built or signed twice.
- [`.github/workflows/ci.yml`](../.github/workflows/ci.yml) runs Linux tests, a
  Slint source check, Windows MSVC packaging and a GNU cross-build, and on main
  pushes the author guard (`tools/assert_main_authors.py` over the pushed range).

A version bump updates these ten files together, and is a separate commit from
the release job: `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, `CHANGELOG.vi.md`,
`docs/BUILD.md`, `docs/OPERATIONS.md`, `extension/manifest.json`,
`extension/manifest.firefox.json`, `packaging/windows/installer.nsi`, and
`version.json` (`versionName` is the new version and `versionCode` increases
by 1).

A release is: the tag on main on both hosts, dispatch `release.yml` for it on
GitHub (approve the `release` Environment), then run the GitLab `release` job on
the tag pipeline to mirror it.

The workflows describe automation, not release approval. The release job
packages the browser host (`UDM-host.exe`) but not the extension itself.
The authenticated updater is part of the engine and the desktop app (and
of `UDM-cli update check` / `update apply`); these build commands compile
it with the rest of the workspace. They do not publish a release.

Continue with [Architecture](ARCHITECTURE.md) for component boundaries or
[Operations](OPERATIONS.md) for deployment, logs and recovery.
