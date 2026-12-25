# Install, update and remove UDM

**English** · [Tiếng Việt](INSTALL.vi.md) · [Index](README.md)

UDM runs on 64-bit Windows 11.

## Choose a file

Download from [GitHub](https://github.com/iamcino/udm/releases/latest) or [GitLab](https://gitlab.com/cino-group/udm/-/releases). Both have the same files.

| File | For |
|---|---|
| `UDM-<version>-setup.exe` | Most people. Adds shortcuts and updates from inside the app. |
| `UDM-<version>-portable.zip` | Running without installing. Extract it to a folder you can write to and open `UDM.exe`. Its data sits next to it in `data`. |

Setup is one window with one button. Its box **Install for everyone on this PC** decides where UDM goes:

- **Ticked**: goes to `Program Files`, needs administrator approval.
- **Not ticked**: goes to your own folder, no administrator needed. On a command line, add `/PERUSER`.

If UDM is already installed, setup updates that copy in its folder and keeps your downloads and settings.

## When Windows warns you

UDM is signed with the project's own certificate, so Windows may show "Windows protected your PC" the first time. Choose **More info**, then **Run anyway**. To be sure, check the file first.

## Check the file you downloaded

Open PowerShell in the folder with the file:

```powershell
(Get-AuthenticodeSignature .\UDM-*-setup.exe).SignerCertificate.Thumbprint
Get-FileHash .\UDM-*-setup.exe -Algorithm SHA256
```

- The first line must be `9FEE47A048EB37ABD97751E89DD750F75A38C5D4`, the same as [the project certificate](signing/UDM-codesign.cer).
- The second must match `SHA256SUMS.txt` from the release. That file carries a Sigstore signature, which `cosign verify-blob` checks with `SHA256SUMS.txt.sigstore.json`.

## Update

UDM looks for a new version at startup and every 6 hours. Nothing installs until you press **Apply Update** in **Settings > Updates & data**. Before it replaces a file, UDM checks the SHA-256 and the signature. If UDM is installed for everyone, Windows asks for administrator approval first.

A browser extension from a store is updated by the browser, usually a few hours to a few days after the store has it.

## Move to another computer, or back up

1. Quit UDM: right-click its tray icon and choose **Quit**.
2. Copy `%LOCALAPPDATA%\UDM` (portable: the `data` folder).
3. Copy the unfinished `.udm.part` files from your download folders too.

A download remembers its full path, so an unfinished file must be in the same place to continue.

## Remove UDM

1. Turn off **Start with Windows** in **Settings > General** if it is on.
2. Uninstall it in **Windows Settings > Apps**. For the portable copy, delete the folder.
3. Remove the extension in your browser.

The uninstaller keeps your data in case you install again. Tick **Delete the download list and settings too** if you no longer need it.
