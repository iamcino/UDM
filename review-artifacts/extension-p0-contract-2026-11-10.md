# Extension Implementation — P0 Owner Contract (2026-11-10)

Status: ADOPTED. This document is the contract basis for the extension implementation
phase (P0–P7). It succeeds the groundwork artifact
`review-artifacts/zed-extension-packaging-groundwork-2026-11-10.md` (Zed, accepted by
Garen, rebuttal PASS by Viktor `f3208fc`). All seven owner decisions were answered by
Cino on 2026-11-10: the recommended package from the groundwork was adopted wholesale.
The implementation phase was scheduled by Cino on 2026-11-10.

## The seven decisions (owner answers, binding for P1–P7)

1. **Distribution routes.** Chrome Web Store and listed Firefox AMO are the consumer
   routes. Deterministic developer loading is used for immediate E2E. Self-hosted CRX
   is not a route (unsuitable for ordinary unmanaged Windows Chrome). Edge Add-ons is
   not a separate store route.
2. **Accounts and keys.** Store accounts, registration fees, publisher identity and
   signing-key custody are the owner's personally. No account creation or store
   submission is authorized yet; those steps return to the owner when the phase
   reaches them.
3. **Browser matrix and host identity.** Simultaneous browsers (Chrome, Edge,
   Chromium, Firefox) are supported by FIXING the host identity mechanism: the host
   validates the browser-provided invocation identity against the registered allowed
   identity. No isolation promise is made on the shared `udm-host.caller` sidecar;
   resolving the single-sidecar conflict is P1 work.
4. **Registration consent.** Native-host registration is an explicit, unchecked
   per-browser opt-in in the installer, plus manual repair. Silent installs never
   opt in by default.
5. **Data roots.** Custom/shared/portable data roots are supported only where a
   durable recorded binding exists. No reliance on a transient environment inherited
   only by the registering shell.
6. **Uninstall.** Uninstall removes owned startup and native-host registry entries
   and generated registration assets. Downloads, the engine DB and the handoff
   recovery journal are retained. Foreign or newer registrations are preserved.
7. **Compatibility.** App and host ship from the same commit. Wire v1 stays
   compatible across extension updates until an explicitly versioned migration.
   Old/new matrix tests are required. Store updater behaviour is disclosed
   independently of the (separately implemented) app updater.

## Entry blockers the phase must clear (from the groundwork, source-proven)

- B1: real Chrome/Firefox launches pass arguments; `crates/host/src/main.rs` routes
  ANY arguments to registration, so a real browser launch ends in usage/status 2
  instead of the bridge. P1 fixes argument dispatch: maintenance flags are
  recognized separately from the documented browser invocation shapes.
- B2: the single `udm-host.caller` sidecar is overwritten per registration and the
  bridge never reads the browser origin/ID, so multi-browser traffic can be
  mislabelled. P1 adds validated invocation identity per decision 3.
- Also recorded: unregister cleanup is incomplete; `extension/handoff.js` calls a
  nonexistent `fx.abort`; the host package version is hardcoded 0.1.0 while the
  build derives the workspace version. These are P1/P2 scope, not contract changes.

## Phase plan (from the groundwork, unchanged)

- P0 — this contract; distribution/identity inventory; privacy/release contract
  docs. Review: Garen, then Viktor. No publication implied.
- P1 — host launch/identity readiness (`crates/host`): B1 + B2, parsing/rejection
  and identity-isolation tests, stdio tests with actual browser argument shapes.
- P2 — registration lifecycle: transactional register/re-register/unregister,
  ownership-aware, error-reporting; disposable HKCU/filesystem test matrix.
- P3–P7 — per the groundwork plan: packaging wiring (host into the build and
  installer per decisions 4–6), per-browser registration matching the real
  extension IDs from the store listings, real-browser E2E with a human watching
  the first Chrome and Firefox flows, and release readiness under decision 7.

## Privacy/release contract points

- The extension and host collect no telemetry, consistent with the product
  invariants (no telemetry anywhere in UDM).
- Registration writes are disclosed opt-ins only (decision 4); nothing is written
  silently beyond them.
- Store listings, IDs and submissions are owner actions (decision 2); the phase
  prepares, the owner publishes.

## Sequencing note (coordinator, 2026-11-10)

P0 is authored by Garen and reviewed by Viktor. P1 is dispatched to Zed after the
transport S2 package lands, so one seat never carries two heavy packages at once.
Each subsequent step is dispatched as its own package with the usual gates
(author gates, Darius independent review where the step ships behaviour, owner
merge decision).
