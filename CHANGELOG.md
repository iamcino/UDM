# Changelog

All notable changes to UDM are listed here. Vietnamese: [CHANGELOG.vi.md](CHANGELOG.vi.md).

## 0.17.0

### Changed

- New theme **Classic**, light and dark: kinds of file on the left, the list in the middle, the chosen file on the right. Choose it in Settings, under Appearance.
- When a download fails, UDM says why in plain words and what you can do.

### Fixed

- Resuming works with more servers. Before, a paused download from some of them started over.
- Servers that allow only one connection no longer make a download fail.
- A download stopped by a full disk goes on by itself once there is room.
- A connection lost in the middle of a file no longer ends the download; UDM waits for the network and goes on.

## 0.16.1

### Fixed

- Files from servers that only send a file whole, such as the Cloudflare WARP installer, download again. They failed with "server ignored the Range request".
- When the connection to such a server breaks, UDM starts the file over by itself instead of giving up.

## 0.16.0

### Changed

- When a new version is waiting, the main window shows an **Update** button.
- An **Open Folder** button sits beside **Open File** once a download is done, and the details then show the file's size and how long it took.
- The tray icon follows your theme. The program's own icon is now the Cinder rabbit.
- The dark Tết theme has less gold dust behind text.

### Fixed

- After the disk was full once, UDM saves again as soon as there is space, without a restart. The message now says plainly that the disk is full.
- When a site asks you to sign in again halfway, UDM keeps what it downloaded. Before, the sign-in page could be saved as the finished file.
- When the address of a download from the browser expires, UDM gets a new one from the link you clicked and goes on.

## 0.15.1

### Changed

- **Save memory** in Settings makes UDM draw without the graphics card, so it uses less memory, a little less smoothly. Off until you turn it on, and only shown on PCs with a graphics card.
- When an update fails, UDM says why and offers the download page.

### Fixed

- UDM announces a new version only once it can be downloaded.
- An update no longer stops because your browser still uses a UDM file.
- If a download site is down or sends a damaged file, the update comes from the other site.
- If an antivirus takes the new version away, UDM goes back to the one you had.

## 0.15.0

### Changed

- When the network goes away, UDM keeps your downloads waiting for up to 12 hours and carries on by itself once you are online again.
- If a crash, a shutdown or a power cut stopped your downloads, UDM asks whether to continue them the next time it opens.
- Setup, updates and removal have a new window with one button. The rabbit takes shape on its bench while files are copied.
- UDM draws through Direct3D 12, and on the processor where no graphics card can start.
- A Tết theme in red lacquer: each finished file is a bánh chưng, and an apricot branch blossoms as your downloads progress.
- Glass bends light like a real lens, and Cinder is calmer: coal that warms evenly under the pointer.

### Fixed

- The window no longer stays empty on PCs with Radeon 780M graphics.
- Updating from inside UDM works when it is installed for everyone on the PC. Windows asks for an administrator first.

## 0.14.0

### Changed

- The main window is new. The speed of the last minute is a landscape with one band for each running file, and three pages at the top replace the sidebar.
- Six themes in light and dark: Cinder, Porcelain, Glass, Paper, Ink and Christmas. Icons, buttons, sounds and the rabbit are made of the material of the theme. Liquid Glass and the Frosted option are gone.
- The Christmas theme has a tree, a snowman and a string of lights. Each finished file is a present under the tree, and the lights come on as your downloads progress.
- Download details shows the parts a file is fetched in.
- Windows stays awake while files download. UDM can put the PC to sleep or shut it down when everything is done.
- The taskbar button shows the overall progress, and a notification can open the finished file or its folder.
- A second speed limit for the hours you choose, your own HTTP or SOCKS5 proxy, and a folder, connections and login for each site.
- UDM can unpack finished ZIP, 7z, RAR and TAR files into a folder next to the archive. Off until you turn it on in Settings.
- **Log level** in Settings now takes effect, and the log says why UDM closed each time.
- Downloads use IPv4 and IPv6 together when both reach the server, so one slow family does not hold the file back. An address routed through a proxy stays on the proxy.
- With browser extension 0.12.0, you can choose many links on a page and send them to UDM together.

