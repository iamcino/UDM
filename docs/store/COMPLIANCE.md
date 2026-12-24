# UDM extension 0.12.0 - store disclosures

The extension connects browser downloads to UDM on Windows. See [English](PRIVACY.en.md) and [Vietnamese](PRIVACY.vi.md) policies for controls and retention.

## Required permissions

| Permission | Chrome and Edge | Firefox | Purpose |
|---|---|---|---|
| `<all_urls>` | Yes | Yes | Match requests and redirects across sites when download hosts differ from starting sites. |
| webRequest | Yes | Yes | Observe headers, bodies and response metadata to identify downloads and media and reproduce requests. |
| webRequestBlocking | No | Yes | Hold eligible responses and cancel when UDM takes over. |
| tabs | Yes | Yes | Check the originating tab URL and show status in a blank tab. |
| downloads | Yes | Yes | Detect, cancel and erase duplicate downloads, start menu downloads and retry returned downloads. |
| downloads.shelf | Yes | No | Hide duplicate browser download UI during capture when selected. |
| contextMenus | Yes | Yes | Offer download actions for links, images and pages, and open the list of a page's links. |
| nativeMessaging | Yes | Yes | Contact the installed helper to start or locate UDM and carry messages if local WebSocket fails. |
| scripting | Yes | Yes | Add the download button to a page after it played media; read the links of a tab once, when the person opens the list. No new install warning. |
| storage | Yes | Yes | Keep settings, exclusions, pending transfers, attention records and session status. |

Both manifests set `incognito` to `not_allowed`. Firefox requires 140.0 or later.

## Data declarations

Chrome recorded the four categories below, three certifications and the host justification on 2026-12-15. Firefox requires all three identifiers below in `data_collection_permissions`. The table groups related capture fields.

| Chrome | Firefox | Data |
|---|---|---|
| Authentication information | websiteContent | Cookie and Authorization when available and enabled |
| Web history | browsingActivity | Original, redirect, final and referring URLs |
| User activity | websiteActivity | Trigger, method, tab, frame and request IDs |
| Website content | websiteContent | Headers, form or raw request body, filename, MIME type and size; the page title as a stream's file name |

Observation can precede a download. Offers go only to local UDM via loopback WebSocket or Native Messaging. The extension has no telemetry, ads, data sales, third-party sharing or remote browsing-data collection. UDM or the browser may use request data at the download destination.

## Store snapshot

| Store | Identifier | 0.7.0 status on 2026-12-15 |
|---|---|---|
| Chrome | alcngbbggbcbjkbhlmampinlcioihcmm | PENDING_REVIEW |
| Edge | - | Submitted, status Succeeded |
| Firefox AMO | udm-integration@cino.pw | Public at 19:46 +07 |

All three packages predate the GitHub and GitLab footer links on main, planned for the next extension version.

- Privacy - https://github.com/iamcino/UDM/blob/main/docs/store/PRIVACY.en.md
- Homepage - https://github.com/iamcino/UDM
- Support - https://github.com/iamcino/UDM/issues
