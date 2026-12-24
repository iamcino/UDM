# Browser and media

**English** · [Tiếng Việt](BROWSER.vi.md) · [Index](README.md)

## Connect a browser

1. Install the extension from the browser's store: [Chrome Web Store](https://chromewebstore.google.com/detail/alcngbbggbcbjkbhlmampinlcioihcmm) for Chrome, Brave, Vivaldi and Opera; [Edge Add-ons](https://microsoftedge.microsoft.com/addons/detail/icddgiofbkoggmmpbjobhhlgkklhdneh) for Edge; [Firefox Add-ons](https://addons.mozilla.org/en-US/firefox/addon/udm-integration/) for Firefox, Zen, LibreWolf, Floorp and Waterfox.
2. In UDM, open **Settings > Browser** and turn that browser's row on. No restart is needed.
3. Try a download. UDM opens a window where you choose where to save it.

Leave **Extension ID** empty when the extension comes from a store. Only people who load the `extension` folder themselves fill it in.

When UDM isn't running, the browser downloads as usual.

## Choose what goes to UDM

- In UDM, **Settings > Browser**: turn receiving downloads, asking first, sending sign-in cookies, and letting the browser open UDM on or off.
- In the extension's **Options**, under **Don't send to UDM**: add a domain (`example.com`), every subdomain (`*.example.com`), a file extension (`.iso`) or any text in the link.
- Right-click a link, image or page and choose **Download with UDM** to send just that.

Private windows are never sent to UDM.

## Download media on a page

When a page plays video or audio, the extension finds the files and the HLS and DASH streams the player uses.

1. Move the pointer over the video and press the button in its corner, or open the extension's popup and pick from **Media on this page**.
2. Choose the quality, audio only or subtitles in the UDM window.
3. Keep watching. The extension doesn't stop the video and makes no requests of its own.

You can also paste a `.m3u8` or `.mpd` link into UDM. Video is saved as MP4 (a WebM stream stays WebM), audio as M4A, subtitles as VTT or SRT.

| Not downloaded | Why |
|---|---|
| Live streams | There is no complete file yet. Try again when a recording is up. |
| DRM or encrypted media | UDM does not remove protection. |
| YouTube | Not supported. |

To hide the button, press its × to turn it off for that site, or turn off **Show a download button on videos** in Options. The list in the popup still works.

## Download many links at once

1. Open the extension's popup and choose **Links on this page**, or right-click the page and choose **Choose links on this page**.
2. Filter by type or name and pick the rows you want. Hold Shift to pick a range.
3. Press **Download with UDM**. The links appear on UDM's Add page, where you choose the folder and start.

This sends no cookies. For a file that needs you signed in, click it on the page.

## What is sent

The extension sends only to UDM on your own computer: the link, the referring page, the browser's name, and the file's name and size. While **Send sign-in cookies to UDM** is on (the default), it also sends the cookies and sign-in headers of that request, so files that need you signed in can download. UDM stores them encrypted. With it off, those downloads can fail.

More: [Extension privacy](store/PRIVACY.en.md). How the two hand over a download: [technical notes](../extension/README.md).
