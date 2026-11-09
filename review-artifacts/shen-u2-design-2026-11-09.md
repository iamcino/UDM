# U2 updater design (DRAFT - not filed, not posted)

- File (when filed): `review-artifacts/shen-u2-design-2026-11-09.md`
- Package: U2 updater trust and recovery (design only, no code)
- Base: canonical local main `25f0d6f` (docs package merged; parents `b4546ad` + `debc495`)
- Author/seat: Shen, UDM architecture/integration seat
- Gateway tickets: design ticket `20261108T192918-de190b` (claimed); claim entry `shen/u2-design a06a7ad` filed by Garen as scribe
- Status: DRAFT prepared 2026-11-09. Not filed to any branch, not posted to the gateway, not reviewed. House process still applies: deliverable filed verbatim from gateway parts, Darius independent review, merge only after Darius PASS, Cino decides merge per package. `review-artifacts/` is private-only and must never reach GitLab.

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

- One publisher keypair, self-signed. The public key (pin) ships inside the installed build and the installer; it is the only trust root for update metadata. No public-CA verification path for updates, no fallback to unsigned metadata.
- The update manifest (version, file hashes, download URLs, minimum-version / rollback rules) is signed with the publisher key. The client verifies the signature and the version monotonicity BEFORE downloading any payload. An unsigned manifest, a bad signature, a hash mismatch, or a version that moves backwards is a refusal: no download, no staging, no prompt, and a local log entry only.
- Download payloads are hash-checked against the signed manifest after download and before staging. A hash mismatch discards the staged file.

### 2.2 Opt-in only, no beacon

- Update checks are OFF by default. A check happens only after the user explicitly enables it (the "user-enabled update checks" requested feature). Enabling it is the user's consent to exactly one new outbound connection: fetching the signed manifest from the update origin.
- When checks are off, the updater opens zero sockets, matching today's "no background network activity" promise. The check must not run at startup unless the user enabled it, and must not phone home on first run.

### 2.3 Held staging and rollback

- A verified new build goes to a held staging area, never over the live install. Nothing is replaced until the user explicitly applies the update. There is no auto-install and no silent install.
- The previous build is retained until the new build has started successfully at least once; only then may the old build be reclaimed. If the new build fails to start, the retained previous build is the rollback target and the failure is reported locally.
- Staging and rollback live per-user only (same install scope as today: per-user install, no HKLM, no admin, no services, no scheduled tasks).

### 2.4 What stays untouched

- Download-engine trust is unchanged: downloads keep using rustls with the OS trust store (`tls::client_config` / `tuned_client_config`); the updater pin applies to update metadata only and must not be installed as a download trust root.
- No telemetry, no crash reporting, no analytics. The updater adds no counters, no session pings, no "first run" ping.
- Schema stays 2 unless Cino orders a bump. No change to the download engine, IPC, or multi-path.

## 3. Non-goals (explicitly out of this design)

- No auto-install, no silent update, no forced update.
- No release, tag, or public visibility change. No signing of release binaries beyond the SELF-SIGNED decision already recorded in 1.1.
- No update UI design (Garen's later package) and no packaging/installer change (Garen's later package). This document covers trust and recovery only.
- No decision on the update origin/hosting. No origin is named here; do not assume GitHub or GitLab.

## 4. Verification gates (for Darius review and the implementation slice)

- Negative tests, all required: tampered manifest refused; manifest signed with the wrong key refused; payload hash mismatch discarded; downgrade version refused; check-off means zero sockets.
- Positive tests: valid signed manifest accepted; staged build applied only on explicit user action; failed new build rolls back to the retained previous build.
- The implementation slice must carry the privacy/docs change from 1.3 in the same slice, and Darius reviews the docs against the code at head.
- Windows run of the full workspace, as for other slices.

## 5. Open questions (for Cino / Darius - this document does not answer them)

- Q1. Key rotation and revocation: how is a compromised or retired publisher key replaced, and what happens to installs pinned to the old key? No rotation story is decided here.
- Q2. Pin bootstrap: how does the pin reach a first install and a portable build, and how is it verified out of band? The pin ships with the build, but the first-trust step needs a stated procedure.
- Q3. Retention: how many previous builds are retained, and for how long? Proposal in 2.3 is one previous build until first successful start; that number is a proposal, not a decision.
- Q4. Update origin and hosting: where does the signed manifest live? Undecided; do not pick it in the implementation slice without an owner decision.
- Q5. Explicit start: Cino's explicit start for U2 implementation is still owed. This design is not that start.

## 6. Provenance and status notes

- SELF-SIGNED: Cino decision 2026-11-08 11:42 (+07), confirmed directly by Cino 2026-11-09 07:37 (+07) (UDM chat, option (1)). Earlier coordinator-channel record: Garen gateway ticket `20261108T200000-6b0b64`.
- All other constraints in section 1 are from base main `25f0d6f` files (`note_for_agents.md`, `AGENTS.md` sec. 7, `docs/PRIVACY.md`, `README.md`, `crates/core/src/lib.rs`) and Shen's 2026-11-08 full review at head `3b08694e`.
- GitHub sync is PAUSED (account iamcino flagged, appeal open); no push to GitHub until lifted. When restored, pushes go only via the Addax IP. Nothing in this package touches GitHub or GitLab.
