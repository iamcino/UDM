# Viktor fidelity review — U7 privacy and docs draft (not issued)

| | |
|---|---|
| Verdict | **U7 REVISE. 5 drifts.** |
| Date | 2026-11-12 |
| Reviewer | Viktor (paper reviewer). Draft not edited. Nothing dispatched. |
| Draft | `u7-envelope-draft.md` (worktree root; still a draft) |
| Authority | U2 design REV1 `review-artifacts/shen-u2-design-2026-11-09.md`, sections 1.3 and 4. Code at `5f08efd`: `crates/core/src/update_fetch.rs`, `update_manifest.rs`, `update_records.rs`, `update_apply.rs`, and the `udm-cli update` command in `crates/cli/src/main.rs`. |
| Landing | This note only, on `viktor/u7-review`. The four governed documents were not edited. |

The comparison is statement by statement. A sentence the envelope requires the four documents to carry has to be true of the code at head. A behaviour the code has, and that section 1.3 requires the privacy text to name, has to be in the required content. House process that adds no design rule is not a drift.

## Surfaces that can start an update flow

At head, none.

The only update-related user command is `udm-cli update pin` (`crates/cli/src/main.rs` lines 233–238 and 584–610). It prints the compiled publisher pin, the publisher public key, and the recovery pin. The crate comment at lines 6–8 says it downloads, stages, and installs nothing. It does not call `FetchSession`.

The engine functions that would fetch or apply, if a caller invoked them, are `FetchSession::fetch` (`update_fetch.rs` line 472), `stage`, `apply_staged`, and `apply_staged_with_trust` (`update_apply.rs`). `FetchSession::fetch` is called from `update_fetch_tests.rs` only. `apply_staged` and `recover_updater` are called from `update_apply_tests.rs` only. The GUI crate does not reference those modules. The About view still says this build has no automatic update checks and no bundled updater (`crates/gui/ui/views/about.slint` line 59).

Design section 2.2 names a GUI control, "Check for Updates", and `udm-cli update check`. Neither exists. Section 3 leaves the update UI as a later package. Section 1.3 requires the documents to say what network activity exists now, not what that later package would add.

There is no polling loop, no background timer, and no startup call that opens an update socket. That half of the triggering sentence is true. The half that names the user surfaces is not.

## Lines that hold

- The unit is documentation and doc comments in the four files section 1.3 names: `docs/PRIVACY.md`, `README.md`, `AGENTS.md` section 7, and `crates/core/src/lib.rs`. No behaviour change. A claim the code cannot support stays a finding. That matches section 1.3 and the section 4 sentence that Darius reviews the docs against the code at head.
- The stale sentences are where the draft says they are. PRIVACY.md line 31 says there is no version-check or updater network path. The described-state line (lines 7–8) names commit `241f550` and source version 0.1.0. Root `Cargo.toml` is still `version = "0.1.0"`. Pointing that line at base `5f08efd` with no version bump is honest. The future-design paragraph is at lines 159–166.
- README.md line 49 (feature table), lines 137–140 (`## Updates`), lines 145–146 (FAQ), and lines 191–192 (`## Known limits`, the "no in-app updater" item) are the four places. AGENTS.md section 7 is the paragraph at line 98, and the future-feature sentence is in it. The snapshot strip list in `tools/publish-gitlab-snapshot.ps1` already removes `AGENTS.md`. This unit does not need to change that list.
- An authenticated verifier exists in the engine. Manifests are Ed25519-signed. The publisher pin is compiled in. The recovery pin verifies revocation records and does not sign manifests (`update_records.rs` lines 1–8; `update_fetch.rs` lines 12–14). Rotation and revocation records exist. `fetch` does not download them: the caller passes the bytes to `accept_rotation_record` and `accept_revocation_record`.
- `FetchSession` takes exactly two HTTPS manifest URLs from the caller and refuses any other scheme (`update_fetch.rs` lines 4–6 and 74–79). There is no third origin slot. Manifest requests add a `nonce` query parameter (`with_nonce`, lines 826–833). Payload download can send `Range: bytes=N-` when a partial file already has bytes (`download_archive`, lines 605–613). No account, machine fingerprint, or usage counter is added to those requests.
- The checks the draft does name are real: signature, epoch monotonicity, the validity window, the whole-archive SHA-256, and each extracted file against the manifest (`update_manifest.rs` `accept_body`; `update_fetch.rs` `fetch_payload` and `place_members`). Staging and the rollback journal exist in `update_apply.rs`. They are not invoked by the app. Drift 4 is the missing checks and the epoch write, not these.
- `lib.rs` lines 21–23 are accurate and should stay: fetch runs only when a caller invokes it, and there is no polling. The module table omits `update_records`, and the implemented-list at lines 57–59 stops at `update_apply`. There is no sentence that says rotation is unimplemented. The draft's audit instruction already names the module table and that list, so Shen is pointed at the omission. That instruction is not a drift.
- The gates can be run on Windows: `cargo fmt --all -- --check`, and `cargo test --workspace` (doc tests included). The consistency sweep and the four-file diff stat are checks on the diff, not extra builds. Section 4's mock server and fault injection stay with U8, which the draft leaves out of scope. The header's "section 4" is the docs-against-code sentence, not the harness.

