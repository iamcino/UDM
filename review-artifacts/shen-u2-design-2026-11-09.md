# U2 updater design (REVISION 1 - 2026-11-09)

- File (when filed): `review-artifacts/shen-u2-design-2026-11-09.md`
- Package: U2 updater trust and recovery (design only, no code)
- Base: canonical local main `25f0d6f` (docs package merged; parents `b4546ad` + `debc495`)
- Author/seat: Shen, UDM architecture/integration seat
- Gateway tickets: design ticket `20261108T192918-de190b` (claimed); claim entry `shen/u2-design a06a7ad` filed by Garen as scribe; revision ticket `20261109T034125-4e1695` (claimed by Shen, charter clause (b))
- Status: REVISION 1 prepared 2026-11-09, delivered via gateway for filing as a revision commit on branch `shen/u2-design` (Garen scribe). Answers Darius review 244a54d (2026-11-09, verdict FAIL: gates (a), (b), (d) FAIL; gate (c) PASS). House process still applies: Darius independent re-review, merge only after Darius PASS, Cino decides merge per package. `review-artifacts/` is private-only and must never reach GitLab.
- REVISION NOTE: this revision adds the mechanics the first draft omitted (crypto parameters for the pin, NTFS atomic-swap protocol with PR 2 journal reuse and mid-swap power-loss rollback, replay/freeze protection without a CA timestamp authority, the revocation and compromised-key playbook, the G7 packaging and release-workflow contract, wire-protocol and trigger semantics, concrete verification harness). It changes no boundary: SELF-SIGNED trust model per Cino's decision, SCHEMA_VERSION stays 2, zero telemetry, per-user install only, no admin/services/HKLM. It decides no owner policy: the update origin and the explicit start stay Cino decisions (see section 5).

## 1. Decisions already recorded (not decided by this document)

### 1.1 Signing: SELF-SIGNED - Cino-confirmed directly

- Cino decided on 2026-11-08 at 11:42 (+07) that UDM is signed SELF-SIGNED.
- Confirmed directly by Cino in the UDM chat on 2026-11-09 at 07:37 (+07), answering option (1). This supersedes the earlier status where the point was recorded only as a coordinator-channel record from Garen (gateway ticket `20261108T200000-6b0b64`) and differed from Shen's 2026-11-08 review note, which recorded U2 trust/signing policy as UNDECIDED.
- Consequence: update trust does NOT rest on a public CA. The publisher key is the trust root. Everything in section 2 follows from that single decision.

### 1.2 Scope as recorded in coordination notes

- U2 is "updater trust and recovery (authenticated metadata, publisher pin, held staging, rollback)". Owner for trust/recovery was Viktor; Garen later for update UI and packaging. Gate was blocked: no signing, no auto-install, no release. Cino: explicit start, plus the publisher-pin and signing policy. (Source: `note_for_agents.md`, post-PR-20 open-items list, item 6, at base.)
- The signing-policy half of that gate is now closed by 1.1. The explicit-start half is NOT closed by this document: this design authorizes no implementation, no build, no release.

### 1.3 Current promises this design must not break silently

- `crates/core/src/lib.rs` hard rule 1: no "check for updates" beacon and no outbound connection beyond the user's own downloads.
- `README.md`: "Zero telemetry. No analytics, no crash reporting, no auto-updates."
- `docs/PRIVACY.md`: "No automatic updates. udm never phones home to check for versions. Updating is: you download a new build, you replace the files. There is no updater service and no bundled update channel."
- `AGENTS.md` sec. 7 (2026-11-05): "User-enabled update checks are a requested future feature, not implemented yet. Existing privacy promises must change alongside corresponding implementation."
- Shen's 2026-11-08 review finding, still standing: any U2 package must include the privacy/docs change in the same slice. A design document changes no promise; the implementation slice must update PRIVACY.md, README.md, `lib.rs` and AGENTS.md sec. 7 together with the code, and must say exactly what new network activity exists.

