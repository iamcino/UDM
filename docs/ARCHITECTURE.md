# UDM architecture

UDM separates download work from presentation. **Usagi**, packaged as
`usagi` in `crates/core`, owns transfers, task state and persistence. The
desktop app and CLI are front-ends; the browser host bridges a deliberately
narrow local handoff protocol.

Read [Engine](ENGINE.md) for transfer safety, [Design](DESIGN.md) for the
interface, and [Build](BUILD.md) for toolchains and generated UI code.

## Components and boundaries

| Component | Responsibility |
|---|---|
| `crates/core` - `usagi` | Engine API, queue admission, segment workers, transports, byte budgets, hashes, category routing, redb storage, handoff coordinator and pipe protocol. |
| `crates/gui` - package `udm-gui`, binary `UDM` (`UDM.exe`) | Slint window, task/detail views, settings, tray popover, startup registration and coordinator boot. |
| `crates/cli` - package `udm-cli`, binary `UDM-cli` | Standalone downloads, probes, imports, task operations, queue commands, settings, update commands and diagnostics. |
| `crates/host` - package `udm-host`, binary `UDM-host` | Browser Native Messaging framing, local pipe forwarding and explicit per-user registration commands. |
| `extension/` | Chrome/Firefox download interception, exclusions, local options and handoff presentation. |
| `packaging/` | Windows resources, installer, build scripts and verification campaigns. |

GUI, CLI and host depend on `usagi`; the core does not depend on a front-end.
The GUI owns an `Arc<Engine>`. The host is a separate process launched by
the browser, not a service or a second engine instance.

```text
Browser extension ── Native Messaging ── UDM-host
                                             │ paired per-user named pipe
                                             ▼
UDM.exe (Slint + tray) ── Engine API   handoff Coordinator
        │                                    │ EngineAdapter
        └────────────────┬───────────────────┘
                         ▼
                     Usagi engine ◄── UDM-cli (when DB is free)
                         │
            ┌────────────┼─────────────┐
            ▼            ▼             ▼
       HTTP stack     redb store    download files
     H3 / H2 / H1.1   udm.redb      .udm.part → final
```

The coordinator journal is a separate local JSON file, not a redb table.
The host and GUI must resolve the same data root for pairing and recovery.

## Execution and ownership

The engine runs a Tokio multi-thread runtime and a supervisor that admits
queued work up to `max_concurrent_tasks`. Each admitted task drives its
segment workers. Pause, cancel, retry and removal pass through engine
lifecycle handling; revoking an attempt and draining its workers matters
before files or ownership can be released.

Each run has a generation. File claims, progress mutations, persistence and
finalization check that generation, so an old worker cannot publish into a
new attempt. Persistence also uses an epoch and a shared save lock to keep
task records and segment coverage from different moments out of one commit.
Generation counters are runtime fences, not restart recovery proofs.

The Slint event loop runs on the main thread. `src/state.rs` connects
callbacks to engine actions and refreshes snapshots every 150 ms. A slower
2 s refresh handles auxiliary information such as storage and Auto theme
resolution. Tray summaries are throttled to at least 900 ms and updated
only when their composed text changes. Network transfers run outside the
UI event loop; snapshots are shared state reads, not a second task database.

Engine events provide local feedback such as failure toasts. They are not
an analytics stream. The GUI installs a panic hook that writes diagnostics
and a backtrace to its local log, because release builds have no console.

## UI contract

`crates/gui/ui/app.slint` declares the main window properties and callbacks.
`model.slint` defines row data; `state.rs` maps engine snapshots to it and
implements actions, selection, detail presentation and filtering. The tray,
startup and handoff boot modules own their platform-specific responsibilities.
The popup has its own Slint window and receives its translated data from Rust.

Rows carry action capability flags derived from engine state. The list can
show a record without making it actionable: coordinator recovery rows use
`recovery:<tx>` keys, which do not parse as numeric engine task IDs. They
appear only in **All**, respect the text filter and expose no engine actions.
They are not an additional `TaskState` variant.

