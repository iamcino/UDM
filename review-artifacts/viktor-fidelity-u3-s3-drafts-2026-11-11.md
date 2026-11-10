# Viktor fidelity review — U3 and S3 dispatch drafts (not issued)

| | |
|---|---|
| Verdict | **U3 REVISE. S3 REVISE.** |
| Date | 2026-11-11 |
| Reviewer | Viktor (reviewer seat). Drafts not edited. Nothing dispatched. |
| Drafts | `C:\projects\u3-envelope-draft.md`, `C:\projects\s3-envelope-draft.md` (outside the repo; both still marked NOT YET ISSUED) |
| U3 authority read | U2 design REV1: `review-artifacts/shen-u2-design-2026-11-09.md` (revision commit `7607c74`, merged `5fa5bab`). There is no `docs/shen-u2-design-2026-11-09-REV1.md` in this tree; that artifact is the REV1 text. U2 caller contract read at `shen/u2-implementation` `3d4b097` (`VerifiedManifest::epoch`). O2 taken as the draft states it: both public release hosts, EasyKey-style sequential fallback with working-host memory, no dedicated host. |
| S3 authority read | Confirmed design `review-artifacts/zed-transport-design-2026-11-10.md` on `zed/transport-design` at `6ce198c` (Viktor confirm `3b41e2b`). S1 merge `60775ec` and S2 merge `7ea083f` are ancestors of local main. |

## U3 REVISE

Lines that hold:

- Authority and scope line 8 match O2 as stated: exactly the two release hosts, configuration with no third origin, GitHub then GitLab, one origin at a time, working host remembered for the session, Yeager parallel query not adopted, no dedicated host.
- Line 9 holds the hard rule that a failed manifest check issues no package request to any origin.
- Line 10 holds HTTPS only, rustls, the OS trust store, and 30 seconds per request. Refusing a redirect to a non-HTTPS URL is the same HTTPS rule.
- Line 11 holds Range resume, whole-file SHA-256 before handoff, and staging / rename / rollback deferred to U4, with U3 handing off bytes in a caller-provided location.
- Line 12 holds no polling. Privacy defaults stay U7.
- Base `3d4b097` matches the landed U1+U2 PASS.

### Line 9 — sequencing gap on the success path

> the signed manifest is fetched and FULLY verified first (unit U2 verification: Ed25519 signature against the pinned keys, canonical JSON, monotonic version, epoch strictly greater, validity windows). A manifest that fails any check ends the attempt: no package request is issued to any origin.

REV1 section 2.1 accepts a manifest only when `manifest_epoch` is strictly greater than the stored `last_seen_epoch`, and then: on acceptance, `last_seen_epoch` is updated durably before any payload download. Unit U2 is pure and side-effect free. `VerifiedManifest::epoch` at `3d4b097` states the caller stores that epoch before any payload download. Line 9 states the failure path and then goes on to the package. The durable epoch write is the step between a passing verify and the first package byte. It is absent.

Same line, two further gaps:

- REV1 section 2.1 requires an interactive manifest GET to append a random nonce query parameter. The nonce is a cache-buster. Authenticity stays the signature, the epoch, and the validity window. The fetch unit never says this.
- "pinned keys" is broader than Unit U2. U2 verifies a signature for the pinned publisher key. The recovery key does not sign regular manifests (REV1 section 2.1). The parenthetical should name the publisher key and the U2 verifier, not both pins.

"Ends the attempt" needs one reading made explicit. The colon limits it to "no package request". A transport failure, and a manifest that fails verification, still follow line 8 for the other configured origin's own manifest. A refused manifest must not be shopped for a package. It also must not erase the other official origin.

### Line 10 — added redirect host ban; dropped retry rule; dropped pin boundary

> Transport: HTTPS only, rustls with the OS trust store; 30 second timeout per request; no redirects to non-HTTPS or to hosts outside the two configured origins.

REV1 section 2.1 requires HTTPS, rustls, and the OS trust store. It does not allowlist redirect hosts. O2 names the two release hosts and points at EasyKey and Yeager. Both of those updaters follow HTTPS redirects because the release file lives on another host (`Updater.cpp` comment in EasyKey; `http::get` comment in Yeager `crates/app/src/updater.rs`). A GitHub or GitLab release asset URL that redirects to the host's asset CDN is still that origin. Refusing every host outside `github.com` and `gitlab.com` is new scope, and it makes the two O2 hosts unable to deliver the asset. Keep the non-HTTPS refusal. Drop the unconfigured-host refusal.

The same sentence stops at the timeout. REV1 section 2.1 also sets the retry rule: transient network errors at most twice, backoff 1 s then 3 s; HTTP 4xx is never retried; HTTP 5xx is retried once, then reported as failure. Stating 30 s alone reads as a replacement of that rule.

Also absent from the transport bullet, and required where this unit builds the TLS client: TLS protects the transport only; update trust is the publisher pin, never the certificate; the updater pin must not be installed as a download trust root (REV1 sections 2.1 and 2.4).

Cancellation is part of the same wire protocol and is absent: the user may cancel a manifest fetch or a payload download; cancellation aborts the transfer and discards the partial. A partial kept for Range resume is not a staged candidate, and a cancelled partial is not handed on.

### Line 11 — Range and hash rules thinner than REV1