## 2. Proposed design

### 2.1 Trust model

Crypto parameters (Darius review item: pin parameters were unspecified - specified here):

- Signature algorithm: Ed25519. Manifests are signed with the publisher Ed25519 private key; the client verifies with the pinned public key. No RSA/ECDSA path exists.
- Pin: the SHA-256 fingerprint of the publisher Ed25519 public key, lowercase hex. The pin is a fingerprint, not the key itself; the full public key is embedded alongside it for verification.
- Embedding mechanism: a single compiled constant in `crates/core` (one source file, the pin module) holds the publisher public key and its SHA-256 fingerprint. The installer build consumes the same source at build time (see section 2.5); a CI check fails the build if the installer pin and the binary pin differ. `udm-cli update pin` prints the fingerprint so it can be compared out of band against the fingerprint published in the signed release notes (see section 2.5 for first-trust procedure).
- One publisher keypair, self-signed. The public key (pin) ships inside the installed build and the installer; it is the only trust root for update metadata. No public-CA verification path for updates, no fallback to unsigned metadata.

Manifest (signed metadata; fields are normative):

- `version`: semantic version of the release. `manifest_epoch`: a monotonically increasing integer u64, starting at 1 for the first published manifest, +1 for every subsequently published manifest, independent of the semantic version. `issued_at`: UTC signing time. `valid_until`: `issued_at` + 14 days maximum. `files`: list of payload files, each with path, SHA-256 hash, and size. `min_version`: the oldest installed version allowed to apply this update (older installs must update stepwise or reinstall manually). `urls`: download URLs for the payload archive. `signatures`: array of {key_id, signature} - Ed25519 signatures over the canonical manifest bytes (JSON, sorted keys, no whitespace). During a key rotation window the array holds two signatures (old key and new key); otherwise one.
- The client verifies the signature and the version monotonicity AND the epoch monotonicity AND the validity window BEFORE downloading any payload. An unsigned manifest, a bad signature, a hash mismatch, a version that moves backwards, an epoch that does not increase, or a manifest past `valid_until` is a refusal: no download, no staging, no prompt, and a local log entry only.
- Download payloads are hash-checked (SHA-256) against the signed manifest after download and before staging. A hash mismatch discards the staged file.

Replay and freeze protection without a CA timestamp authority (Darius review item 2 - the mechanism is designed here, not deferred):

- Epoch: the client durably stores `last_seen_epoch` in a per-user updater state file under the install directory (not in the download schema - SCHEMA_VERSION stays 2). A manifest is accepted only if `manifest_epoch` is strictly greater than `last_seen_epoch`; an equal or lower epoch is a replay and is refused, even if the signature is valid and the version is newer. On acceptance, `last_seen_epoch` is updated durably before any payload download.
- Freshness window: a manifest is accepted only if `valid_until` is in the future and `issued_at` is no more than 1 day ahead of local time. If local time is before `issued_at` minus 1 day, the client treats it as clock skew, refuses the manifest, logs locally, and surfaces a notice telling the user to check the system clock. No TSA, no OCSP, no CA timestamp: freshness rests on the signed `issued_at`/`valid_until` pair plus the epoch, all covered by the publisher signature.
- Freeze attack: an attacker continually serving an old but still-valid manifest is bounded by the validity window, not eliminated outright, and this design says so honestly: a manifest whose epoch is not greater than `last_seen_epoch` is refused as replay; a manifest within its 14-day window cannot be distinguished from a server that has legitimately published nothing newer, so the client surfaces the manifest's `issued_at` age to the user; a manifest older than 14 days is always refused, so a freeze cannot conceal a security update for longer than the window. The nonce below prevents a stale manifest from being served out of a cache.
- Nonce: for an interactive check, the client appends a random nonce as a query parameter to the manifest request URL. The nonce is a cache-buster only, not an authenticator: it prevents a proxy or cache from serving a stale manifest, while authenticity rests on the signature, the epoch, and the validity window.
- Downgrade protection is therefore threefold: semantic version monotonicity, epoch monotonicity, and the validity window. Any one failing is a refusal.

