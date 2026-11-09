# Viktor review r1 — Zed public documentation rewrite

| | |
|---|---|
| Verdict | **REVISE** |
| Date | 2026-11-09 |
| Reviewer | Viktor (adversarial reviewer; no edits on `zed/docs-rewrite`) |
| Delivery | `zed/docs-rewrite` @ `9983ea84f2008d583e0a8111867fb95066557cb5` (`9983ea8`) |
| Base | `241f550ea6a93eab2d65683cb6e40c0a85b65811` (`241f550`), read from `C:\projects\UDM` `main` |
| Tree reviewed | `C:\projects\UDM-zed-docs` (read-only) |
| Scope | `README.md`, `README.vi.md`, `docs/BUILD.md`, `docs/ARCHITECTURE.md`, `docs/ENGINE.md`, `docs/DESIGN.md`, `docs/OPERATIONS.md`, `docs/PRIVACY.md`, `docs/REFERENCES.md`, `extension/README.md`, opening crate docs in `usagi` / `udm-gui` / `udm-host` / `udm-cli`, and the ready note in that branch's `note_for_agents.md` |

## Round verdict

**REVISE.** The rewrite is factually strong on the discrepancies Zed named: portable data is `data\` beside the executable, schema marker 2 keeps `.v1` table names, packaging omits the host and extension, uninstall leaves optional registrations, the blanket no-IPC and no-registry claims are gone, removal can delete an owned partial without `--files`, and updater / N2 / N3 / speed limit / queue scheduling / torrent / media resolving stay labelled unimplemented. English and Vietnamese READMEs carry the same facts. A first-time Windows reader can build, install and see the product limits from these pages.

Three medium defects still mislead that reader, or mislead the next agent who trusts the ready note. They are listed below. The style match with the Yeager and EasyKey READMEs is accepted for a pre-release tree: hero, promise, language switch, benefit table, numbered start, limits, privacy, removal and a document route. There is no release to badge and no screenshot set in `docs/`, so missing shields and pictures are not a finding.

Gateway task `20261109T100327-54fa17` returned `ERROR: no such item` for this seat. `gw inbox` printed one 2026-11-08 handover line and then the SSH session stalled. The review used the coordinator brief plus the delivery tree. That access gap is a scope note for Garen, not a Zed defect.

## Findings

### 1. Medium — CLI exit status is still the wrong story

- **File:** `docs/OPERATIONS.md`, section "Command-line operations"; ready note flag 7 in `note_for_agents.md` on `9983ea8`
- **Problem:** `docs/OPERATIONS.md` says command failures are reported on stderr with a nonzero status, and that the CLI top-level handler returns 1, including for a locked database. The GUI lock path is accurately code 2 (`crates/gui/src/main.rs`, `DatabaseLocked` → `exit(2)`). The CLI top-level `Err` arm is accurately code 1 (`crates/cli/src/main.rs`, `ExitCode::from(1)`). Other CLI outcomes are different, and one of them does not use stderr:

  | Outcome | Status | Where the message goes |
  |---|---|---|
  | `probe` failure | 2 | stdout (`println!("  probe failed: …")`) |
  | `get` / `import` / `watch` task failed or canceled | 3 | the failure line is stderr; the closing summary is stdout |
  | Ctrl-C / interrupt during a wait | 130 | stdout |
  | Top-level error, including a locked database | 1 | stderr |

  Flag 7 says "CLI errors return 1". That sentence is false for probe, failed downloads and interrupt. Probe's code 2 is the sharp case: the ready note presents code 2 as the old locked-database claim that was removed, while probe still exits 2 for a failed probe.

- **Fix that satisfies this review:** In `docs/OPERATIONS.md`, replace the two-sentence exit paragraph with the table above (0 for success). In the ready note, replace "CLI errors return 1" with "the CLI top-level error arm returns 1, including a locked database; probe returns 2, a failed or canceled wait returns 3, and interrupt returns 130."

### 2. Medium — the README sends the reader to help text that undoes two corrections

- **File:** `README.md` and `README.vi.md`, section "Command-line use" / "Dùng dòng lệnh"; `crates/cli/src/main.rs` clap docs (unchanged body)
- **Problem:** Both READMEs tell the reader to run `udm-cli --help` and `udm-cli <command> --help`. Those strings still say:

  - `--portable`: "data directory next to the executable"
  - `watch`: "Resume paused, queued or failed tasks"
  - `--segments`: "Connections per task"

  The rewritten pages are right on all three: portable application data is `<exe>\data` (`Paths::discover` joins `"data"`), `watch_resumes` is `!state.is_terminal()` so Failed and Canceled are excluded, and a segment is a byte-range request. Flag 7 mentions the stale `watch` help and stops there. It does not mention that `--help` still places portable data beside the executable, which is the discrepancy flag 2 says was corrected. A reader who follows the README's own next step gets the old path and the old watch rule.

- **Fix that satisfies this review:** Correct those three clap doc comments. They are user-visible documentation and they do not change behaviour. If this package is still forbidden to touch any Rust outside the opening `//!` block, the minimum fix is one sentence in both READMEs and in `docs/OPERATIONS.md` that quotes the three stale help lines and states the resolved behaviour beside each. The help-string correction is the one that actually satisfies the review; the warning is the fallback that stays inside a markdown-only rule.

