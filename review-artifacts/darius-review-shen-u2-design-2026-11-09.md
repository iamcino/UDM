# Independent QA Review: Shen U2 Authenticated Updater Design Deliverable

| | |
|---|---|
| **Date** | 2026-11-09 |
| **Reviewer** | Darius, Independent QA and Reviewer |
| **Product** | Universal Download Manager (UDM); core engine Usagi |
| **Document Under Review** | `review-artifacts/shen-u2-design-2026-11-09.md` |
| **Branch** | `shen/u2-design` (unmodified, unmerged) |
| **Head Commit** | `fb4486e` (`docs(arch): Shen U2 authenticated updater design (filed verbatim by Garen as scribe)`) |
| **Base Commit** | `25f0d6f` (canonical local `main`) |
| **Author / Seat** | Shen, Architecture / Integration Seat |
| **Scribe** | Garen (filed verbatim from gateway base64 chunks `20261109T024115-009037`, `20261109T024205-5d8eb7`, chunks 1–7, DONE `20261109T024409-567c44`, byte-verified 8,276 bytes) |
| **Review Type** | Design Review Only (No application code exists or was written) |
| **Overall Verdict** | **FAIL** (1 PASS / 3 FAIL; 0 Code Blockers; Actionable Design Findings) |

---

## 1. Executive Summary

This report delivers the independent QA design review of Shen's U2 authenticated updater design deliverable (`review-artifacts/shen-u2-design-2026-11-09.md`), submitted on branch `shen/u2-design` (head `fb4486e`, base `25f0d6f`). Per Cino's standing process, this review evaluates the document purely at the architectural contract and specification level without modifying or merging the branch.

The document demonstrates commendable boundary discipline regarding project invariants: it explicitly affirms Cino's direct decision of 2026-11-08 confirming a SELF-SIGNED trust model without commercial CAs, maintains `SCHEMA_VERSION` at 2, introduces zero telemetry or tracking, adheres strictly to per-user install scope without Windows services, scheduled tasks, or HKLM registry modifications, and reaffirms that privacy documentation (`PRIVACY.md`, `README.md`, `lib.rs`, `AGENTS.md` §7) must be updated in lockstep with any implementation slice. This boundary compliance earns a **PASS** on Gate (c).

However, as an architectural specification for the dispatched U2 package, the deliverable falls substantially short of the required completeness, technical rigor, and owner directives:
1. **Scope Fidelity (Gate a — FAIL):** The document omits the technical mechanics of the atomic swap on Windows NTFS, provides no replay or freeze protection architecture beyond basic version monotonicity, completely omits the revocation and compromised-key playbook (conceding it in §5 Q1 as undecided), and explicitly excludes interaction with G7 packaging and the release workflow as a non-goal (§3).
2. **Owner Decisions Honoured (Gate b — FAIL):** While the self-signed trust anchor and no-beacon defaults are respected, the rollback design completely ignores mid-swap power loss and fails to reuse the PR 2 finalize-journal architecture (`Step::Prepared`, `Step::MetadataSynced`, `recover_finalizations()`). Furthermore, replay protection without a CA timestamp authority is left completely unspecified.
3. **Internal Consistency (Gate d — FAIL):** The document retains unfiled draft markers in its title and status metadata, defers key architectural requirements (revocation, pin bootstrap, packaging) as placeholder open questions or non-goals, and outlines verification gates as high-level bullet points without concrete test harness specifications.

Consequently, the deliverable receives an overall verdict of **FAIL**. Branch `shen/u2-design` must **not** be merged into `main` in its current form. Detailed section citations and actionable remediation steps are set out below to assist Shen in producing a passing revision.

---

## 2. Gate-by-Gate Evaluation & Section Evidence

### Gate (a): Scope Fidelity
**Criteria:**
The document must deliver the complete U2 package as dispatched:
- Trust anchor specification;
- Update flow from check to user execution;
- Staging and verification order;
- Atomic swap and rollback mechanisms;
- Downgrade and replay protection;
- Revocation and compromised-key playbook;
- Interaction with G7 packaging and the release workflow;
- Explicit non-goals;
- An explicit decisions-needed-from-Cino list.