## 0.13.0

### Changed

- Menu and button icons are smoother, and the rabbit logo and window icons stay sharp at every Windows display scale.
- MPEG-TS streams with HEVC video or MP3, AC-3, or E-AC-3 audio can now be saved as MP4.

### Fixed

- UDM comes back reliably after an update or when you start it again while it is hidden in the tray.

## 0.12.1

### Changed

- UDM uses Cino UI 0.15.4: secondary buttons have a thin edge, so they are easier to see.
- The installer is about 10% smaller.
- The guide is rewritten in short pages, one for each task, in English and Vietnamese.

### Fixed

- The Queues page no longer shows a sideways scroll bar at the default window size.

## 0.12.0

### Changed

- UDM downloads streaming media (HLS and DASH) as one MP4, with a choice of quality, audio only or subtitles.
- The browser extension finds the media on a page and shows a download button on the video, without interrupting what you watch. Live streams and protected media are not downloaded, and UDM says why.
- Queues collect files to download later, or start and stop on the days and times you set while UDM is open.
- A download whose link expired continues from a fresh link, and Replace link takes a new one by hand.
- Language and accent colour can be set to Auto.
- Download details is more compact and shows the reason clearly when a download fails.
- HTTP/3 works over IPv6, and stays off for addresses that go through the system proxy.
- Finished files carry the Windows mark for files from the Internet, so Windows can check them when you open them.
- About is laid out again, and lists, number boxes and buttons share one style with Cino UI 0.15.3.

### Fixed

- HTTP/3 downloads no longer stall for a long time before they finish.
- Download details no longer cuts off its buttons, and shows times in your time zone.
- After an in-app update, the installed apps list in Windows shows the new version.
- Text stays readable on thin light glass over a dark wallpaper.
- The browser connection for Chromium no longer asks for an extension ID when you use the store version.
- Sizes and speeds use the decimal comma everywhere when UDM is in Vietnamese.

## 0.11.0

### Changed

- The interface moves to cino-ui 0.11.2.
- UDM follows the Windows contrast themes and text size, in the app and in the browser extension.
- The UDM logo sits on a tile that follows the theme: graphite in dark mode, light in light mode, glass in Liquid Glass. The rabbit keeps its colours.
- The tray icon follows the taskbar colour, its edge lights up in your accent colour while downloads run, and a new version shows as a blue Windows 11 style dot.
- New app icon: the rabbit on a graphite tile, for the app, setup, notifications and the browser extension.
- The browser extension accent colours match the app in light and dark mode.

## 0.10.0

### Changed

- The interface moves to cino-ui 0.11.0.
- Setup reuses the folder UDM is already installed in and offers an in-place update instead of installing a second copy.

### Fixed

- The setup logo stays sharp at every Windows display scale from 125% to 300%.
- A folder given with /D always wins over the installed and default folders, so scripted and portable installs land where they are told.
- Settings no longer jumps when a guide closes.

## 0.9.1

### Changed

- The interface moves to cino-ui 0.10.0 with crisp vector icons, a corrected Liquid Glass frosted backdrop, and clearer typography.
- Downloads hold speed better with dynamic work-stealing on HTTP/1.1, an adaptive window on HTTP/2, and an average speed readout for the active session.

### Fixed

- HTTP/3 no longer discards a valid response when the server stops reading the request early.
- Popup menus, category chips, and the Show details menu item render and behave correctly, and the detail and tray windows keep their rounded chrome.

## 0.9.0

### Changed

- The interface moves to cino-ui 0.9.1 with the femtovg renderer, Liquid Glass icons, and a native caption drag surface on every window.
- The browser extension follows the app accent color through the hello appearance handshake.

### Fixed

- The downloads table keeps its scrollbar gutter, so columns stay aligned with the header.
- Add and quick-add text fields expose their accessible labels again.
- The Firefox extension zip is no longer loaded manually as a temporary add-on; install it from Firefox Add-ons.

## 0.8.0

### Changed

