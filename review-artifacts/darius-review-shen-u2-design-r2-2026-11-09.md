# Independent QA Re-Review (Round 2): Shen U2 Authenticated Updater Design Deliverable

| | |
|---|---|
| **Date** | 2026-11-09 |
| **Reviewer** | Darius, Independent QA and Reviewer |
| **Product** | Universal Download Manager (UDM); core engine Usagi |
| **Document Under Review** | `review-artifacts/shen-u2-design-2026-11-09.md` |
| **Branch / Ref** | `shen/u2-design` at ref `refs/tmp/u2r` |
| **Revision Head Commit** | `7607c74` (`docs(arch): Shen U2 design revision 1 - answers Darius FAIL 244a54d in full`) |
| **Prior Review** | `244a54d` (on head `fb4486e`, verdict FAIL) |
| **Base Commit** | `25f0d6f` (canonical local `main`) |
| **Author / Seat** | Shen, Architecture / Integration Seat |
| **Scribe** | Garen (filed revision from gateway chunks, byte-verified 26,652 bytes) |
| **Review Type** | Design Re-Review (Round 2) — Design Specification Only |
| **Overall Verdict** | **PASS** (4/4 PASS; 0 Code Blockers; All Prior Findings Addressed) |

---

## 1. Executive Summary

This report delivers the Round 2 independent QA design re-review of Shen's revised U2 authenticated updater design deliverable (`review-artifacts/shen-u2-design-2026-11-09.md`), submitted as revision commit `7607c74` at ref `refs/tmp/u2r`. This revision directly answers Darius's Round 1 review (`244a54d` on head `fb4486e`), which returned an overall verdict of **FAIL** due to critical omissions across NTFS atomic swap mechanics, mid-swap power-loss recovery, replay/freeze protection without a CA timestamp authority, the revocation playbook, packaging integration, and crypto parameters.

Per Cino's standing process, this re-review audits the revised document line by line against each finding and remediation directive from the original review:

1. **Scope Fidelity (Gate a — PASS):** Revision 1 specifies explicit cryptographic parameters for the pin (Ed25519, SHA-256 fingerprint, compiled constant embedding), full wire protocol and update flow dynamics (timeouts, retries, Range resume, cancellation, structured error presentation), concrete Windows NTFS atomic-swap mechanics with unprivileged trampoline fallback (`udm-updater-helper.exe`), threefold replay/freeze protection (version monotonicity, integer `manifest_epoch`, 14-day validity window, cache-busting nonces), an actionable revocation and rotation playbook featuring an offline secondary recovery key, and a complete integration contract with G7 packaging and the release workflow (§2.5).
2. **Owner Decisions Honoured (Gate b — PASS):** The self-signed trust anchor is strictly maintained per Cino's ruling of 2026-11-08 / 2026-11-09. The no-beacon invariant is clarified and reinforced: update checks are strictly user-initiated manual actions opening exactly zero sockets when inactive, eliminating earlier startup check ambiguities. Crash resilience and mid-swap power-loss rollback directly reuse the PR 2 finalize-journal architecture (`Step::Prepared`, `Step::OldRenamed`, `Step::NewStaged`, `Step::Completed` in `udm.redb`) coupled with startup reconciliation (`recover_updater()`). Replay protection functions deterministically without requiring an RFC 3161 TSA.
3. **Boundaries (Gate c — PASS):** `SCHEMA_VERSION` remains strictly pinned at 2 (updater state is persisted in a separate per-user state file; swap journal occupies an isolated table in `udm.redb`). Telemetry, analytics, and session pings remain strictly zero. Install, staging, and rollback operations are confined to per-user scope (no admin elevation, no Windows services, no scheduled tasks, no HKLM registry modifications).
4. **Internal Consistency (Gate d — PASS):** All draft markers and unfiled disclaimers have been stripped. Key terms are employed with rigorous consistency. Open questions regarding revocation, pin bootstrapping, and retention policy are formally closed within the normative specification, leaving only genuine owner policy decisions (manifest hosting origin and explicit start authorization) reserved for Cino in §5. Concrete mock server and fault-injection verification test harnesses are specified in §4.

