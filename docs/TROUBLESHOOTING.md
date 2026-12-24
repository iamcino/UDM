# Troubleshooting

**English** · [Tiếng Việt](TROUBLESHOOTING.vi.md) · [Index](README.md)

## Downloads

| You see | Try |
|---|---|
| A download failed because its link expired | Get a new link and choose [Replace link](DOWNLOADS.md#when-a-link-expires). |
| The browser can download it, UDM can't | The site may need you signed in. Turn on **Send sign-in cookies to UDM** in **Settings > Browser** and start the download from the site again. |
| It starts again instead of continuing | The server doesn't support continuing, or the file on the server changed. |
| It is at 100% but not finished | UDM is writing the last part and checking the file. Large files take a little longer. |
| It is slower than expected | Check **Speed limit**. Try fewer connections if the server limits them. |
| A company network that needs a proxy | Keep **Proxy** on **Same as Windows** in **Settings > Connection**, or enter your own there, and don't choose **HTTP/3 only**. |
| A queue didn't start on time | UDM must be open and the computer awake. See [Queues](QUEUES.md#good-to-know). |

## Browser

| You see | Try |
|---|---|
| UDM doesn't take the download | Open UDM and check that the browser's row in **Settings > Browser** is on. If it says the registration is broken, turn it off and on again. |
| Chrome asks where to save before UDM opens | Turn off "Ask where to save each file before downloading" in Chrome's download settings. |
| You moved the portable folder | Open UDM once; it repairs the path by itself. |
| Firefox says the extension is unverified | That copy came from a file. Remove it in `about:addons` and install it from Firefox Add-ons. |
| Zen doesn't connect | Zen 1.21.15b and later has a fault on Zen's side. UDM says so in **Settings > Browser**. |
| A **Needs recovery** row in the list | A handoff was cut off halfway. Check whether the file is already in the list before you download it again. |

## The app

| You see | Try |
|---|---|
| UDM keeps running after you close it | It stays in the tray to keep downloading. Right-click the tray icon and choose **Quit**. |
| `UDM-cli` can't open the database | Only one program can use the data at a time. Quit UDM first. |
| An older version won't open | It may not read a newer version's data. Back up before you change versions. |

## Report a problem

Open **About > Open log file**, then create an [issue on GitHub](https://github.com/iamcino/udm/issues) with the UDM version, what you were doing and the related log lines. The log can contain links and file names, so remove what is private first.