- The main window is redesigned: Library and Categories lead the sidebar, the control card is two rows with one Add, columns fold under the file name in narrow windows, "Move to Recycle Bin" is the one delete with "Remove from List" as its own menu item, and menus, toolbar, and selection are fully keyboard-reachable.
- The tray popup, batch, quick-add, browser download, and Add windows share the new canvas: header totals with lime speed, file cards with kind tiles, category chips, preview cards with numbered links, and footers with only the actions that apply.
- Settings moves into the main sidebar with group headings over rounded cards of rows, a "Theme" picker listing Cinder and Liquid Glass (Cinder is the active family), a "Color mode" row ("Follow Windows", "Light", "Dark"), a "Frosted" switch, and accent swatches; every new label ships in Vietnamese.
- Windows have smoothly rounded corners on Windows 11, the Inter font, and refreshed light and dark surfaces.
- The extension popup, options, and Sent pages are redesigned to match the app, and the options page saves every change at once with no Save button.
- The extension pages follow the app's appearance ("Theme", "Color mode", "Frosted"), and both footers link to the GitHub and GitLab repositories.
- Settings gains "Show a Windows notification" (on by default), a total speed limit, and "Try again after an error" for network failures (up to 3 tries, 30 seconds apart; any action on the task cancels the retry).
- Dropping files from Explorer onto the main window opens the same reviewed quick-add as Add, with exact paths including spaces and Vietnamese diacritics; dropping a .url file opens its target address.
- Setup follows the Windows display language with Vietnamese next to English, shows branded "UDM · Cino" art on the welcome and finish pages, and offers "Open UDM" at the end.

### Fixed

- Download-finished notifications stay in Action Center as a Windows toast until dismissed; clicking the toast does nothing, as before.
- UDM no longer flashes a black first frame on startup in the light theme; every window paints its first frame in the theme color.
- Drop Target is a fixed dialog with "Review URLs" enabled only for valid links; mistakes keep the pasted text and explain the cause.
- The download details dialog is fixed-size with no maximize button; long file names shorten with a tooltip showing the full text.
- The browser download dialog is fixed-size with a proportionate category and fully readable labels.
- The sidebar logo row brightens on hover, press, and keyboard focus like every other row.
- The tray popup is exactly as tall as its contents.
- Downloads handed over by the Firefox extension are captured again: the extension keeps its loopback socket under the Gecko content policy.
- A form POST that redirects to a GET-only file host no longer replays the POST at the final address (HTTP 405); UDM replays the original request and follows the redirect as the browser does.
- Setup closes a respawned UDM copy and retries, verifies the new files replaced the old ones before finishing, and names the step when a silent failure stops it.
- Setup reads its script as UTF-8 on every build path, so the Vietnamese installer text is never garbled.

## 0.7.0

### Changed

- Browser downloads still ask for confirmation by default. Turn off "Ask before capturing downloads" in Settings to start them with the dialog defaults.
- Settings adds icons and outlines to action buttons and links directly to the Chrome Web Store, Microsoft Edge Add-ons, Firefox Add-ons, GitHub and GitLab through their icons.
- The download list shows the combined size of selected files and counts files whose size is unknown.
- You can now move completed files to the Windows Recycle Bin from UDM.
- The title bar spans the window above the menu and sidebar. The footer shows the version and copyright on the right.
- Screen readers can identify navigation items, menu actions, text fields and drop-down lists by name.
- Pop-ups fit their contents and keep the bottom controls on one row. The browser handoff dialog groups the return action and countdown in the footer.
- The Usagi core library can parse HLS and DASH manifests and plan downloads of unencrypted media.
- UDM now uses the [PolyForm Noncommercial 1.0.0 license](LICENSE) for noncommercial use.

### Fixed

- On 64-bit Windows, setup and uninstall now close running UDM processes in the selected folder and stop if files remain locked.
- Updating or uninstalling while UDM is running no longer stalls: setup closes the running copy within a bounded wait before replacing files.
- Chromium could miss request headers needed for downloads. The extension now requests access to all sites at installation instead of relying on optional permission.
- Downloads no longer stop short when a server returns only part of the requested byte range. UDM requests the remaining bytes.
- Restoring UDM after minimizing it or hiding it in the tray brings the window back on screen without shrinking it.
- Copy buttons in the browser handoff dialog no longer extend beyond their intended area. Translated labels fit in the download details dialog.

