## Download capture (0.7.0)

### What capture does

When you start a download in Chromium or Firefox (and Gecko-based browsers such as Zen), the UDM browser extension intercepts eligible file downloads before the browser saves them and hands them off to UDM:

- **Chromium**: `downloads.onDeterminingFilename` pauses eligible downloads while the extension sends a download offer to UDM over the local loopback WebSocket.
- **Firefox / Gecko**: `webRequest.onHeadersReceived` inspects eligible responses and cancels the browser download only when UDM accepts the offer.
- **Rules**: UDM matches filenames and MIME types against your capture rules (archives, installers, disk images, media, documents, plus any exclusions you configure).

### Request context (ON by default) and what is sent

To download files from sites that require a login or session check, **"Send cookies and sign-in headers to UDM"** is **ON by default** in UDM Settings.

When capture sends an offer to UDM, it includes:

- The download URL (`url` and `final_url`), HTTP method, `Referer`, `User-Agent`, and redirect chain.
- Filtered request headers (proxy headers are stripped).
- **`Cookie` and `Authorization` headers**, plus raw request body bytes if present (when context sending is ON).
- Response hints (`Content-Length`, `Content-Disposition` filename, `Accept-Ranges`).

Before handoff, request context stays only in a short-lived in-memory cache in the extension (30 seconds, up to 256 entries) and is never written to browser storage. After handoff, UDM stores it encrypted at rest.

### How to turn it off

- **Stop sending cookies and sign-in headers (keep capture ON)**: Open UDM **Settings > Browser integration** and uncheck **"Send cookies and sign-in headers to UDM"**. The extension strips `Cookie` and `Authorization` at the source before sending any offer.
- **Turn off download capture completely**:
  - In UDM **Settings > Browser integration**, uncheck **"Capture downloads in the browser"**, or
  - In the extension's popup or **Options** page, turn off **"Send downloads to UDM"**. Changes save right away (you can also add domains or extensions under **Don't send to UDM**).

### Incognito and Private windows

Downloads and requests from **Incognito** (Chromium) or **Private** (Firefox / Gecko) windows are **never captured**. All capture listeners exit immediately when `incognito` is true, so private requests never enter the memory cache and are never sent to UDM.

### The `sent.html` return flow

When UDM receives a captured download, the extension opens `sent.html` to show live handoff status (filename, source host, and state: waiting, downloading, returned, or discarded). Only minimal case metadata (`tx`, filename, host, status, timestamp) is stored in `storage.session` - cookies, headers, and request bodies never appear on `sent.html`.

- **Show in UDM**: Appears once the download is committed in UDM and brings UDM to the front for that task.
- **Download in browser instead**: Returns the download to the browser and suppresses re-capture for that URL for 120 seconds so the browser completes the download directly.
