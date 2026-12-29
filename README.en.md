<div align="center">

<img src="crates/gui/assets/icon-256.png" width="88" alt="UDM">

# Universal Download Manager

**A download manager for Windows 11. Fast, picks up where it stopped, no account, no telemetry.**

[Tiếng Việt](README.md) · **English**

[![Latest release](https://img.shields.io/github/v/release/iamcino/udm?label=latest&color=0a7aff)](https://github.com/iamcino/udm/releases/latest)
[![CI](https://github.com/iamcino/udm/actions/workflows/ci.yml/badge.svg)](https://github.com/iamcino/udm/actions/workflows/ci.yml)
![Windows 11 x64](https://img.shields.io/badge/Windows%2011-x64-0a7aff)
[![PolyForm Noncommercial 1.0.0](https://img.shields.io/badge/license-PolyForm%20Noncommercial-green)](LICENSE)

[**Download UDM**](https://github.com/iamcino/udm/releases/latest) · [Documentation](docs/README.md) · [What's new](CHANGELOG.md) · [Report a problem](https://github.com/iamcino/udm/issues)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/main-dark-en.png">
  <img src="docs/screenshots/main-light-en.png" width="820" alt="The UDM main window">
</picture>

</div>

## What UDM does

- **Fast downloads**: splits a file over several connections and uses HTTP/3, HTTP/2 or HTTP/1.1, whichever the server offers.
- **Continues**: after a pause, a restart or a lost connection, when the server allows it. When a link expires, give UDM a fresh one and it goes on.
- **Takes over from the browser**: start a download in Chrome, Edge, Firefox or a related browser and UDM does it.
- **Media**: saves HLS and DASH streams as one file, in the quality you choose. Live streams, DRM media and YouTube are not downloaded.
- **Queues and schedules**: collect large files and let them download at night.
- **Private**: history and settings stay on your computer.

<table>
<tr>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/queues-dark-en.png"><img src="docs/screenshots/queues-light-en.png" alt="The Queues page"></picture><br><b>Queues</b>: set the order, the start and the stop time</td>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/settings-dark-en.png"><img src="docs/screenshots/settings-light-en.png" alt="The Settings page"></picture><br><b>Settings</b>: theme, light and dark, language</td>
</tr>
<tr>
<td><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/dialog-dark-en.png"><img src="docs/screenshots/dialog-light-en.png" alt="The Add download window"></picture><br><b>Add download</b>: see the size before you start</td>
<td><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/details-dark-en.png"><img src="docs/screenshots/details-light-en.png" alt="The Download details window"></picture><br><b>Details</b>: speed, time left, where it is saved</td>
</tr>
</table>

## Themes made of a material

Every running file is a band in the landscape, as thick as the file is fast. The theme decides what the band is made of, and how it answers your touch.

<table>
<tr>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/theme-porcelain-dark-en.png"><img src="docs/screenshots/theme-porcelain-light-en.png" alt="Porcelain"></picture><br><b>Porcelain</b></td>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/theme-glass-dark-en.png"><img src="docs/screenshots/theme-glass-light-en.png" alt="Glass"></picture><br><b>Glass</b></td>
</tr>
<tr>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/theme-paper-dark-en.png"><img src="docs/screenshots/theme-paper-light-en.png" alt="Paper"></picture><br><b>Paper</b></td>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/theme-ink-dark-en.png"><img src="docs/screenshots/theme-ink-light-en.png" alt="Ink"></picture><br><b>Ink</b></td>
</tr>
<tr>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/theme-christmas-dark-en.png"><img src="docs/screenshots/theme-christmas-light-en.png" alt="Christmas"></picture><br><b>Christmas</b></td>
<td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/theme-tet-dark-en.png"><img src="docs/screenshots/theme-tet-light-en.png" alt="Tết"></picture><br><b>Tết</b></td>
</tr>
</table>

## Classic

For a plain window: kinds of file on the left, the list in the middle, the chosen file on the right.

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/theme-classic-dark-en.png"><img src="docs/screenshots/theme-classic-light-en.png" alt="Classic"></picture>

## Get started

1. Download `UDM-<version>-setup.exe` from [GitHub](https://github.com/iamcino/udm/releases/latest) or [GitLab](https://gitlab.com/cino-group/udm/-/releases/permalink/latest/downloads/UDM-setup.exe) and run it. To use UDM without installing, take `portable.zip`.
2. If Windows shows "Windows protected your PC", choose **More info**, then **Run anyway**. Releases are signed with the project's own certificate; [here is how to check it](docs/INSTALL.md#check-the-file-you-downloaded).
3. Open UDM, paste a link into the box at the top and press **Enter**.

To download straight from the browser, install the extension and turn the browser on in **Settings > Browser**:

| Browser | Install from |
|---|---|
| Chrome, Brave, Vivaldi, Opera | <img src="crates/gui/assets/links/chrome-web-store.svg" alt="Chrome Web Store" width="16" height="16"> [Chrome Web Store](https://chromewebstore.google.com/detail/alcngbbggbcbjkbhlmampinlcioihcmm) |
| Microsoft Edge | <img src="crates/gui/assets/links/edge-addons.svg" alt="Microsoft Edge Add-ons" width="16" height="16"> [Microsoft Edge Add-ons](https://microsoftedge.microsoft.com/addons/detail/icddgiofbkoggmmpbjobhhlgkklhdneh) |
| Firefox, Zen, LibreWolf, Floorp, Waterfox | <img src="crates/gui/assets/links/firefox-addons.svg" alt="Firefox Add-ons" width="16" height="16"> [Firefox Add-ons](https://addons.mozilla.org/en-US/firefox/addon/udm-integration/) |

## Documentation

| You want to | Read |
|---|---|
| Install, update, check a file, uninstall | [Install](docs/INSTALL.md) |
| Add downloads, add many at once, replace a link | [Downloads](docs/DOWNLOADS.md) |
| Download at night | [Queues and schedules](docs/QUEUES.md) |
| Download from the browser, or media on a page | [Browser and media](docs/BROWSER.md) |
| Know what each setting does | [Settings](docs/SETTINGS.md) |
| Fix a problem | [Troubleshooting](docs/TROUBLESHOOTING.md) |
| Know what UDM keeps and sends | [Privacy](docs/PRIVACY.md) · [Extension](docs/store/PRIVACY.en.md) |
| Use the command line, move your data | [Operations](docs/OPERATIONS.md) |
| Build or change UDM | [Build](docs/BUILD.md) · [Architecture](docs/ARCHITECTURE.md) |

## Licence

[PolyForm Noncommercial 1.0.0](LICENSE): free for noncommercial use. UDM is written in Rust with [Slint](https://slint.dev), and its interface uses [Cino UI](https://github.com/iamcino/cino-ui).
