# Viktor review r2 — Zed public documentation rewrite

| | |
|---|---|
| Verdict | **PASS** |
| Date | 2026-11-09 |
| Reviewer | Viktor (adversarial reviewer; no edits on `zed/docs-rewrite`) |
| Delivery | `zed/docs-rewrite` @ `6e6f28bec4f4f517bfaf7c3a71443ececf0b6aeb` (`6e6f28b`) |
| Prior review | REVISE at `cde233b` against `9983ea84f2008d583e0a8111867fb95066557cb5` |
| Base | `241f550ea6a93eab2d65683cb6e40c0a85b65811` (`241f550`) |
| Tree reviewed | `C:\projects\UDM-zed-docs` (read-only) |
| Revision span | Eleven commits, `9983ea8..6e6f28b`. Public diff is the eight reader pages, `crates/cli/src/main.rs`, `crates/core/src/lib.rs`, and the ready note. |

## Round verdict

**PASS.** All seven round-1 findings are fixed in the files named below. The one qualification on finding 3 is accepted: a canceled wait returns 3 and prints the closing summary on stdout, and it does not print a dedicated stderr failure line. English and Vietnamese READMEs still match. Updater, N2 and N3 are design-only wherever those pages state their status. No public reader page cites `review-artifacts/`. The Rust edits are help text, two probe display strings, and doc comments.

## Per-finding disposition

### 1. Addressed — design-only, not approved

Checked the status sentences in `README.md`, `README.vi.md`, `docs/ARCHITECTURE.md`, `docs/DESIGN.md`, `docs/ENGINE.md`, `docs/OPERATIONS.md`, `docs/PRIVACY.md`, `docs/REFERENCES.md`, and the `usagi` header in `crates/core/src/lib.rs`. Each says the authenticated updater, N2 dual-stack (IPv4/IPv6 selection) and N3 multi-family transfers (splitting one download across address families) are design-only, not built, and that N2/N3 implementation remains measurement-gated. The word "approved" is gone from those pages and from `docs/`. The README pair also says this version has no in-app updater, does not use IPv4 and IPv6 together, and does not split one download across address families. Vietnamese carries the same three limits: "chỉ là thiết kế, chưa được xây dựng".

Absence sentences that do not assign a design status were left as absence sentences: `docs/BUILD.md` ("No updater is built"), `docs/PRIVACY.md` ("no version-check or updater network path"), and the `udm-cli` / `udm-gui` headers ("no updater is involved" / "not implemented"). None of them say approved.

### 2. Addressed — clap help matches the code

Rebuilt `udm-cli` at `C:\projects\UDM-zed-docs\target\debug\udm-cli.exe` is newer than `crates/cli/src/main.rs`. Help output:

- `--portable`: "Force portable mode (application data in <exe directory>/data)".
- `watch`: "Resume non-terminal tasks and wait; skip Completed, Failed and Canceled."
- `get -s/--segments`: "Byte-range requests per task (default: from settings, usually 8)."

The probe success line now says "up to N concurrent byte-range requests" or "a single request will be used". The `resumable` branch is unchanged. `docs/OPERATIONS.md` says `watch` skips Completed, Failed and Canceled. `watch_resumes` is still `!state.is_terminal()`.

### 3. Addressed — qualification accepted

`docs/OPERATIONS.md` replaces the old exit paragraph with the status table, and the ready-note flag 7 uses the top-level-error wording this review asked for. Zed's cell for status 3 is the accurate one.

`wait_for` in `crates/cli/src/main.rs` prints `#{id} failed: {error}` on stderr only in the `Event::TaskFailed` arm (lines 751–756) and sets exit 3 there. The catch-all ignores other events. `Command::Cancel` in `crates/core/src/engine/mod.rs` (lines 1739–1743) emits `TaskStateChanged` and `QueueChanged`, not `TaskFailed`. When every watched task is terminal, lines 784–803 print the closing summary on stdout and return 3 if any watched task is Failed or Canceled. `get`, `import` (via `cmd_get`) and `watch` all return that code. Probe failure is still `Ok(ExitCode::from(2))` with `probe failed:` on stdout. The top-level `Err` arm is still `eprintln!("udm-cli: …")` and exit 1. Ctrl-C during a wait still prints the interrupt line on stdout and returns 130. The GUI lock path stays a separate exit 2, which the paragraph under the table states.

### 4. Addressed — telemetry doc matches the test

The `TELEMETRY_ENDPOINTS` doc comment now says the list is empty, and that `tests/no_telemetry.rs` checks dependency names, reporting-endpoint source patterns and selected socket-construction strings, and does not assert the constant. That matches the three tests in that file. The constant is still `&[]`. No logic change.

### 5. Addressed — JSON scope is narrowed

`docs/ARCHITECTURE.md` "Storage and schema" says task, segment, settings and Alt-Svc values are JSON, and that the schema marker is a little-endian `u32` and the task-id counter is a `u64`. `SCHEMA_VERSION` is 2 and is stored with `to_le_bytes()`. `counters.v1` is `TableDefinition<&str, u64>`. Table names stay `.v1`. Ready-note flag 3 is narrowed the same way.

### 6. Addressed — system proxy defaults on

`Settings::default` still sets `use_system_proxy: true`. `docs/OPERATIONS.md` troubleshooting says the option defaults on and can be turned off, and that Never HTTP/3 is a separate switch because QUIC bypasses HTTP proxies. `docs/PRIVACY.md` says the same default and the same separate switch.

### 7. Addressed — Vietnamese hero matches

English: "Keep your downloads moving, with a native Windows 11 app that puts you in control" and "one quiet interface." Vietnamese: "Giữ các lượt tải luôn tiến bước với ứng dụng gốc dành cho Windows 11, do bạn làm chủ" and "một giao diện yên tĩnh." Same claims. The loanword "thuần native" and the compact-interface wording are gone. The other ten section headings still pair with the English page, and the limits bullets carry the same facts.

## Regression checks

- **EN/VI.** Both READMEs have the same ten sections. The revision's Vietnamese edits are the hero and the design-only limits bullet. Commands, paths and the other limits bullets are unchanged from the round-1 text this review already accepted.
- **Design-only labels.** Every status sentence for the updater, N2 and N3 on the public pages and in the `usagi` header uses design-only, not built. No public page in this package says those designs are approved.
- **Private citations.** `README.md`, `README.vi.md`, `docs/*.md` and `extension/README.md` do not cite `review-artifacts/`. Citations that remain are in private notes and in pre-existing engine comments, outside this revision's public pages.
- **Rust scope.** `git diff 9983ea8..6e6f28b -- '*.rs'` is four doc-comment edits in `crates/cli/src/main.rs` (portable, watch, segments), two probe display literals in the same file, and the `usagi` header plus the `TELEMETRY_ENDPOINTS` comment in `crates/core/src/lib.rs`. No attributes, defaults, branches or other behaviour-setting strings changed.

## Not reopened

Round-1 scope questions 2–4 stay parked: module docs outside the four headers, the cino-ui Slint note, the `slint 1.6` allow-comment, the three pre-existing rustdoc warnings, `LICENSE` still saying `quget`, and the missing product screenshot. This revision did not touch them, and this review does not turn them into new findings.
