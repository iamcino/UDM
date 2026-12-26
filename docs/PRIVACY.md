# UDM privacy policy

**UDM has no telemetry, advertising or remote crash reporting.** It downloads
files you request and keeps its working data under your control. No account,
licence server or cloud service is needed to use it.

It distinguishes network downloads from local
diagnostics and the optional Windows registrations.

## What leaves your computer

When you add an HTTP or HTTPS download, UDM can resolve hostnames, establish
TCP/TLS or QUIC connections, probe response metadata and request the file in
one or more byte ranges. It can follow redirects, and use an HTTP/3 service
advertised through Alt-Svc. Those destinations can differ from the hostname
in the link you originally pasted. DNS resolvers, proxies and destination
servers observe the traffic they normally handle.

Requests include a configurable User-Agent (default `udm/<version>`), normal
HTTP headers and, where appropriate, range and strong-ETag validators. Your
URL can itself contain a private token or identifying query parameters.
HTTPS encrypts transport; it does not make the request anonymous to the server.

The system-proxy option defaults on and can be turned off in settings. When
on, system HTTP proxy settings are used for HTTP/1.1 and HTTP/2, and addresses
that go through a proxy do not use HTTP/3. HTTP/3 is direct QUIC/UDP: the
HTTP/3-only choice, or turning the system proxy off, connects around the proxy.
Your own proxy (HTTP or SOCKS5) replaces the system one and is never connected
around, except for this computer and the local network. With SOCKS5 the proxy
looks host names up.

Logins for sites and for your own proxy are sealed with Windows DPAPI for the
current user. A site login is sent only to the exact host you wrote and is
dropped when a redirect goes from `https` to `http`. Passwords are never logged.

UDM sends no usage counts, machine fingerprint, feature analytics, advertising
identifiers or remote crash reports. Local task/history/settings management works
offline; downloads and explicit probes require their destination networks.
On Windows a finished file carries the usual "from the Internet" mark with the
site's address, not the full link. The built-in updater has its own section
below. When update checks are enabled
(the default), the desktop app checks at startup and every 6 hours while it
runs; with checks turned off it opens no new update connection.

## Idle does not mean no socket exists

UDM sends no idle telemetry beacon. The only periodic project traffic is the
update check described below, which runs at startup and every 6 hours while
the desktop app is running and checks are enabled. Its transport stack can
create a local QUIC UDP endpoint during initialization and retain pooled
connections after requests finish. Such endpoints or idle sockets can appear
in operating-system tools even with no active download. Protocol connection
maintenance can also persist while a pool is alive.

The privacy claim is absence of telemetry and of any project-service traffic
beyond the disclosed update checks, not a guarantee of zero socket handles
whenever the queue is empty. `UDM-cli doctor` itself initializes a network
stack to check QUIC availability.

## Updates and the built-in updater

The updater is deliberately simple. Every release is published on two
hosts, GitHub (`iamcino/udm`) and GitLab (`cino-group/udm`). A check asks
both hosts at the same time which release is the latest and, when that is
newer than the installed one, reads its checksum file, so that a version is
offered only once it can be downloaded. The newest acceptable version either
host has is the offer. A version older than the minimum compiled into this
build is skipped, and the other host is still asked. If one host cannot
be reached, the other is enough. A check writes nothing but a line in the log,
so checking again gives the same answer. A published version that
is not newer than the installed one is reported as already current. When
every readable version is below that minimum, the check reports that no
acceptable update is available; that is not an error.

Three surfaces run a check, all only when update checks resolve on: the
desktop app's automatic check (once at startup and every 6 hours while
it runs), the graphical interface's Check for Updates button (and the
tray menu's Check for Updates item), and `UDM-cli update check`. After an
automatic check that failed, the next ones come after 1, 5 and 30 minutes. Checks
resolve on by default: an absent flag file means on. `UDM-cli update
checks on` writes the flag file on the install base, and `UDM-cli update
checks off` writes durable opt-out content to that same file rather than
deleting it; the settings page's Enable update checks checkbox reads and
writes the flag directly - it is not a field of the saved settings form.
Turning checks off stops new checks from starting; a check already
running finishes, and no new check opens an update socket while checks
are off.

Applying an update is a separate, explicit action - the graphical
interface's Apply Update button or `UDM-cli update apply` - and nothing
is installed until you invoke it. Apply downloads two files from the
host the check selected: the portable zip and a `.sha256` sidecar next
to it. The other host is contacted when
those files are missing, incomplete, damaged or not genuine; both are tried
up to three times. Acceptance is a fixed gate, identical for both hosts: the
first 64 characters of the sidecar are the zip's SHA-256, checked
before the zip is extracted; then every executable in it (`udm.exe`,
`udm-cli.exe`, `udm-host.exe`) must carry an Authenticode signature that
verifies, whose signer certificate's public key hashes (SHA-256 over
the SubjectPublicKeyInfo) to the pin compiled into the updater. The
signing certificate is self-issued, so the pin - not a public root - is
the trust anchor; a valid RFC 3161 timestamp is also required, and
validity is judged at signing time, so a countersigned build stays
acceptable after the signing certificate expires. A tampered zip served
with a recomputed sidecar still fails the signature gate. Anything that
fails is discarded and nothing is installed.

