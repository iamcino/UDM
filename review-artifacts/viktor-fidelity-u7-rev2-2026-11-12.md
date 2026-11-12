# Viktor fidelity review — U7 privacy and docs rev.2

| | |
|---|---|
| Verdict | **U7 CONFIRM. 0 drifts.** |
| Date | 2026-11-12 |
| Reviewer | Viktor (paper reviewer). Rev.2 not edited. Nothing dispatched. The four governed documents were not edited. |
| Rev.2 | `u7-envelope-rev2.md` (worktree root; still a draft) |
| Prior verdict | `review-artifacts/viktor-fidelity-u7-draft-2026-11-12.md`, commit `f1d8220`, 5 drifts. On main as `99f016f`. |
| Authority | U2 design REV1 `review-artifacts/shen-u2-design-2026-11-09.md`, sections 1.3 and 4. Code at `5f08efd`: `crates/core/src/update_fetch.rs`, `update_manifest.rs`, `update_records.rs`, `update_apply.rs`, and the `udm-cli update` command in `crates/cli/src/main.rs`. |
| Landing | This note only, on `viktor/u7-review`. |

Rev.2 puts each corrected wording into the required content. The five product passages are complete. The one addition, the `update_apply.rs` startup-recovery comment, is a READY finding and is not an edit. Zero drifts. Rev.2 is dispatchable.

## Particular checks

### 1. Triggering

Passage (a) is the corrected triggering paragraph. The only wording change inside it is a semicolon where the corrected paragraph had a full stop, before `` `fetch` does not download those records ``. Same facts: no user-facing surface starts a flow; the only update command is `udm-cli update pin`; it prints the compiled publisher pin, the publisher public key, and the recovery pin; it opens no update socket; the GUI has no update control; `FetchSession::fetch`, `stage`, and `apply_staged` exist and nothing in `udm` or `udm-cli` calls them; tests call them; no polling and no idle update socket; rotation and revocation records are verified only from caller-supplied bytes, and no command passes them.

Checked against head. `UpdateCommand` is only `Pin` (`crates/cli/src/main.rs` lines 233–238 and 584–610). The GUI crate does not name the fetch, apply, or records modules. `about.slint` line 59 still says this build has no automatic update checks or bundled updater.

The About-view sentence that sat inside the corrected paragraph is not inside passage (a). It is the files-in-scope rule: `README.vi.md` and `about.slint` stay untouched, they remain true under this wording, and the envelope must not require an English sentence they would then contradict. That is the same constraint. The sentence "that file is out of scope" is an instruction to Shen, and the public-docs rule already forbids process language in PRIVACY.md. `README.vi.md` still says the app does not check for updates and has no in-app updater. Passage (a) does not tell those files to change.

README, all four places, carries the corrected position: no automatic or background checks, no graphical updater, the app does not check for or apply updates, `udm-cli update pin` only prints the compiled fingerprints, manual install remains how a user updates, and the text must not say a check or apply runs when the user asks. The four line anchors match the draft (feature table line 49, `## Updates` lines 137–140, FAQ lines 145–146, Known limits lines 191–192).

AGENTS.md section 7 is the corrected dated statement: the engine contains an authenticated updater (fetch, verify, stage, apply, rotation and revocation records); no GUI control and no CLI command other than `pin` invokes it; `pin` does not use the network; the privacy documents in this slice say that; user-facing check and apply remain a later package; do not write that user-enabled update checks are implemented. "No other part of AGENTS.md changes" was already the draft's scope. It does not widen section 7.

### 2. Destinations

Passage (b) is the corrected destinations paragraph, word for word. Caller-supplied origins, no built-in origin, no third slot, O2 order only when the caller follows it, in-memory preference after one success on the other origin, no caller in the running app, payload URLs from the signed manifest, the `sha256` query parameter stripped before the payload request, HTTPS redirects followed so a CDN can be contacted, non-HTTPS refused.

