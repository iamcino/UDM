# UDM extension privacy policy - 0.11.0

22 December 2026 | [Tiếng Việt](PRIVACY.vi.md)

## When the extension observes requests

To match downloads to their original requests, the extension listens for browser network events across sites, including frames and XMLHttpRequest. It temporarily caches request details in memory even for requests that never become downloads. Turning off capture stops automatic handoff. It does not unregister these listeners. Disable the extension to stop observation. Private browsing is disabled.

Capture starts enabled. Eligible HTTP(S) downloads can trigger an offer to UDM before you choose whether to proceed. You can also right-click a link, image or page to start a download.

## Media on a page

When a page plays video or audio, the extension remembers the address of the file or playlist, the page address and the headers the browser sent for it, including cookies. It lists them in the popup and can show a download button on the video. These details stay in the browser's in-memory session storage until the tab opens another page or closes. They go to UDM only when you press the button. The extension makes no request of its own for them and does nothing on YouTube.

## What a download offer can contain

- **Authentication information** - cookies and the Authorization header, which can grant access to private files or accounts.
- **Web history** - original and final URLs, redirects and referring URL.
- **User activity** - download trigger, request method and identifiers for the tab, frame, request and download.
- **Website content** - filtered request headers, user agent, available request body (including form fields or raw bytes), response status, file name, type, size and range support. For a stream you choose to download, the page title is included as the suggested file name. The offer excludes rendered page text and response bodies.

UDM's browser integration setting for sending cookies and login headers defaults on. Once the extension receives the off setting, it omits Cookie and Authorization from offers. Other headers, URLs and form fields can still contain sensitive data.

## Where the data goes

The extension sends offers only to UDM on your computer. Native Messaging connects the browser to a locally installed helper that can start UDM and establish a local WebSocket connection on 127.0.0.1. Native Messaging also serves as a fallback.

The extension has no telemetry or ads and does not sell data, share it with third parties or upload browsing records to a remote service. To get the file, UDM or the browser contacts the download site and may send relevant request data, including credentials.

## Storage and controls

The extension keeps full offers in memory. Session storage, where available, holds connection and handoff status details and the media list described above. Local extension storage holds preferences, exclusions, sites without the media button, pending transfers and attention records. These can include URLs, referrers and filenames. Clear in the popup removes attention history and retains unresolved transfers.

On Windows, UDM can save request context for unfinished tasks using Windows data protection (DPAPI) for the current user. UDM omits that protected context when it saves a completed task. Clearing the popup leaves desktop tasks intact.

[Support](https://github.com/iamcino/UDM/issues) - omit private URLs and login information from public reports.