Appearance tokens bridge UDM's `ui/theme.slint` to the cino-ui theme
(the exact version is in `crates/gui/Cargo.toml`; every window runs on the
kit native frame).
Dark and Light are explicit choices; Auto resolves Windows' app colour
preference. Generated Rust is derived at build time from the .slint sources into
`OUT_DIR`; there is no checked-in generated file to keep in sync. See
[Build](BUILD.md#slint-ui-generation).

## Storage and schema

`Store` opens `udm.redb` exclusively.

**Single-owner invariant:** exactly one process owns a data directory at a time, and that owner is the foundation of checkpoint integrity - one writer holds the file handle from verify to rename, so no second process can interleave writes into a half-checkpointed download. The GUI and the CLI therefore do not open the same data directory concurrently; this is a guarantee the design makes, not a limitation it apologizes for. A future CLI-to-GUI command channel keeps the invariant intact: the running GUI stays the sole owner and the CLI becomes a client of its per-user pipe. **The schema marker is 5.** Table names
retain their `.v1` suffix; that suffix is not the database schema version.
Task, segment, settings and Alt-Svc values are encoded as JSON bytes by the
in-repository codecs. The schema marker is a little-endian `u32`, and the
task-id counter is a `u64`; neither is JSON.

| Table | Key | Stored information |
|---|---|---|
| `tasks.v1` | Task ID (`u64`) | Task identity/state, paths, remote metadata, hash data, route state, representation binding, checkpoint, finalize intent and optional handoff marker. |
| `segments.v1` | Task ID (`u64`) | Segment indices, inclusive ranges, contiguous completed bytes and EOF/finished flags. |
| `meta.v1` | String | Settings JSON and the schema marker. |
| `counters.v1` | String | Next task ID. |
| `alt_svc.v1` | Origin string | Learned HTTP/3 service, expiry and failure state. |
| `handoff_markers.v1` | String | Browser transaction id to the engine task id. |
| `ui_preferences.v1` | String | Column layout and other presentation preferences. The engine does not read them. |
| `queues.v1` | Queue id (`u64`; key 0 is the directory) | Managed-queue directory and each queue's name, cap and admission flag. |
| `queue_members.v1` | Task id (`u64`) | Which queue a task belongs to, its order, and why it is held. |
| `run_ledger.v1` | Intent revision (`u64`; key 0 is the high-water) | Start, stop and retry intents and how far each one got. |
| `speed_policies.v1` | `"current"` | Optional app, queue and per-file byte budgets. Absent means no budget. |

Opening an older database keeps its task rows and writes schema marker 5,
creating the managed-queue tables empty. Managed queues stay off until the
first queue is created. A schema newer than 5 is refused, so an older
build cannot open a store that a newer schema has upgraded. Keep a backup before upgrading
if you might go back. Schema 5 does not rename the `.v1` tables.

Progress crosses several boundaries: received bytes, buffered writes, flushed
coverage and durable coverage are different facts. Before storing a progress
checkpoint, Usagi synchronizes the held partial-file handle and binds the
snapshot to file identity. The periodic progress commit is durable (default
`persist_interval_ms = 1000`); minor intermediate saves may be non-durable.
The interval is a target cadence, not an upper bound on bytes lost or time
to checkpoint under disk failure or load.

Recovery trusts a valid checkpoint, its matching file identity and coverage,
then revalidates the remote representation before reuse. File length alone
does not prove valid segment content. Finalization uses a durable intent
because filesystem rename and database completion cannot be one atomic
transaction. Startup reconciles these intents before recovering interrupted
active tasks as **Paused**. See [Engine](ENGINE.md) for the full sequence.

## Browser handoff

`integration.rs` implements a serialized coordinator; `integration_pipe.rs` supplies
versioned JSON framing and the Windows per-user named-pipe boundary. The
host uses a pairing secret and the registered caller identity, then forwards
requests. Its stdout is reserved for Native Messaging frames.

The GUI starts the coordinator only when a positive handoff lease and a
nonempty registered caller list exist. Fresh settings default to 60 seconds;
an explicitly stored `null` remains disabled. Registration remains the
opt-in gate. No companion background service starts UDM on the host's behalf.

1. **Prepare** validates and durably records the intent before acknowledging.
2. The extension confirms cancellation of the browser download.
3. **Commit** durably records the commitment before associating an engine task.
4. A persisted `handoff_tx` marker lets recovery find an already-created task
   instead of creating a duplicate when association recording was interrupted.

`handoff/records.json` stores the coordinator records; `callers.json` is the
allow-list, `pairing.key` is replaced at each coordinator start, and
`host.log` contains coarse local host diagnostics. Pending committed
associations surface through `Coordinator::recovery_entries()` as **Needs
recovery** rows. Expiry before commitment does not authorize an automatic
download; extension-side recovery presentation and GUI pending-association
rows cover different predicates. See [extension details](../extension/README.md).

## Filesystem and Windows integration

`Paths::discover()` resolves application data to `%LOCALAPPDATA%\UDM`, or
`data\` beside the executable in portable mode. `UDM_DATA_DIR` overrides the
data root; `UDM_DOWNLOAD_DIR` controls the default download destination.
The selected download directory holds both partial and completed files.
A lowercase `udm` store and the older `quget` directory are renamed to
`UDM` on first start. Both `UDM.portable` and `udm.portable` select portable
mode. The installed programs live under
`%PROGRAMFILES%\UDM` (all users) or `%LOCALAPPDATA%\Programs\UDM` (one user).

The application runs as the current user. The disclosed Windows registry
exceptions are the installer's uninstall entry, explicit Native Messaging
host registration, and the optional `UDM` HKCU Run startup value. Auto theme
reads the Windows app-mode preference. An
all-users install also writes HKLM: its uninstall entry and, when a browser is
turned on, the host registration, each after an administrator prompt. There
are no services or scheduled tasks. Startup registration is synchronized
from the saved setting when UDM starts, including its current executable path.

The database lock still excludes a second GUI or CLI engine on the same data
root. Browser handoff IPC does not turn the CLI into a remote control client.

## Measurements and scope limits

Task and aggregate speeds, byte counters, request lifetimes and protocol
connection gauges have distinct meanings. HTTP/2 and HTTP/3 multiplex
requests; segment counts cannot stand in for physical connection counts.
The current HTTP/1.1 and HTTP/2 pools do not expose the needed census, so
`EngineConnections` is **Unavailable**, not zero or a derived H3 subtotal.
All instrumentation is local; there is no metric export.

Managed queues are on after the first queue is made, on the Queues page or with
`UDM-cli queue create`, which also creates Main. Schedules live in the
`schedules.v1` table and are evaluated by `engine::queue_run`. The transport's
byte budget is inactive until a `speed_policies.v1` row enables a cap. The
queue-level retry policy is a library module with no caller in the download
loop. Torrents are
absent. Streams (HLS, DASH) are resolved by the engine's `media` module and
saved as one file; see [Engine](ENGINE.md#streams-hls-and-dash). The authenticated updater is built into the app and
the CLI. Downloads use IPv4 and IPv6 paths together when both answer
and no proxy routes the address; otherwise the ordinary path runs.