## 0.6.3

- Downloads no longer send the referring page address (Referer) to a
  different origin when a download moves to another server, so redirect
  targets and segment servers do not receive a private page URL from
  another site.
- The download details panel now hides when nothing is selected, instead
  of keeping the details of a download that has just been deselected or
  removed.
- Browser-integration pipe tests now use isolated pipe names, so parallel
  test runs cannot connect to the wrong UDM pipe on Windows.
- Window controls work reliably again: minimize, maximize, restore
  from the system menu, dragging, and resizing from every edge and
  corner, with the shared cino-ui 0.4.6 window frame.
- The browser download dialog and the download details window were
  redesigned: a clearer layout, download categories, and controls
  that all work.
- Browser integration registration now heals itself: if the native
  host registration or manifest is stale or missing, UDM repairs it
  on start, and every admitted browser extension stays registered
  across restarts instead of being dropped.

## 0.6.2

- Fixed some downloads failing at 0 B as soon as they started. A
  partial file with the same name left over from an earlier attempt
  no longer blocks a new download, and downloads handed over by the
  browser extension now include the page address (Referer), so sites
  that require it can be checked and downloaded normally.
- Every UDM window now shares the same look: no Windows title bar,
  rounded corners, and UDM's own minimize, maximize, and close
  buttons, with dragging and resizing kept.
- The buttons in the download details window now line up in one
  row, and each one carries an icon.
- The tray popup is more compact: its actions are icon buttons with
  tooltips, Hide (a minimize icon) and Update sit at the top next to
  Settings, and Quit uses a red power icon.
- The browser integration guides in Settings now open from an
  Instruction button, keeping the Settings page short.
- Toolbar tooltips in the main window now show above the URL bar
  instead of behind it, and the full reason a download failed is
  readable.
- The Browser download dialog is tidier: one folder field with
  Browse, icons on its buttons, and every control works.
- Removing downloads now asks for confirmation in a clearly marked
  bar with a red delete icon, and the details panel at the bottom of
  the main window is more compact, with labels and values aligned.
- The browser extension no longer sends downloads from private
  (incognito) windows to UDM; those downloads stay in the browser.
- The browser extension shows its name and description in Vietnamese
  when the browser uses Vietnamese, and it now ships icons in the
  small sizes browsers use for the toolbar.
- The Firefox extension now needs Firefox 140 or later; when you
  install it, Firefox lists the kinds of data the extension sends to
  UDM on your computer.

## 0.6.1

- Build and release tooling now runs on Python instead of PowerShell;
  installed apps and downloads are unchanged.
- Fixed the main window not responding to drags on its title strip
  and its minimize, maximize, and close buttons not working. The
  window frame now installs correctly on every launch, including
  starts minimized to the tray.
- Fixed the tray popup rendering with a transparent, unreadable
  background. The popup now uses the solid themed surface in both
  dark and light themes.
- The tray popup gains a compact Update button that lights up only
  when an update is available. Right-clicking the tray icon toggles
  the popup open and closed, and the popup has a Hide button;
  left-clicking the tray icon opens the main window.
- Fixed installing for all users failing with a permission error,
  and the install scope label showing the wrong mode. The browser
  extension registration now follows the scope recorded at install
  time: machine scope registers for all users through the elevated
  path, per-user scope registers without elevation.
- The installer now closes the running instance gracefully before
  upgrading; if the program file cannot be replaced because it is
  locked, setup aborts with a clear error and leaves the previous
  version intact, instead of silently skipping the locked file while
  the version record flips to the new release.
- Interface icons refreshed to the current icon set across the
  main window, popup, and dialogs.

## 0.6.0

- The installer now offers a choice of installing for your user
  account only or for all users on the machine, and fresh installs
  default to all users. Uninstalling removes the entries for the
  scope you installed with.
- Tray popup: the Open File and Retry actions now work from the
  popup for finished and failed downloads.
