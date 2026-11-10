# Viktor rebuttal — Zed extension packaging groundwork

| | |
|---|---|
| Verdict | **PASS** |
| Date | 2026-11-10 |
| Reviewer | Viktor (reviewer seat; no edits on `zed/extension-packaging-groundwork`) |
| Delivery | `zed/extension-packaging-groundwork` @ `2af3f4a35081efa39cc0e0a6619210ea6b6a733c` (`2af3f4a`) |
| Base checked | `bcdb55fbab2d3f91fb72c1e5ceb4b0145b863bc4` (`bcdb55f`) |
| Tree read | `C:\projects\UDM-ext` at `2af3f4a`. Source blobs for `build.ps1`, `crates/host/src/main.rs`, and `extension/handoff.js` match `bcdb55f`. The branch diff is the groundwork artifact, `note_for_agents.md`, and `PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md`. |
| Artifact | `review-artifacts/zed-extension-packaging-groundwork-2026-11-10.md` |
| Docs re-read | Chrome native messaging, Mozilla native messaging, and Edge native messaging, 2026-11-10 |

## Verdict

**PASS.** The groundwork may be cited as the packaging and registration audit of `bcdb55f`. It states what `build.ps1` builds, what the NSIS script installs and removes, what the host CLI actually registers, how each browser finds a host, where the extension source and manifests are, what the ID routes cost, and how a real-browser G4 run has to be built. The distribution-route question is an owner question. No route is selected.

The Zed branch was not modified. No installer, browser, or build was run for this rebuttal. The groundwork's own NOT RUN record stands.

## What holds

### Build and NSIS

`packaging/windows/build.ps1` takes release/debug (release default), `SkipInstaller`, `NoSlintCompile`, `Sign`, and `PfxPath` (lines 12–24). Version is the first `version = "..."` line in the workspace `Cargo.toml` (script line 31; workspace package version `0.1.0` at `Cargo.toml:6`). The cargo invocation is one `cargo build` of `-p udm-gui -p udm-cli` (lines 40 and 43). It passes no `--target`, `--locked`, or `--offline`. Output is `target\release` or `target\debug` (lines 41 and 44). `crates/host` is a workspace member (`Cargo.toml:3`) with binary `udm-host` (`crates/host/Cargo.toml:8–10`) and is not in that package list.

The staged set is `udm.exe`, `udm-cli.exe`, `LICENSE.txt`, `PRIVACY.md`, `CINO-UI-LICENSE.txt`, and `BE-VIETNAM-PRO-OFL.txt` (lines 48–53). `Sign` calls `Sign-File` on the two executables (lines 60–63). The helper forwards `PfxPath` and sets ProjectName `UDM` (lines 55–58). `tools/signing/sign.ps1` pins the certificate (lines 28–32), checks a supplied PFX against that pin (lines 45–59), signs with SHA256 and an RFC 3161 timestamp with retries (lines 68–82), and runs `verify.ps1` (line 90). NSIS runs from `packaging/windows` with `/DVERSION` (lines 66–71), then the setup exe is signed when `Sign` is set (lines 72–75). The portable zip is rebuilt from `%TEMP%\udm-portable`, adds `udm.portable`, and contains those six files (lines 78–90). It contains no host and no extension.

`tools/release-gitlab.ps1` calls `build.ps1` (lines 196–200), checks that the setup and zip exist (lines 207–208), verifies `udm.exe`, `udm-cli.exe`, and the setup (lines 217–219), and verifies every `*.exe` found inside the zip (lines 222–225). An exe that is absent from the zip never enters that loop. The release note says the browser extension host is not packaged (lines 243–244). `packaging/windows/package-review.ps1` builds and hashes `udm.exe` and `udm-cli.exe` only (lines 19, 30–34, 46–54). `packaging/cross/build-windows.sh` builds and copies those two binaries and zips them with the same text files (lines 29–38, 40–44).

