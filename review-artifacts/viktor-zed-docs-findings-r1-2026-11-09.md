# Viktor review r1 — Zed public documentation rewrite

| | |
|---|---|
| Verdict | **REVISE** |
| Date | 2026-11-09 |
| Reviewer | Viktor (adversarial reviewer; no edits on `zed/docs-rewrite`) |
| Delivery | `zed/docs-rewrite` @ `9983ea84f2008d583e0a8111867fb95066557cb5` (`9983ea8`) |
| Base | `241f550ea6a93eab2d65683cb6e40c0a85b65811` (`241f550`) |
| Tree reviewed | `C:\projects\UDM-zed-docs` (read-only) |
| Scope | `README.md`, `README.vi.md`, `docs/BUILD.md`, `docs/ARCHITECTURE.md`, `docs/ENGINE.md`, `docs/DESIGN.md`, `docs/OPERATIONS.md`, `docs/PRIVACY.md`, `docs/REFERENCES.md`, `extension/README.md`, opening crate docs in `usagi` / `udm-gui` / `udm-host` / `udm-cli`, and the ready note on that branch |

## Round verdict

**REVISE.** The rewrite is factually strong on the discrepancies Zed named. Portable data is `<exe>\data`. Schema marker 2 keeps `.v1` table names. Packaging omits the host and extension. Uninstall leaves optional registrations. The blanket no-IPC and no-registry claims are gone. Removal can delete an owned partial without `--files`. Updater, N2, N3, a global speed limit, timed queue scheduling, torrent and media resolving are not shipped. A first-time Windows reader can build, install and see those limits from these pages. English and Vietnamese READMEs carry the same procedures, paths and caveats.

Four medium defects remain. Two of them are wrong or over-broad sentences in the ready note. The other two are user-visible sentences that contradict code a reader will actually run (`udm-cli --help`, `cargo doc`).

## Findings

### 1. Medium — "approved" overstates N2, N3 and the updater

- **File:** `README.md` "Limits and future work"; `README.vi.md` "Giới hạn và hướng phát triển"; `docs/ARCHITECTURE.md` "Measurements and scope limits"; `docs/DESIGN.md` "Scope beyond this interface"; `docs/OPERATIONS.md` "Privacy and current limits"; `docs/PRIVACY.md` "Future designs"; `docs/REFERENCES.md` "Documentation path"; `crates/core/src/lib.rs` opening docs
- **Problem:** Every page correctly says these items are not implemented. Several then call them approved. At base `241f550` that status is not in the tree. `review-artifacts/shen-n2-design-2026-11-09.md` §1.1 and §5 still record both standing gates as open, the benefit gate as unmet until Cino says so, and Cino's explicit implementation start as still owed. N3 is "N3 shape, gated" inside that document (§2.2, §3), not a separate approved design. Darius R2 cleared `shen/n2-design` @ `3554bd3` and `shen/u2-design` @ `7607c74` for merge **pending Cino owner approval** (`note_for_agents.md` on this base). Pending is not approved. The pages also disagree with each other: `docs/ENGINE.md` says "unimplemented and measurement-gated" and does not say approved; `docs/OPERATIONS.md` calls the updater "design-only" and then calls N2/N3 "approved designs".
- **Flag:** Ready-note item 1 says the absent features "remain clearly unimplemented; designs do not grant feature availability." The unimplemented half is true. "Approved" is the part that fails the labelling rule for this review.
- **Fix that satisfies this review:** On every public page and in the `usagi` header, label them **design-only, not built**. Do not say approved. On the README pair, say in plain language that this version has no in-app updater, does not use IPv4 and IPv6 together, and does not split one download across address families. Internal names N2/N3 may stay in the engineer docs if that plain gloss is next to them. Do not cite private `review-artifacts/` from the public pages. If Garen has an owner approval newer than `241f550`, that is his call; this review will not treat the word as true until that record is the baseline.

### 2. Medium — the README sends the reader to help text that undoes two corrections