**Audit & Findings:**
1. **Trust Anchor (§1.1, §2.1):**
   - The document specifies in §1.1 and §2.1 that update trust rests on a single self-signed publisher keypair whose public key (pin) is embedded directly inside the installed binary and installer, bypassing commercial CAs entirely.
   - *Finding:* While conceptually aligned with Cino's ruling, the document omits necessary cryptographic concrete parameters (algorithm: e.g. Ed25519 vs RSA/ECDSA; fingerprint hash function: SHA-256; embedding mechanism: compiled constant in `crates/core` or PE resource).
2. **Update Flow (§2.1, §2.2, §2.3):**
   - The high-level lifecycle is outlined: explicit user enablement -> fetch signed manifest -> verify signature and version monotonicity -> fetch payload -> hash-verify payload -> held staging -> explicit user apply -> retain previous build -> verify startup.
   - *Finding:* Lacks specification of wire protocol details, request timeout/retry policies, user cancellation handling, download resume for multi-megabyte payloads, and error presentation states.
3. **Staging & Verification Order (§2.1, §2.3):**
   - Section 2.1 establishes the correct sequence: manifest signature and version monotonicity must be verified *before* downloading payloads; payload SHA-256 hashes must be verified against the signed manifest *before* staging. Section 2.3 mandates held staging without touching the live installation.
   - *Finding:* Satisfied at the specification ordering level.
4. **Atomic Swap & Rollback (§2.3):**
   - Section 2.3 states:
     > *"A verified new build goes to a held staging area, never over the live install. Nothing is replaced until the user explicitly applies the update. There is no auto-install and no silent install. The previous build is retained until the new build has started successfully at least once; only then may the old build be reclaimed. If the new build fails to start, the retained previous build is the rollback target and the failure is reported locally."*
   - *Deficiency:* There is **zero technical design for the atomic swap itself**. On Windows NTFS, actively running executables (`udm.exe`) are locked against modification. Replacing an active binary requires an explicit staging/rename sequence (e.g. renaming the running executable to `udm.exe.old`, moving the staged candidate to `udm.exe`, and relaunching, or executing an unprivileged trampoline helper). The document specifies no filesystem protocol, no file locking mitigation, and no mechanism to ensure atomicity across multi-file updates (e.g. `udm.exe` + `udm-cli.exe` + assets).
5. **Downgrade & Replay Protection (§2.1):**
   - Section 2.1 specifies: *"The client verifies the signature and the version monotonicity BEFORE downloading any payload... a version that moves backwards is a refusal: no download, no staging, no prompt, and a local log entry only."*
   - *Deficiency:* Downgrade protection is addressed solely via semantic version monotonicity. **Replay protection is completely missing**. An attacker intercepting update traffic can replay an older, already-known signed manifest (e.g., version N+1 when current is N, but N+1 contains known vulnerabilities and has been superseded by N+2), or mount a freeze attack (continually serving an existing valid manifest to conceal newer security updates). The document specifies no freshness window, validity timestamps, manifest sequence counters, or anti-replay tokens.
6. **Revocation & Compromised-Key Playbook (§5 Q1):**
   - In §5, item Q1, the document states:
     > *"Q1. Key rotation and revocation: how is a compromised or retired publisher key replaced, and what happens to installs pinned to the old key? No rotation story is decided here."*
   - *Deficiency:* The dispatched U2 package explicitly mandates a "revocation and compromised-key playbook". Rather than designing this critical operational safety mechanism (e.g. dual-signing migration windows, secondary offline recovery keys, or an authenticated out-of-band revocation list), the document **completely omits the playbook**, explicitly punting it to an open question.
7. **Interaction with G7 Packaging & Release Workflow (§1.2, §3):**
   - In §3 (Non-goals), the document states:
     > *"No update UI design (Garen's later package) and no packaging/installer change (Garen's later package). This document covers trust and recovery only."*
     > *"No release, tag, or public visibility change. No signing of release binaries beyond the SELF-SIGNED decision already recorded in 1.1."*
   - *Deficiency:* The dispatch explicitly requires specifying how U2 interacts with G7 packaging (the Inno Setup installer, NSIS migration, and release artifacts) and the release workflow. Dismissing packaging interaction as an out-of-scope non-goal leaves unresolved how the installer embeds/provisions the publisher pin, how release artifacts are packaged and hashed for the manifest, and how portable installs differ from per-user directory layouts during updates.