`packaging/windows/installer.nsi` is per-user: `RequestExecutionLevel user`, `InstallDir` `$LOCALAPPDATA\Programs\udm`, Directory page, no component page (lines 26–27, 37–38). One required section, `SectionIn RO` (lines 49–50). Installed payload is the GUI, the CLI, and the four text files (lines 54–59), plus shortcuts (lines 62–65), the HKCU uninstall key (lines 67–87), and `uninstall.exe` (line 89). The comment at line 53 is not an action. Uninstall deletes shortcuts, that uninstall key, the enumerated files, and an empty `$INSTDIR` (lines 92–107). The user-data note is lines 109–110. The script does not call `udm-host`, does not write a Native Messaging key, and does not touch `HKCU\...\Run`.

`crates/gui/src/startup.rs` writes the value name `UDM` (lines 29–30). `sync` stores a quoted executable path and appends `--minimized` when asked, or deletes that value (lines 71–107). It does not delete the Run key.

### Host CLI and registration

`crates/host/src/main.rs` sends every non-empty argument vector to `reg::run` and enters `bridge` only when the vector is empty (lines 33–37). `reg::run` accepts `--register <browser> <extension-id>` (3 arguments) or `--unregister <browser>` (2 arguments) and returns 2 otherwise (lines 92–103). `describe` accepts `chrome` and `firefox` only (lines 32–49). An Edge or Chromium label fails `describe` and the register path returns 2 (lines 107–110). The id check rejects empty, `/`, `\`, space, and `"` (line 112).

Register order is data-root discovery, current executable, handoff directory, `host-manifest-<browser>.json`, HKCU default value, `udm-host.caller`, then `callers.json` (lines 116–166). A failure returns 1 after the writes that already happened. There is no rollback. A new id for the same browser is pushed beside the old caller (lines 159–162); the old caller is not removed. The sidecar write replaces the file (lines 147–151).

Generated JSON matches `manifest_json` (lines 56–68): `type` `stdio`, Chrome `allowed_origins` of `chrome-extension://<id>/` with the trailing slash, Firefox `allowed_extensions` of the id argument. Host names are `pw.cino.udm.handoff.chrome` and `pw.cino.udm.handoff.firefox`. Registry keys are `Software\Google\Chrome\NativeMessagingHosts\pw.cino.udm.handoff.chrome` and `Software\Mozilla\NativeMessagingHosts\pw.cino.udm.handoff.firefox` (lines 36–46).

`set_host_key` uses `RegCreateKeyExW` on `HKEY_CURRENT_USER` with `KEY_WRITE` and no WOW64 flag, then `RegSetValueExW` of a null value name, `REG_SZ`, UTF-16 (lines 226–254). `delete_host_key` uses `RegDeleteTreeW` and treats error 2 as success (lines 259–267). Non-Windows register and unregister return `Unsupported` (lines 272–288).

Unregister deletes the host key first, drops every caller whose text starts with `<browser>:`, and removes the sidecar only when its text starts with that prefix (lines 175–203). `write_callers` errors are ignored. `Paths::discover` failure after a successful key delete still reaches the success print and returns 0 (lines 187–203). The manifest file is left in place. The delete does not read the key's current path before removing it.

`handoff_boot.rs` reads `callers.json` once, and only starts the pipe when the lease is `Some(secs)` with `secs > 0` and the list is non-empty (lines 28–38). The list copied into `CoordinatorConfig` is that snapshot (lines 56–59). A later register or unregister is invisible until the next GUI start.

The bridge reads `udm-host.caller` and does not read an origin from the request (lines 60–69 and 85–91). `handle` discovers paths, reads `pairing.key`, connects `pipe_name()`, pairs with that sidecar caller, and forwards the request (lines 78–123). Failure answers `unavailable`. `bridge` reads and writes framed JSON and returns on a bad frame (lines 126–140). The host crate has no engine open and no redb open. `Paths::discover` still sets `db_file` through `migrate_legacy_db`, which can rename `quget.redb` to `udm.redb` (`paths.rs:85`, `231–240`). The groundwork's split between "does not open the engine DB" and "can touch the legacy filename" matches that code.