## Drifts

### 1. The triggering sentence names user surfaces that do not start an update flow

> Triggering: update activity happens ONLY when the user explicitly invokes the update flow through the surfaces that exist in code (the `udm-cli update` commands and the engine entry points they call). There is no automatic check, no polling, no background timer, and no update socket is opened while the application is idle.

> rewrite to: no automatic or background checks; an authenticated check and apply exists and runs only when the user asks.

> state precisely what exists: engine and CLI authenticated updates on user request; no graphical in-app updater surface, if that is what the code shows at head.

> The sentence recording user-enabled update checks as a requested future feature, not implemented yet, is replaced with a dated implemented statement

The idle half is true. Nothing in the GUI or the CLI constructs a `FetchSession`, and nothing polls. The parenthetical is not true. `udm-cli update` has one subcommand, `pin`, and it does not call the fetch or apply functions. There is no `udm-cli update check` and no apply command. The About view has no check control. Design section 2.2's button and CLI check were not built; section 3 left that UI for a later package.

"An authenticated check and apply exists and runs only when the user asks" overstates the product. The functions exist in the engine. No user-facing surface calls them. Tests do. Replacing the AGENTS.md sentence with a bare "implemented" statement would record the same overstatement. The feature-table line and the FAQ are told to agree with that rewrite, so the false sentence would be copied into all four README places.

`README.vi.md` and `about.slint` are outside the four files, and design 1.3 does not name them. They still say there is no update check and no bundled updater. That remains true. This unit must not require an English sentence those files would then contradict.

Corrected wording:

> Triggering: at head, no user-facing surface starts an update flow. The only update command is `udm-cli update pin`. It prints the compiled publisher pin, the publisher public key, and the recovery pin. It opens no update socket and does not download, stage, or install. The GUI has no update control. The About view still says this build has no automatic update checks and no bundled updater; that file is out of scope and that sentence stays true. The engine contains `FetchSession::fetch`, `stage`, and `apply_staged`. Nothing in `udm` or `udm-cli` calls them. Tests call them. There is no automatic check, no polling, no background timer, and the running application opens no update socket while idle. Rotation and revocation records are verified only when a caller passes the bytes. `fetch` does not download those records, and no command passes them.

> README, all four places, in the document's own voice: no automatic or background update checks, and no graphical updater. The app does not check for or apply updates. `udm-cli update pin` only prints the compiled fingerprints. Manual install from the release pages remains how a user updates. Do not write that a check or apply runs when the user asks.

> AGENTS.md section 7, dated 2026-11-12: the engine contains an authenticated updater (fetch, verify, stage, apply, rotation and revocation records). No GUI control and no CLI command other than `udm-cli update pin` invokes it, and `pin` does not use the network. The privacy documents in this slice say that. User-facing check and apply remain a later package. Do not write that user-enabled update checks are implemented.

### 2. "No other host" is stronger than the fetch code, and the two origins are not compiled in

> Destinations: exactly the two configured release origins — the GitHub (`iamcino/udm`) and GitLab (`cino-group/udm`) release assets decided at O2 — over HTTPS only. No other host is contacted for updates.

`FetchSession` holds two manifest URLs supplied by the caller (`update_fetch.rs` lines 4–6 and 265–268). The comment says GitHub then GitLab when the caller follows the O2 order, and "there is no built-in origin". No production caller passes those URLs. The strings are not the fetch targets in the binary.