That is the code. `FetchSession` holds `[Origin; 2]` from the caller (`update_fetch.rs` lines 4–6 and 265–268). `open` does not embed a host. `preferred` is a session mutex, set on success (line 480), not written to disk. `archive_targets` (lines 844–885) drops the `sha256` parameter and refuses a non-HTTPS payload URL. `https_redirect_policy` (lines 790–798) follows an HTTPS redirect and refuses any other scheme. Design section 3 still names no origin.

### 3. What is sent

Passage (c) is the corrected what-is-sent paragraph, word for word. Built-in `udm/<version>` User-Agent, not the configurable download User-Agent. Production session uses the system HTTP proxy and does not read the download setting that turns it off. Nonce on manifest GETs only: 16 random bytes, hex, query key `nonce`, cache-buster. Payload requests omit it, and send `Range: bytes=N-` only when a partial file already has bytes. rustls with the OS trust store, HTTP/1.1 and HTTP/2 only, not the download engine's HTTP/3 path. The publisher pin is not a TLS root. No account, fingerprint, usage data, or telemetry.

`build_client` sets `DEFAULT_USER_AGENT` (`update_fetch.rs` lines 775–781; `lib.rs` lines 94–96). `FetchSession::open` passes `system_proxy: true` (lines 288–294). The only `get_buffered` call is the manifest GET with `interactive_nonce: true` (line 505). `download_archive` does not add a nonce (lines 605–613). `os_trust_config` offers `h2` and `http/1.1` only (line 772). The module comment (lines 26–27) keeps the pin out of the TLS roots.

### 4. Checks

Passage (d), through "Startup does not run updater recovery.", is the corrected checks paragraph, word for word. The order is the code's order. `verify_governed` (`update_manifest.rs` lines 390–474) refuses a revoked key and checks the signature before `accept_body`. `accept_body` (lines 491–530) then requires epoch strictly greater, manifest version strictly greater, installed version at or above `min_version`, and the window: not expired, at most 14 days (`MAX_VALIDITY_SECS`), `issued_at` at most one day ahead (`MAX_ISSUED_AHEAD_SECS`). `fetch_manifest` stores the epoch at `update_fetch.rs` line 537 and only then returns to `fetch_payload` (line 481). Nothing rolls that write back. The whole-archive hash is the `sha256` parameter taken off the signed URLs. `place_members` checks path, hash, and size in both directions. `stage` and the journal run only when called. No GUI or CLI call site does that. `recover_updater` is called from `update_apply_tests.rs` only.

The parenthetical after that sentence is the deliberate addition. Judgment below. It is an instruction to the author. It is not a sixth product claim, and the public-docs rule forbids copying it into PRIVACY.md. The sentence PRIVACY.md must carry is the one that precedes it: startup does not run updater recovery.

### 5. Local state

Passage (e) is the corrected local-state paragraph, word for word. Ordinary use creates none, because the GUI and CLI do not call the writers. The epoch file is JSON at `FetchInput.epoch_path` (`update_fetch.rs` lines 95–96), one field `last_seen_epoch`. Trust state is `updater-trust.json` on the install base (`update_apply.rs` lines 307–309): `%LOCALAPPDATA%\Programs\UDM`, or the portable executable directory (lines 257–259). The journal is a table in `udm.redb` on that same base (`db_file`, lines 282–285), not the application database under `%LOCALAPPDATA%\udm`. Staging, `updater-recovery.log`, and `.old` copies are on that base. The payload partial is `.u3-payload.partial` in the caller-supplied destination directory. None of it is uploaded. Deleting the application data directory does not delete the install base.

### Future paragraph, README position, AGENTS, lib.rs

The future-design paragraph is still PRIVACY.md lines 159–166. One sentence currently calls the updater, N2, and N3 design-only and not built, and the next sentence says N2/N3 stay measurement-gated. Rev.2 tells Shen to reword the updater clause only, so the document no longer speaks of the updater as future, and to leave the N2 and N3 sentences. That is the round-1 rule. `lib.rs` lines 59–61 still say N2 and N3 are not built. The success test is in the envelope: the updater clause stops being future; N2 and N3 stay.