### 3. Medium — crate docs still claim a test that the privacy page correctly says does not exist

- **File:** `crates/core/src/lib.rs`, doc comment on `TELEMETRY_ENDPOINTS`; contradicted by `docs/PRIVACY.md` "How to inspect the claim" and `docs/REFERENCES.md` "Tooling and verification"
- **Problem:** The constant's doc comment says the empty list "is asserted to stay empty by `tests/no_telemetry.rs`". That test checks `Cargo.lock` crate names, a source scan for assembled `metrics.udm`-style strings, and three socket-construction strings under `crates/gui/src` and `crates/core/src/store`. It never names `TELEMETRY_ENDPOINTS`. `docs/PRIVACY.md` and `docs/REFERENCES.md` say this accurately, and flag 9 is right about the test. `cargo doc` for the same crate still publishes the false assertion. The comment sits in the file whose opening header this package rewrote.

- **Fix that satisfies this review:** Change that doc comment so it matches the test: the list is empty; `no_telemetry.rs` does not assert the constant; `udm-cli doctor` only prints a marker when the list is non-empty. No logic change.

### 4. Low — "records are JSON" covers two values that are not JSON

- **File:** `docs/ARCHITECTURE.md`, section "Storage and schema"
- **Problem:** The section says records are encoded as JSON bytes, then lists `meta.v1` as "Settings JSON and the schema marker." Settings, tasks, segments and Alt-Svc values are JSON (`serde_json::to_vec` / `Settings::to_json`). The schema marker is `schema_version` stored as a little-endian `u32` (`SCHEMA_VERSION.to_le_bytes()`). `counters.v1` stores the `task_id` counter as a `u64`, not JSON. The schema-marker-2 and `.v1`-table-name claims are correct.
- **Fix that satisfies this review:** Say task, segment, settings and Alt-Svc values are JSON, and that the schema marker and the task-id counter are not.

## Flags in the ready note

Checked against `241f550`. A flag marked verified is not a finding.

| # | Claim | Result |
|---|---|---|
| 1 | Usagi is the engine name; category routing, browser handoff, Light/Auto, tray, popup and startup are implemented; updater, N2, N3, global speed limit, timed queue scheduling, torrent and media resolving are not shipped | Verified. Each public page that mentions the absent items labels them design-only or unimplemented. No torrent, speed-limit or updater implementation in `crates/`. |
| 2 | Portable root is `<exe>/data`; downloads stay in their own destination; a copied partial can lose checkpoint identity | Verified in `paths.rs` (`dir.join("data")`) and the durability checkpoint rules. See finding 2 for the leftover `--portable` help string. |
| 3 | Schema marker 2, `.v1` table names, JSON records, strong-ETag binding, Retry resets `representation_restarts`, resume/watch do not, local BLAKE3 runs without a publisher checksum, no fixed crash-loss bound | Verified in `store/mod.rs`, `engine/mod.rs` `resume_task` (`reset_attempts` only on `Command::Retry`), and `engine/task.rs` `finish` (BLAKE3 when no enabled publisher comparison). Finding 4 narrows "JSON records" only. |
| 4 | Local handoff IPC, HKCU exceptions and retained sockets exist; H3-only fails an eligible attempt; HTTP, IP-literal and global H3-off still use the TCP path | Verified in `net/stack.rs` `h3_target` / `effective_pref` / `probe`, `h3.rs` endpoint bind, and the registry modules. |
| 5 | Packages omit host and extension; fresh lease is 60 s; explicit `null` stays disabled; no lease settings file or CLI setter; one sidecar per host directory | Verified in `packaging/windows/build.ps1`, `installer.nsi`, `cross/build-windows.sh`, `Settings::default`, `apply_pair` (no `handoff_lease_secs`), and `udm-host.caller` overwrite in `crates/host/src/reg.rs`. |
| 6 | Post-cancellation commit failures can be labelled `kept-by-browser` after cancel and history erase; GUI recovery rows are pending committed associations only | Verified in `extension/handoff.js` (erase, then a non-recovery commit result records `kept-by-browser`) and `state.rs` (`recovery:` rows only when `library == 0`, all action flags false). The extension README states the gap. |
| 7 | Uninstall leaves startup and host registration; remove can delete an owned partial without `--files`; CLI errors return 1; `watch` excludes Failed; settings log level does not drive the desktop logger | Partial. Uninstall, removal (`delete_part_on_remove` default true), `watch_resumes`, and `UDM_LOG` versus saved `log_level` are verified. "CLI errors return 1" is finding 1. |
| 8 | Cross-build stops before copy on Cargo failure; four CI jobs have the private-repo guard; release has no private guard of its own and depends on those jobs; Unix regeneration still writes a 1.6.0 banner and does not rewrite includes | Verified in `build-windows.sh` (`set -euo pipefail`, `cargo build` before `cp`), `.github/workflows/ci.yml` (four `repository.private` guards; `release` is `startsWith(github.ref, 'refs/tags/v')` and `needs` the four), `regenerate-slint.sh` and `regenerate-slint.ps1`. The release-skip conclusion follows GitHub's implied `success()` on a custom `if`. This review did not push a tag to observe it. |
| 9 | RFC 7693 is BLAKE2; `sha256:` is application syntax; the policy test does not assert `TELEMETRY_ENDPOINTS`; desktop truncation is startup-only above about 8 MiB; `host.log` is uncapped | Verified in `REFERENCES.md`, `no_telemetry.rs`, `init_logging` and `crates/host/src/main.rs` `log`. Finding 3 is the leftover crate-doc sentence. |

