# Viktor fidelity review — record-signing envelope draft v1

| | |
|---|---|
| Verdict | **REVISE. 5 drifts.** |
| Date | 2026-11-13 |
| Reviewer | Viktor, one-off. The 2026-11-12 19:37 formation still routes envelope fidelity to Sona. Her opencode channel is down (coordinator-verified twice at 00:52–00:57 +07: every opencode run dies at init with EUNKNOWN). Garen reassigned this review under the standing fallback rule. The formation is unchanged. |
| Draft | `recordsign-envelope-draft.md` (worktree root). Not edited. Nothing dispatched to Shen. |
| Code | Private main `72d2869`. `crates/publisher-tool/src/main.rs`, `crates/publisher-tool/src/lib.rs`, `crates/core/src/update_records.rs`, `crates/core/src/update_fetch.rs`, `crates/core/src/update_records_tests.rs`, `crates/core/src/update_fetch_tests.rs`, `crates/core/tests/u8_verification_harness.rs`. Those publisher-tool and records sources are identical at `fdcecd5` and at `72d2869`. |
| Landing | This note only, on `viktor/recordsign-review`. |

The draft adds `sign-rotation` and `sign-revocation` to the existing offline tool. The client already verifies those records. Five places tell the tool to accept, omit, or refuse something other than what `RotationRecord::verify`, `RevocationRecord::verify`, and the two `accept_*` methods do. The two signer roles are the verifier's two shapes. The round-trip the draft names is writable on the public API. Those two checks are below, ahead of the drifts.

## Particular checks

### The two producer shapes

`accept_rotation_record` and `accept_revocation_record` consume exactly two kinds.

A rotation has `kind` `"rotation"` and exactly one signature (`one_signature`, `update_records.rs` lines 1074–1086). The signer is the session's current publisher: the compiled publisher, or the adopted successor once `now_unix >= cutover_at` of the stored rotation (`required_rotation_signer`, lines 986–991; `accept_rotation` docs, lines 621–623). The module comment states that role (lines 3–4). A TEST recovery key in the signature fails `RecordError::WrongSigner` (`recovery_key_cannot_sign_a_rotation_or_a_manifest_or_be_revoked`, lines 395–401). The compiled recovery key fails `RecordError::RecoveryKeyForbidden` (`verify`, lines 333–338).

A revocation has `kind` `"revocation"` and exactly one signature. The signer is the recovery identity from `set_recovery_key` or from `open`. A TEST publisher key in the signature fails `WrongSigner` (`revocation_is_signed_by_the_recovery_key_and_then_blocks_that_publisher`, lines 434–438). A recovery identity that is the compiled publisher fails `RecoveryKeyForbidden` (`RevocationRecord::verify`, lines 454–456; `reject_publisher_as_recovery`, lines 994–1000).

No third kind parses. A second signature is `Malformed`. The draft's two roles match this. The rotation bytes the draft describes do not: drifts 1 and 2 omit `new_public_key` as raw key bytes and omit `window_until`. With those two corrections, the two commands produce the two shapes and no other.

### The round-trip is writable on the public API

The draft's proof (line 20) is a package test that passes tool bytes to `FetchSession::accept_rotation_record` and `accept_revocation_record`, then checks two observables: a client that accepted the rotation verifies a dual-signed manifest, and a client that accepted the revocation refuses that key with `Refusal::RevokedKey`. Both are reachable without a client change and without the private U8 TLS fixture.

