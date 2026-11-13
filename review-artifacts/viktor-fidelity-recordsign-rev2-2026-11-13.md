# Viktor fidelity review — record-signing envelope rev.2

| | |
|---|---|
| Verdict | **CONFIRM. 0 drifts.** |
| Date | 2026-11-13 |
| Reviewer | Viktor, round 2 of the same one-off. Round 1 is `review-artifacts/viktor-fidelity-recordsign-draft-2026-11-13.md` (`89b087a`). |
| Envelope | `recordsign-envelope-rev2.md` (worktree root). Not edited. Nothing dispatched to Shen. |
| Code | This branch at `89b087a`, whose Rust sources are `72d2869`. `crates/publisher-tool/src/main.rs`, `crates/publisher-tool/src/lib.rs`, `crates/core/src/update_records.rs`, and `crates/core/src/update_fetch.rs` are identical at `fdcecd5`, at `72d2869`, and at `89b087a`. |
| Landing | This note only, on `viktor/recordsign-review`. |

Rev.2 replaces the five draft sentences round 1 refused. Each replacement matches the corrected wording in substance, and each matches the verifier. The round-trip paragraph and the `window_until` sentence are the round-1 findings written into the envelope. They do not add a requirement the landed API cannot meet, and they do not move a rule round 1 held.

## Drift 1 — CLOSED

Round 1: the draft allowed a successor pin in place of the public key. The verifier's `new_public_key` is the raw key as 64 lowercase hex. A pin does not decode.

Rev.2 (the `sign-rotation` paragraph) states the corrected wording: the successor input is a public-key file, 64 lowercase hex, the `publisher.pub` format `keygen` writes; those characters are `new_public_key`; the pin is computed from the decoded bytes; a pin is not accepted in place of the key and is not written into the record.

Code. `RotationWire` requires `new_public_key` (`update_records.rs` lines 251–259). `from_json` accepts only 64 lowercase hex and decodes them to 32 bytes (lines 283–294). `Ed25519Identity::from_public_key` computes the pin (lines 57–62, 1116–1118). The module comment is the same rule (lines 12–14). `keygen` writes that public file as 64 lowercase hex ( `lib.rs` lines 15–19 and 150–151). There is no successor-pin field on the wire. An extra field is `Malformed` (`deny_unknown_fields`, line 250).

## Drift 2 — CLOSED

Round 1: the draft named five inputs and three acceptance properties, and omitted `window_until`, clock `issued_at`, the zero epoch, a negative timestamp, and the successor checks.

Rev.2's `sign-rotation` bullet is the corrected wording. The "(drift 1)" marker is the inlined drift-1 sentence, which is the right substitution inside an envelope. `issued_at` is the signing clock: library `now_unix`, CLI clock, not an operator flag. The output names `kind` `"rotation"`, `new_public_key`, `announced_epoch`, `cutover_at`, `cutover_epoch`, `issued_at`, `window_until`, and exactly one signature over `RotationRecord::canonical_bytes` whose `key_id` is the signing key's pin. The refusal list is the corrected list, including the exact 30-day boundaries and the adoption-time errors that stay in the client.

Code, against `RotationRecord::verify` (lines 332–346):

- `check_schedule` (lines 349–394). Negative `issued_at`, `cutover_at`, or `window_until` is `Malformed`. `announced_epoch == 0` is `Malformed`. `cutover_at < issued_at + MIN_ROTATION_LEAD_SECS` is `LeadTimeTooShort`; equal is accepted (`MIN_ROTATION_LEAD_SECS` is 30 days, lines 30–31). `cutover_epoch < announced_epoch + 1` is `ReleaseCycleTooShort`; a larger gap passes. `window_until <= cutover_at`, or `window_until > cutover_at + MAX_DUAL_WINDOW_SECS`, is `DualWindowInvalid`; equal to the 30-day cap passes (`MAX_DUAL_WINDOW_SECS`, lines 33–39). The schedule test accepts the exact lead and the exact window and refuses the three violations (`update_records_tests.rs` lines 155–219).
- `check_successor` (lines 397–408). The successor pin equal to the signer pin is `SuccessorRejected`. The successor public key or pin equal to the compiled recovery key is `SuccessorRejected` (`is_compiled_recovery`, lines 88–91). The pin is SHA-256 of the public key, so the pin clause is the whole signer comparison for a key this module can construct.
- Signing with the compiled recovery key is `RecoveryKeyForbidden` (lines 333–338), both the public key or pin and a signature `key_id` equal to `RECOVERY_PIN_SHA256`.
- Canonical bytes are `announced_epoch`, `cutover_at`, `cutover_epoch`, `issued_at`, `kind`, `new_public_key`, `window_until` (lines 305–322). Signatures are outside that byte string (lines 16–18). `one_signature` requires exactly one (lines 1074–1086).
- `sign_manifest` sets `issued_at` from `now_unix` (`lib.rs` lines 183–184 and 249). The CLI reads the clock (`main.rs` lines 165–170). The same split is what this bullet requires.
- `AnnouncedEpochUnbound`, `AnnouncementAfterCutover`, `NotNewer`, `RetiringKeyClosed`, and a revoked signer or successor are `accept_rotation` only (lines 637–676). They are not `RotationRecord::verify`.