**Overall Verdict: PASS.**  
Branch `shen/u2-design` at revision commit `7607c74` is cleared from an independent QA perspective for merge into `main`, subject to final merge authorization by Cino.

---

## 2. Per-Finding Audit & Concrete Section Dispositions

Every finding identified in Darius's Round 1 review (`darius-review-shen-u2-design-2026-11-09.md` @ `244a54d`) has been evaluated against the revised text (`refs/tmp/u2r:review-artifacts/shen-u2-design-2026-11-09.md` @ `7607c74`).

---

### Finding 1: Cryptographic Parameters for the Publisher Pin
- **Original Finding (Gate a.1, Remediation 1):** While conceptually aligned with Cino's self-signed ruling, the document omitted concrete cryptographic parameters (signature algorithm, fingerprint hash function, binary embedding mechanism).
- **Revised Text Evidence (§2.1, §2.5):**
  - *Algorithm:* Section 2.1 explicitly mandates Ed25519:
    > *"Signature algorithm: Ed25519. Manifests are signed with the publisher Ed25519 private key; the client verifies with the pinned public key. No RSA/ECDSA path exists."*
  - *Fingerprint Hash:* Section 2.1 specifies:
    > *"Pin: the SHA-256 fingerprint of the publisher Ed25519 public key, lowercase hex. The pin is a fingerprint, not the key itself; the full public key is embedded alongside it for verification."*
  - *Embedding Mechanism:* Section 2.1 and §2.5 define a single source of truth:
    > *"Embedding mechanism: a single compiled constant in `crates/core` (one source file, the pin module) holds the publisher public key and its SHA-256 fingerprint. The installer build consumes the same source at build time (see section 2.5); a CI check fails the build if the installer pin and the binary pin differ. `udm-cli update pin` prints the fingerprint so it can be compared out of band against the fingerprint published in the signed release notes..."*
- **Disposition:** **ADDRESSED**.

---

### Finding 2: Wire Protocol & Update Flow Specifications
- **Original Finding (Gate a.2):** Lacks specification of wire protocol details, request timeout/retry policies, user cancellation handling, download resume for multi-megabyte payloads, and error presentation states.
- **Revised Text Evidence (§2.1):**
  - Section 2.1 incorporates a comprehensive wire protocol and update flow specification:
    - *Lifecycle:* Explicit user action -> fetch signed manifest (HTTPS GET) -> verify signature, version, epoch, validity window -> fetch payload archive -> SHA-256 verify each file -> held staging -> explicit user apply -> journaled swap -> verify startup -> reclaim previous build.
    - *Transport:* HTTPS GET via `rustls` with the OS trust store. TLS secures transport only; metadata authenticity rests strictly on the publisher pin signature. The updater pin is never installed into download engine TLS stores.
    - *Timeouts & Retries:* Normative 30s timeout per request (connect + read). Transient errors retried at most twice with exponential backoff (1s then 3s). HTTP 4xx errors are never retried; HTTP 5xx errors are retried once before failing closed.
    - *Cancellation:* User cancellation aborts active transfers immediately and completely purges partial staged payloads; partial files are never retained as candidates.
    - *Range Resume:* HTTP Range resume supported for multi-megabyte payloads; partial files tracked by byte count, requiring HTTP 206 responses; full SHA-256 verification of the completed archive is mandatory before staging acceptance.
    - *Error Presentation:* Non-silent error taxonomy surfaced via GUI notices and CLI output: `"Update check failed: <reason>"`, `"Manifest refused: <reason>"`, `"Payload hash mismatch: <file>"`, `"Update applied, new build failed to start, rolled back"`. Background retries on failure are forbidden.
- **Disposition:** **ADDRESSED**.

---