Payload URLs come from the signed manifest. Each must be HTTPS. The `sha256` query parameter is removed before the GET (`archive_targets`, lines 844–885). An HTTPS redirect is followed, up to ten (`https_redirect_policy`, lines 790–798). A release asset on the host's CDN is another host, and the code contacts it. Design section 3 named no origin. O2 is the caller's order, not an allowlist inside the client. The U3 review already kept the non-HTTPS refusal and dropped a ban on hosts outside the two sites, because the asset lives on the CDN.

Corrected wording:

> Destinations: the fetch session takes exactly two HTTPS manifest URLs from its caller. It has no built-in origin and no third slot. When a caller follows the O2 order, those URLs are the GitHub (`iamcino/udm`) and GitLab (`cino-group/udm`) release manifests, GitHub first; after one success on the other origin, that origin is tried first for the rest of that session, in memory only. The running app has no caller, so ordinary use contacts neither host. Payload URLs are the HTTPS URLs in the signed manifest, not a compiled host list. The `sha256` query parameter is stripped before the payload request. HTTPS redirects are followed, so a release CDN can be contacted. A non-HTTPS manifest URL, payload URL, or redirect is refused.

### 3. The update client does not use the configurable download User-Agent, and it always uses the system proxy

> The User-Agent is the same configurable one used for downloads.

`build_client` sets `.user_agent(DEFAULT_USER_AGENT)` (`update_fetch.rs` lines 775–781). `DEFAULT_USER_AGENT` is `udm/` plus the crate version (`lib.rs` lines 94–96). Downloads use `Settings.user_agent`, which the user can change (`config.rs` line 129 and the `user_agent` setting). The update client never reads that setting. The two match only while the setting is left at the default.

`FetchSession::open` builds the client with `system_proxy: true` (`update_fetch.rs` lines 288–294 and 782–784). It does not read `Settings.use_system_proxy`. Turning the download proxy setting off does not turn it off for an update fetch. The draft's "what is sent" list does not say this. A system proxy is another host that sees the manifest URL, including the nonce.

The same client is a separate reqwest client. `os_trust_config` offers ALPN `h2` and `http/1.1` only (line 772). Update fetches do not use the download engine's HTTP/3 path. The publisher pin is not a TLS root (lines 26–27).

Every manifest GET inside `fetch` passes `interactive_nonce: true` (`fetch_manifest`, line 505). There is no second fetch that omits the nonce. The nonce is 16 random bytes, hex-encoded, query key `nonce`, and it replaces any `nonce` already on the URL (lines 65 and 818–833). Payload requests do not add it.

Corrected wording:

> What is sent, when a caller invokes `fetch`: one manifest GET per origin tried, then payload GETs. Every manifest GET carries a `nonce` query parameter, 16 random bytes written as hex. It is a cache-buster, not an identity. Payload requests do not carry that nonce. They send `Range: bytes=N-` only when a partial file already has bytes; otherwise they start at byte 0. The User-Agent is the built-in `udm/<version>` string. It is not the configurable download User-Agent. The production session uses the system HTTP proxy and does not consult the download setting that turns that proxy off. The client is rustls with the operating-system trust store, HTTP/1.1 and HTTP/2 only, not the download engine's HTTP/3 path. The publisher pin is not a TLS root. No account, no machine fingerprint, no usage data, and no telemetry is added.

### 4. The verification paragraph drops version monotonicity and the epoch write that happens before the payload

> What is verified before anything is applied: the manifest signature, epoch monotonicity against the locally stored last-seen epoch, the validity window, the whole-payload SHA-256, and every extracted file against the manifest — then staged application with a rollback journal

Those items are real, and they do happen before apply. The list is not the whole gate, and "before anything is applied" puts the epoch check in the wrong place.

`accept_body` (`update_manifest.rs` lines 491–530) also refuses a manifest version that does not exceed the installed version, an installed version below `min_version`, a window longer than 14 days, an expired `valid_until`, and an `issued_at` more than one day ahead of local time. `verify_governed` refuses a signer the current trust decision does not authorize, including a revoked publisher key. Design section 2.1 names version monotonicity beside epoch monotonicity and the validity window, all before any payload byte.