Wire protocol and update flow (Darius review item: flow details were unspecified - specified here):

- Lifecycle: explicit user action -> fetch signed manifest (HTTPS GET) -> verify signature, version, epoch, validity window -> fetch payload archive -> SHA-256 verify each file against the signed manifest -> held staging -> explicit user apply -> journaled swap -> verify startup -> reclaim previous build.
- Transport: manifest and payload are fetched over HTTPS using rustls with the OS trust store. TLS protects the transport only; update trust is the publisher pin signature, never the TLS certificate. The updater pin must not be installed as a download trust root.
- Timeouts and retries: 30 s per request (connect + read). Transient network errors are retried at most twice, with 1 s then 3 s backoff. HTTP 4xx is never retried. HTTP 5xx is retried once, then reported as a failure.
- Cancellation: the user may cancel a manifest fetch or a payload download at any time; cancellation aborts the transfer and discards the partial staged payload. No partial file is ever kept as a staged candidate.
- Resume: payload download supports HTTP Range resume for multi-megabyte payloads. The partial file is kept in staging with its byte count; resume requires the server to answer 206 with the matching range; after completion the SHA-256 of the whole file must match the signed manifest before staging is accepted. A server that does not support Range restarts the download from byte 0.
- Error presentation states (no silent failures): every refusal or failure produces a local log entry and a user-visible notice in the GUI (or CLI output): "Update check failed: <reason>", "Manifest refused: <reason>", "Payload hash mismatch: <file>", "Update applied, new build failed to start, rolled back". No failure is silent and no failure auto-retries in the background.

Revocation and compromised-key playbook (Darius review item 3 - the playbook is designed here; the first draft deferred it as Q1):

- Secondary recovery key: a second Ed25519 keypair (the recovery key) is generated offline at the same time as the publisher key. Its public key pin is embedded alongside the primary pin in the same compiled constant. The recovery key NEVER signs regular manifests; its sole purpose is signing rotation and revocation records. Compromise of the publisher key does not compromise the recovery key, and vice versa.
- Planned rotation: a new publisher keypair is generated offline. The new public key is announced in a signed rotation record (signed by the old publisher key) at least one release cycle and at least 30 days before cutover. During the transition window, manifests carry two signatures (old key and new key); a client pinned to the old key verifies the old signature, records the announced new pin, and continues; a client already on the new pin verifies the new signature. After the window, manifests are signed by the new key only. A client that missed the announcement and still pins the old key fails closed with a clear notice directing the user to download a fresh installer manually (out-of-band recovery).
- Compromise: if the publisher key is compromised, the owner publishes a signed revocation record (signed by the recovery key) at the update origin, naming the compromised key_id. A client that fetches the record stops trusting the compromised key, refuses staging of anything signed by it, fails closed, logs locally, and surfaces a clear notice to the user. The client keeps running its current build; no automatic downgrade and no automatic re-download is attempted.
- Client behaviour on a revoked key or an invalid signature: fail closed, log the error locally, refuse staging, surface a clear notice to the user. Never fall back to an unsigned manifest and never accept a manifest signed by a revoked key.
- Both keys compromised: there is no automatic recovery path. Recovery is out-of-band only: the user downloads a fresh installer (with a new pin) manually. This is stated explicitly so no implementer invents a silent trust bootstrap.
- Executing a rotation or a revocation is an owner decision at the time it is needed; this playbook specifies the mechanism, not the decision to use it.