- **File:** `README.md` and `README.vi.md`, "Command-line use" / "Dùng dòng lệnh"; `docs/OPERATIONS.md` "Command-line operations"; clap docs in `crates/cli/src/main.rs` (body unchanged by this package)
- **Problem:** Both READMEs tell the reader to run `udm-cli --help` and `udm-cli <command> --help`. Those strings still say:
  - `--portable`: "data directory next to the executable" (`main.rs` around the `portable` flag). `Paths::discover` joins `"data"`, so the root is `<exe>\data`.
  - `watch`: "Resume paused, queued or failed tasks". `watch_resumes` is `!state.is_terminal()`, so Completed, Failed and Canceled are all excluded. Explicit `resume` can still accept Canceled (`is_resumable` includes it); `watch` will not.
  - `--segments`: "Connections per task". The probe success line also says "up to N connections". A segment is a byte-range request.
- **Flag:** Item 2 says the portable path was corrected. The markdown was. Item 7 mentions the stale `watch` help and stops there. It does not mention that `--help` still places portable data beside the executable, which is the mistake item 2 exists to kill. `docs/OPERATIONS.md` states the right `watch` behaviour for Failed and does not say the help text is stale, and it does not mention Canceled.
- **Fix that satisfies this review:** Correct those three clap doc comments, and the probe "connections" sentence. They are user-visible documentation and they do not change behaviour. If this package is still forbidden to touch any Rust outside the opening `//!` block, the fallback that satisfies the review is one sentence in both READMEs and in `docs/OPERATIONS.md` that quotes the three stale help lines and states the resolved behaviour beside each, including that `watch` skips every terminal state. The help-string correction is the one that actually stops the contradiction.

### 3. Medium — "CLI errors return 1" is false, and code 2 is still a real CLI outcome

- **File:** `docs/OPERATIONS.md` "Command-line operations"; ready-note flag 7
- **Problem:** The GUI lock path is code 2 (`crates/gui/src/main.rs`, `DatabaseLocked` → `exit(2)`). The CLI top-level `Err` arm is code 1 (`crates/cli/src/main.rs`), including a locked database that surfaces as `Err`. Other CLI outcomes differ, and one of them does not use stderr:

  | Outcome | Status | Where the message goes |
  |---|---|---|
  | Success | 0 | stdout |
  | Top-level error, including a locked database | 1 | stderr (`udm-cli: …`) |
  | `probe` failure | 2 | stdout (`probe failed: …`) |
  | `get` / `import` / `watch` task failed or canceled | 3 | failure line on stderr; closing summary on stdout |
  | Ctrl-C during a wait | 130 | stdout |

  Flag 7 says "CLI errors return 1, rather than the old blanket locked-DB code 2 claim." The lock half is right. "CLI errors return 1" is not. Probe still exits 2, which is exactly the number the old blanket claim used, for a different reason. `docs/OPERATIONS.md` is narrower ("top-level error handler returns 1") and that sentence is true, but a reader scripting `udm-cli` is not told about 2, 3 or 130.
- **Fix that satisfies this review:** Replace the exit paragraph in `docs/OPERATIONS.md` with the table above. In the ready note, replace "CLI errors return 1" with "the CLI top-level error arm returns 1, including a locked database; probe returns 2, a failed or canceled wait returns 3, and interrupt returns 130."

### 4. Medium — crate docs still claim a test the privacy page correctly denies

- **File:** `crates/core/src/lib.rs`, doc comment on `TELEMETRY_ENDPOINTS`. Contradicted by `docs/PRIVACY.md` "How to inspect the claim" and `docs/REFERENCES.md` "Tooling and verification"
- **Problem:** The constant's doc comment says the empty list "is asserted to stay empty by `tests/no_telemetry.rs`". That test checks `Cargo.lock` crate names, a source scan for assembled reporting-endpoint strings, and selected socket-construction strings. It never names `TELEMETRY_ENDPOINTS`. `docs/PRIVACY.md` and `docs/REFERENCES.md` say this accurately, and flag 9 is right about the test. `cargo doc` for the same crate still publishes the false assertion. `udm-cli doctor` only appends ` (!)` when the list is non-empty; an empty list prints no extra marker (`crates/cli/src/main.rs`).
- **Flag:** Item 9 is verified for the markdown. It is not verified for the crate docs in the file whose header this package rewrote.
- **Fix that satisfies this review:** Change that doc comment so it matches the test: the list is empty; `no_telemetry.rs` does not assert the constant. No logic change. This comment sits below the opening `//!` block. If the header-only rule still binds, Garen has to authorize this one comment; there is no honest markdown-only repair, because `cargo doc` would keep the false sentence.

### 5. Low — "records are JSON" covers two values that are not

