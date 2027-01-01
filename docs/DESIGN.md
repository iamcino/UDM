# UDM interface and product design

UDM should make a long download easy to start, easy to understand and safe
to leave running. The interface gives the files the space; transport and
recovery details appear when they help explain what is happening.


[Architecture](ARCHITECTURE.md) explains its Rust/Slint boundaries;
[Operations](OPERATIONS.md) is the user guide.

## Product principles

- **A utility earns its space.** No advertisements, promotional panels,
  account requirement or engagement prompts. The main content is the task list.
- **Privacy is the default.** No telemetry switch is needed because there
  is no telemetry implementation. Diagnostics remain local.
- **Stay within the user's account.** No service is required, and only an
  all-users install asks for an administrator. Startup and browser
  registration are disclosed.
- **Show evidence, not promises.** A protocol badge names the transport in
  use; a segment count is not presented as a physical connection count.
  Unknown information should not look like a measured zero.
- **Make background work predictable.** Closing, minimizing, starting hidden
  and starting with Windows are separate choices. A recovery record must
  remain visible without pretending it is a runnable task.

## Visual language

The interface uses Slint with the cino-ui components and theme
(the exact version is in `crates/gui/Cargo.toml`). Every window runs on the kit native frame:
rounded region corners, native caption/resize/Snap hit-tests, no DWM shadow.
Its quiet surfaces, source-list navigation and grouped settings draw from
the Apple HIG style shared by the project's companion apps, adapted to
Windows 11. It is not a claim that the app uses native Windows controls
for every element.

`crates/gui/ui/theme.slint` adapts UDM token names to
the kit `ui/theme.slint` in the pinned package. The shared theme owns surfaces, text,
spacing-related shapes and the **Inter** font. UDM owns table
geometry and supplies five accent choices with light-mode contrast
adjustments: blue, green, orange, pink and purple.

| Element | Design role |
|---|---|
| Window, rail and grouped surfaces | Separate navigation, content and controls through surface tone. |
| Accent | Primary actions, selection and active progress. |
| Semantic colours | Success, warning and failure, reinforced by text labels. |
| Thin linear progress | Communicate transfer progress without a large gauge. |
| Typography | Clear task names, quieter metadata, compact labels and units. |
| Rounded groups and controls | Follow shared theme radii rather than view-specific shapes. |

Dark, Light and Auto are implemented. Auto reads Windows' app colour
preference and resolves the same light/dark tokens; it is refreshed while
the application runs. The tray popover is its own borderless window with a
fixed dark surface; it is not a native menu and it does not follow the
Windows menu theme.

## Main window

The strip at the top holds the three pages (**Downloading**, **Completed**
and **Queues**), search and **Settings**; it is also the title bar. There is
no sidebar. Settings and About have a rail of their own pages.

Downloading opens with the speed of the last minute as a landscape
(`src/land.rs`): one band for each running file, as thick as the file is
fast, up to four files and one band for the rest. The band, the mark in front
of the file and its progress bar share a colour. The pointer names the file
and the second under it. With nothing running, the landscape folds away.
Beside the total speed is the link field with the one **Add** button; with
the field empty, Add opens the Add Download dialog. **More actions** has what
concerns the whole list. Files finished today close the list.

Completed groups files by day, with the categories as chips above. Commands
for chosen files float at the lower edge, only while files are chosen, and
nothing else moves. In a narrow window the time, then Size, move to the line
under the file name.

The details window draws the file as the parts it is fetched in, each filling
from its own start.

### Themes made of a material

Every theme takes its ground, keys and controls from the kit's `Material`.
`src/land_paint.rs` draws the landscape and the progress bars (`src/cinder.rs`
those of Cinder), `src/glyphs.rs` the icons and
`src/logo.rs` the rabbit. A material shows in how it is made and how
it answers, not in its colour alone:

| Theme | Landscape | Under the pointer or a press |
|---|---|---|
| Cinder | Layers of a banked fire, each evenly as hot as its place in the list says; white ash by day | Warms evenly at once and cools slowly; a press raises the heat |
| Porcelain | Cobalt waves under the glaze | A ring runs through the glaze |
| Glass | Clear sheets whose edge mirrors what lies above; drops that bend what is under them (`src/lens.rs`) | A drop follows the pointer, is drawn out by speed and melts into others; a press sends a ripple |
| Paper | Folded facets that cast shadows | The fold lifts, then settles |
| Ink | Brushed ridges with a wash below | Ink spreads and dries |
| Christmas | Rows of stitches with reindeer, firs and snowflakes knitted in | The wool gives and springs back |
| Tết | Coats of lacquer: cinnabar, gold leaf, eggshell, amber, each with a gold edge | The coat is polished away and the ones below come out in rings, then it closes |

The two themes of a season also have things that stand on the landscape
(`src/props.rs`). Christmas has felt and a string of lights (`src/noel.rs`), Tết
has inlay and a bough of yellow apricot (`src/tet.rs`). They show something
true: each finished file is a present under the tree, or a bánh chưng, and the
bulbs come on, or the buds open, with the progress of the running files.
Nothing moves by itself. Every thing stands where there are no words, checked by a test.

The picture is computed once a second, and at up to 30 frames a second only
while something moves. With "Animation effects"
off in Windows the last state shows at once, and
Windows contrast themes turn the materials off.

Only Cinder burns in the accent the person chose; the others bring their own
colour. The five accents are the five colours a fire has: coal (orange, the
one of a new install), strontium (red, saved as `pink`), copper (green), gas
(blue) and potassium (violet). The accent of Windows goes to the nearest.

A material also has a sound, made by the kit. `src/sound.rs` plays it for
notices and, if chosen, for presses, and only while a UDM window is in front.
Otherwise the Windows notification makes its own sound, so Do not disturb keeps
working.

The tray shows the rabbit of the theme. The icon of the program itself, on the
taskbar, in Explorer, in notices and in setup, is always the Cinder rabbit. See
[assets/logo](../crates/gui/assets/logo/README.md).

### Classic

The one theme without a material, for people who want a plain good tool. It
takes its finish from the kit (`Theme.classic`) and has a layout of its own in
`ui/views/classic.slint`: a side list with the kinds of file, the table, and a
panel with the chosen file. The table is the same `DownloadsView`, so keys,
selection and the right-click menu do not differ. `src/classic.rs` fills the
panel, and draws files as files from `assets/files`.

- It keeps an accent of its own (`classic_accent`), aqua at first. Aqua is light, so it carries dark words. A blue picked by hand is saved as `azure`, because 0.17.0 wrote `blue` for everybody. Cinder keeps its five fires.
- The button for a waiting update stands at the foot of the side list.
- With large text the size leaves the table; the panel still has it.
- A contrast theme takes the finish away and leaves the layout.
- Setup wears Porcelain for it, because the rabbit there works a material.
- The extension has no Classic yet and shows Porcelain.

Header and rows read one column struct and one alignment table, so they
cannot drift. Icon-only controls always carry a tooltip. A row has one
delete, **Move to Recycle Bin**; **Remove from List** keeps the file and
appears only as a labelled menu item.

Every accent-coloured surface derives from `Theme.accent` through
`UdmState` (`accent-fg`, `accent-hover`, `accent-soft`, `accent-border`,
`accent-ring`, `accent-hi`). Action and file-type hues do not follow the
accent.

Rows combine a filename-extension badge, a readable name and compact
transport/segment/checksum metadata. Actions are state-dependent. The
table supports row selection, bulk operations, a right-click menu and
resizable columns; double-clicking a completed row opens its file. A task
detail view exposes information that would make the table too dense.

The layout must remain usable at the supported minimum window size, at
normal and maximized sizes, and with bulk selection active. Clear finished
and row controls must remain visible and clickable. Long names, translated
labels and narrow columns need truncation or wrapping that preserves actions.

## Common tasks