Pin bootstrap (Darius review item: Q2 deferred - answered here): the pin reaches a first install from the installer, which is built by CI from the same source commit as the binary, so installer pin and binary pin are identical by construction (CI check, section 2.1). A portable build carries the same compiled constant. First-trust procedure: the user (or operator) runs `udm-cli update pin`, which prints the SHA-256 fingerprint, and compares it against the fingerprint published in the signed release notes for that release. If they differ, the install is not trusted for updates and the user reports it; the client itself never auto-trusts a pin learned from the network.

### 2.2 Opt-in only, no beacon (trigger semantics clarified)

- Update checks are OFF by default. A check happens only when the user explicitly initiates it by a manual action: clicking "Check for Updates" in the GUI, or running `udm-cli update check`. There is no automatic check on startup, no scheduled check, and no background polling, whether or not the user has enabled update checks. Enabling checks only permits the manual action to perform network traffic; it never causes traffic by itself.
- When no check is running, the updater opens zero sockets, matching today's "no background network activity" promise. The updater never phones home on first run.
- Each explicit user-initiated check performs exactly the network traffic in section 2.1 (one manifest fetch, then payload fetches only after verification). No other outbound connection is introduced.

### 2.3 Held staging, atomic swap, and rollback

- A verified new build goes to a held staging area, never over the live install. Nothing is replaced until the user explicitly applies the update. There is no auto-install and no silent install.
- Retention policy (design parameter, stated concretely): exactly one previous build is retained, until the new build has started successfully at least once; only then may the old build be reclaimed. The staging area holds at most one staged candidate plus the one retained previous build.
- Staging and rollback live per-user only (same install scope as today: per-user install, no HKLM, no admin, no services, no scheduled tasks).

Atomic swap protocol on Windows NTFS (Darius review item 1 - the mechanics are specified here):

- NTFS constraint: a running executable (`udm.exe`) is locked against modification and deletion, but it CAN be renamed while running. The swap therefore uses rename, never overwrite-in-place.
- Swap sequence (primary path, performed by the running process after the user explicitly applies the update): (1) write the journal record (Step::Prepared, below) durably; (2) rename the running `udm.exe` to `udm.exe.old`; (3) move the staged candidate to `udm.exe`; (4) move the staged `udm-cli.exe` to `udm-cli.exe` (the CLI is not running, so a direct rename replaces it); (5) move staged assets into place file by file; (6) record Step::NewStaged; (7) exit and relaunch the new `udm.exe`; (8) on first successful start the new build records Step::Completed and the old `.old` files may be reclaimed.
- Trampoline fallback: if the self-rename is refused (for example the file is locked by antivirus), the updater spawns the unprivileged helper `udm-updater-helper.exe` (shipped in the install directory), which waits for the main process to exit, performs the same rename sequence, and relaunches the new build, then exits. The helper runs per-user, with no admin rights, no service, and no scheduled task.
- Multi-file atomicity: there is no single instant at which all files switch. Atomicity is per-file rename plus journal ordering: each file move is one NTFS rename (atomic per file), the journal lists every file with its expected SHA-256 hash, and the startup reconciliation below resolves any mixed old/new set. A crash mid-sequence therefore never leaves a partially written file, only a detectable mix of whole old and whole new files.

Finalize journal and mid-swap power-loss rollback (Darius review item 1 - PR 2 journal reuse, specified here):