## Accepted without a finding

- Version 0.1.0, Rust 1.92, Slint 1.18.1, and the dependency lines in `docs/REFERENCES.md` match the manifests (`h3` 0.0.8, `h3-quinn` 0.0.10, `quinn` 0.11, `reqwest` 0.13, `redb` 4.4, `clap` 4.5, `rfd` 0.16, `embed-resource` 3).
- UI names used in the READMEs match `i18n.rs`: "Add Download" / "Thêm lượt tải", "Needs recovery" / "Cần khôi phục", "Never HTTP/3" / "Không dùng HTTP/3", "Start with Windows" / "Khởi động cùng Windows", tray "Exit" / "Thoát".
- Defaults checked in `Settings::default`: 3 concurrent tasks, 8 segments, 2 MiB minimum segment, category routing off, close-to-tray on, minimize-to-tray / start-minimized / start-with-Windows off, `verify_checksums` on, `delete_part_on_remove` on, `handoff_lease_secs: Some(60)`.
- Installer path `%LOCALAPPDATA%\Programs\udm`, HKCU uninstall key, and the uninstaller leaving `%LOCALAPPDATA%\udm` match `installer.nsi`.
- Extension exclusions, Firefox id `udm-handoff@cino.pw`, 20-entry log cap, and the single-sidecar warning match `handoff.js`, `manifest.firefox.json`, `background.js` and `reg.rs`.
- `README.vi.md` tracks `README.md` section for section, including the unimplemented-feature list and the packaging omission. Links from the Vietnamese page into the English docs use the English anchors.

## Scope questions for Garen, not Zed fixes by themselves

1. **Header-only Rust rule.** Findings 2 and 3 are doc comments outside the opening `//!` block. Zed's own check was that the four Rust bodies are unchanged once that block is stripped. If that rule still binds, authorize those comments explicitly. The markdown warning in finding 2 is the fallback; finding 3 has no honest markdown-only repair, because `cargo doc` would keep the false sentence.
2. **`crates/core/src/paths.rs` module docs** still say portable data lives next to the executable and that there are no registry writes. `TransportPref::Http3Only`'s comment says the task fails whenever the origin has no QUIC endpoint; `h3_target` still sends plain HTTP and IP literals down the TCP path. Those files were outside the four headers. The public markdown already states the accurate rule. Updating the module docs is a doc-comment fix, and it needs permission.
3. **Parked historical copy** Zed already named: the cino-ui integration note's old Slint target, the `slint 1.6` allow-comment in `crates/gui/src/main.rs`, the three pre-existing rustdoc warnings, and `LICENSE` still saying `quget`. This review agrees those stay parked.
4. **Gateway brief.** This seat could not read task `20261109T100327-54fa17`. If that body added review criteria beyond the coordinator message, they were not applied here.