8. **Non-Goals & Cino Decisions (§3, §5):**
   - Non-goals are clearly delineated in §3.
   - Decisions needed from Cino are listed in §5 (Q1–Q5).

**Gate (a) Result:** **FAIL**

---

### Gate (b): Owner Decisions Honoured
**Criteria:**
- Trust anchor is the SELF-SIGNED certificate fingerprint pin per Cino's ruling of 2026-11-08 (no commercial CA);
- No-beacon invariant holds (user-initiated check only, no automatic update traffic, consistent with README and PRIVACY.md);
- Downgrade and replay protection must work WITHOUT a CA timestamp authority;
- Rollback must cover mid-swap power loss, reusing the PR 2 finalize-journal thinking.

**Audit & Findings:**
1. **Self-Signed Trust Anchor (§1.1, §2.1):**
   - Section 1.1 explicitly cites Cino's 2026-11-08 ruling (confirmed directly 2026-11-09 07:37 +07, option 1): UDM is signed SELF-SIGNED. Section 2.1 establishes that update trust rests entirely on the embedded publisher public key pin without commercial CA chains.
   - *Finding:* Fully honours Cino's decision.
2. **No-Beacon Invariant (§1.3, §2.2):**
   - Section 1.3 affirms existing privacy rules (`crates/core/src/lib.rs` hard rule 1, `README.md`, `docs/PRIVACY.md`). Section 2.2 stipulates update checks are OFF by default and generate zero background sockets when disabled.
   - *Finding:* However, §2.2 contains an operational ambiguity: *"The check must not run at startup unless the user enabled it"*. This phrasing implies that if enabled, update checks could automatically execute on startup. The project contract and prompt require that update checks be strictly **user-initiated** (explicit manual user gesture), precluding background automatic polling at startup.
3. **Downgrade & Replay Protection Without CA Timestamp Authority (§2.1):**
   - Without an RFC 3161 Timestamp Authority (TSA) or OCSP responder, replay and freeze protection must be architected into the update metadata itself.
   - *Deficiency:* Section 2.1 specifies only version monotonicity. There is no mechanism defined to prove manifest freshness or prevent replay of superseded manifests without a TSA.
4. **Mid-Swap Power Loss Rollback & PR 2 Finalize-Journal Reuse (§2.3):**
   - Section 2.3 only considers post-replacement startup failures (*"If the new build fails to start, the retained previous build is the rollback target"*).
   - *Fatal Omission:* There is **zero coverage of mid-swap power loss or process termination**, and **zero reuse of PR 2 finalize-journal architecture**.
   - PR 2 (`codex/usagi-finalize-pr2`, verified in `darius-review-usagi-pr2-finalize-2026-11-07.md`) established a battle-tested crash-resilient journal pattern for filesystem modifications:
     1. Durable intent record committed before operation (`Step::Prepared`);
     2. Native replacement/rename on NTFS;
     3. Metadata sync (`Step::MetadataSynced`);
     4. Completion commit (`Step::BeforeCompletion` -> `Completed`);
     5. Automatic startup recovery reconciliation (`recover_finalizations()`).
   - Shen's design does not mention redb, journaling, transaction stages, crash cut points, or startup reconciliation for an interrupted swap. If power fails mid-swap (e.g. while renaming or copying files), the installation is left corrupted without a journal to detect the partial state or restore the retained previous build.

**Gate (b) Result:** **FAIL**

---

### Gate (c): Boundaries
**Criteria:**
- `SCHEMA_VERSION` stays 2;
- Zero telemetry;
- No admin rights, services, or HKLM writes;
- Does not silently widen `AGENTS.md` section 7 exceptions.

**Audit & Findings:**
1. **Schema Invariance (§2.4):**
   - Section 2.4 explicitly specifies: *"Schema stays 2 unless Cino orders a bump. No change to the download engine, IPC, or multi-path."*