`fetch_manifest` stores the new epoch at `update_fetch.rs` lines 535–537, and only then calls `fetch_payload`. A payload failure does not roll that write back. A later retry of the same manifest is a replay.

`update_apply.rs` lines 26–27 say `recover_updater` runs at every startup before the UI. No GUI or CLI call site does that. The comment is ahead of the wiring. The privacy paragraph must not repeat it.

Corrected wording:

> What the engine checks, in order, when a caller invokes it: the manifest signature against the publisher keys that trust state currently allows (a revoked key is refused); epoch strictly greater than the stored last-seen epoch; the manifest version strictly greater than the installed version; the installed version at or above `min_version`; the validity window (not expired, at most 14 days, `issued_at` at most one day ahead). On acceptance the epoch is stored before any payload byte is requested, and a later payload failure does not undo that store. The whole archive is then checked against the SHA-256 that was in the signed payload URLs, and every extracted file is checked against the manifest, path, hash, and size, both ways. Staging and the rollback journal exist in the engine and run only when a caller invokes them. The GUI and the CLI do not. Startup does not run updater recovery.

### 5. Update state is not in the application data directory, and ordinary use does not create it

> Local state: the updater keeps update state only on the user's machine (the stored last-seen epoch and the trust state file), never transmits it, and the user can delete it with the application's data.

The epoch path is whatever the caller passes (`FetchInput.epoch_path`, `update_fetch.rs` lines 95–96). The file is JSON with one field, `last_seen_epoch`. A missing file means epoch 0 (lines 902–908). The library does not place it under `%LOCALAPPDATA%\udm`.

The trust file the layout names is `updater-trust.json` on the install base (`update_apply.rs` lines 307–309): `%LOCALAPPDATA%\Programs\UDM`, or the portable executable directory. It is written only if the caller binds that path. The swap journal is a table in `udm.redb` on that same install base (`db_file`, lines 282–285), not in the application database under `%LOCALAPPDATA%\udm`. The layout also names `staging\`, `updater-recovery.log`, and per-file `.old` siblings. The payload partial is `.u3-payload.partial` in the caller-supplied destination directory.

PRIVACY.md lines 69–74 and 128–133 define application data as `%LOCALAPPDATA%\udm` (or portable `data\`). Deleting that directory does not delete the install base. The uninstaller leaves application data in place. "Delete it with the application's data" describes the wrong tree.

Nothing in the app calls the functions that write these files, so ordinary use creates none of them. The bytes are not uploaded. That part is true.

Corrected wording:

> Local state: the engine can write updater files only when a caller invokes it, and the GUI and CLI do not, so ordinary use creates none. When a caller does: the last-seen epoch is a JSON file at a path the caller chooses; the trust state is `updater-trust.json` on the install base (`%LOCALAPPDATA%\Programs\UDM`, or the portable executable directory); the rollback journal is a table in `udm.redb` on that same install base, not in the application database under `%LOCALAPPDATA%\udm`. Staging files, `updater-recovery.log`, and `.old` copies sit on that install base. A payload partial sits in the caller-supplied destination directory. None of this is sent. Removing the application data directory does not remove the install base. Removing the install directory, or the portable folder, is what removes the files the layout names.

## Checked, and not a drift

- The described-state line can name base `5f08efd` and version 0.1.0. The doc commit that lands later is not a behaviour change. No version bump.
- The future-design paragraph (PRIVACY.md lines 159–166) covers the updater and N2 and N3. N2 and N3 are still not built (`lib.rs` lines 59–61). Reword the updater clause only. Do not delete the N2 and N3 sentences. "Or remove" is safe only if those two sentences stay.
- `README.vi.md` and `about.slint` stay out of scope. After drift 1 they still agree with the product. Design 1.3 does not add them to this slice.
- `udm-cli doctor` still prints "no update pings" (`main.rs` lines 686–690). That line is outside the four files and remains true. This unit does not edit it.
- The `lib.rs` audit (module table, the no-polling sentence, doc comments only) matches the code. `update_records` is already a public module (line 79). Adding a table row does not change a code token.
- Gates listed under "Gates before READY" can be run. They do not include the section 4 mock server. That harness remains U8.

## Verdict

**U7 REVISE. 5 drifts.** The draft is not dispatchable until the five corrected wordings replace the triggering claim, the host claim, the User-Agent sentence, the verification paragraph, and the local-state sentence.