- The swap reuses the PR 2 finalize-journal pattern (`codex/usagi-finalize-pr2`, verified in `darius-review-usagi-pr2-finalize-2026-11-07.md`): a durable intent record committed before the operation, native replacement/rename on NTFS, a completion commit, and automatic startup recovery reconciliation.
- Journal: a dedicated table in `udm.redb` (the same store as the PR 2 journal), holding one swap transaction with explicit phase markers: Step::Prepared (intent recorded: new build version, per-file hashes, target paths; committed durably before any rename), Step::OldRenamed (running exe renamed to `.old`), Step::NewStaged (all new files moved into place), Step::Completed (new build verified started at least once).
- Startup recovery (`recover_updater()`): runs at every startup before the UI launches. It reads the journal and reconciles: at Step::Prepared (no rename done) it discards the journal and keeps the old build; at Step::OldRenamed (old renamed, new not yet in place) it moves the staged candidate into place if all hashes verify, otherwise restores `.old` to `udm.exe`; at Step::NewStaged (new in place, startup not yet verified) it re-verifies the new files' hashes and either completes the swap (awaiting the first-successful-start receipt) or restores the `.old` files; at Step::Completed it reclaims the `.old` files. Every reconciliation is logged locally and, if a rollback happened, surfaced as a user notice.
- "Started successfully" means: the new binary launches, reports its version, and reaches ready state (UI or CLI ready) without crashing. Only then is Step::Completed recorded. If the new build fails to start, the retained previous build is the rollback target and the failure is reported locally; the next launch runs `recover_updater()` and restores it before the UI appears.
- Power loss or process termination at any cut point (between any two journal steps) is therefore recoverable: the journal names the exact interrupted step, the files are whole (per-file renames), and `recover_updater()` either completes the swap forward or restores the previous build. The design names no cut point it cannot recover from.

### 2.4 What stays untouched

- Download-engine trust is unchanged: downloads keep using rustls with the OS trust store (`tls::client_config` / `tuned_client_config`); the updater pin applies to update metadata only and must not be installed as a download trust root.
- No telemetry, no crash reporting, no analytics. The updater adds no counters, no session pings, no "first run" ping.
- Schema stays 2 unless Cino orders a bump. No change to the download engine, IPC, or multi-path. Updater state (`last_seen_epoch`, pin fingerprint) lives in a per-user updater state file under the install directory, not in the download schema.

### 2.5 Integration contract with G7 packaging and the release workflow (Darius review item 4)