- `FetchSession::with_tls`, `Origin::new`, and `os_trust_config` are public (`update_fetch.rs` lines 74–80, 309–315, 771). `TrustRoot`'s fields are public (`update_manifest.rs` lines 92–97), so the session's publisher is the TEST public key. `open` installs the compiled recovery key (lines 296–301). The test uses `with_tls`.
- `with_tls` leaves recovery empty (line 334). `accept_rotation_record` (lines 385–401) and `accept_revocation_record` (lines 408–419) call `recovery_identity` and return `FetchError::Trust` until `set_recovery_key` (lines 345–349, 430–439). The recovery key is a third TEST key: not the publisher, and not the successor. `set_recovery_key` takes the raw public key and the pin `Ed25519Identity::from_pinning` recomputes.
- `accept_rotation_record` takes `now_unix` and `last_seen_epoch`. `now_unix` is strictly before `cutover_at`. `announced_epoch` equals `last_seen_epoch` or the next epoch (`epoch_is_bound`, lines 1017–1025). The test chooses both. `RotationRecord::from_json` is public, so the test reads the tool's `issued_at`, `cutover_at`, and `window_until` back out of the file.
- The dual-signed manifest is two calls to public `sign_manifest` (`lib.rs` lines 191–265) with the same `now_unix`, previous manifest, and payload, one call per key. `Manifest::canonical_bytes` covers every field except `signatures` (`update_manifest.rs` lines 277–312). `Manifest` and `ManifestSignature` fields are public, so the test copies both signatures onto one value. `client_trust` (lines 423–427) and `ClientTrust::decision` are public. `Manifest::verify_governed` (`update_manifest.rs` lines 390–481) returns `VerifiedManifest::signer_pins` (lines 152–155). During the window those pins are the retiring key and the successor. `either_key_authorizes_during_the_dual_window_and_only_the_new_key_after_it` already accepts that pair (lines 318–327). `Keypair::ring` is private (`lib.rs` line 95). The test does not need it.
- After `accept_revocation_record`, `verify_governed` on a manifest signed by that publisher returns `Refusal::RevokedKey` (`update_manifest.rs` lines 442–445). The records test asserts that variant (lines 449–456). Case 9's `verify_served` is the same call: session decision, then `verify_governed`, then `Refusal::RevokedKey` (`u8_verification_harness.rs` lines 30–48 and 514–518).

`crates/core/tests/common/u8_fixture.rs` is the harness's private server. The publisher-tool crate cannot import it. The draft's parenthetical asks for the observables, and `verify_governed` plus `signer_pins` are those observables. Case 13 also fetches the dual-signed manifest over TLS (`case13_dual_signed_manifest_fetch_after_rotation`, lines 531–587). The draft does not require that fetch. Rebuilding the fixture would be a new server, and this package does not need one.

Each `sign_manifest` call still writes one signature. The CLI still refuses a second `--key` (`second_key_flag_is_refused_by_the_cli`). Assembling the two signatures in the test does not change `sign-manifest`.

## Drifts

### 1. A successor pin is not a rotation the verifier can accept

Draft line 15, inputs: "the successor public key (or its pin)".

The rotation wire requires `new_public_key` (`RotationWire`, `update_records.rs` lines 251–259). `from_json` accepts only 64 lowercase hex characters and decodes them as the raw 32-byte key (lines 283–294). The pin is SHA-256 of those bytes. The module comment states the rule: the record carries the new public key, the client computes the pin, and it does not trust a separately declared pin (lines 12–14). A pin does not decode to a public key. A record with a pin in `new_public_key`, or with the field absent, is `RecordError::Malformed`. `accept_rotation_record` then returns `FetchError::Trust`.

Corrected wording, in place of "the successor public key (or its pin)":

> The successor input is a public-key file: 64 lowercase hex characters, the `publisher.pub` format `keygen` already writes. The tool writes those characters as `new_public_key`. It computes the successor pin from the decoded bytes. It does not take a pin in place of the public key, and it does not write a declared pin into the record.

### 2. The rotation the verifier accepts has a dual window and an `issued_at`, and the draft's acceptance list stops early

Draft line 15 names five inputs: current publisher key file, successor, announced epoch, cutover epoch, cutover time. It then says the bytes are exactly what the verifier accepts, and lists three properties: signed by the current publisher key; `cutover_at` at least 30 days after `issued_at`; `cutover_epoch` strictly greater than the announced epoch. The refusal parenthesis names "cutover too soon" and "epoch not increasing".

`RotationRecord::verify` (`update_records.rs` lines 332–346) also runs `check_schedule` (lines 349–394) and `check_successor` (lines 397–408). The wire object carries `issued_at` and `window_until` beside `cutover_at` (lines 254–258). The canonical bytes cover `announced_epoch`, `cutover_at`, `cutover_epoch`, `issued_at`, `kind`, `new_public_key`, and `window_until` (lines 305–322).