`check_issued_skew` (lines 1103–1113) refuses an `issued_at` more than one day ahead of the caller's clock. The tool's `issued_at` is that clock, so the check does not refuse the tool's own timestamp. A client within a day of the tool accepts it. Round 1 held that, and rev.2 does not turn it into an operator flag.

## Drift 3 — CLOSED

Round 1: the draft's revocation inputs were the recovery key and a `key_id`, with no `issued_at` and no hex or recovery-pin refusal.

Rev.2's `sign-revocation` bullet is the corrected wording, verbatim. Inputs are the recovery seed file and `key_id`, the publisher pin to revoke. `issued_at` is the clock, library `now_unix` and CLI clock, not an operator flag. The output is `kind` `"revocation"`, that `key_id`, that `issued_at`, and exactly one signature over `RevocationRecord::canonical_bytes` whose `key_id` is the recovery key's pin. The tool refuses a `key_id` that is not 64 lowercase hex, a `key_id` equal to the signing key's pin, and a `key_id` equal to the compiled recovery pin (`RevokesRecoveryKey`), and it writes no file.

Code. `RevocationWire` is `kind`, `key_id`, `issued_at`, `signatures` (lines 264–268). `from_json` requires 64 lowercase hex (lines 423–426). Canonical bytes are `issued_at`, `key_id`, `kind` (lines 437–446). `verify` (lines 453–472) returns `RevokesRecoveryKey` when `key_id` equals the recovery identity's pin or `RECOVERY_PIN_SHA256`. The signing key is that recovery identity, so both clauses of the bullet are that match. The test asserts the refusal and an empty revoked set (`update_records_tests.rs` lines 419–426). A negative `issued_at` is `Malformed` on this path; the only source of `issued_at` is the clock, which is the `sign_manifest` split round 1 required, not a second operator field.

## Drift 4 — CLOSED

Round 1: the draft told the tool to classify a seed as publisher or recovery, and the parenthetical would have made `sign-manifest` refuse a recovery seed. The seed file has no role field.

Rev.2's key-separation paragraph is the corrected wording. The seed has no role. Each new command signs with the key file it is given. `sign-manifest` and `keygen` stay as they are, including a `sign-manifest` that does not inspect the seed. The tool refuses a `sign-rotation` signing key whose public key or pin equals the compiled recovery key, and a `sign-revocation` signing key whose public key or pin equals the compiled publisher key. Tests do not use a real seed to reach those checks. Cross-wiring of two TEST keys is shown at the client: recovery-signed rotation bytes fail `accept_rotation_record` with `FetchError::Trust`, and publisher-signed revocation bytes fail `accept_revocation_record` with `FetchError::Trust`. The record error is `WrongSigner`, whose text is "trust record is not signed by the required key".

The corrected wording's last citation sentence ("the fetch API stringifies the record error") is not repeated. The observable it pointed at is still stated, and it is the inner string, not a different message. `accept_rotation_record` and `accept_revocation_record` store `err.to_string()` in `FetchError::Trust` (`update_fetch.rs` lines 397–398 and 415–416). `WrongSigner`'s display is that sentence (`update_records.rs` lines 112–113). `FetchError::Trust`'s own display prefixes "updater trust state refused: " (`update_fetch.rs` lines 205–206). The envelope names the variant and the record sentence. It does not tell the tool to reject a TEST publisher seed, and it does not tell `sign-manifest` to inspect one.

Code for the two compiled checks. `RotationRecord::verify` returns `RecoveryKeyForbidden` when the signer `is_compiled_recovery` (lines 88–91 and 333–338). `RevocationRecord::verify` returns `RecoveryKeyForbidden` when the recovery identity `is_compiled_publisher` (lines 93–96 and 454–456). A TEST seed matches neither constant. `load_keypair` derives a public key and stops (`lib.rs` lines 121–132). `sign_manifest` signs that key and does not read `update_pin` (lines 243–264).