- The blanket non-goal exclusion of packaging from the first draft is removed. This section specifies the technical interface between U2 and G7; the installer implementation itself remains Garen's later package.
- Pin provisioning: the single source of truth for the publisher pin is the compiled constant in `crates/core` (section 2.1). The Inno Setup installer build and the NSIS migration build consume that constant at build time; the installer does not generate or fetch a pin. The CI check in section 2.1 fails the build on any mismatch between the installer pin and the binary pin.
- Payload archive structure: the update payload is a `.zip` archive containing `udm.exe`, `udm-cli.exe`, and `assets/` (exact layout mirrors the install directory). The signed manifest lists every file in the archive with its SHA-256 hash and size; the client verifies each file after extraction and before staging. A file missing from the manifest, or a manifest file missing from the archive, is a refusal.
- Directory layouts: per-user installed mode is `%LOCALAPPDATA%\Programs\UDM` (`udm.exe`, `udm-cli.exe`, `assets\`, `staging\`, `previous\`, updater state file, `udm.redb` with the updater journal table). Portable mode uses the same layout relative to the executable directory (no registry, no HKLM, no per-user path assumptions). The swap protocol in section 2.3 is identical in both modes; only the base directory differs.
- CI release manifest generation and signing step: at release time the release operator runs `cargo run -p udm-publisher-tool -- sign-manifest --manifest <path> --key <offline key>`, which reads the previous published manifest to set `manifest_epoch` to previous + 1, sets `issued_at` to now and `valid_until` to `issued_at` + 14 days, hashes the payload archive files, and signs the canonical manifest bytes with the offline publisher key. The publisher private key is offline-only and is never present on CI runners or in the repository. Who runs a release, and when, is an owner decision; this step specifies only the mechanics.
- First-trust procedure (see section 2.1): the release notes for each release publish the pin fingerprint; the user compares it with `udm-cli update pin`.

## 3. Non-goals (explicitly out of this design)

- No auto-install, no silent update, no forced update.
- No release, tag, or public visibility change. No signing of release binaries beyond the SELF-SIGNED decision already recorded in 1.1.
- No update UI design (Garen's later package). This document specifies only the trigger semantics (section 2.2) and the error states the UI must surface (section 2.1); the UI itself is not designed here.
- The installer implementation itself (Inno Setup / NSIS) remains Garen's later package; section 2.5 specifies only the interface contract (pin provisioning, payload structure, layouts, CI signing step).
- No decision on the update origin/hosting. No origin is named here; do not assume GitHub or GitLab.

## 4. Verification gates (concrete test harness - Darius review item 6)

Mock HTTP update server fixtures (local test server, test keypair only, never the real publisher key):

- Fixture server serves signed manifests and payload archives over local HTTP with a test Ed25519 keypair whose pin is injected for tests only. Fixture cases: valid manifest accepted; tampered manifest (one byte changed after signing) refused; manifest signed with the wrong key refused; payload hash mismatch discarded; downgrade version refused; downgraded `manifest_epoch` (equal or lower than `last_seen_epoch`) refused as replay; expired `valid_until` refused; `issued_at` more than 1 day in the future refused as clock skew; manifest with a revoked key_id refused; check-off means zero sockets (no outbound connection during a full engine run with checks off).
- Positive tests: valid signed manifest accepted; staged build applied only on explicit user action; new build starts, Step::Completed is recorded, old build reclaimed; dual-signature transition manifest accepted by an old-pin client that records the new pin.

Fault-injection tests (journal steps): terminate the process at each journal step (after Step::Prepared, after Step::OldRenamed, after Step::NewStaged) and assert that the next launch runs `recover_updater()` and ends with a working install - either the new build (swap completed forward, hashes verified) or the previous build (rollback, `.old` restored) - with a local log entry and a user notice, and never a corrupted or half-swapped install. Cases: kill during the `udm.exe` rename, kill during the `udm-cli.exe` move, kill during asset moves, kill before the first successful start.

- The implementation slice must carry the privacy/docs change from 1.3 in the same slice, and Darius reviews the docs against the code at head.
- Windows run of the full workspace, as for other slices.

## 5. Open questions (for Cino - this document does not answer them)

- Q1. Update origin and hosting: where does the signed manifest live? Undecided; do not pick it in the implementation slice without an owner decision.
- Q2. Explicit start: Cino's explicit start for U2 implementation is still owed. This design is not that start.
- Closed in this revision (no longer open): key rotation and revocation (playbook in section 2.1); pin bootstrap (procedure in sections 2.1 and 2.5); retention policy (one previous build, section 2.3). Executing a rotation or revocation, if ever needed, is an owner decision at that time; the mechanism is specified here.

## 6. Provenance and status notes

- SELF-SIGNED: Cino decision 2026-11-08 11:42 (+07), confirmed directly by Cino 2026-11-09 07:37 (+07) (UDM chat, option (1)). Earlier coordinator-channel record: Garen gateway ticket `20261108T200000-6b0b64`.
- All other constraints in section 1 are from base main `25f0d6f` files (`note_for_agents.md`, `AGENTS.md` sec. 7, `docs/PRIVACY.md`, `README.md`, `crates/core/src/lib.rs`) and Shen's 2026-11-08 full review at head `3b08694e`.
- PR 2 finalize journal: `codex/usagi-finalize-pr2`, verified in `darius-review-usagi-pr2-finalize-2026-11-07.md` (Step::Prepared, Step::MetadataSynced, `recover_finalizations()`).
- Revision: Darius review 244a54d (2026-11-09) on head `fb4486e`; full review text received from Garen via gateway tickets `20261109T053539-76aeab` (cover) and U2REV chunks `20261109T053604-32f1bc`..`20261109T053628-696d94`, reassembled 21,283 bytes, sha256 `51f290851537bd7b1f70ec5f66eaccedc6a43900a74c795e211e1d7c20d2ded5`, verified byte-identical.
- GitHub sync is PAUSED (account iamcino flagged, appeal open); no push to GitHub until lifted. When restored, pushes go only via the Addax IP. Nothing in this package touches GitHub or GitLab.