Held, and left as written: "at least 30 days" matches `cutover_at < issued_at + MIN_ROTATION_LEAD_SECS` (lines 30–31 and 358–366). Exactly 30 days is accepted. "Strictly greater" matches `cutover_epoch < announced_epoch + 1` (lines 368–376). A gap larger than one is accepted. `rotation_schedule_rejects_a_short_lead_a_missing_cycle_and_a_long_window` (lines 155–219) refuses a short lead, an equal epoch, and a window of `MAX_DUAL_WINDOW_SECS + 1`, and it accepts the exact 30-day lead and the exact 30-day window.

Missing from the input list and from the acceptance list:

- `window_until`. The window must satisfy `cutover_at < window_until <= cutover_at + MAX_DUAL_WINDOW_SECS` (lines 33–39 and 378–392). Empty and longer than 30 days are `RecordError::DualWindowInvalid`. REV1 names no single length, so the operator supplies the end. The good fixture uses 10 days (test lines 59–68). There is no default in the code.
- `issued_at`. `sign_manifest` sets it from `now_unix` (`lib.rs` lines 183–184 and 249). The CLI reads the clock (`main.rs` lines 165–170). The same split applies here. `check_issued_skew` refuses an `issued_at` more than one day ahead (`update_records.rs` lines 41–44 and 1103–1113; test `an_issued_at_more_than_one_day_ahead_is_refused`, lines 620–637). A clock value is inside that bound for a client within a day of the tool.
- `announced_epoch == 0` is `Malformed` (lines 353–356).
- A negative `issued_at`, `cutover_at`, or `window_until` is `Malformed` (lines 350–351).
- The successor pin equal to the signing key's pin is `SuccessorRejected` (lines 397–401).
- The successor equal to the compiled recovery key is `SuccessorRejected` (lines 403–407). `accept_rotation` repeats that check against the session's recovery identity (lines 644–649). The tool sees the compiled constants. It does not see an arbitrary TEST recovery key unless that key is also an input, and this command does not take one.

"Epoch not increasing" is `ReleaseCycleTooShort`: `cutover_epoch` is not at least one past `announced_epoch`. It is not `AnnouncedEpochUnbound` (lines 1017–1025; test `announced_epoch_must_be_the_stored_epoch_or_the_next_one`, lines 574–591) and it is not `NotNewer`. Those two, plus `AnnouncementAfterCutover`, `RetiringKeyClosed`, and a revoked signer or successor, read client state the tool does not have. They stay in `accept_rotation`. The tool does not grow a stored-epoch flag to refuse them.

Corrected wording, replacing the sign-rotation bullet from "inputs:" through "not at the client.":

> Inputs: the current publisher key file (the existing seed file), the successor public-key file (drift 1), `announced_epoch`, `cutover_epoch`, `cutover_at`, and `window_until`. `issued_at` is the signing clock. The library function takes `now_unix`, as `sign_manifest` does. The CLI uses the clock. `issued_at` is not an operator flag.
>
> Output: one rotation record file. `kind` is `"rotation"`. `new_public_key` is the successor's raw public key. `announced_epoch`, `cutover_at`, `cutover_epoch`, `issued_at`, and `window_until` are the values above. Exactly one signature: `key_id` is the signing key's pin, and the signature is over `RotationRecord::canonical_bytes`.
>
> The tool refuses, and writes no file, when `verify` would refuse these inputs: `cutover_at` earlier than `issued_at` plus 30 days (exactly 30 days is accepted); `cutover_epoch` less than `announced_epoch + 1` (a larger gap is accepted); `announced_epoch` equal to 0; `window_until` at or before `cutover_at`, or later than `cutover_at` plus 30 days (exactly 30 days is accepted); a negative timestamp; successor pin equal to the signing key's pin; successor public key or pin equal to the compiled recovery key. Signing with the compiled recovery key is `RecoveryKeyForbidden` and is refused the same way. Adoption-time refusals stay in the client: `AnnouncedEpochUnbound`, `AnnouncementAfterCutover`, `NotNewer`, `RetiringKeyClosed`, and a revoked signer or successor.

### 3. The revocation record needs `issued_at`, and `key_id` has to be a publisher pin the recovery key is allowed to name

Draft line 16, inputs: "the recovery key file, the key_id to revoke." The output sentence says the file is "in exactly the form `accept_revocation_record` verifies" and does not name another field.