Code for the cross-wire. `accept_rotation` verifies against `required_rotation_signer` (lines 642–643, 986–991), so a signature whose `key_id` is the TEST recovery pin is `WrongSigner` before the signature bytes are checked. `accept_revocation` verifies against the installed recovery identity (lines 707–709), so a signature whose `key_id` is the TEST publisher pin is `WrongSigner`. The records tests assert that error (lines 395–401 and 434–438). Tool bytes put the signing key's pin in the signature `key_id`, which is the case those tests exercise. The session recovery key has to be installed first: `with_tls` leaves recovery empty (`update_fetch.rs` line 334), and `recovery_identity` returns `FetchError::Trust` until `set_recovery_key` (lines 345–349 and 430–439). Rev.2's round-trip installs that third TEST key.

## Drift 5 — CLOSED

Round 1: the Darius gate named three refusals and would have passed a 31-day window or a revocation of the recovery pin. "Wrong key for the record kind" was the seed-role check drift 4 removed from the tool.

Rev.2's Darius bullet is the corrected wording. "The `FetchError::Trust` pair in drift 4" is "the `FetchError::Trust` pair (key separation, above)", which is the right substitution. The gate audits bytes against `RotationWire`, `RevocationWire`, `canonical_bytes`, and `verify`. It requires a refused file, and no output file, for: lead shorter than 30 days; `cutover_epoch` less than `announced_epoch + 1`; `announced_epoch` equal to 0; an empty dual window; a dual window longer than 30 days; successor pin equal to the signing key; successor public key equal to the compiled recovery public key; a revocation `key_id` that is not 64 lowercase hex; a revocation `key_id` equal to the signing key's pin; a revocation `key_id` equal to the compiled recovery pin. The same suite accepts an exact 30-day lead and an exact 30-day window. Cross-wiring is the Trust pair on the two `accept_*` methods. No real seed is used.

Those predicates are the comparisons in drift 2 and drift 3. "Shorter than" and "longer than" are the strict inequalities, so the exact boundaries the schedule test accepts stay accepted. The sign-rotation bullet states the window predicate in full: `window_until` at or before `cutover_at`, or later than `cutover_at` plus 30 days. "Empty" in the gate is that `<=` check (`DualWindowInvalid`, lines 378–392). The sign-rotation bullet also refuses a successor pin equal to the compiled recovery pin; the gate's public-key case is the demonstration round 1 named, and `is_compiled_recovery` is public key or pin.

## No new drift

### Wire shapes and canonical bytes

A rotation file the envelope describes is a `RotationWire`: `kind` `"rotation"`, `new_public_key` as 64 lowercase hex, the five schedule integers, and one `SignatureWire` (`key_id`, `signature`). A revocation file is a `RevocationWire`: `kind` `"revocation"`, `key_id` as 64 lowercase hex, `issued_at`, and one signature. Unknown fields are refused. The signature covers `canonical_bytes` and not the signature object. Rev.2 names those fields and defers encoding to `update_records.rs` (the binding bullet that round 1 held). It does not add a field, drop a field, or swap which `key_id` is the revoked pin and which `key_id` is the signer pin.

### Verify paths the envelope does not turn into operator flags

`verify` also returns `Malformed` when a timestamp addition overflows, and `IssuedTooFarAhead` when `issued_at` is more than a day ahead of the caller. Round 1's corrected lists omitted both. Overflow is not an operator schedule the ceremony can choose. Skew is the clock split, not a flag. Rev.2 does not claim a record with those inputs is accepted. The binding rule is unchanged: bytes that `verify` rejects are not a successful output.

`accept_rotation` also returns `SuccessorRejected` when the successor equals the session's recovery identity (lines 644–649). The command does not take that identity. Round 1 left that check in the client. Rev.2 does not give the command a recovery-key input and does not tell the tool to refuse an arbitrary TEST recovery successor.

### The round-trip paragraph is the construction round 1 already checked

Rev.2 makes the acceptance proof a publisher-tool test on the public API: `FetchSession::with_tls`, publisher set to a TEST key, a third TEST key via `set_recovery_key`, tool bytes into `accept_rotation_record` and `accept_revocation_record`, then `Manifest::verify_governed`. The dual-signed manifest is two `sign_manifest` calls, one per key, signatures copied onto one value. During the window, `signer_pins` are the retiring key and the successor. After revocation, the same publisher is `Refusal::RevokedKey`. The U8 fixture is not imported.