- Interface terminology is unified across the app, so the same
  action carries the same name in the main window, the tray popup,
  dialogs, and Settings.
- In the new-download dialog, pressing Enter now starts the
  download, and Tab moves through the dialog controls in order.
- The storage card in Settings uses a single-fill usage bar, and
  lists scroll back to the top when you switch views.
- Fixed downloads silently falling back to a slower connection
  after a server advertised a new HTTP/3 endpoint mid-session.
  Downloads now stay on the live HTTP/3 connection.
- Fixed upgrading from 0.5.3 losing your settings: a renamed
  settings field made 0.6.0 reject the settings stored by 0.5.3
  as corrupt. Settings you already have now carry over as-is.

## 0.5.3

- Fixed in-app updates switching installed copies to portable mode.
  Updating from 0.5.1 or 0.5.2 could leave UDM opening an empty
  portable data folder while your downloads stayed in the per-user
  data folder. The updater now preserves your install mode, and
  UDM repairs an already-switched install on startup: your task
  list is restored, and a populated portable database is set aside
  as a timestamped backup instead of being merged or deleted.

## 0.5.2

- Multi-segment downloads run at full speed again. On Windows, the
  preallocated partial file made the filesystem zero-fill gigabytes
  while segments wrote, which stalled downloads at about half speed;
  partial files are now marked sparse while downloading.
- The save dialog now takes the file name from the redirect target
  when the server sends no file name, instead of keeping the name
  from the original link.
- Tray popover: the gear opens Settings, an Update button appears
  when a new version is available, double-clicking the tray icon
  opens the main window, and the Firefox extension can be updated
  from the popover after UDM updates.
- The download detail view gained Open file and Open in UDM
  actions, plus an option to open a file automatically when its
  download completes (off by default).
- A refreshed look: the Usagi logo and a vivid icon set across the
  app, tray, installer and browser extension, with uniform window
  backgrounds in both themes.
- Release integrity: `SHA256SUMS.txt` is now signed with Sigstore
  (keyless). The README shows how to verify the signature with
  cosign before trusting the checksums.

## 0.5.1

- Fixed the browser extension package: the context-menu script
  (`menus.js`) was missing from the 0.5.0 extension bundles, so the
  right-click menus never appeared. The bundles now include it, and a
  packaging test keeps every runtime file in the bundle.

- Corrected the 0.5.0 notes below: scheduled queue times and automatic
  retry are not active yet.

## 0.5.0

- Managed download queues: group downloads into queues with their own
  parallel-download limits, and start or stop a whole queue at once.
  The same queue commands are available in the command-line tool.
  Scheduled queue times and automatic retry are not active in this
  release.
- A rebuilt tray popover and a refreshed app icon set.
- UDM is now written in capitals on Windows: `UDM.exe`, `UDM-cli.exe` and
  `UDM-host.exe`, the installer, and the data folder
  (`%LOCALAPPDATA%\UDM`). Existing installs are renamed automatically the
  first time 0.5.0 starts; downloads and settings carry over unchanged.
- Fixes from 0.4.0 field reports across the download engine, the main
  window and the browser extension.
- The Vietnamese actions column now fits inside the download table.


## 0.4.0

- New menu bar (Downloads, Tasks, View, Help) with keyboard shortcuts such as Ctrl+F to find, and the same commands in the task list.
- New Add Download dialog: paste one or many links, preview the file name and size, and review duplicates before anything starts. "Later" adds the download paused.
- Batch download builder: numbered file patterns (for example file001 to file100) with a preview before adding.
- Optional clipboard watching: when you copy a download link, UDM offers to add it. Off by default.
- Category editor: rename categories, change their folders and file types, add your own.
- Column settings for the download list, remembered across restarts.
- Open a detail window for any download from the list, not only for browser downloads.
- Browser extension: right-click menus for links, pages, and images; the browser download shelf stays hidden while capture is on; the toolbar button shows a badge when a download needs attention.
- UDM can remember the folder you chose per category.

## 0.3.4

