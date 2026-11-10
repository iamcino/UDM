# Extension Implementation — P0 Owner Contract (2026-11-10, rev. 3)

Status: ADOPTED, revised after Viktor's fidelity rebuttal (note `8608f5a`,
REVISE) — rev. 3 corrects transcription drift found in rev. 1; the groundwork
artifact's own wording governs wherever a summary differs from it.

Basis: `review-artifacts/zed-extension-packaging-groundwork-2026-11-10.md`
(Zed; accepted by Garen; rebuttal PASS by Viktor `f3208fc`). All seven owner
decisions were answered by Cino on 2026-11-10, adopting the groundwork's
recommended package. The implementation phase was scheduled by Cino on
2026-11-10. Where a decision's adopted answer reached the coordinator through
Zed's decision relay rather than the artifact's recommendation text, that
provenance is stated explicitly (see decision 2).

## The seven decisions (owner answers, binding for P1–P7)

1. **Distribution routes.** Chrome Web Store and listed Firefox AMO are the
   consumer routes. Deterministic developer loading is used for immediate E2E.
   Self-hosted CRX is unsuitable for ordinary unmanaged Windows Chrome under
   current product constraints. Edge Add-ons is NOT decided by the adopted
   recommendation: per the groundwork it remains, if desired, a separate
   owner-selected listing/ID — it is neither adopted nor foreclosed here.
2. **Accounts and keys.** The groundwork authorizes no account creation or
   submission. The adopted answer (decision relay, 2026-11-10) assigns store
   accounts, registration fees, publisher identity and signing-key custody to
   the owner personally; any account creation or store submission still needs
   its own owner instruction at the time.
3. **Browser matrix and host identity.** Simultaneous browsers (Chrome, Edge,
   Chromium, Firefox) are supported by FIXING the host identity mechanism: the
   host validates the browser-provided invocation identity against the
   registered allowed identity. No isolation promise is made on the shared
   `udm-host.caller` sidecar; resolving the single-sidecar conflict is P1 work.
4. **Registration consent.** Native-host registration is an explicit, unchecked
   per-browser opt-in in the installer, plus manual repair. Silent installs
   never opt in by default.
5. **Data roots.** Custom/shared/portable data roots are supported only where
   a durable recorded binding exists. No reliance on a transient environment
   inherited only by the registering shell.
6. **Uninstall.** Uninstall removes owned startup and native-host registry
   entries and generated registration assets, while retaining downloads, the
   engine DB and the handoff recovery journal, with foreign/newer
   registrations preserved — and without recursive user-data deletion.
7. **Compatibility.** App and host ship from the same commit. Wire v1 stays
   compatible across extension updates until an explicitly versioned
   migration. Old/new matrix tests are required. Store updater behaviour is
   disclosed independently of the unimplemented app updater.

## Entry blockers the phase must clear (from the groundwork, source-proven)

- B1: real Chrome/Firefox launches pass arguments; `crates/host/src/main.rs`
  routes ANY arguments to registration, so a real browser launch ends in
  usage/status 2 instead of the bridge. P1 fixes argument dispatch:
  maintenance flags are recognized separately from the documented browser
  invocation shapes.
- B2: the single `udm-host.caller` sidecar is overwritten per registration and
  the bridge never reads the browser origin/ID, so multi-browser traffic can
  be mislabelled. P1 adds validated invocation identity per decision 3.
- Also recorded: unregister cleanup is incomplete (P2 scope); the
  `extension/handoff.js` `fx.abort` call and the post-cancel
  kept-by-browser outcome reporting are P3 scope; the hardcoded host package
  version (0.1.0, versus the build-derived workspace version), with the extension versions separately hardcoded in the manifest json files, is P4 scope.

## Phase plan (groundwork Part B, summarized faithfully)

- P0 — this contract; distribution/identity inventory; privacy/release
  contract docs. Review: Garen, then Viktor. No publication implied.
- P1 — host launch/identity readiness (`crates/host`): B1 + B2,
  parsing/rejection and identity-isolation tests, stdio tests with actual
  browser argument shapes.
- P2 — registration lifecycle: transactional register/re-register/unregister,
  ownership-aware, error-reporting; disposable HKCU/filesystem test matrix;
  explicit Edge/Chromium support added here if selected.
- P3 — owed development E2E against unpacked Chrome and temporary Firefox
  BEFORE installer coupling, including the `fx.abort` correction and
  post-cancel outcome/recovery reporting fixes.
- P4–P7 — per the groundwork plan: version/compatibility alignment (including
  the hardcoded-version defect), opt-in install and removal, and installed
  acceptance/handoff. Store-listing IDs belong to the steps that pin them,
  and NO store submission, signing or publication happens without an
  explicit owner instruction first (the P6 gate). The P7 gate stands as written in the groundwork: release remains a separate owner approval through the GitLab snapshot tooling.

## Privacy/release contract points

- The extension and host collect no telemetry, consistent with the product
  invariants (no telemetry anywhere in UDM).
- Registration is HKCU-only: no HKLM, no administrator rights, no services,
  and no Windows configuration changes.
- Registration writes are disclosed opt-ins only (decision 4); nothing is
  written silently beyond them.
- Store listings, IDs and submissions are owner actions (decision 2); the
  phase prepares, the owner publishes.

## Sequencing note (coordinator, 2026-11-10)

P0 is authored by Garen and reviewed by Viktor. P1 is dispatched to Zed
after the transport S2 package lands, so one seat never carries two heavy
packages at once. Each subsequent step is dispatched as its own package with
the usual gates (author gates, Darius independent review where the step
ships behaviour, owner merge decision).