> Package download supports Range resume; the completed file is verified against the whole-file SHA-256 from the verified manifest BEFORE it is handed on; a hash mismatch discards the bytes. Staging, rename swap and rollback are unit U4 and are OUT of scope here - U3 delivers bytes verified in a caller-provided location only.

Whole-file SHA-256 before handoff, discard on mismatch, and U4 deferral stay. REV1's resume paragraph adds two rules this sentence does not: resume requires HTTP 206 with the matching range; a server that does not support Range restarts from byte 0. A 200 that ignores the range must not complete a partial.

REV1 section 2.5 is a second check the sentence does not carry. The payload is a zip. The manifest `files` list (normative in section 2.1, and the U2 model at `3d4b097`) stores path, SHA-256, and size per member. There is no archive-level hash field. After extraction and before staging, each member is verified, and a member missing from the manifest or a manifest path missing from the archive is a refusal. "Whole file" in the resume paragraph means hash the reassembled download, not the resumed suffix. It does not replace the member check. If that check is U4's first act, the envelope has to say so. As written, U3's handoff is the last verification named, and U4 is told only to stage.

### Line 14 — the negative test locks in the added ban

> Negative: non-HTTPS redirect refused; redirect to an unconfigured host refused.

The non-HTTPS case matches line 10's HTTPS rule. "Redirect to an unconfigured host refused" is the added ban. The test list also does not cover the durable epoch write before any package byte, the nonce, the retry matrix, 206 versus a range-ignoring 200, restart from byte 0, or member-hash refusal.

## S3 REVISE

Lines that hold, in spirit, against the confirmed design:

- Line 8 keeps the product cap: at most 2 paths per task, one per family, and the S1/S2 selection order stays.
- Line 9 keeps proxy ineligibility, I5 `EngineConnections` Unavailable, and section 2.3 logical-versus-effective URL (option a) unchanged.
- Line 10 keeps reclaim on the committed durability checkpoint plus allocation-epoch checks. That is section 5: `durability::prepare` then a successful redb commit; live `segment.done` is not the handoff offset; the worker is joined before the epoch increments.
- Line 12 keeps Proof A attribution: cases attributable to this slice, case by case, and anything not run is NOT RUN with attribution, including later slices and WAN campaigns.
- Line 14 keeps no measurement on the owner line and no temporary IPv6 disable.
- Citations `6ce198c`, confirm `3b41e2b`, S1 `60775ec`, and S2 `7ea083f` are the right commits.

### Lines 6 and 7 — scope is the S1 client split, already merged

> S3 makes H2 run truly in parallel using independently built clients (the groundwork finding stands: H1/H2 share one reqwest client per NetStack today, so real parallel H2 requires separately built client instances with their own connection pools)

> Per-family BUILT clients with connector-level family verification (never clones).

Confirmed section 3, S3 row: a parallel H2 connection experiment, initially two independently built pool instances on one family. The evidence is an H2-capable fixture with ALPN confirmation and server accept/connection ids proving two actual sessions. Clones or idle-max changes cannot prove it. H1 fallback observations stay separate. Connection experiments hold family and path count fixed. Section 7: S3 and S4 need an explicit bounded budget and stay separate from the two-path default. Section 4 and the confirm at `3b41e2b` say the same: the cap is not two sockets and not two sessions per transport, and S3 stays outside that cap.

S1 already built one independently built reqwest client per family (`Http12Client::family` on main; S1 evidence: two clients, one per family, connector-level peer check, never a clone as the pin). One family client still has one pool, so two H2 requests on that family share one session. That residual is what S3 exists to test. "One reqwest client per NetStack today" was the pre-S1 groundwork fact. It does not stand after `60775ec`.

Line 7, as an invariant, correctly forbids regressing to clones. As the only construction requirement in the scope list, it tells Zed to build the per-family clients S1 already shipped. The operative S3 requirement is the second pool instance on one family, with the explicit budget section 7 requires, without raising the product path cap on line 8.

### Line 8 — cap kept, experiment budget missing

> Path cap stays at most 2 paths per task, one per family; dual-family selection order from S1/S2 unchanged in spirit.

The cap sentence is the invariant and it stays. Section 7 says the same-family experiment is separate from this default and needs its own bounded budget. The draft never opens that budget, so the cap as written is the ceiling of the slice and forbids the confirmed S3 shape (two sessions on one family, path count held fixed).

### Line 12 — attribution held, session proof omitted

> the design Proof A cases attributable to S3, run and reported case by case; anything not run is NOT RUN with attribution (later slices, WAN campaigns).

Attribution discipline survives. The S3 row's own proof does not: H2 ALPN plus server accept/connection ids for two actual sessions, H1 observations reported separately, clones and idle-max changes not accepted as that proof. Equal-concurrency discipline on any comparative numbers is consistent with the benefit-gate package and does not authorize an owner-line run. Line 14 already forbids that run. S3's required result is the local two-session proof, not a Proof B cell.

## Clearance

U3 clears when the success path stores `last_seen_epoch` durably before any package request, the manifest nonce and the retry rule are in the fetch bullet, redirects stay HTTPS without an asset-host ban, Range requires 206 or else restarts from byte 0, and the per-file manifest hashes are assigned to U3 or named as U4's entry check. The line 14 host-ban test goes with the ban.

S3 clears when the scope is two independently built pool instances on one family, with the section 7 budget stated as separate from the unchanged two-path cap, and the proof is two sessions by ALPN and server accept/connection ids. Per-family built clients stay as an invariant already landed in S1, not as the work of this slice.