2. **Zero Telemetry (§2.4):**
   - Section 2.4 confirms: *"No telemetry, no crash reporting, no analytics. The updater adds no counters, no session pings, no 'first run' ping."*
3. **No Admin Rights or Services (§2.3):**
   - Section 2.3 mandates: *"Staging and rollback live per-user only (same install scope as today: per-user install, no HKLM, no admin, no services, no scheduled tasks)."*
4. **AGENTS.md Section 7 Exceptions (§1.3, §2.4):**
   - Section 1.3 explicitly records that the narrow update-check exception under `AGENTS.md` §7 requires updating `PRIVACY.md`, `README.md`, `lib.rs`, and `AGENTS.md` §7 in the same implementation slice, accurately stating what outbound network traffic is introduced. No unauthorized registry keys, services, or background daemons are introduced.

**Gate (c) Result:** **PASS**

---

### Gate (d): Internal Consistency
**Criteria:**
- Key terms (`pin`, `manifest`, `staging`) used consistently;
- No placeholder sections;
- Every decision needed from Cino is listed explicitly at the end.

**Audit & Findings:**
1. **Term Consistency (§2.1, §2.2, §2.3):**
   - The terms `pin`, `manifest`, and `staging` are applied consistently with defined roles throughout the architecture.
2. **Placeholder Sections & Deferrals (§0, §3, §4, §5):**
   - *Title & Header:* The document retains internal draft markers (§0: *"# U2 updater design (DRAFT - not filed, not posted)"*; line 7: *"Status: DRAFT prepared 2026-11-09. Not filed to any branch, not posted to the gateway, not reviewed."*), conflicting with its official submission on branch `shen/u2-design`.
   - *Deferred Scope:* Section 5 Q1 openly defers the revocation and rotation story (*"No rotation story is decided here"*), treating a core dispatch requirement as an unanswered open question. Section 5 Q2 defers the initial pin bootstrap procedure without proposing an implementation.
   - *Packaging Exclusion:* Section 3 defers G7 packaging and installer contracts entirely.
   - *Verification Placeholders:* Section 4 provides high-level testing bullet points without test fixture structures, mock HTTP server contracts, or fault injection definitions.
3. **Decisions-Needed List (§5):**
   - Section 5 explicitly enumerates 5 structured open questions for Cino (Q1: Key rotation/revocation, Q2: Pin bootstrap, Q3: Retention policy, Q4: Update origin and hosting, Q5: Explicit start authorization).

**Gate (d) Result:** **FAIL**

---

## 3. Summary of Gates & Findings

| Gate | Description | Status | Primary Section Evidence |
|:---:|---|:---:|:---|
| **(a)** | Scope Fidelity (Trust anchor, update flow, staging/verification, atomic swap/rollback, replay protection, revocation playbook, G7 packaging) | **FAIL** | §2.3 (no atomic swap design); §2.1 (no replay protection); §5 Q1 (revocation playbook omitted); §3 (G7 packaging excluded) |
| **(b)** | Owner Decisions Honoured (Self-signed pin, no-beacon user-initiated check, no-CA replay protection, mid-swap power loss rollback via PR 2 journal) | **FAIL** | §2.3 (zero mid-swap power loss coverage, zero PR 2 journal reuse); §2.1 (no CA-free replay architecture); §2.2 (startup check ambiguity) |
| **(c)** | Boundaries (SCHEMA_VERSION=2, zero telemetry, per-user install, no admin/services/HKLM, AGENTS.md §7 respected) | **PASS** | §1.3, §2.3, §2.4 (strict boundary adherence, zero telemetry, Schema 2 pinned, no elevated privileges) |
| **(d)** | Internal Consistency (Consistent terminology, absence of draft/placeholder sections, explicit Cino decisions list) | **FAIL** | §0, §7 (unfiled draft markers); §5 Q1, Q2 (placeholder deferrals of core design); §3, §4 (abstract verification and packaging deferral) |

---

## 4. Actionable Remediation for Shen

To achieve a passing review on revision, the architecture seat should address the following specific deficiencies:

1. **Architect Atomic Swap & Mid-Swap Power Loss Rollback (§2.3):**
   - Detail the Windows NTFS atomic swap protocol for in-use binaries: specify how the running `udm.exe` is renamed (e.g. to `udm.exe.old`), the staged candidate moved into place, and the process restarted without requiring elevated administrator rights.
   - **Reuse PR 2 finalize-journal thinking**: define a persistent journal transaction (recorded in `udm.redb` or a dedicated update journal file) with explicit phase markers (`Step::Prepared`, `Step::OldRenamed`, `Step::NewStaged`, `Step::Completed`).
   - Define a startup recovery reconciliation routine (`recover_updater()`) that detects an interrupted swap resulting from mid-swap power loss, re-verifies hashes, and either completes the replacement or safely restores the `.old` binary before launching the UI.
2. **Formulate Replay & Freeze Protection Without CA Timestamp Authority (§2.1):**
   - In the absence of an RFC 3161 TSA, design a deterministic replay protection mechanism:
     - Incorporate a monotonically increasing integer manifest sequence number (`manifest_epoch`) in addition to semantic versioning;
     - Include an explicit signed timestamp with a maximum validity window (`valid_until` / max age, e.g. 14 days) and evaluate it against client local time with sanity checks;
     - For interactive checks, include a client-generated nonce in the manifest request URL or evaluate cached manifests against the last-observed valid sequence number.
3. **Develop the Revocation & Compromised-Key Playbook (§2.1, §5 Q1):**
   - Eliminate the Q1 placeholder deferral by providing a concrete architectural playbook for key rotation and revocation:
     - Define a dual-signature transition scheme (manifest signed by both old and new keys during planned rotation);
     - Specify a secondary embedded fallback/recovery public key pin used exclusively for key replacement;
     - Specify client behavior when encountering a revoked key or invalid signature (fail closed, log error locally, refuse staging, surface clear notice to user).
4. **Define Integration Contract with G7 Packaging & Release Workflow (§3):**
   - Remove the blanket non-goal exclusion of packaging and specify the technical interface between U2 and G7:
     - Specify how the self-signed publisher public key pin is provisioned and embedded in the Inno/NSIS installer and CLI builds;
     - Define the structure of update payload archives (e.g. `.zip` containing `udm.exe`, `udm-cli.exe`, assets) and directory layouts for both per-user installed (`%LOCALAPPDATA%\Programs\UDM`) and portable modes;
     - Define the CI release manifest generation and signing step (`cargo run -p udm-publisher-tool -- sign-manifest ...`).
5. **Clarify Update Trigger Semantics vs No-Beacon Invariant (§2.2):**
   - Remove the ambiguous phrasing in §2.2 (*"The check must not run at startup unless the user enabled it"*).
   - Reaffirm strictly that update checks are **user-initiated only via explicit manual action** (e.g. clicking "Check for Updates" in the GUI or running `udm-cli update check`), ensuring zero automatic background network traffic on startup or schedule, fully honoring the README and PRIVACY.md promises.
6. **Eliminate Draft Markers and Specify Verification Test Harness (§0, §4):**
   - Remove the obsolete header lines marking the deliverable as an unfiled draft.
   - Expand §4 verification gates with concrete test specifications: define mock HTTP update server fixtures, positive verification of signed manifests, negative tests for corrupted signatures and downgraded sequence numbers, and fault-injection test scenarios simulating process termination at each journal step.

---

## 5. Review Conclusion & Merge Readiness

The U2 authenticated updater design deliverable (`review-artifacts/shen-u2-design-2026-11-09.md`) on branch `shen/u2-design` (commit `fb4486e`) demonstrates rigorous compliance with project boundaries and privacy invariants (Gate c PASS). However, it lacks essential technical architecture for atomic swap mechanics, omits replay protection without a CA timestamp authority, fails to cover mid-swap power loss using PR 2 finalize-journal patterns, defers the revocation playbook, and excludes packaging integration.

**Overall Verdict: FAIL.**  
Branch `shen/u2-design` is **NOT** cleared for merge into `main`. The branch remains untouched in local git. Revision is returned to Shen for architectural completion.