`RevocationWire` is `kind`, `key_id`, `issued_at`, and `signatures` (`update_records.rs` lines 264–268). Canonical bytes are `issued_at`, `key_id`, and `kind` (lines 437–446). `from_json` requires `key_id` to be 64 lowercase hex (lines 423–426). `verify` (lines 453–472) refuses a negative `issued_at`, an `issued_at` more than one day ahead, and a `key_id` equal to the recovery pin or to `RECOVERY_PIN_SHA256` (`RecordError::RevokesRecoveryKey`). The test `recovery_key_cannot_sign_a_rotation_or_a_manifest_or_be_revoked` asserts that last refusal and asserts the revoked set stays empty (lines 419–426). `issued_at` follows the same clock rule as drift 2.

Corrected wording, replacing the sign-revocation input and output sentences (the parenthetical is drift 4):

> Inputs: the recovery key file (the same seed format), and `key_id`, the pin of the publisher key to revoke. `issued_at` is the signing clock, library `now_unix` and CLI clock, and it is not an operator flag.
>
> Output: one revocation record file. `kind` is `"revocation"`. `key_id` and `issued_at` are the values above. Exactly one signature: `key_id` is the recovery key's pin, and the signature is over `RevocationRecord::canonical_bytes`.
>
> The tool refuses, and writes no file, when `key_id` is not 64 lowercase hex, when `key_id` equals the signing key's pin, or when `key_id` equals the compiled recovery pin (`RevokesRecoveryKey`).

### 4. The tool cannot classify a seed file as publisher or recovery, and the separation sentence would change `sign-manifest`

Draft line 16: "The tool never accepts a publisher key for this command (the recovery key never signs manifests or rotations, and the publisher key never signs revocations — the U5 separation, enforced in the tool as it is in the client)."

The seed file is 64 lowercase hex characters of a 32-byte seed (`lib.rs` lines 15–19). It has no role field. `keygen` writes that format for every TEST key. `load_keypair` derives the public key and stops (lines 121–132). `sign_manifest` signs with whatever seed it was given (lines 243–264). It does not read `update_pin`.

The client split on TEST keys is which identity the session holds. `accept_rotation` verifies against `required_rotation_signer`, so a rotation signed by the TEST recovery key is `WrongSigner` (test lines 395–401). `accept_revocation` verifies against the recovery identity, so a revocation signed by the TEST publisher key is `WrongSigner` (test lines 434–438). `RecoveryKeyForbidden` on a rotation signer fires for the compiled recovery key (lines 333–338). `RecoveryKeyForbidden` on a revocation signer fires when the recovery identity is the compiled publisher (lines 454–456). A TEST seed matches neither compiled constant (`update_records_tests.rs` lines 23–24).

A tool check that rejects "a publisher key" on `sign-revocation` has nothing to read except the compiled publisher pin. That check is real for the ceremony, and a TEST dry-run does not exercise it. The sentence also says the recovery key never signs manifests. Putting that refusal into `sign-manifest` changes `sign-manifest`. Line 23 forbids that change. The client already refuses a recovery signature on a manifest at verify time (`Refusal::RecoveryKeyForbidden`, `update_manifest.rs` lines 437–440; records test lines 409–417).

Corrected wording, replacing the parenthetical on the revocation command:

> The seed file has no role. `sign-rotation` signs with the key file it is given. `sign-revocation` signs with the key file it is given. `sign-manifest` and `keygen` stay as they are, including a `sign-manifest` that does not inspect the seed.
>
> The tool refuses a `sign-rotation` signing key whose public key or pin equals the compiled recovery key, and a `sign-revocation` signing key whose public key or pin equals the compiled publisher key. Those are the compiled-pin checks `verify` already makes. The tests do not use a real seed to reach them. Cross-wiring of two TEST keys is shown at the client: tool bytes signed by the recovery TEST key fail `accept_rotation_record` with `FetchError::Trust`, and tool bytes signed by the publisher TEST key fail `accept_revocation_record` with `FetchError::Trust`. The display text is `RecordError::WrongSigner` ("trust record is not signed by the required key"). The fetch API stringifies the record error (`update_fetch.rs` lines 397–398 and 415–416).

### 5. The Darius gate lists three refusals, and the verifier's record checks are the set above

Draft line 29: "refusal cases (short cutover, non-increasing epoch, wrong key for the record kind) each demonstrated refused by the tool."