### Finding 3: Staging & Verification Order
- **Original Finding (Gate a.3):** Satisfied in Round 1 at ordering level; required continued verification in revision.
- **Revised Text Evidence (§2.1, §2.3):**
  - Section 2.1 confirms that manifest signature, semantic version monotonicity, integer epoch monotonicity, and validity window must be verified *before* payload retrieval commences.
  - Payloads are SHA-256 hash-checked against the signed manifest *before* movement into the staging area.
  - Section 2.3 guarantees held staging: staged files remain inert in `staging\` and never overwrite live files until explicit user application.
- **Disposition:** **ADDRESSED** (Preserved & Verified).

---

### Finding 4: Windows NTFS Atomic-Swap Mechanics
- **Original Finding (Gate a.4, Remediation 1):** Zero technical design for atomic swap on Windows NTFS. Actively running executables (`udm.exe`) are locked against modification; multi-file atomicity, file locking mitigations, and trampoline mechanics were completely unspecified.
- **Revised Text Evidence (§2.3):**
  - Section 2.3 provides a concrete, multi-stage NTFS swap protocol:
    - *NTFS Locking Mitigation:* Acknowledges that running executables cannot be overwritten or deleted on NTFS, but *can* be renamed. The swap uses rename-away semantics, never overwrite-in-place.
    - *Primary Swap Sequence:*
      1. Commit durable intent record (`Step::Prepared`) to journal;
      2. Atomically rename running `udm.exe` to `udm.exe.old`;
      3. Move staged candidate into place as `udm.exe`;
      4. Move staged `udm-cli.exe` into place (CLI is not running; direct rename);
      5. Move staged assets into place file by file;
      6. Record `Step::NewStaged` in journal;
      7. Exit and relaunch `udm.exe`;
      8. On first verified startup, record `Step::Completed` and reclaim `.old` files.
    - *Trampoline Helper Fallback:* If self-rename is blocked (e.g. anti-virus scan lock), updater spawns unprivileged helper `udm-updater-helper.exe` (shipped in install directory), which waits for main process exit, executes the rename sequence, relaunches the new binary, and exits. Operates entirely per-user without elevation.
    - *Multi-File Atomicity:* Explicitly specifies per-file rename atomicity governed by journal transaction state and startup reconciliation. A crash mid-sequence never creates corrupt file fragments, only a resolvable mix of whole old and whole new files.
- **Disposition:** **ADDRESSED**.

---

### Finding 5: Replay & Freeze Protection Without CA Timestamp Authority
- **Original Finding (Gate a.5, Gate b.3, Remediation 2):** Replay protection was absent beyond version monotonicity; freeze attacks were unmitigated; lack of CA timestamp authority (TSA) left manifest freshness undefined.
- **Revised Text Evidence (§2.1):**
  - Section 2.1 formalizes a deterministic, CA-independent replay and freeze protection architecture:
    - *Monotonic Integer Epoch:* Manifests contain `manifest_epoch: u64` (+1 on each published manifest, strictly monotonic and independent of semver). The client durably records `last_seen_epoch` in its per-user updater state file. Manifests with `manifest_epoch <= last_seen_epoch` are immediately refused as replays, even if signed and carrying higher semver. `last_seen_epoch` is committed durably *before* payload retrieval.
    - *Freshness Window:* Manifests contain `issued_at` and `valid_until` (maximum 14 days from issuance). Manifests past `valid_until` are refused. Manifests with `issued_at` > 1 day in the future are rejected as clock skew with user notification to inspect system clock.
    - *Freeze Attack Bounding:* Freeze attacks are bounded by the 14-day validity window. The client surfaces manifest `issued_at` age to the user so staleness within the window is transparent.
    - *Cache-Busting Nonce:* Client appends a random nonce query parameter to manifest request URLs during interactive checks, preventing caching intermediaries from serving stale manifests.
    - *Threefold Defense:* Semantic version monotonicity + integer epoch monotonicity + signed validity window.
- **Disposition:** **ADDRESSED**.

---

### Finding 6: Revocation & Compromised-Key Playbook
- **Original Finding (Gate a.6, Gate d.2, Remediation 3):** The required revocation and compromised-key playbook was completely omitted from Round 1 and deferred in §5 Q1 as an unanswered open question.
- **Revised Text Evidence (§2.1, §5):**
  - Section 2.1 details an operational safety architecture for key lifecycle management:
    - *Secondary Recovery Key:* An offline Ed25519 recovery keypair is generated concurrently with the primary publisher key. Its public key pin is embedded alongside the primary pin in `crates/core`. It never signs release manifests; its sole authority is signing key rotation and revocation records.
    - *Planned Key Rotation:* Signed rotation records (signed by old publisher key) announced at least one release cycle and 30 days prior to cutover. During transition, manifests are dual-signed (`signatures` array holds {old_key, new_key}). Old clients verify old signature and record the new pin; new clients verify new signature. After transition, manifests use new key only. Un-migrated clients fail closed with instructions to download a fresh installer.
    - *Compromised-Key Revocation:* If publisher key is compromised, owner publishes a revocation record signed by the offline recovery key. Clients fetching the record immediately blacklist the compromised key_id, refuse staging, fail closed, log locally, and alert the user. Current installed binary continues running undisturbed.
    - *Dual Key Compromise:* Explicitly documented as non-recoverable via network; requires out-of-band fresh installer download, precluding unauthorized automated trust bootstrap paths.
    - *Closure:* Section 5 formally marks Q1 as **closed**.
- **Disposition:** **ADDRESSED**.

---

### Finding 7: Interaction with G7 Packaging & Release Workflow
- **Original Finding (Gate a.7, Gate d.2, Remediation 4):** Packaging and release interactions were dismissed in Round 1 as an out-of-scope non-goal (§3), leaving pin provisioning, payload archive structure, directory layouts, and CI release signing undefined.
- **Revised Text Evidence (§2.5, §3):**
  - Blanket non-goal exclusion removed from §3. Section 2.5 defines the formal technical interface between U2 and G7:
    - *Pin Provisioning:* The single compiled constant in `crates/core` acts as single source of truth consumed by Inno Setup and NSIS migration build scripts. CI pipeline strictly verifies binary pin equals installer pin, failing build on discrepancy.
    - *Payload Structure:* Update payload specified as `.zip` archive containing `udm.exe`, `udm-cli.exe`, and `assets/`, mirroring install directory layout. Manifest explicitly hashes and sizes every archive constituent; missing files trigger refusal.
    - *Directory Layouts:* Uniform layouts specified for both per-user installed (`%LOCALAPPDATA%\Programs\UDM`) and portable modes (relative to binary). Same swap protocol applies across both modes.
    - *Release Operator Workflow:* Normative CLI tool command defined:
      `cargo run -p udm-publisher-tool -- sign-manifest --manifest <path> --key <offline key>`
      Reads previous manifest, increments `manifest_epoch`, stamps `issued_at` and `valid_until` (+14d), hashes payload archives, and generates Ed25519 signature over canonical JSON. Publisher private key remains strictly offline and excluded from CI runners.
    - *First-Trust Verification:* Release notes publish pin fingerprint; user can verify locally via `udm-cli update pin`.
- **Disposition:** **ADDRESSED**.

---

### Finding 8: Mid-Swap Power Loss Rollback & PR 2 Finalize-Journal Reuse
- **Original Finding (Gate b.4, Remediation 1):** Round 1 had zero coverage of mid-swap power loss or process termination and failed to reuse the PR 2 finalize-journal architecture (`codex/usagi-finalize-pr2`).
- **Revised Text Evidence (§2.3):**
  - Section 2.3 adapts the battle-tested PR 2 finalize journal pattern:
    - *Storage:* Dedicated table in `udm.redb` (same underlying redb store as PR 2).
    - *Transaction Phase Markers:*
      - `Step::Prepared`: Intent recorded (target version, per-file hashes, target paths) and durably committed before any rename operation occurs;
      - `Step::OldRenamed`: Running binary renamed to `udm.exe.old`;
      - `Step::NewStaged`: All replacement files moved into destination paths;
      - `Step::Completed`: New binary verified started successfully at least once.
    - *Startup Recovery Reconciliation (`recover_updater()`):* Executes on every startup prior to UI presentation:
      - Interruption at `Step::Prepared`: Discards unexecuted journal; launches existing install.
      - Interruption at `Step::OldRenamed`: Staged candidate moved into place if hashes pass; otherwise rolls back `udm.exe.old` -> `udm.exe`.
      - Interruption at `Step::NewStaged`: Re-verifies file hashes; either completes forward (awaiting first successful start) or rolls back to `.old`.
      - Interruption at `Step::Completed`: Reclaims `.old` files.
    - *Crash Resilience:* Every cut point between steps has a deterministic forward completion or rollback path; installation cannot be permanently bricked by sudden power loss or process termination.
- **Disposition:** **ADDRESSED**.

---

### Finding 9: Clarification of Update Trigger Semantics vs No-Beacon Invariant
- **Original Finding (Gate b.2, Remediation 5):** Phrasing in Round 1 §2.2 (*"The check must not run at startup unless the user enabled it"*) implied automatic background checks could execute on startup if enabled, violating the strict no-beacon promise.
- **Revised Text Evidence (§2.2):**
  - Section 2.2 resolves the ambiguity with absolute clarity:
    > *"Update checks are OFF by default. A check happens only when the user explicitly initiates it by a manual action: clicking 'Check for Updates' in the GUI, or running `udm-cli update check`. There is no automatic check on startup, no scheduled check, and no background polling, whether or not the user has enabled update checks. Enabling checks only permits the manual action to perform network traffic; it never causes traffic by itself."*
  - Reaffirms that zero sockets are opened when no check is running, maintaining complete fidelity with `README.md`, `docs/PRIVACY.md`, and `crates/core/src/lib.rs` hard rule 1.
- **Disposition:** **ADDRESSED**.

---

### Finding 10: Elimination of Draft Markers, Deferrals, and Concrete Verification Test Harness
- **Original Finding (Gate d.2, Remediation 6):** Round 1 retained unfiled draft markers in §0, deferred core requirements as open questions in §5, excluded packaging in §3, and provided abstract verification bullet points in §4.
- **Revised Text Evidence (§0, §2.5, §4, §5):**
  - *Title & Header:* Updated to `# U2 updater design (REVISION 1 - 2026-11-09)` with full ticket references (`20261108T192918-de190b`, `20261109T034125-4e1695`), base commit `25f0d6f`, and explicit answer citation to review `244a54d`. Draft markers completely eliminated.
  - *Closed Open Questions:* Section 5 explicitly records Q1 (key rotation/revocation), Q2 (pin bootstrap), and Q3 (retention policy) as closed by concrete design sections. Only legitimate owner policy questions remain open for Cino (Q1: update manifest hosting origin; Q2: explicit start authorization).
  - *Concrete Test Harness:* Section 4 defines an executable test harness:
    - *Mock HTTP Server Fixtures:* Local HTTP test server with ephemeral test Ed25519 keypair. Negative test cases: 1-byte tampered manifest, invalid signature, payload SHA-256 mismatch, semver downgrade, downgraded `manifest_epoch`, expired `valid_until`, clock skew (`issued_at` > 1d future), revoked `key_id`, zero sockets when check is off. Positive test cases: valid manifest acceptance, explicit apply trigger, first startup receipt, dual-signature key rotation acceptance.
    - *Fault-Injection Test Suite:* Crash simulation terminating process after `Step::Prepared`, after `Step::OldRenamed`, and after `Step::NewStaged`. Asserts that subsequent launch runs `recover_updater()` to either complete swap forward or roll back safely to `.old`, surfacing appropriate user notice and preventing corrupted mixed states.
