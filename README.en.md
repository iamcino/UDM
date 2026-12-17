<div align="center">

<img src="crates/gui/assets/icon-256.png" width="96" alt="UDM">

# Universal Download Manager (UDM)

**A lightweight Windows 11 download manager that keeps you in control.**<br>
Splits files into concurrent transfers, saves durable progress on disk, with no account and no telemetry.

[Tiếng Việt](README.md) · **English**

[![GitHub release](https://img.shields.io/github/v/release/iamcino/udm?label=GitHub&logo=github&color=0a7aff)](https://github.com/iamcino/udm/releases)
[![GitLab release](https://img.shields.io/gitlab/v/release/cino-group/udm?label=GitLab&logo=gitlab&color=fc6d26)](https://gitlab.com/cino-group/udm/-/releases)
[![CI](https://github.com/iamcino/udm/actions/workflows/ci.yml/badge.svg)](https://github.com/iamcino/udm/actions/workflows/ci.yml)
![Platform](https://img.shields.io/badge/platform-Windows%2011%20x64-0a7aff)
[![License: PolyForm Noncommercial 1.0.0](https://img.shields.io/badge/license-PolyForm%20Noncommercial%201.0.0-green)](LICENSE)

[Download (GitHub)](https://github.com/iamcino/udm/releases/latest) · [Download (GitLab)](https://gitlab.com/cino-group/udm/-/releases/permalink/latest/downloads/UDM-setup.exe) · [Changelog](CHANGELOG.md) · [Docs Index](docs/README.md) · [Report a Bug](https://github.com/iamcino/udm/issues)

</div>

## What UDM is

Universal Download Manager (UDM) is an open-source download manager built with Rust and [Slint](https://slint.dev), targeting **Windows 11 x64**.

- **Concurrent transfers** over HTTP/1.1, HTTP/2, and HTTP/3 (QUIC).
- **Safe pause and resume**: saves partial data to `<filename>.udm.part` and reuses saved bytes only when strong server validators confirm the file is unchanged.
- **Integrity checks**: verifies SHA-256, SHA-512, SHA-1, MD5, or BLAKE3 checksums before marking a download complete.
- **Browser handoff**: connects Chromium and Gecko browsers to the local app through `UDM-host.exe`.
- **Private and local-only**: no account, no ads, and no telemetry or download history sent to the developer.

## Install

### 1. Desktop app (Windows 11 x64)

- **Installer (`UDM-<version>-setup.exe`)**: download from [GitHub Releases](https://github.com/iamcino/udm/releases/latest) or [GitLab Releases](https://gitlab.com/cino-group/udm/-/releases/permalink/latest/downloads/UDM-setup.exe). By default it installs for all users under `%PROGRAMFILES%\UDM` (requesting administrator approval once); run with `/PERUSER` to install for your account only under `%LOCALAPPDATA%\Programs\UDM` with no administrator rights.
- **Portable ZIP (`UDM-<version>-portable.zip`)**: extract into any writable folder and run `UDM.exe`. Application data stays in `data\` beside the executable.

> **SmartScreen note:** Releases are signed with the project's self-issued certificate, so Windows may show "Windows protected your PC" on first run. Click **More info > Run anyway** and verify the signature/SHA-256 under [Release verification](#updates-and-release-verification).

### 2. Browser extension

Install the extension from your browser’s official store. Loading it manually from the release assets is only for developers testing a local build.

- <img src="crates/gui/assets/links/chrome-web-store.svg" alt="Chrome Web Store" width="16" height="16"> [**Chrome Web Store**](https://chromewebstore.google.com/detail/alcngbbggbcbjkbhlmampinlcioihcmm) (Chromium - Chrome, Brave, Vivaldi, Opera): install directly from the Chrome Web Store, or extract `udm-extension-chrome-<version>.zip` (or use `extension\chrome`), open `chrome://extensions`, enable **Developer mode**, click **Load unpacked**, and select the folder.
- <img src="crates/gui/assets/links/edge-addons.svg" alt="Microsoft Edge Add-ons" width="16" height="16"> [**Microsoft Edge Add-ons**](https://microsoftedge.microsoft.com/addons/detail/icddgiofbkoggmmpbjobhhlgkklhdneh) (Microsoft Edge): install directly from Microsoft Edge Add-ons, or use the same **Load unpacked** flow on `edge://extensions`.
- <img src="crates/gui/assets/links/firefox-addons.svg" alt="Firefox Add-ons" width="16" height="16"> [**Firefox Add-ons**](https://addons.mozilla.org/en-US/firefox/addon/udm-integration/) (Firefox, Zen Browser, LibreWolf, Floorp, Waterfox): open this link in your Gecko browser and install directly from Firefox Add-ons. The store build is signed, installs permanently and updates itself; do not load the bundled unsigned zip by hand through `about:debugging`, as the browser reports it as unverified and a temporary add-on clears on browser restart; temporary loading is only for developers testing a local build. If you already installed from the file and the add-on shows as unverified, open `about:addons`, remove it (**Remove**), then reinstall from Firefox Add-ons at the link above.

## First download walkthrough

1. Open **UDM**, paste a direct HTTP or HTTPS link into the toolbar input, and press **Enter** (or click **Add**). For multiple links, destination selection, or a checksum, click **Add Download**.
2. Watch progress, speed, state, and protocol in the list. Click a row to see its details, or double-click a finished download to open the file. Use the row/toolbar buttons to pause, resume, cancel, or open the file/folder.
3. Closing the main window keeps UDM in the notification area when **Close window to the tray** is on (default):
   - **Left-click** the tray icon: restores and focuses the main window.
   - **Right-click** the tray icon: toggles the tray popover (a second right-click hides it). The popover provides row actions (**Resume**/**Retry**, **Pause**, **Cancel**, **Open File**, **Open Folder**, **Copy URL**, **Copy Destination**), **Open UDM**, **Hide**, **Update**, **Settings**, and **Quit**.

## Browser integration setup

1. Install the browser extension above.
2. In UDM, open **Settings > BROWSER INTEGRATION**:
   - **Chromium family** (Chrome, Edge, Vivaldi, Opera, Brave): open the extension's Options page, copy its Extension ID, paste it into the Chromium row, and flip the toggle.
   - **Gecko family** (Firefox, Zen Browser, LibreWolf, Floorp, Waterfox): uses the fixed ID `udm-integration@cino.pw`; flip the toggle directly (no ID input required).
3. Flipping the toggle registers `UDM-host.exe` immediately in both **per-user / portable** installs (HKCU) and **all-users** installs (requests UAC once to write HKLM). Moving a portable folder is repaired automatically on the next GUI start.

## Settings tour

Open **Settings** from the sidebar or the gear button in the tray popover:

- **Appearance**: **Dark** / Light mode, **Follow Windows**, accent colour, and language (English / Vietnamese). Applied immediately.
- **WINDOW**: **Close window to the tray**, **Minimize window to the tray**, **Start minimized in the tray**, **Start with Windows** (writes only one `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` entry), and **Open file when a download completes**.
- **QUEUE**: **Parallel tasks** and **Connections per task**.
- **DESTINATION** & **CATEGORIES**: default download folder, **Sort downloads into category subfolders**, and extension routing rules.
- **TRANSPORT**: **Auto - use Alt-Svc advertisements**, **Prefer HTTP/3**, **HTTP/3 only**, **Never HTTP/3**, **Enable QUIC / HTTP3**, and **Use the system proxy for HTTP/1.1-2**.
- **INTEGRITY**: **Verify checksums before renaming .part files** and **Existing destination file** (**Rename to a unique name**, **Overwrite**, **Refuse to start**).
- **IDENTITY & LOGGING**: custom **User-Agent header** and **Local log level**.
- **UPDATES**: **Enable update checks** (startup and every 6 hours), **Check for Updates**, and **Apply Update**.
- **CLIPBOARD & DROP**: **Watch the clipboard for download URLs** (off by default; reads clipboard text only to detect HTTP/HTTPS links) and **Open Drop Target**.
- **BROWSER INTEGRATION**: Chromium and Gecko family toggles, plus the immediate capture switches: browser capture, cookies/sign-in headers, and whether the browser may start UDM minimized.
- **Saving changes**: **WINDOW**, **QUEUE**, **DESTINATION**, **TRANSPORT**, **INTEGRITY**, and **IDENTITY & LOGGING** apply only when you click **Save**; **Appearance**, **UPDATES**, **CLIPBOARD & DROP**, and the **BROWSER INTEGRATION** toggles apply immediately.

## Screenshots

The current screenshot set in `docs/screenshots/` is captured from 0.8.0 with the Cinder theme in Dark and Light modes:

| Dark theme | Light theme |
|---|---|
| ![Main window, dark theme](docs/screenshots/main-dark.png) | ![Main window, light theme](docs/screenshots/main-light.png) |
| ![Download progress, dark theme](docs/screenshots/progress-dark.png) | ![Download progress, light theme](docs/screenshots/progress-light.png) |
| ![Download dialog, dark theme](docs/screenshots/dialog-dark.png) | ![Download dialog, light theme](docs/screenshots/dialog-light.png) |
| ![Settings, dark theme](docs/screenshots/settings-dark.png) | ![Settings, light theme](docs/screenshots/settings-light.png) |
| ![Drop Target, dark theme](docs/screenshots/drop-target-dark.png) | ![Drop Target, light theme](docs/screenshots/drop-target-light.png) |
| ![Browser download dialog, dark theme](docs/screenshots/browser-dialog-dark.png) | ![Browser download dialog, light theme](docs/screenshots/browser-dialog-light.png) |
| ![Tray popover, dark theme](docs/screenshots/tray-dark.png) | ![Tray popover, light theme](docs/screenshots/tray-light.png) |

## Updates and release verification

### Update mechanism

When **Enable update checks** is on, UDM reads `version.json` at startup and every 6 hours, checking both **GitHub** and **GitLab** and taking the newest acceptable version from the two. Updates are never installed silently; clicking **Apply Update** (or the highlighted **Update** button in the tray popover):

- Fetches the portable `.zip` and its `.sha256` sidecar.
- Verifies SHA-256 before extracting.
- Verifies **Authenticode** (`WinVerifyTrust`), the pinned signer SPKI hash, and the RFC 3161 timestamp on every executable before replacing files.

### Self-signed release verification

- **Code-signing certificate**: `(Get-AuthenticodeSignature .\UDM.exe).SignerCertificate.Thumbprint` in PowerShell must equal `9FEE47A048EB37ABD97751E89DD750F75A38C5D4` ([docs/signing/UDM-codesign.cer](docs/signing/UDM-codesign.cer)).
- **Sigstore-signed checksums**: verify `SHA256SUMS.txt` using `cosign verify-blob` with the attached `SHA256SUMS.txt.sigstore.json` bundle.
- **VirusTotal report**: each release attaches `virustotal-<tag>.json` (for example `virustotal-v0.6.1.json`) linking to the VirusTotal scan of the published installer.

## Privacy

Queue state (`udm.redb`), logs (`logs\udm.log`), and browser handoff over Native Messaging (`UDM-host.exe`) stay local on your Windows computer. UDM includes no analytics, no ads, and no remote crash reporting.

- Desktop application privacy policy: [docs/PRIVACY.md](docs/PRIVACY.md).
- Browser extension store privacy policy: [docs/store/PRIVACY.en.md](docs/store/PRIVACY.en.md) · [Tiếng Việt](docs/store/PRIVACY.vi.md).

## FAQ and troubleshooting

- **Why do downloads fail on some sites that work in the browser?**
  Version 0.6.2 addresses two common causes: (1) if another task's `.udm.part` already occupies the target filename, UDM treats it as occupied and applies your conflict policy rather than colliding; (2) browser handoff now carries the referring-page URL (`Referer`) when supplied by the browser so servers requiring `Referer` accept probes and segment requests. In 0.7.0, cookies and `Authorization` headers are forwarded when the context switch is on; if it is off, downloads tied to a browser login session may still need the browser itself.
- **Behind a corporate HTTP proxy?**
  In **Settings > TRANSPORT**, keep **Use the system proxy for HTTP/1.1-2** on and select **Never HTTP/3** (QUIC uses UDP and bypasses HTTP proxies).
- **Zen Browser cannot pair with the extension?**
  Zen Browser 1.21.15b and later has an upstream Native Messaging regression (Zen issue #15432) that can make pairing fail even though UDM is registered correctly; that is a Zen bug, not a UDM registration fault. UDM shows this notice in **Settings > BROWSER INTEGRATION** when it detects the case.
- **`UDM-cli` cannot open the database?**
  The GUI and `UDM-cli` cannot open `udm.redb` at the same time. Exit UDM using **Quit** in the tray popover first.
- **More help**: [Operations and troubleshooting](docs/OPERATIONS.md) · [Extension guide](extension/README.md).

Roadmap: version 0.7.0 is planned to explore browser media capture (not shipped in 0.6.x).

---

## For developers

### Build and test

Requirements: Rust **1.99.1** (`rust-toolchain.toml`, MSRV 1.92), MSVC build tools on Windows (or MinGW-w64 when cross-compiling from Linux), NSIS 3 for installers, and Node.js for extension tests.

```powershell
# Build GUI, CLI, and native host
cargo build --release --locked -p udm-gui -p udm-cli -p udm-host

# Package Windows artifacts (uses checked-in Slint code if skipping Slint compile)
python .\packaging\windows\build.py -NoSlintCompile

# Standard verification suite
cargo test -p usagi --locked
cargo test --workspace --locked --no-default-features
cargo check --workspace --all-targets --locked --no-default-features
cargo check -p udm-gui --locked --features slint-compile
node extension/tests/handoff.test.js
```

See the [Build guide](docs/BUILD.md) for full details.

### Architecture and technical docs

```text
Browser extension -- Native Messaging --> UDM-host.exe
                                               | per-user named pipe
                                               v
UDM.exe (Slint UI, tray) --------------> Usagi engine <--- UDM-cli.exe
                                               |
                           +-------------------+-------------------+
                           v                   v                   v
                    HTTP/3 · HTTP/2        udm.redb         .udm.part -> final
                    · HTTP/1.1
```

- `crates/core` (usagi): concurrent download engine, HTTP/1.1-2-3 stack, redb store, updater, and integration coordinator.
- `crates/gui` (udm-gui / UDM.exe): Slint UI, tray integration, dialogs, and Settings.
- `crates/host` (udm-host / UDM-host.exe): Native Messaging host forwarding browser intents to UDM.exe and managing HKCU/HKLM keys.
- `crates/cli` (udm-cli / UDM-cli.exe): command-line client sharing the usagi engine.
- `extension/`: Chromium and Gecko browser extension sources and tests.

Technical docs: [Docs Index](docs/README.md) · [Architecture](docs/ARCHITECTURE.md) · [Design](docs/DESIGN.md) · [Usagi Engine](docs/ENGINE.md) · [References](docs/REFERENCES.md).

### Contributing

Licensed under PolyForm Noncommercial License 1.0.0 ([LICENSE](LICENSE)). Run `cargo test` and `python tools/junk-guard.py` before submitting changes.