`pipe_name` is `\\.\pipe\udm.handoff.<SID>` (`handoff_pipe.rs:363–365`). The DACL is the current user and `SY`, and the pipe mode includes `PIPE_REJECT_REMOTE_CLIENTS` (lines 371 and 392–395). Frames are little-endian `u32` JSON, capped at 1 MiB (lines 46–77). Dispatch accepts wire `v` of 1 only (lines 100–102). `pair` sends the secret and caller and does not negotiate a version (lines 235–246). The module comment records no per-frame read timeout (lines 20–25). One pipe name per SID means two data roots under one user share the endpoint. That part of the G4 harness rule is required by this code.

Portable detection looks at the running executable's directory (`paths.rs:61–71` and `145–154`). A host living in a different directory from `udm.exe` resolves a different root when the portable marker or `UDM_DATA_DIR` differs. Manifests under `<data>\handoff\` follow that root (`reg.rs:131–136`).

### Browser mechanics

Checked against the three primary pages the groundwork names.

Chrome's page: the first argument is the caller origin, `chrome-extension://[ID]/`, and Windows adds `--parent-window=`. Lookup queries the 32-bit registry view, then the 64-bit view. The HKCU key shape matches `reg.rs`. `allowed_origins` has no wildcard. Combined with `main.rs:33–37` and `reg.rs:92–103`, a real Chrome `connectNative` reaches usage and status 2. The empty-argument bridge is a different entry.

Mozilla's page: the process receives the app-manifest path and, since Firefox 55, the add-on id from `browser_specific_settings`. The manifest field is `allowed_extensions`, an add-on id, and the Windows key is `Software\Mozilla\NativeMessagingHosts\<name>` under HKCU or HKLM. The same argument dispatch returns 2 for that pair. The groundwork's "source-proven, not a reproduced browser run" label matches the evidence: the argv shapes are the published protocol, and this rebuttal did not launch a browser.

Edge's page: search is HKCU Edge, then HKCU Chromium, then HKCU Chrome, and only then the HKLM views, 32-bit before 64-bit in each hive. A Chrome HKCU registration is therefore visible to Edge when Edge has no key of its own. The page also says a shared manifest must list every store id, because only the first manifest found is read. The groundwork states that fallback and refuses it as a substitute for an explicit Edge key, an Edge caller, and a tested Edge id. The proposed Edge and Chromium key names are labelled proposed. `describe` does not implement them.

### Extension source

`extension/manifest.json` and `extension/manifest.firefox.json` are each one line. Both are MV3, version `0.1.0`, permissions `downloads`, `nativeMessaging`, and `storage`. Neither file has `host_permissions`, `cookies`, or `update_url`. Chrome's background is `service_worker` `background.js` and has no `key`. Firefox's background scripts are `handoff.js` then `background.js`, with gecko id `udm-handoff@cino.pw` and `strict_min_version` `115.0`.

`options.js:18–22` prints `udm-host --register <firefox|chrome> <runtime.id>`. It does not run that command. `background.js:21` picks `H.HOST_NAMES.firefox` when `globalThis.browser` is set, otherwise the Chrome host name from `handoff.js:29–32`, and `connectNative` is lines 101–106. `downloads.onCreated` is lines 111–125. Defaults are enabled unless `enabled === false`, and exclusions default to an empty array (`background.js:27–33`). `isEligible` requires `http:` or `https:`, an in-progress item, and no matching exclusion (`handoff.js:55–82`). `buildIntent` sends GET, the final or original URL, the browser download id, and filename and size hints (`handoff.js:90–100`).

`handoff.js:231` calls `fx.abort`. The `fx` object in `background.js:62–99` has `pause`, `resume`, `cancel`, `erase`, and `record`. The throw leaves the `!cancelled` block and lands in the `catch` at lines 257–263, which calls `client.abort`, resumes the item, and returns `kept-by-browser` without `fx.record`. After a confirmed cancel, line 235 erases the browser item before commit. A commit that is neither `committed` nor `recovery-required` is then recorded as `kept-by-browser` (lines 237–256). That is the reporting bug the groundwork describes. `HandoffReply.task_ref` is the decimal engine id (`handoff.rs:218` and `230`), so the E2E field name matches the wire.

`commit` persists the committed record before `materialize` (`handoff.rs:689–692`). `materialize` looks up the `handoff_tx` marker before adding (`handoff.rs:528–544`). `EngineAdapter::add_handoff_task` calls `engine.add` with that marker (`handoff.rs:404–414`). The GUI task rows come from `engine.snapshot()` (`state.rs:868–900`).