- **Disposition:** **ADDRESSED**.

---

## 3. Gate-by-Gate Evaluation Summary

| Gate | Description | R1 Verdict | R2 Verdict | Concrete Revision Evidence |
|:---:|---|:---:|:---:|:---|
| **(a)** | Scope Fidelity | **FAIL** | **PASS** | §2.1 (Ed25519/SHA-256 pin, wire protocol, timeouts, Range resume); §2.3 (NTFS rename swap, helper fallback, multi-file atomicity); §2.1 (epoch/validity replay protection, recovery-key playbook); §2.5 (G7 packaging contract, zip payload, CI signing tool) |
| **(b)** | Owner Decisions Honoured | **FAIL** | **PASS** | §1.1 & §2.1 (self-signed pin per Cino decision); §2.2 (strictly user-initiated check, zero startup polling, zero background sockets); §2.1 (CA-free replay/freeze defense); §2.3 (mid-swap power loss rollback reusing PR 2 finalize journal & `recover_updater()`) |
| **(c)** | Boundaries | **PASS** | **PASS** | §2.4 (`SCHEMA_VERSION=2`, zero telemetry/analytics); §2.3 & §2.5 (strictly per-user install scope, no admin/services/HKLM); §1.3 (lockstep privacy docs update requirement affirmed) |
| **(d)** | Internal Consistency | **FAIL** | **PASS** | §0 (draft markers stripped, revision provenance recorded); §2.1–§2.5 (consistent terms); §4 (concrete mock server & fault-injection harness); §5 (Q1–Q3 closed, owner decisions cleanly isolated) |