The swap replaces the install tree file by file: each current file
steps aside to a `.old` sibling (`.old-1` and so on while a program still
holds that one), the new file takes its place, and any
failure puts the replaced files back, also when an antivirus takes the new
ones away or the new build does not start. The graphical interface then
relaunches into the new build; after a command-line apply, restart UDM
yourself. At the next start, UDM deletes the `.old` backups and any
staging remnant. `UDM-cli update pin` prints the compiled signing-key
pin so you can compare it with the `update-pin.txt` the installer
writes into the install directory and with the fingerprint published
with the release; it opens no update socket. The CLI itself never
schedules a check; only the desktop app runs the automatic startup and
6-hour checks.

### What an update request looks like

A check sends one HTTPS GET per host for the address of its latest release
(`/iamcino/udm/releases/latest` on GitHub,
`/cino-group/udm/-/releases/permalink/latest` on GitLab) and reads only where
it redirects to. For a version newer than the installed one it also gets the
`.sha256` sidecar. An apply sends HTTPS GETs for the portable zip and its
`.sha256` sidecar; redirects are followed,
so a release CDN can be contacted. A redirect or address that is not
HTTPS is refused. Requests go through WinHTTP (the operating system's
HTTP stack, with its proxy configuration), not the download engine's
HTTP/3 path. The User-Agent is `UDM/<version>`. No nonce, account,
machine fingerprint, usage data or telemetry is added to any update
request.

### What the updater can write

