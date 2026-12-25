# Universal Download Manager: browser extension

**Send eligible browser downloads to the running UDM app.** The Chrome and
Firefox extension uses a local Native Messaging host, `UDM-host`, and a
durable prepare/commit protocol to transfer download ownership.

The installer ships `UDM-host.exe` beside the app. The portable zip stores
`udm-host.exe`, renamed to `UDM-host.exe` on first start. Both include
the extension itself in the `extension` folder (`extension\chrome`,
`extension\firefox`), plus the Firefox build as an installable zip file,
`udm-extension-firefox-<version>.zip`, in that folder; each release also
attaches the extension as standalone zips
(`udm-extension-chrome-<version>.zip` and
`udm-extension-firefox-<version>.zip`). Store rollout is tracked in [the
0.7.0 store snapshot](../docs/store/COMPLIANCE.md#store-snapshot). For
users install the signed build from the browser store; only local
development builds load manually (Chrome: Load unpacked folder; Firefox:
the bundled zip as a temporary add-on). The extension passes the request context needed to reissue the download:
URL, redirect chain, Referer, User-Agent, permitted request headers and
cookies when context sending is on. POST bodies up to 256 KiB are replayed
once with no automatic retry; larger or undecodable bodies stay in the
browser.

**Media on a page.** When a page plays a video or audio file, or an HLS or
DASH stream, the popup lists it and a small button appears in the video's
corner while the pointer is over it. Pressing either sends the link to UDM,
which asks for the quality; the page keeps playing. Live streams and
copy-protected (DRM) media are refused with the reason, and YouTube is not
supported. The button can be switched off per site or in Options. This needs
a UDM version whose `hello` lists the `media` capability; without it nothing
is shown.

**All links on a page.** The popup and the page's context menu open
`links.html` beside the tab. The worker reads the tab's links once
(`scripting.executeScript`), the person filters and chooses, and one `links`
request (wire v2, up to 1,000 addresses with the referrer a browser would
send) puts them on the app's Add page. Nothing downloads before the person
adds them there. Cookies are not part of it, so a file that needs a sign-in is
better clicked on the page. Needs an app whose `hello` lists `links`; an older
one gets nothing and the page says to update.

**Themes.** `theme.css` holds the app's seven materials; `theme.js` picks one
from the `material` key of the app's appearance and tells a pressed key where
it was touched. An app without that key gets charcoal or glass.

| File | Role |
|---|---|
| `links.html`, `links.js`, `links.css` | The list of a page's links |
| `page_links.js` | Its rows, groups and filter, without any browser API |
| `theme.js`, `theme.css` | The app's theme on every page of the extension |
| `media.js` | Which responses are media, one entry per stream |
| `media_button.js` | The button, added to a page only after media was seen on it |

## Before you start

- Windows 11 with a build of UDM and `UDM-host` from the same source tree.
- Chrome/Chromium developer-mode loading, or the signed Firefox Add-ons build (temporary loading only for local development builds).
- A stable user-writable host location and the same resolved application data
  root for UDM and the host.

From the repository root, build all three binaries:

```powershell
cargo build --release --locked --no-default-features -p udm-gui -p udm-cli -p udm-host
```

They are under `target\release\`. For a portable app, keep the host beside
it with the same `UDM.portable` or `udm.portable` marker, or explicitly give both processes the
same `UDM_DATA_DIR` environment. A per-user app and a host in an unrelated
portable directory will otherwise look for different pairing files.

## Load and register one browser

The usual way to register is UDM Settings → Browser integration: turn a
browser's toggle on (Chrome asks for its extension ID; Firefox uses its
fixed ID) and the status light shows the result. The steps below are the
manual equivalent, using the host from the installed or portable folder.

1. **Load the extension.** In Chrome, open `chrome://extensions`, enable
   Developer mode, choose **Load unpacked** and select `extension\chrome`
   (in a source checkout, that folder; in an install, the same folder
   beside the app). For Firefox, Zen, LibreWolf, Floorp or Waterfox,
   install from [Firefox Add-ons](https://addons.mozilla.org/en-US/firefox/addon/udm-integration/)
   opened in that browser: the store build is signed, permanent and
   self-updating. The bundled `udm-extension-firefox-<version>.zip` is
   not an install path for users - loaded by hand it is only an
   unverified temporary add-on that clears on browser restart; that
   temporary loading (`about:debugging` > **This Firefox** > **Load
   Temporary Add-on**) is only for developers testing a local build.
   If a copy installed from the file shows as unverified, remove it in
   `about:addons` (**Remove**) and reinstall from Firefox Add-ons.
2. **Read the registration command** on the extension's Options page. It
   includes that installation's actual extension ID.
3. **Run the command using the host you intend to keep.** For example, from
   its directory in PowerShell:

   ```powershell
   .\UDM-host.exe --register chrome <extension-id>
   ```

   Or, for the Firefox manifest's fixed ID:

   ```powershell
   .\UDM-host.exe --register firefox udm-integration@cino.pw
   ```

   Replace `<extension-id>` with the Options value. Registering both
   browsers beside the same host is supported: browser launches are
   independent (each browser is checked against its own manifest); the
   single `udm-host.caller` sidecar is the bare-launch identity only.
4. **No restart needed.** After a successful register, UDM starts the
   coordinator when the handoff lease is positive and none is up, and
   caller changes apply to the running coordinator at once. Turning a
   toggle off refuses the next connection at pairing. Keep UDM running
   while handing downloads to it.
5. **Try a public direct file link.** Check both UDM's task list and the
   extension popup's recent outcomes.

No administrator prompt or service is needed. Registration writes a browser
host manifest under `<data>\handoff\`, its HKCU Native Messaging host key,
the caller allow-list, and `udm-host.caller` beside the executable. It does
not happen silently at app start. Moving the host does not require
re-registration: starting the GUI repairs a moved portable folder by
repointing the HKCU value and the manifest path at the current host
location. Re-toggle a browser only if its row reports registration-broken,
which means the repair could not place the executable or the manifest.

Fresh settings already have a **60-second** handoff lease. A positive lease
and a nonempty registered caller list are both required to start the
coordinator. An explicitly stored `null` lease stays disabled for existing
installations. There is no separate settings file or supported CLI setter
for this lease at this revision; do not look for the configuration-file step
described by older versions of this guide.

## Capture and exclusions

Sending downloads to UDM is on by default while the extension is enabled.
You can turn it off in the popup or Options, and add exclusions there one
at a time (a pasted list with one entry per line or comma also works):

| Rule | Matching behaviour |
|---|---|
| `example.com` | Exact host, and the general URL-substring rule also applies. |
| `*.example.com` | The host itself and its subdomains. |
| `.zip` | Browser-reported filename suffix. |
| `/private-download/` | Case-insensitive substring of the URL. |

Right-click menus offer **Download with UDM** on a link, **Download page
with UDM** on a page, and **Download image with UDM** on an image. While
capture is on, Chrome hides its download shelf by default (Options can
show it again). Firefox has no shelf API, so that step does not run there. The toolbar button shows a badge with
the count of outcomes that need attention. The popup lists those outcomes
and its **Clear** button drops the stale ones. Opening the popup clears
the badge.

Only in-progress HTTP/HTTPS downloads are eligible. Excluded items, finished
items and other URL schemes stay with the browser. Rules are case-insensitive;
host-looking text is not an exact-host-only exclusion when it also occurs
elsewhere in a URL.

## How ownership moves

```text
Browser download → cancel and erase the browser copy → prepare → durable acknowledgement
                                                              ↓
                                          user decision in the UDM dialog
                                                              ↓
                       commit (download now, or added paused) → durable commitment → associated Usagi task
                       discard → the handoff is dropped and no task is created
```

The coordinator keys a transaction by registered caller and opaque
transaction ID. The extension cancels and erases the browser's own copy
first, so the browser's Save As prompt can never block the handoff; only
then does it prepare, and the coordinator durably records prepare before
acknowledging. Nothing is committed until the user decides in UDM's
confirmation dialog: the decision (destination, category, download now
or added paused) is bound to the transaction and committed, or the
handoff is discarded and no task is created. Commit records the
commitment before asking the engine to create a task. The engine's
persisted `handoff_tx` marker lets recovery find a task whose
association reply was lost, avoiding duplicate materialization for that
transaction. An expired prepared record does not authorize automatic
transfer; it is surfaced as a notice in the main window instead.

The host uses length-prefixed JSON on stdin/stdout and a paired per-user
named pipe. It forwards coordinator states rather than inventing a successful
download. It does not start the GUI, export a network listener or remotely
control an arbitrary engine task.

## Recovery and current limits

| Situation | What the current implementation does |
|---|---|
| App/host unavailable before prepare succeeds | Leaves/resumes the browser download. |
| Browser cancellation cannot be confirmed | Stops the handoff before prepare; the browser keeps its download. |
| Commit arrives after lease expiry | Returns `recovery-required`; no automatic task start. The extension records a recovery outcome. |
| Commitment is durable but task association is pending | Keeps recovery evidence; the extension can report recovery and UDM shows a read-only Needs recovery row in All. |
| App restarts with pending committed records | Reconciles them against engine transaction markers and creates/finds the associated task where possible. |

**Post-cancellation reporting gap:** if commit returns another failure or
`unavailable`, the current extension records `kept-by-browser` even though
the browser download may already have been cancelled and its history entry
erased. That label is not proof the browser still has the file. Check UDM's
task list and journal before manually starting another copy. This guide
does not promise automatic recovery for every lost reply.

The extension's recovery outcome and the GUI's recovery row are different:
the GUI lists pending committed associations, not every expired prepared
transaction. Those rows have no task actions. There is no automatic retry
or user-facing recovery workflow for every outcome at this revision.

**Chrome and Firefox beside one exe are independent:** a browser launch
is checked against that browser's own host manifest
(`<data>\handoff\host-manifest-<browser>.json`), never against the shared
sidecar. Registering both browsers beside the same host is supported. The
single `udm-host.caller` beside the executable is the bare-launch identity
only: it names the most recently registered browser, and a bare launch (no
browser) uses it. It does not limit browser launches.

## Disable or remove the integration

Turn off capture first, then turn the browser's toggle off in Settings →
Browser integration, or run the matching command from the registered
host's directory using the same data root:

```powershell
.\UDM-host.exe --unregister chrome
# Or, for the Firefox registration:
.\UDM-host.exe --unregister firefox
```

Unregistration removes that browser's HKCU key and caller-list entries; it
removes the local sidecar if it names that browser. It does not erase the
transaction journal, host log or all generated manifest files. No restart
is needed: the change applies at pairing, so the next connection from that
browser is refused. Then disable/remove the extension in the browser. The
same cleanup happens for both browsers when you run the app uninstaller;
the Settings toggle does the same per browser.

## Privacy

Both manifests set `incognito` to `not_allowed` and request
`host_permissions: ["<all_urls>"]`. Chrome's manifest asks for `downloads`,
`downloads.shelf`, `contextMenus`, `nativeMessaging`, `storage`,
`webRequest` and `tabs`. Firefox's manifest asks for `downloads`,
`contextMenus`, `nativeMessaging`, `storage`, `webRequest`,
`webRequestBlocking` and `tabs` (no shelf permission). A download offer sent
to local UDM can carry URL, redirect chain, method, filtered request
headers, user agent, referrer, request body when present, filename/size
hints and browser/download/tab/frame/request IDs. Cookies and the
Authorization header are included when context sending is on (the default);
once the off setting arrives the extension omits both. Offers never include
page titles, rendered page text or response bodies. Offers go only to UDM on
this computer over a local WebSocket on 127.0.0.1 or Native Messaging. Its
own code makes no external HTTP requests and has no telemetry or ads; it
does not sell or share browsing data. UDM's engine makes the actual
file requests after commitment.

Capture settings/exclusions and pending or attention-worthy outcomes stay in
`storage.local`. A recent entry may contain a filename or URL fallback.
The coordinator journal also stores intent URLs and recovery evidence under
the data root. These records can be sensitive. See [Privacy](../docs/PRIVACY.md).

## Source map and checks

| File | Responsibility |
|---|---|
| `manifest.json`, `manifest.firefox.json` | Browser manifests; Firefox ID `udm-integration@cino.pw`. |
| `integration.js` | Eligibility, intent, wire client and ownership flow without browser APIs. |
| `background.js` | Download interception, Native Messaging and browser-local state. |
| `popup.*`, `options.*`, `strings.js` | Capture controls, recent outcomes, exclusions, registration command and EN/VI strings. |
| `tests/handoff.test.js` | Node tests for the shared flow and exclusions. |

Run `node extension/tests/handoff.test.js` from the repository root.
Core handoff and Windows pipe tests live under `crates/core/tests/`.
Unit tests do not replace a real browser/host/GUI run, especially for native
registration, browser cancellation and restart recovery.