- Completed downloads whose file was moved or deleted now disappear from the list automatically, instead of turning into a failed entry on restart.
- The download detail window now repaints fully and shows current figures after being minimized and restored.
- The tray tooltip uses a plain hyphen.

## 0.3.3

- **Update mechanism, rebuilt**: the updater now discovers new versions from a `version.json` file published with each release, and a minimum accepted version (0.3.2) is compiled into the app.
- **Update checks, per file**: the portable zip is now verified against its own `.sha256` sidecar file instead of `SHA256SUMS.txt`, and the install runs through a file handle held locked from verification to rename.
- **Startup cleanup, wider**: cleanup now runs for the command-line tool too, and the updater removes old Firefox extension archives (`udm-extension-firefox-*.zip`) from the install folder, keeping only the current one.
- **Kept from before**: the SPKI signature pin and the parallel check of both release hosts.

## 0.3.2

- **Sidebar, straightened**: the Library and Categories rows now line up in one column instead of drifting toward the middle.
- **Browser icons, accurate**: the Chrome and Firefox icons in Settings are now the real brand marks.
- **Download detail window**: the figures (size, progress, speed) stand out from their labels, and the window opens hugging its content instead of leaving a large empty area.
- **Buttons, aligned**: the icons on Add Download and Clear finished now sit on the same line as their text.
- **Version info, correct**: the version shown for `udm.exe` in Windows now matches the release (it previously stayed at 0.2.0).

## 0.3.1

- **Handoff dialog, finished properly**: the browser-download confirmation dialog now sizes to its content, can be resized, and comes to the front when a download arrives.
- **A window for each download**: choosing Download opens a compact detail window for that download — progress, speed, and Pause / Resume / Cancel / Retry / Open Folder without going back to the main window.
- **Main window refresh**: a top toolbar puts Add Download and the task actions up front; the sidebar's Library and Categories sections collapse; icons are now vivid colour.
- **Tray**: left-clicking the tray icon opens the main window (the menu stays on right-click).
- **Settings, tidied**: browsers are grouped with their icon and status, fields are sized to their content, and the Chrome group explains the "Ask where to save each file" setting that can make Chrome show a Save As dialog before UDM receives a download.
- **Extension**: renamed to "Universal Download Manager"; its popup now lists only downloads that need attention.
- **Fixed**: UDM could exit silently on launch, and never show the confirmation dialog, when a browser handoff was still pending.

## 0.3.0

- **Categories in the main window**: the sidebar now shows the download categories with a count for each. Selecting a category filters the task list, combined with the status filter and search; Finished and Unfinished views are included.
- **Browser downloads ask first**: when the extension hands a download over, UDM now shows a confirmation dialog with the file name, size and source. Choose the folder and the category, then download now, add the download paused, or discard it. If the dialog expires unanswered, a notice in the main window keeps the handoff from being lost.

## 0.2.4

- **Update checks, fixed**: after a successful check, checking again no longer fails with a "manifest epoch" refusal. A check is now a pure read — repeating it gives the same answer, and "Already current" is reported correctly.
- **Updater rebuilt on the release hosts**: UDM now asks GitHub and GitLab for their latest release in parallel and takes the newest. An update is accepted only when the archive's SHA-256 matches the published `SHA256SUMS.txt` and every program file carries a valid UDM code signature.

## 0.2.3

- **Close to tray, fixed**: closing the window with "Close to tray" on now keeps UDM running in the tray; the app no longer exits when the window is hidden.
- **Minimize to tray, fixed**: minimizing with "Minimize to tray" on no longer brings the window straight back.
- **Settings from the command line**: `udm-cli settings set` now accepts `close_to_tray`, `minimize_to_tray`, `start_minimized` and `start_with_windows`.
- **Browser handoff, more reliable**: the extension cancels the browser's own download first, so Chrome's Save As dialog no longer blocks the handoff; a download the browser keeps is resumed in the browser instead of being dropped.
- **Tray**: **Check for Updates** now restores the main window before it starts checking, so the result is visible.
- **Alignment fixes**: the About page pills, the brand button icon and label, and the browser status dots in Settings are centred on their rows.
- **Tray menu follows the theme**: the tray menu is now dark when the app is dark, and light when the app is light.