The updater writes only on the install base (the install directory, or
the portable executable's directory): the checks flag
`update-checks-enabled` when you toggle checks; one line per check
and per install step in `update.log`, at most 256 KB (in `%LOCALAPPDATA%\UDM`
when the install base is not writable); one `update-staging-<unpredictable>` directory while an apply runs
(removed when it finishes); and the `.old` backups of replaced files
until the next start removes them. With checks turned off and no apply
invoked, ordinary use creates none of these. None of this is sent
anywhere. Removing the application data directory does not remove the
install base; removing the install directory, or the portable folder,
is what removes these files.

## What stays on your computer

| Data | Contents and location |
|---|---|
| Task database | `udm.redb`: URLs, file paths/names, task history/state, settings, the clipboard-monitoring opt-in, segment coverage, remote validators, hashes, local recovery metadata and optional browser transaction markers. |
| Alt-Svc cache | In the database: learned HTTP/3 services, expiry and failure state, keyed by origin. It supports transport selection and is not uploaded. |
| Download files | Completed files and `<filename>.udm.part` partials in your selected download destination. |
| Desktop log | `logs\udm.log`: local tracing output, errors, the reason each time UDM closes, and GUI panic diagnostics/backtraces. `logs\running` exists only while UDM runs and holds its process number and start time. |
| Browser handoff files | `handoff\records.json`, `callers.json`, `pairing.key`, host manifests and `host.log` under the application data root. |
| Browser capture (0.7.0) | `integration\endpoint.json` (WebSocket port, no token), `integration\capture-host.json` (app path and auto-start switch for the native host). Captured request context lives in the task database, DPAPI-sealed, until the task completes. |
| Host identity sidecar | `udm-host.caller` beside the registered host executable. It is the bare-launch identity only; browser launches are checked against each browser's own host manifest, so Chrome and Firefox beside one executable are independent. |
| Extension storage | Browser-local capture settings/exclusions and the 20 most recent handoff log entries. |

These records are not an encrypted secret store. URLs, filenames, errors and
paths can reveal private information. The host's log uses coarse operation
and outcome messages rather than request payloads, but the transaction
journal needs the intent URL and hints for recovery. Protect pairing keys
and inspect logs, screenshots or database exports before sharing them.

The desktop log starts a new file at 1 MiB and keeps at most two older ones
for 7 days, about 3 MiB in total. The
separate host log is append-only and has no size cap.

## Where application data lives

- **Per-user:** `%LOCALAPPDATA%\UDM` on Windows.
- **Portable:** `data\` beside the executable when `UDM.portable` (or the
  older lowercase `udm.portable`) exists there, or `UDM_PORTABLE=1` is set.
- **Override:** `UDM_DATA_DIR` selects the application data root.

The download destination is independent of portable mode: normally the
user's Downloads folder, a saved default or a per-task choice. The `tmp\`
application directory is scratch space, not the normal partial-file folder.
Development paths use the user's XDG data directory on Linux or
`~/Library/Application Support/udm` on macOS. Legacy `quget` locations and
environment names remain fallbacks for upgrades.

## Browser handoff

The extension uses the browser's `downloads`, `nativeMessaging`, `storage`
and `tabs` permissions. It reads download metadata to decide eligibility,
pauses and cancels eligible browser downloads during handoff, and keeps local
settings and recent outcomes. It reads the source tab's current/pending
address only to decide whether that tab is a browser blank/new-tab surface
that may be replaced by the handoff-status page; it does not track browsing
history. It has no page content script. With 0.7.0 capture context enabled,
cookies and request headers may be held locally for replay as described in
the capture-context section below; they are not sent anywhere except UDM on
the same computer.

The extension sends a GET intent containing URL, filename/size hints and the
browser download ID to the local `UDM-host` process. The host uses a paired
Windows named pipe to the running UDM coordinator. The extension makes no
external HTTP requests of its own; UDM requests the file after commitment.
This separation means a URL that needs the browser's login session may fail
in UDM even if the browser could download it.

Capture defaults on while the extension is enabled, subject to its toggle
and exclusions. Host registration is a separate explicit opt-in, done from
Settings → Browser integration (one toggle per browser, applied
immediately, no restart) or with `UDM-host --register`. Fresh UDM
settings carry a 60-second prepare lease, but no coordinator starts without
registered callers; an explicitly stored `null` lease remains disabled.
The journal preserves intents and ownership transitions locally for recovery.
See [the extension guide](../extension/README.md) for setup and current limits.

## Browser capture with request context (0.7.0)

This section describes the 0.7.0 capture upgrade. It changes one statement in the section above. From 0.7.0 the
extension **does** pass the browser's request context to UDM, so a
download that needs your login session works in UDM as it does in the
browser. Context sending is **on by default** and has its own switch
in UDM's capture settings. The 0.6.x flow described above stays in
place when the app does not support the new capability.

**What is collected.** For each download the extension offers to UDM,
it collects:

- the URL and redirect chain;
- the Referer;
- the browser's User-Agent;
- the request headers the browser sent, and the `Cookie` header;
- a replayable POST body up to 256 KiB;
- the response's type, length and file name.

Hop-by-hop and engine-owned headers (`Host`, `Range`, `Connection`,
`Proxy-*` and similar) are dropped in the extension and again in UDM.
With the switch **off**, the extension removes cookies and
`Authorization` before anything is sent, and UDM drops them again if
they arrive.

**Permissions.** Reading request headers needs the browser's
`webRequest` permission and host access. Chromium browsers list host
access as an optional permission. Firefox grants that access when the
add-on is installed. Without host access the extension
sees no headers. Firefox then keeps the 0.6.x behaviour, and Chromium
offers only what the browser's download entry shows.

**Where it is kept.**

- **In the extension:** a memory-only cache of the last 30 seconds (at
  most 256 requests). It is never written to disk. For media a page
  plays, the address and request headers stay in the browser's in-memory
  session storage until the tab opens another page or closes, so the
  popup can list it.
- **In UDM before you accept the download:** in memory only, keyed by
  browser and transaction. It is not written to the handoff journal.
  If UDM exits before you accept, the context is gone and the download
  starts without it.
- **With the task:** in the task database, sealed with Windows DPAPI
  for your Windows account, never in plain text. The sealed context is
  removed when the download completes and is deleted with the task.
  Another Windows account cannot unseal it.
- **Never in a log.**

**Where it goes.** Only to the servers the download contacts, on
UDM's own requests for that file.

**Local connection.** The extension reaches UDM over the existing
native-messaging host or, when available, a WebSocket on `127.0.0.1`
(default port 39713, or one of the next four if that one is busy).
The socket accepts only registered extension origins, and each
connection must present a token. UDM issues a new token each time it
starts and hands it to the extension over native messaging.
`integration\endpoint.json` records the port, not the token. The
extension keeps the token in session storage (Chromium) or memory
(Firefox), never in local storage.

**Starting UDM.** When the browser offers a download and UDM is not
running, the native host may start UDM minimized to the tray, at most
once every 30 seconds. A UDM setting controls whether the browser may
start it, and `integration\capture-host.json` passes that switch to
the native host.

**POST replay.** A decodable POST body of up to 256 KiB is sent
once, on a single request with no probe, resume or automatic retry. It is
kept with the same protections as the headers. Larger, truncated,
multipart or undecodable bodies are not replayable and stay in the
browser.

## Clipboard and drop intake

Clipboard monitoring is **opt-in and off by default** (Settings → Clipboard &
drop). A fresh install, and an upgrade from a version without the feature,
reads nothing from the clipboard. The choice is stored locally in the task
database; it is never sent anywhere.

When you turn it on, UDM registers a Windows clipboard-format listener and
reads the clipboard's text only when the clipboard changes. It looks for
HTTP(S) URLs: one eligible URL opens the review draft, a list of URLs opens
the batch preview. Text that is not a download URL is discarded. Intake
makes **no network request** - nothing is probed or downloaded until you
press Start in the review window. Copies made from UDM itself (Copy URL)
are recognized and ignored, so the app never prompts you about your own
copy-out.

Rejected or ignored clipboard text is never written to the log, the
database or any file. While monitoring is on, UDM keeps a small bounded
in-memory set of URL dedup keys so one copy prompts once; turning
monitoring off unregisters the listener immediately and drops that
ephemeral state. There are no global keyboard hooks and no background
clipboard history.

The **Drop Target** is a small floating window opened only by its explicit
Settings button and closed by its own close button or Escape. It accepts
URL text (paste) and routes it through the same reviewed draft/batch
intake. File or executable content is classified and rejected: it is never
run, never inspected beyond the URL-text classification, and never turned
into a task. Closing the window drops its field text.

## Windows privileges and registrations

The app manifest requests `asInvoker` and runtime data stays in the user's
profile (or the portable folder). The installer offers all-users and
per-user scopes and records that choice beside the installed executable.
All-users installation requires administrator approval. No scope installs
a service, creates a scheduled task, or changes Windows network, security
or privacy configuration.

The disclosed registry uses follow the selected installation scope:

| Integration | What it writes | How to undo it |
|---|---|---|
| Per-user installation | UDM uninstall metadata under HKCU, plus user shortcuts/files. | Run the uninstaller. |
| All-users installation | UDM uninstall metadata under HKLM, plus shared shortcuts/files. | Run the uninstaller. |
| Native Messaging host | Per-user and portable copies write HKCU. All-users copies write HKLM through an administrator-approved helper when you toggle integration. Chromium keys use `pw.cino.udm.integration.chrome` under Chrome, Edge, Vivaldi and Opera; Gecko uses `pw.cino.udm.integration.firefox` under Mozilla. Both registry views are covered. Machine manifests stay in the installed program folder; caller metadata stays in your own data folder. | Turn the browser off in Settings > Browser integration (all-users removal requests administrator approval), run `UDM-host --unregister chromium` / `--unregister gecko`, or run the app uninstaller. |
| Start with Windows | `UDM` under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, pointing to the current executable. | Disable Start with Windows in UDM. |

Startup is off by default. Once selected, the saved setting synchronizes
the entry at app start. The settings view reads registry presence for the
toggle. Auto theme also reads Windows' app-mode registry preference; it
does not change that preference.

Portable mode does not silently register a browser host or enable startup.
The uninstaller sweeps the browser-host registration for both browsers;
undo optional startup before deleting the program.

## Deleting your data

Exit UDM from the tray before copying or deleting its database. The per-user
uninstaller leaves application data and downloaded files intact. To erase
them, remove the data directory and the download files you choose separately.
Deleting a portable folder can include its `data\` directory.

Disable startup first (the uninstaller unregisters the browser hosts for
you). Browser extension settings and recent outcomes live in browser-local
storage; removing desktop data does not clear that storage. Removing task records can also delete an owned
partial under the default removal policy. See [Operations](OPERATIONS.md).

## How to inspect the claim

```sh
cargo test -p usagi --locked --test no_telemetry
cargo deny check
```

The test inspects dependency names, scans first-party Rust sources for known
reporting endpoint patterns and checks selected GUI/store socket patterns.
The core also declares an empty `TELEMETRY_ENDPOINTS` list; the current test
does not directly assert that constant. `deny.toml` adds explicit bans
on telemetry/fingerprinting and selected update/crypto dependencies.

These checks are tripwires, not a proof that any imaginable telemetry could
never be introduced. Source review and runtime inspection remain useful.
Read `crates/core/src/net/` for HTTP/QUIC traffic and `integration_pipe.rs` plus
`crates/host/` for local IPC. When inspecting traffic, distinguish a bound
local endpoint, an idle pooled connection and an actual outbound request.

## Future designs

The authenticated updater described above is built into the engine; the
user-facing check surfaces (the desktop app's automatic startup and 6-hour
checks, `UDM-cli update checks` and `update check`, and the graphical Check
for Updates button) and both apply surfaces (the graphical Apply Update
action and `UDM-cli update apply`) are part of this version. A download
whose address no proxy intercepts may be split across IPv4 and IPv6
connections to the same origin; both go to the server the address names,
and an address routed through a proxy stays on the proxied path.