README's position is the corrected ban: no check-on-request in any of the four places. The hard rule repeats it: no check-on-request, no GUI updater, no startup recovery.

AGENTS section 7 is the engine-implemented statement, with user-facing check and apply left as a later package. It does not say user-enabled update checks are implemented.

The lib.rs audit matches the checked note. Lines 21–23 stay: fetch only when a caller invokes it, no polling. The module table omits `update_records` while line 79 already declares the public module. The new row is specified as rotation and revocation records, verified from caller-supplied bytes, no network. That is `update_records.rs`: `accept_rotation` and `accept_revocation` take the bytes, and the module has no network import. The implemented list at lines 57–59 stops at `update_apply`; extending it to cover `update_records` does not touch the N2 and N3 sentences. Doc comments only. Adding the row changes no code token.

### The startup-recovery comment, recorded and not edited

`update_apply.rs` lines 26–27 say `recover_updater` runs at every startup before the UI. No production call site does that. Round 1 said the privacy paragraph must not repeat the comment. It did not put `update_apply.rs` in the four files section 1.3 names.

Rev.2 handles that the right way. Passage (d) requires the true sentence, "Startup does not run updater recovery.", and says PRIVACY.md must not repeat the comment. The gates require the discrepancy in the READY report. Out of scope lists the comment fix as a finding only. The diff-stat gate still requires that only the four files change, so the comment cannot be fixed inside this unit. The comment is a real discrepancy. Reporting it at READY, and not editing it, is the handling that keeps the slice inside section 1.3.

## What else the rewrite touched

The opening "central fact" says the engine contains a complete authenticated updater and that no user-facing surface invokes it. The next sentences say the GUI has no control, `pin` prints fingerprints and uses no network, and user-facing check and apply are a later package. "Complete" is that summary. The required passages do not use the word, and they are the text whose facts must survive. Passage (a) and passage (d) already say nothing in the app calls fetch, stage, or apply, and startup does not run recovery. The hard rule forbids promising those. The summary does not add a claim the passages contradict.

Draft v1's separate Ed25519 sentence is not a required paragraph anymore. Section 1.3 requires the documents to name the network activity that exists. Passages (a), (c), and (d) do that: signature against the keys trust state allows, a revoked key refused, the compiled pin printed by `pin`, the pin not a TLS root. Dropping the algorithm name does not hide a request and does not state a false one.

The described-state line names base `5f08efd` and version 0.1.0. Root `Cargo.toml` is still `version = "0.1.0"`. The doc commit that lands later is not a behaviour change.

The hide-list in the hard rules now names the caller-supplied origins, the CDN redirect, the production session's system proxy, the pre-payload epoch store, and the install-base locations. Those are the disclosures the five passages already require.

`udm-cli doctor` still prints "no update pings" (`main.rs` line 687). The envelope leaves that line alone. The snapshot strip list still removes `AGENTS.md`. The section 4 mock server stays out of scope with U8.

## Checked, and not a drift

- The About-view sentence moved from the triggering paragraph to the files-in-scope rule. The product facts in passage (a) are intact. `about.slint` and `README.vi.md` stay out of the four files and still agree with the rev.2 position.
- "Complete" in the central-fact sentence is bounded by the sentences under it and by passages (a) and (d). It is not a required word in the four documents.
- The N2 and N3 content shares its first sentence with the updater. The instruction to reword the updater clause only, and to keep N2 and N3 as not built, is the split round 1 required.
- The `update_records` row text is true of the module. Extending the implemented list does not mark N2 or N3 built.
- The startup-recovery parenthetical is author instruction, repeated in the gates and in out of scope. It does not belong in PRIVACY.md. Recording the comment at READY, and not editing `update_apply.rs`, is in scope for the report and out of scope for the diff.

## Verdict

**U7 CONFIRM. 0 drifts.** Rev.2 is dispatchable.
