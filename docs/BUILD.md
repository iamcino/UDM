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
python .\packaging\windows\build.py -NoSlintCompile
```

Omit `-NoSlintCompile` for a normal source-compiled UI build. Use
`-SkipInstaller` if NSIS is unavailable, or `-Profile debug` for a debug
package. The script reads the version from the workspace manifest and
stages these outputs under `dist\`:

- `UDM.exe`, `UDM-cli.exe` and `UDM-host.exe` (signed with `-Sign`);
- `UDM-0.12.0-setup.exe` unless the installer is skipped;
- `UDM-0.12.0-portable.zip`, containing the executables, the `extension`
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

`build.py` and `installer.nsi` include `UDM-host.exe` beside the app,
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

## Slint UI generation

`udm-gui` pins `slint` and `slint-build` to **1.19.1**. `crates/gui/build.rs`
always compiles `crates/gui/ui/app.slint` with the Fluent style, embedded
resources and the cino-ui import mapping (`cino_ui::library_paths()` from
the pinned crates.io package, =0.4.7), and writes the generated
Rust into the build's `OUT_DIR`; `slint::include_modules!` reads it from
there. There is no checked-in generated file and no regeneration step:
editing any .slint source is enough, the next build derives fresh output
from the sources. (A checked-in `slint_generated.rs` used to redden
pipelines whenever a .slint edit landed without a manual regen - defect
class C4 in the house build_reliability ledger; the class is closed by
construction.) The build needs a couple of GB of RAM for i-slint-compiler.

## Cross-build for Windows

On a Debian/Ubuntu build machine, provision MinGW-w64 and `zip`, then run:

```sh
rustup target add x86_64-pc-windows-gnu
./packaging/cross/build-windows.sh
```

The script builds the GUI, CLI and host, and
creates the portable ZIP in `dist/` (it now contains `udm-host.exe`);
unlike the Windows `build.py` package, the cross-build keeps lowercase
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
  primary release path: triggered only by pushing a `vX.Y.Z` tag through
  `tools/release-dispatch.py` (branch refs such as `main` are refused by name
  before any run exists; there is no `workflow_dispatch` trigger), it builds,
  signs (pinned certificate `docs/signing/UDM-codesign.cer`, key held in the
  GitHub `release` Environment, which needs the owner's approval) and packages
  on a GitHub-hosted runner through `tools/release-github-build.py` (core
  shared in `tools/release-core.py`), signs `SHA256SUMS.txt` with Sigstore
  keyless signing under the workflow identity, and publishes the GitHub
  release. `UDM-<version>-portable.zip.sha256` is hashed from the final zip.
- [`.gitlab-ci.yml`](../.gitlab-ci.yml) runs the tests and a packaged build on
  every push. Its manual `release` job on the `v*` tag pipeline is the mirror
  leg: `tools/release-gitlab-mirror.py` downloads the published GitHub
  release, checks the hashes, the Sigstore bundle, the sidecar and the
  signatures, adds the lowercase `udm-<version>-portable.zip` twin (GitHub
  asset names are case-insensitive), signs the GitLab listing under the GitLab
  job identity and publishes the same binaries on GitLab with the
  `UDM-setup.exe` permalink. Nothing is built or signed twice.
- [`.github/workflows/ci.yml`](../.github/workflows/ci.yml) runs the reduced
  per-push set: Linux tests, a path-filtered Slint source check, a Windows MSVC
  compile check, and on main pushes the author guard
  (`tools/assert_main_authors.py` over the pushed range). On version-bump,
  packaging, updater, or journey-tooling diffs it also runs the automated
  update journey (`update-journey`: previous published release -> candidate).
  Windows packaging and the full measurement battery live in
  `.github/workflows/battery-nightly.yml` for nightly and manual land-gate
  runs (the nightly packaging leg also runs the same update journey).

Upgrade evidence for an ordinary release is the automated update journey
(previous published release -> candidate setup): settings and queue/task
sentinel preservation, native host manifest validity, a bounded launch, and
a negative verifier case (`tools/test-update-journey.py`, CI job
`Automated update journey (previous release -> candidate)`). A manual
upgrade journey is required only when the diff touches the installer
(`packaging/windows/installer.nsi`, `packaging/windows/build.py`) or the
updater module (`crates/core/src/updater.rs`).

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

## Pre-push automation

To catch CI failures before pushing while keeping local checks under 5 minutes,
install the diff-mapped Git `pre-push` hook (safe to re-run, worktree-aware):

```sh
sh tools/install-pre-push-hook.sh
```

`tools/pre-push.sh` invokes `tools/pre-push.py`, which maps the pushed diff to
the reduced verification legs:

- **Every diff** first runs the cheap guards: junk, leak, workflow shape
  (`tools/workflow-guard.py`: concurrency, job timeouts, cargo job cap) and
  the current-version changelog section parse, so a bad heading or workflow
  dies locally in seconds, never inside a release build.
- **Docs-only diffs** (`docs/**`, `*.md`, root `README*`): those cheap guards
  only; Cargo/Rust legs are skipped.
- **Tool/extension diffs**: the changed tool's own test, and Node extension
  tests for `extension/**` - CI is never their first runner.
- **Crate diffs** (`crates/core`, `crates/cli`, `crates/host`, `crates/gui`):
  runs `rustfmt --check` on changed `.rs` files, `cargo clippy` and `cargo test -p <crate>`
  with explicit `-j <N>` (`--locked --no-default-features`), downstream workspace
  `cargo check` when library crates (`usagi`, `udm-host`) change, and `cargo check -p udm-gui`
  when GUI/Slint/manifest files change. For usagi, the hook runs the lib unit tests and
  compiles all test targets; usagi integration tests run in CI "Tests (Linux)" on every
  push, because their sequential time-bound runtime (~165 s warm) exceeds the 120 s
  per-leg budget.
- **Changelog/version diffs**: runs `tools/check-update-pin.py` and `tools/test-changelog-tool.py`.
- **Timeouts and blocking**: enforces per-leg (120s) and total (<300s) timeouts,
  kills hanging process trees, blocks the push on failure with a reproduction command,
  and classifies failures (`compile`, `test`, `fmt-clippy`, `changelog-version`,
  `flake-load`, `env`). All legs run even after a failure (collect-all, with a
  failure signature per leg) so one fix-push cycle cannot reveal the next red.
- **Exact-tree receipt**: a dirty tree is refused; a passing run writes
  `.git/udm-preflight-receipt.json` bound to the exact SHA, and
  `tools/push-both.py` refuses a main push whose tip has no matching receipt.
  One command on a clean tree: `python tools/pre-push.py`.

Each run records `sha`, `legs`, `duration_s`, `result`, and failure `class` to
the local metrics log and `orch ledger` (when available). View aggregated
metrics with:

```sh
python tools/pre-push.py --summary
```

Continue with [Architecture](ARCHITECTURE.md) for component boundaries or
[Operations](OPERATIONS.md) for deployment, logs and recovery.