| To… | Use… |
|---|---|
| Start a direct file download | Paste its URL at the top and press Enter. |
| Add several links or supply a checksum | Add with the URL field empty; one URL per line. |
| Choose a destination | The Add form's folder control. |
| Find or narrow the list | Search in the top strip, and the category chips on Completed. |
| Pause, resume, cancel or retry | Eligible row, context-menu or bulk actions. |
| Delete a finished file | Move to Recycle Bin in its row, or in the bar for chosen files. |
| Drop a task but keep its file | Remove from List in the row menu or the bar for chosen files. |
| Inspect one task | Its detail view. |
| Open a finished file or its folder | The task's available file/folder actions. |
| Change appearance or background behaviour | Settings. |
| Glance at ongoing work | Right-click the tray icon. |

State labels accompany colour: active work uses the accent, paused/recovery
uses warning, completed uses success and failed uses danger. Unknown-size
progress remains indeterminate. Errors are visible through row/detail
information and transient feedback; they do not disappear into a console
that the desktop user cannot see.

## Tray, popup and lifecycle

The tray tooltip reads `UDM - Universal Download Manager`. A left click
opens the main window; a right click opens or closes the popover beside the icon. It shows a totals line and at
most five rows for downloads that are queued, probing, downloading,
verifying or paused (name, speed, time remaining, and pause, resume or
open-folder when that action is valid), plus an "and N more" line when
more than five match, then **Open UDM** and **Quit**. When an update is offered, the
line reads "Update available". Escape, the close control,
or losing focus hides it. It does not open by itself when a download starts.
There is no native tray menu, so
pause-all is not a tray command.

| Setting | Default | Meaning |
|---|---|---|
| Close to tray | On | Closing hides the window and keeps the app running. |
| Minimize to tray | Off | Minimizing can hide the window to the tray. |
| Start minimized | Off | Launch with the main window hidden. |
| Start with Windows | Off | Register a per-user HKCU Run entry. |

**Quit** in the tray popover always quits. Startup settings explain the registry
write; the UI reads actual registry presence when showing the toggle and
warns about an executable under Temp or Downloads. Startup synchronization
uses the current executable path, so a moved portable copy can update its
entry on a later launch.

## Categories and browser recovery

Category routing is a destination policy, not a separate category library
of its own. It is off by default. When enabled, eligible new tasks use
filename suffixes to select a subfolder. The preview and engine share the
classification code; already-locked tasks are not moved when settings change.

Browser handoff has its own ownership boundary: prepare must be durable
before browser cancellation, and commit follows confirmed cancellation.
An unresolved committed task association appears as **Needs recovery** in
the All list. These rows are read-only and filterable, with no engine
selection or action capabilities. The warning label describes uncertainty;
it must not imply that clicking Retry will repair it.

The extension also presents recovery outcomes, including an expired commit.
That extension status is broader than the GUI's pending-association rows.
The UI must not promise that every interrupted handoff produces a GUI row
or that the browser still has the file after cancellation.

## Language and verification

English and Vietnamese are implemented through the GUI's Rust strings and
Slint translation boundary. Protocol diagnostics can remain verbatim; task
IDs, category IDs and physical folder names do not change with language.
Popup text is supplied independently from Rust rather than assuming the main
window's translation callback exists on another window instance.

For a UI change, compile both Slint paths and inspect screenshots with
completed, active, paused, failed and recovery data. Check both themes,
long English/Vietnamese labels, resizing, selection and unobscured controls.
Compilation alone cannot establish that the layout is readable.

## Scope beyond this interface

The Queues page creates, renames, orders and schedules download queues; its
tab counts the files that wait. The computer is not woken for a
schedule. Batch download, clipboard
review, the category editor, column settings and the detail window are
shipped, and so are streams (HLS, DASH): a link to a playlist shows its
qualities as chips in Add download and in the browser handoff. Torrents are
not. Downloads use IPv4 and IPv6 paths together when both answer and
no proxy routes the address; otherwise the ordinary path runs. The updater is a shipped Apply flow,
not a silent install.