That is still writable, for the reasons in round 1, rechecked on this tree:

- `with_tls`, `Origin::new`, `set_recovery_key`, `accept_rotation_record`, `accept_revocation_record`, and `client_trust` are public (`update_fetch.rs` lines 74–80, 309–315, 345–349, 385–420, 422–428). `TrustRoot`'s fields are public (`update_manifest.rs` lines 92–97). `persist_trust` is a no-op when no trust file is bound (lines 457–468), so the test does not need a path.
- `Manifest`, `ManifestSignature`, and `sign_manifest` are public. `Manifest::canonical_bytes` covers every field except `signatures` (lines 277–312). Two calls with the same `now_unix`, previous manifest, and payload produce the same body. Copying both signatures onto one value does not change `sign_manifest`, which still writes one signature (`lib.rs` lines 256–264). The CLI still refuses a second `--key` (`publisher_tool_tests.rs`, `second_key_flag_is_refused_by_the_cli`).
- The window in that sentence is `decision` when `now_unix >= cutover_at` and `manifest_epoch >= cutover_epoch` and `now_unix < window_until` (lines 768–770). Both keys are then authorizing. `verify_governed` pushes every authorizing signature into `signer_pins` (lines 456–468). `either_key_authorizes_during_the_dual_window_and_only_the_new_key_after_it` already accepts the pair (`update_records_tests.rs` lines 300–327).
- `sign_manifest` sets `valid_until` to `issued_at + MAX_VALIDITY_SECS`, 14 days (`update_manifest.rs` line 33; `lib.rs` lines 249–250). The rotation lead is 30 days. A manifest signed at the rotation's `issued_at` is `Refusal::Expired` before cutover (lines 522–526). The envelope does not share those clocks. `sign_manifest`'s `now_unix` is its own argument. A manifest issued inside the open window, with the epoch already at `cutover_epoch`, verifies. Accept still uses a `now_unix` strictly before `cutover_at` (lines 656–660) and an `announced_epoch` equal to `last_seen_epoch` or the next one (lines 1017–1025). Round 1 required both choices. Rev.2 does not cancel them.
- After `accept_revocation_record`, a manifest signature that names the revoked pin is `Refusal::RevokedKey` (lines 442–445), which is what the records test asserts (lines 449–456).

### Rules round 1 held, still held

- The tool has two commands. `main.rs` lines 63–79 dispatch `keygen` and `sign-manifest` only.
- The lead and the epoch direction are not tightened. Earlier than 30 days is refused; exactly 30 days is accepted. `cutover_epoch` less than `announced_epoch + 1` is refused; a larger gap is accepted.
- "Current publisher key" is the seed file the operator passes. The tool does not read `TrustPhase` and does not decide which installed key is current. After cutover the client signer is the successor (`required_rotation_signer`). That stays a client fact.
- A revocation is immediate, a second copy returns `Ok`, and nothing installs a replacement (`accept_revocation`, lines 697–719). The record has no permanence field. Rev.2 does not add one. `Refusal::RevokedKey` remains the named observable.
- The stop-and-report rule and the rule that canonicalization comes from `update_records.rs` are still the brake (rev.2 binding bullets).
- CLI shape is unchanged: flags, `--help` updated, errors on stderr with a non-zero exit, no partial file. The existing tool uses exit 2 for a missing flag and exit 1 for `ToolError` (`main.rs` lines 117–137). `ToolError` means nothing was written (`lib.rs` lines 39–40).
- `sign-manifest` and `keygen` behaviour stay. The drift-4 parenthetical that would have changed `sign-manifest` is gone.
- Out of scope is unchanged: no real record, no publish, no key-generation change, no client change. The dry-run stays on TEST keys (`lib.rs` lines 8–13).
- The base is still private main after the U8 merge. Rev.2 names `fdcecd5` and `72d2869` as the identical publisher-tool and records bytes. They are identical, and they are the bytes at this head.
- The operator supplies `window_until`. There is no default. `MAX_DUAL_WINDOW_SECS` is a cap. The good fixture uses 10 days. Rev.2 states that, which is what round 1 held.

## Verdict

**CONFIRM. 0 drifts.** The five round-1 drifts are closed against `RotationRecord::verify`, `RevocationRecord::verify`, the two wire structs, and both `canonical_bytes` functions. Rev.2 does not add a field, a refusal, or a test shape the landed verifier does not already have. This note does not dispatch the envelope.