`crates/host/Cargo.toml:3` hardcodes `0.1.0`. The extension versions are their own `0.1.0` strings. `build.ps1` versions the setup from the workspace line. Those three can drift independently. Wire `v` is checked on dispatch and is not a semantic-version handshake.

### ID routes and the owner question

Registration stores the id the operator passes. It does not install an extension. The installer sections above do not install one either. A wrong id fails the browser allow-list or `caller_allowed` (`handoff_pipe.rs:182–188`). The route table keeps store, self-hosted CRX, listed AMO, unlisted signed XPI, unpacked Chrome, and temporary Firefox as separate rows, with update and key-loss failure modes on each row, and it states that the costs are estimates without a fee or a review-time number.

Decision 1 asks which of Chrome Web Store, listed Firefox AMO, signed unlisted Firefox XPI, and developer-only distribution the owner authorizes, and asks whether Edge Add-ons is a separate route. The CRX row stays in the table. The same decision sentence says ordinary unmanaged Windows Chrome cannot use self-hosted CRX without enterprise policy, and that policy is outside this package. That is an argued exclusion inside the question, not a route marked chosen. Decisions 2 through 7 are separate questions (account and key custody, simultaneous browsers, installer versus first-run versus manual registration, data-root inventory, uninstall cleanup, version window). Each recommendation is labelled as a recommendation. P6 still requires an explicit owner instruction before submit or publish. Nothing in Part B is authorized implementation.

### G4 E2E design

`review-artifacts/darius-review-g4-2026-11-09.md` lines 25–214 are the source gates, the SHA-256 check of the extension files, and the Rust suite. The loss sentence at lines 220–222 is wider than `handoff.js:235–263`. The groundwork is right to keep browser E2E at NOT RUN and to keep that sentence out of the E2E evidence.

The proposed harness follows the code constraints: fix the argument dispatch before any browser claim; one registration at a time until launch identity is validated; shared `UDM_DATA_DIR` on the GUI and on the browser process that spawns the host; stop other coordinators for the same SID; Chrome id from a pinned public `key`, compared to `runtime.id` before register; Firefox id from `gecko.id`, not the `moz-extension` origin; a real `downloads.onCreated` from a slow loopback response; proof through host arguments, journal, marker, GUI row, hash, and a reviewed screenshot; the negative cases include wrong id, stale registry, unconfirmed cancel, and replay. Store publication stays outside the run. The design does not treat a stdin harness as the closing test. That is the right bar for this defect.

## Precision for later citation

These do not change the verdict.

The sentence that the cross-build "does the same" as `package-review.ps1` covers the GUI-and-CLI-only inventory. `build-windows.sh` does not hash the binaries. The hash loop is `package-review.ps1:46–54`.

The Firefox JSON sample under "exact generated manifest forms" uses `udm-handoff@cino.pw`. That string is the extension's gecko id. `manifest_json` writes the id argument (`reg.rs:66`). The Chrome sample's `REAL_ID` is the same kind of placeholder.

The sidecar rule is the identity of the no-argument bridge. A current Chrome or Firefox launch exits in `reg::run` before `read_caller`. Forwarding Chrome traffic under a Firefox sidecar is the failure mode of a multi-browser package once arguments are accepted and the sidecar is still the only caller. Both defects are in the tree. They are sequential, and the groundwork already orders the launch fix first (A5 step 4, package P1 before a multi-browser claim).

`installer.nsi` lines 12–13 still name `target\x86_64-pc-windows-msvc\release`. The `File` statements read `..\..\dist\` for the two executables (lines 54–55) and the repo tree for the four text files (lines 56–59). `build.ps1` fills `dist` from `target\release` or `target\debug` before `makensis`. The audit's account of the section matches the `File` statements.

The id check's "quote" is the double-quote character at `reg.rs:112`. A single quote is accepted. That is still not a Chrome id or a Gecko id grammar.

## Out of scope

No production code was changed. The author branch was not modified. This rebuttal does not choose a distribution route, does not authorize P1–P7, and does not treat the groundwork as packaging or E2E readiness.