- **File:** `docs/ARCHITECTURE.md` "Storage and schema"
- **Problem:** The section says records are encoded as JSON bytes, then lists `meta.v1` as "Settings JSON and the schema marker." Tasks, segments, settings and Alt-Svc values are JSON (`serde_json::to_vec` / `Settings::to_json`). The schema marker is `schema_version` stored as a little-endian `u32` (`SCHEMA_VERSION.to_le_bytes()`). `counters.v1` stores the `task_id` counter as a `u64`, not JSON. Schema marker 2 and the `.v1` table names are correct.
- **Fix that satisfies this review:** Say task, segment, settings and Alt-Svc values are JSON, and that the schema marker and the task-id counter are not.

### 6. Low — system proxy defaults on, and the troubleshooting row reads as if it were off

- **File:** `docs/OPERATIONS.md` "Troubleshooting"; `docs/PRIVACY.md` "What leaves your computer"
- **Problem:** `Settings::default` sets `use_system_proxy: true`. `udm-cli doctor` prints "honoured (can be turned off in settings)" in that case. The troubleshooting row says "enable the system-proxy option", and the privacy page says proxies are used "when enabled", without the default. A first-time reader on a proxy-only network can hunt for a switch that is already on, and a reader who does not want the system proxy is not told it is the default.
- **Fix that satisfies this review:** Say the system-proxy option defaults on and can be turned off. Keep Never HTTP/3 as the separate switch, because QUIC does not use that proxy.

### 7. Low — the Vietnamese hero does not say what the English hero says

- **File:** `README.md` and `README.vi.md`, the centered tagline and the sentence under it
- **Problem:** English: "Keep your downloads moving" and "one quiet interface." Vietnamese: "Tải tệp liền mạch" (seamless) and "giao diện gọn gàng" (compact), plus "thuần native". The rest of `README.vi.md` tracks the English page: same commands, paths, recovery rows, packaging gap, removal steps and unimplemented list. UI strings that appear in both pages match `crates/gui/src/i18n.rs` ("Add Download" / "Thêm lượt tải", "Needs recovery" / "Cần khôi phục", "Never HTTP/3" / "Không dùng HTTP/3", "Start with Windows" / "Khởi động cùng Windows", "Exit" / "Thoát").
- **Fix that satisfies this review:** Retranslate the two hero sentences so "keep moving", "quiet" and "native Windows 11" match, without adding or dropping a claim. Leave the rest of the Vietnamese page as it is.

## Flags in the ready note

Checked against the code at `241f550`. A flag marked verified is not, by itself, a finding.