---

## 4. Architectural Boundaries & Non-Negotiable Invariants Audit

The non-negotiable product invariants and project boundaries were thoroughly re-checked against Revision 1:

1. **Self-Signed Trust Anchor:** **PASS.**
   Update trust rests entirely on the publisher Ed25519 public key pin embedded in `crates/core`. Zero commercial CAs, zero OS certificate store dependency for update trust, zero fallback to unsigned metadata (§1.1, §2.1).
2. **No-Beacon Invariant:** **PASS.**
   Section 2.2 firmly establishes that update checks execute *only* upon explicit user gesture (GUI click or CLI invocation). Zero automatic checks on startup, zero background polling, zero sockets opened when idle. Strict adherence to `README.md` and `docs/PRIVACY.md` is maintained.
3. **Schema Invariance (`SCHEMA_VERSION = 2`):** **PASS.**
   Section 2.4 confirms the download database schema remains at version 2. Updater state (`last_seen_epoch`, pin fingerprint) is isolated in a per-user file under the install directory. The finalize journal occupies an isolated table in `udm.redb` without impacting download entities.
4. **Per-User Scope & Zero Privilege Escalation:** **PASS.**
   All files, staging directories, logs, and state are confined to per-user locations (`%LOCALAPPDATA%\Programs\UDM` or the portable executable directory). No administrator elevation, no HKLM registry modifications, no Windows services, and no scheduled tasks are introduced (§2.3, §2.5). The fallback trampoline helper operates strictly within the unprivileged user context.
5. **Zero Telemetry:** **PASS.**
   Section 2.4 strictly re-affirms zero telemetry, zero usage tracking, zero analytics, zero crash reporting pings, and zero first-run telemetry.
6. **Zero Implementation Code in Deliverable:** **PASS.**
   Inspection of git commit `7607c74` at ref `refs/tmp/u2r` confirms the commit modifies exactly one documentation file (`review-artifacts/shen-u2-design-2026-11-09.md`). Zero crate or application code was introduced, strictly honoring design review constraints.

---

## 5. Review Conclusion & Merge Readiness

Shen's revised U2 updater design deliverable (`review-artifacts/shen-u2-design-2026-11-09.md`, Revision 1, commit `7607c74` at ref `refs/tmp/u2r`) completely rectifies all deficiencies identified in Darius's Round 1 review (`244a54d`). The document provides an exemplary, robust, and technically exhaustive specification for authenticated update delivery, Windows NTFS atomic swapping, crash recovery, replay defense, and key lifecycle management while maintaining unyielding fidelity to product privacy invariants.

**Overall Verdict: PASS.**  
Branch `shen/u2-design` at revision commit `7607c74` is cleared from an independent QA perspective for merge into `main`, subject to final merge authorization by Cino.