## 0.2.2

- **Downloads survive stalls**: when one connection of a multi-part
  download stalls, UDM retries just that part instead of restarting
  the whole attempt, and the task row shows the retry while it
  happens. A download that previously could burn all its attempts on
  a few stalled connections and fail now recovers on its own.
- **Browser handoff, more reliable**: Chrome cancellations are
  confirmed before ownership moves, and a download the browser keeps
  is resumed in the browser on every exit path.
- **Firefox extension as an installable file**: the installer and the
  portable zip bundle the Firefox extension as a zip file in the
  `extension` folder — select that file under **Load Temporary
  Add-on**. All bundled zips now write their entry names portably,
  so the extension icon resolves in Firefox.
- **Tray**: a **Check for Updates** item joins the tray menu, and the
  About page's GitHub/GitLab links carry their brand marks.
- **Fixed**: the downloads popup could open straddling two monitors.
- **Fixed**: timeout errors said "timed out after 0s"; they now show
  the measured wait.

## 0.2.1

- **The browser extension ships with UDM**: the installer and the portable
  zip now carry the extension in the `extension` folder (`chrome` and
  `firefox` subfolders), and each release also attaches it as standalone
  zips. The install guides in Settings and the README were rewritten for
  the bundled layout.
- **About page, trimmed**: the real version, the author and license line,
  project links (GitHub, GitLab) and the data locations. The long texts
  moved out; they live in the README and the privacy document.
- **Data folder renamed**: the per-user data folder no longer uses the
  pre-release codename `quget`; existing installs are migrated to `udm`
  automatically on the first start, with all data (including update
  state) carried over.
- **User-Agent freshness**: a User-Agent still at the factory default now
  follows the current version instead of the version that first installed
  UDM; customized values are untouched.
- **Fixed**: the closing note in **Settings → Browser** could render
  clipped.
- **Fixed**: the Chrome extension mistook current Chrome for Firefox and
  called the wrong native host, so handoffs never connected. The
  extension's options page now shows the extension ID and points to
  registration in **Settings → Browser** instead of a terminal command.

## 0.2.0

- **Browser handoff, built in**: the installer and portable ZIP now ship
  `udm-host.exe`, and each browser is switched on from **Settings → Browser**
  (Chrome and Firefox). Load the extension manually (see the extension setup
  guide), flip the toggle, and downloads you start in the browser are handed
  to UDM; turn the toggle off and the browser keeps its own downloads.
  The Browser settings row shows when the browser last connected.
- **Automatic update checks**: UDM now checks for updates at startup and
  every 6 hours (on by default; **Settings → Enable update checks** turns
  them off). A staged update shows a badge on the tray icon. Applying an
  update is still always your explicit **Apply**.
- **Stronger update verification**: update manifests must pass stricter
  publisher and version checks before anything is staged, so a stale or
  substituted manifest is refused instead of offered.

## 0.1.0

First public release of Universal Download Manager for Windows 11 x64.

- **Usagi download engine**: segmented HTTP and HTTPS downloads over HTTP/1.1, HTTP/2 and
  HTTP/3 (QUIC), using HTTP/3 when available and falling back when the transport policy allows.
- **Careful resume**: synced checkpoints and representation checks reuse eligible partial data
  without mixing different versions of a file.
- **Optional checksums**: SHA-256, SHA-512, SHA-1, MD5 or BLAKE3, checked before a download
  completes.
- **Category routing** (off by default) places downloads into subfolders by file type.
- **Tray icon** with live totals and an active-downloads popup; closing the window keeps
  downloads running in the tray.
- **English and Vietnamese**, Dark/Light/Auto themes and accent colours.
- **Opt-in Start with Windows**, written only to the current user's Run key.
- **Browser handoff** for Chrome and Firefox through a local native messaging host. The host
  and extension are not bundled in this release yet; see docs/BUILD.md.
- **Per-user installer and portable ZIP**: no administrator rights, services or telemetry, and
  no update checks.
- Executables and installer are signed with the self-signed UDM code signing certificate.
