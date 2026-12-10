# Universal Download Manager extension privacy policy

Submission draft for 0.6.2, prepared 2026-12-10. Publish after final hotfix fields, including Referer, have been verified.

[Tiếng Việt](PRIVACY.vi.md) | [Desktop application privacy](../PRIVACY.md)

This policy covers the browser extension and its handoff to UDM on the same Windows computer. The extension has no telemetry, advertising or remote crash reporting. The developer does not receive your download history or extension usage data.

## Download integration

With capture enabled, the extension observes eligible in-progress HTTP(S) downloads. It reads download URLs, a final redirected URL when supplied, filename/size hints and the browser download identifier. Context-menu actions can send a link, image or page/frame URL through the same flow. Capture defaults on while the extension is enabled, subject to exclusions and separate native-host registration.

It sends a GET download intent, transaction identifiers and status to the local UDM-host using Native Messaging. It sends its own version for compatibility checks. Version 0.6.2 also carries the referring-page URL (Referer) when supplied by the browser; UDM can use it for file probes and segment requests. URLs and Referer may contain private tokens or identifying information. This version does not read or forward browser cookies, Authorization headers or page contents.

The host communicates with the running UDM app through local Windows IPC. During handoff the browser copy is cancelled and its browser download-history entry erased. UDM presents the destination/decision interface and keeps local task/recovery records. When the app is unavailable before acceptance, the extension attempts browser reissue. Later interruptions may require attention; recovery is not guaranteed for every outcome.

## Local storage and retention

Browser storage.local holds capture/exclusion/download-UI settings, pending handoff records containing URLs and file hints, and up to 20 attention outcomes. Records can contain filename or URL, time, transaction/download IDs, status and task reference. Pending records clear on settled outcomes; unresolved recovery records can remain. Attention rows remain until cleared, displaced by newer rows or the extension is removed. The popup Clear control removes stale attention outcomes, not active pending transactions. Removing the extension clears its local data according to browser removal behavior.

UDM keeps separate local task history, handoff journal and diagnostics. Clearing extension records does not erase desktop records or downloaded files. Exit UDM before deleting desktop data; delete downloaded files separately. The desktop application's privacy policy describes its data directory, updater and other features.

## Network and sharing

The extension's own runtime makes no external HTTP requests and sends no analytics to the developer. Native messaging and extension state processing stay on your computer. UDM makes the requested network downloads: destination servers, redirects, DNS resolvers and proxies can receive necessary request information, including Referer when supplied. The desktop app's separately documented update checks and browser-store updates also use the network. Local handoff therefore does not mean all download data stays on the machine.

We do not sell extension data, use it for advertising, creditworthiness or lending decisions, or transfer it for unrelated purposes. Use of browser API information follows the Chrome Web Store User Data Policy, including Limited Use requirements. The developer has no remote access to your local records through the extension.

## Controls and contact

Turn capture off in the popup or Options, add URL/host/file-extension exclusions, or disable/remove the extension. Chromium users can change the preference for hiding browser download UI; Firefox does not use that API. Turn browser integration off in UDM to unregister the host. These controls do not delete existing desktop downloads/history. Do not enable private-browsing access until that mode's storage behavior has been verified for the submitted build.

Contact: [UDM support](https://github.com/iamcino/UDM/issues). Do not post private URLs, credentials or local logs publicly. Data-handling changes require an updated policy and any required consent before submission.