"Short cutover" and "non-increasing epoch" are the two schedule examples from line 15. "Wrong key for the record kind" is the seed-role check drift 4 removes from the tool. The gate does not name `DualWindowInvalid`, `announced_epoch == 0`, successor-is-signer, successor-is-compiled-recovery, a non-hex `key_id`, or `RevokesRecoveryKey`. A tool that emits a 31-day window, or a revocation of the recovery pin, passes this gate and fails `verify`. The exact 30-day boundaries the schedule test accepts have to be demonstrated as accepted, so "short" is not implemented as "30 days or less".

Corrected wording, replacing the Darius gate bullet:

> Darius gate: the record bytes are audited against `RotationWire`, `RevocationWire`, `canonical_bytes`, and `verify` in `update_records.rs`. The tool refuses each of the following and leaves no output file: lead shorter than 30 days; `cutover_epoch` less than `announced_epoch + 1`; `announced_epoch` equal to 0; an empty dual window; a dual window longer than 30 days; successor pin equal to the signing key; successor public key equal to the compiled recovery public key; revocation `key_id` that is not 64 lowercase hex; revocation `key_id` equal to the signing key's pin; revocation `key_id` equal to the compiled recovery pin. The same suite shows an exact 30-day lead accepted and an exact 30-day window accepted. TEST-key cross-wiring is the `FetchError::Trust` pair in drift 4, demonstrated on `accept_rotation_record` and `accept_revocation_record`. No real seed is used.

## Checked, and not a drift

- The tool really has two commands. `main.rs` lines 21–23 and 63–79 dispatch `keygen` and `sign-manifest`. `fdcecd5` and `72d2869` have the same `main.rs`, `lib.rs`, `update_records.rs`, and `update_fetch.rs`. The draft's pin is the current bytes. Test helpers `rotation_bytes` and `u8_fixture::rotation_record_bytes` build records inside the usagi tests. They are not a ceremony tool.
- Lead and epoch direction, as stated on line 15, match `check_schedule`. The revision keeps "at least 30 days" and "strictly greater", and adds the window, the zero epoch, and the exact boundaries. It does not tighten either bound.
- After cutover the current publisher is the successor (`required_rotation_signer`). The draft's "current publisher key" is that phrase. The operator passes the key file. The tool does not decide which installed key is current, and it does not encode `TrustPhase`. The client opens the dual window only when the clock has reached `cutover_at` and the manifest epoch has reached `cutover_epoch` (`decision`, line 768; test `cutover_waits_for_both_the_clock_and_one_release_cycle`).
- Revocation permanence is `accept_revocation` (lines 697–719): immediate, the same record a second time returns `Ok`, and nothing installs a replacement key. `revoking_both_publisher_keys_leaves_no_in_band_replacement` (lines 469–508) is the empty-publisher end state. The draft does not contradict it. The record has no permanence field for the tool to set. `Refusal::RevokedKey` is the observable the draft's test names, and it is the right one.
- Line 20's stop-and-report rule, and line 21's rule that canonicalization and field names come from `update_records.rs`, are the right brake. Drifts 1–3 are the input lists that contradict them. The corrected bullets remove the contradiction. The package still stops if a byte the verifier rejects cannot be produced without editing the model.
- Line 22 matches the tool. Errors go to stderr with exit 1 (`main.rs` lines 127–137). A missing flag exits 2 (lines 117–124). `ToolError` writes nothing (`lib.rs` lines 39–40). `sign_manifest` writes only after the checks (lines 262–264).
- Line 23 holds for `sign-manifest` and `keygen`. Drift 4 is the parenthetical that would add a refusal to `sign-manifest`. The corrected parenthetical leaves both commands alone.
- Lines 33–34 hold. The package does not produce a real record, does not publish, does not change key generation, and does not change the client. The dry-run stays on TEST keys. Real seeds stay owner-offline, which is the crate rule (`lib.rs` lines 8–13).
- The base line "private main at dispatch (post-U8 merge)" matches this tree: `72d2869` is after the U8 harness. The draft does not name a SHA. The code this note cites is `72d2869`.

## Verdict

**REVISE. 5 drifts.** The draft is not dispatchable until the five corrected wordings replace the sign-rotation inputs, the sign-revocation inputs, the key-separation parenthetical, and the Darius gate bullet. This note does not dispatch it.
