# Settings

**English** · [Tiếng Việt](SETTINGS.vi.md) · [Index](README.md)

Settings save as soon as you change them; there is no Save button. They stay on this computer.

<picture><source media="(prefers-color-scheme: dark)" srcset="screenshots/settings-dark-en.png"><img src="screenshots/settings-light-en.png" width="760" alt="The Settings page"></picture>

## General

| Setting | Default | Notes |
|---|---|---|
| Theme | Cinder | Each theme is drawn as its material. Cinder burns in your accent color, the others bring their own. |
| Color mode, Accent color, Language | | **Auto** uses what Windows uses. A new install starts with orange as the accent. |
| Sounds | Notices | The sound of the theme while a UDM window is in front; otherwise Windows plays its own. **Presses too** adds a quiet one for buttons. |
| Start with Windows | Off | Needs no administrator. Keep UDM in a permanent folder. |
| Open hidden in the tray | Off | |
| When you close the window | Keep in tray | UDM keeps downloading. Choose Quit if you prefer. |
| Minimizing also goes to the tray | Off | |
| Save memory | Off | UDM draws without the graphics card, so it needs far less memory. Motion is less smooth and Glass is not see-through. Counts from the next start. Not shown on a PC without a graphics card, where UDM does this anyway. |
| Show a Windows notification | On | When a download finishes or fails for good. Click it to open the file or its folder. |
| Open the file | Off | When a download finishes. |
| Extract archives | Off | ZIP, 7z, RAR and TAR, into a folder next to the archive, which stays. See below. |
| When everything is done | Do nothing | Sleep or shut down. You get 60 seconds to cancel. This time only: UDM forgets the choice when it closes. |
| Keep the computer awake while downloading | On | The screen can still turn off. |

In the tray: left-click opens the window, right-click shows the running downloads and Quit.

### Extracting archives

UDM reads archives with the library that comes with Windows, so it depends on your Windows what opens: ZIP and TAR work everywhere, the others need a recent Windows 11 and may not open on Windows 10.

- Files that are already there are never replaced. The folder gets a number when its name is taken.
- Archives with a password, archives split into parts, and archives that try to write outside their folder stay packed, and UDM says why.
- Windows still treats the files as downloaded from the Internet, just like the archive.
- With **Open the file** on, the new folder opens instead of the archive. **When everything is done** waits until extracting ends.

## Downloads

| Setting | Default | Notes |
|---|---|---|
| Default folder | The Windows Downloads folder | |
| Sort into category subfolders | Off | For example `Downloads\Documents`. |
| When the file already exists | Rename the new file | You can replace it or not download. |
| Check the checksum before finishing | On | When the link or you give one. |
| Downloads at once | 3 | |
| Connections per download | 8 | More is usually faster; some servers limit them. |
| Speed limit | None | For all downloads together. |
| Another limit for part of the day | Off | Replaces the limit above between the times you set, every day. |
| Try again after an error | On | When the network fails, UDM waits for it, up to 12 hours. |
| Continue downloads when UDM opens | Off | For downloads that were running when UDM last closed. Off: UDM asks first. |

## Categories

Each category puts a group of file extensions into one subfolder. Changes apply to new downloads; files you already have don't move.

## Connection

| Setting | Default | Notes |
|---|---|---|
| HTTP/3 | Auto | Used when the server offers it. |
| Proxy | Same as Windows | Addresses that go through a proxy don't use HTTP/3. **My own** takes an HTTP or SOCKS5 address and a login. The local network is still reached directly. UDM's own update check keeps using the Windows proxy. |
| Sites | Empty | Folder, connections and login per site, see below. |
| User-Agent | `udm/<version>` | The name UDM sends to servers. |

### Per site

Press **Add site** and write the address, for example `example.com` or `nas.local:5001`. What you leave empty works as usual.

- **Folder and connections** also count for subdomains such as `dl.example.com`. A folder you choose for a download still wins.
- **The login** goes only to the exact address you wrote, as Basic login, which most NAS devices and company servers use. With an `http://` link the password crosses the network unencrypted.
- **The password** is encrypted by Windows for your account. On another computer you have to enter it again.

## Browser and Clipboard

- **Browser**: see [Browser and media](BROWSER.md).
- **Watch the clipboard** (off by default): when you copy a link, UDM opens the add window. It looks only for HTTP and HTTPS links and downloads nothing until you press the button.
- **Drop target**: a small window you drop links on.

## Updates & data

UDM checks for a new version at startup and every 6 hours (on by default) and installs it when you say so. **Restore defaults** resets every setting.