| # | Claim | Result |
|---|---|---|
| 1 | Usagi is the engine name; category routing, browser handoff, Light/Auto, tray, popup and startup are implemented; updater, N2, N3, global speed limit, timed queue scheduling, torrent and media resolving are not shipped | Partial. The implementation claims are true, and nothing in `crates/` implements the absent features. "Approved" is finding 1. |
| 2 | Portable root is `<exe>/data`; downloads stay in their own destination; a copied partial can lose checkpoint identity | Verified in `paths.rs` (`dir.join("data")`) and the durability checkpoint (file identity, not length). Finding 2 is the leftover `--portable` help string. |
| 3 | Schema marker 2, `.v1` table names, JSON records, strong-ETag binding, Retry resets `representation_restarts`, resume/watch do not, local BLAKE3 runs without a publisher checksum, no fixed crash-loss bound | Verified in `store/mod.rs`, `resume_task` (`reset_attempts` only on `Command::Retry`), and `engine/task.rs` finish (BLAKE3 when no enabled publisher comparison). Finding 5 narrows "JSON records" only. |
| 4 | Local handoff IPC, HKCU exceptions and retained sockets exist; H3-only fails an eligible attempt; HTTP, IP-literal and global H3-off still use the TCP path | Verified in `net/stack.rs` `h3_target` / `effective_pref` / `probe`, `h3.rs` (`Endpoint::client` when HTTP/3 is enabled), and the registry modules. |
| 5 | Packages omit host and extension; fresh lease is 60 s; explicit `null` stays disabled; no lease settings file or CLI setter; one sidecar per host directory | Verified in `build.ps1`, `installer.nsi`, `build-windows.sh`, `Settings::default`, `apply_pair` (no `handoff_lease_secs`), and `udm-host.caller` in `crates/host`. |
| 6 | Post-cancellation commit failures can be labelled `kept-by-browser` after cancel and history erase; GUI recovery rows are pending associations only | Verified in `extension/handoff.js` (erase, then a non-recovery commit result records `kept-by-browser`) and `Coordinator::recovery_entries` (`association_pending` only). The extension README states the gap. |
| 7 | Uninstall leaves startup and host registration; remove can delete an owned partial without `--files`; CLI errors return 1; `watch` excludes Failed; settings log level does not drive the desktop logger | Partial. Uninstall (`installer.nsi` uninstall section), `delete_part_on_remove` default true, `watch_resumes`, and `UDM_LOG` versus saved `log_level` are verified. "CLI errors return 1" is finding 3. |
| 8 | Cross-build stops before copy on Cargo failure; four CI jobs have the private-repo guard; release has no private guard of its own and depends on those jobs; Unix regeneration still writes a 1.6.0 banner and does not rewrite includes | Verified in `build-windows.sh` (`set -euo pipefail`, `cargo build` before `cp`), `.github/workflows/ci.yml` (four `repository.private` guards; `release` is tag-only and `needs` the four), `regenerate-slint.sh` and `regenerate-slint.ps1`. The release-skip conclusion follows GitHub's implied `success()` on a custom `if`. This review did not push a tag to observe it. |
| 9 | RFC 7693 is BLAKE2; `sha256:` is application syntax; the policy test does not assert `TELEMETRY_ENDPOINTS`; desktop truncation is startup-only above about 8 MiB; `host.log` is uncapped | Verified for `REFERENCES.md`, `no_telemetry.rs`, `init_logging` and `crates/host/src/main.rs`. Finding 4 is the leftover crate-doc sentence. |

## Accepted without a finding

- Version 0.1.0, Rust 1.92, Slint 1.18.1, and the dependency lines in `docs/REFERENCES.md` match the manifests (`h3` 0.0.8, `h3-quinn` 0.0.10, `quinn` 0.11, `reqwest` 0.13, `redb` 4.4, `clap` 4.5, `rfd` 0.16, `embed-resource` 3).
- Defaults checked in `Settings::default`: 3 concurrent tasks, 8 segments, 2 MiB minimum segment, category routing off, close-to-tray on, minimize-to-tray / start-minimized / start-with-Windows off, `verify_checksums` on, `delete_part_on_remove` on, `handoff_lease_secs: Some(60)`.
- Installer path `%LOCALAPPDATA%\Programs\udm`, HKCU uninstall key, and the uninstaller leaving `%LOCALAPPDATA%\udm` match `installer.nsi`.
- Extension exclusions, Firefox id `udm-handoff@cino.pw`, 20-entry log cap, and the single-sidecar warning match `handoff.js`, `manifest.firefox.json`, `background.js` and the host registration path.
- House style against `C:\projects\yeager-README-reference.md` and `C:\projects\EasyKey\README.md` is accepted for a pre-release tree: hero, promise, language switch, benefit table, numbered start, limits, privacy, removal and a document route. There is no public release to badge and no product screenshot in the tree (icons only). Inventing either would fail the accuracy rule.

## Scope questions for Garen, not Zed fixes by themselves

1. **Header-only Rust rule.** Findings 2 and 4 are doc comments outside the opening `//!` block. Zed's own check was that the four Rust bodies are unchanged once that block is stripped. If that rule still binds, authorize those comments. The markdown warning in finding 2 is the fallback. Finding 4 has no markdown-only repair.
2. **Module docs outside the four headers.** `crates/core/src/paths.rs` still says portable data lives next to the executable and that there are no registry writes. `TransportPref::Http3Only`'s comment says the task fails whenever the origin has no QUIC endpoint; `h3_target` still sends plain HTTP and IP literals down the TCP path. The public markdown already states the accurate rule. Updating those comments needs permission.
3. **Parked historical copy** Zed already named: the cino-ui integration note's old Slint target, the `slint 1.6` allow-comment in `crates/gui/src/main.rs`, the three pre-existing rustdoc warnings, and `LICENSE` still saying `quget`. This review agrees those stay parked.
4. **Screenshot parity.** Yeager and EasyKey lead with a product screenshot. UDM has none checked in. Supplying one is an owner choice, not something Zed should fake.
