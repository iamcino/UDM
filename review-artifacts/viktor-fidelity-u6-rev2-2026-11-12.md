# Viktor fidelity review — U6 publisher-tool rev.2

| | |
|---|---|
| Verdict | **U6 REVISE. 2 drifts.** |
| Date | 2026-11-12 |
| Reviewer | Viktor (paper reviewer). Rev.2 not edited. Nothing dispatched. |
| Rev.2 | `C:\projects\u6-envelope-rev2.md` (outside the repo) |
| Prior verdict | `review-artifacts/viktor-fidelity-u6-draft-2026-11-12.md`, commit `cae960e`, 9 drifts |
| Authority | U2 design REV1 `review-artifacts/shen-u2-design-2026-11-09.md`, sections 2.1, 2.2, 2.5, 3, and 4. U2 verifier `crates/core/src/update_manifest.rs`. U3 rules it relies on: `read_zip`, `place_members`, `safe_relative`, `archive_targets` in `crates/core/src/update_fetch.rs`. |
| Landing | Docs-only commit on main. Rev.2 is not in this clone. |

Rev.2 says it applies every corrected wording verbatim. Seven of the nine do. Two do not. The four questions Garen marked are answered here, then the drifts.

## Particular checks

### `--first-publish` does not stay inside the epoch wording

The corrected wording for drift 2 says epoch 1 is only the first published manifest, the one case with no previous published manifest, and that a later sign with no previous manifest refuses and writes nothing. Omitting the previous file does not mean epoch 1. It does not name a flag.

Rev.2 adds `--first-publish`. The command surface is `sign-manifest --manifest <path> --key <keyfile> --previous-manifest <path> [--payload <zip>] [--first-publish]`. The epoch rule refuses a sign with no previous manifest, then excepts the case "marked explicitly with `--first-publish`", which sets epoch 1. Test 2 requires that flag. Section 2.5's command is `sign-manifest --manifest <path> --key <offline key>`. It reads the previous published manifest and sets `manifest_epoch` to previous + 1. It does not name a mode switch. The flag is machinery the design does not name. Drift 1 below.

### `verify-manifest` is gone, and there is no second verifier

The command is not in the text. The invariant states acceptance as the client's `Manifest::verify` with the same TEST public key supplied as a fresh TEST trust root, and it says there is no second verifier in this unit. Tests 5 and 10 are that call: key A fails under a fresh TEST trust root built from key B, and the round-trip verifies under a fresh TEST trust root from the signing TEST public key and is refused under a different one. `keygen` is labeled local TEST-key tooling, not a section 2.5 command, and not the generator of the real publisher or recovery key. The hard rule still forbids referencing the real publisher key, which is what "the test does not load `update_pin::publisher_pin`" was protecting.

Test 6, "a payload archive with a tampered member fails verification of the `files[]` entry", is the same sentence as draft v1 test 5. It is not a command. The check it names is U3 `place_members`: hash or size mismatch is `MemberMismatch` (`update_fetch.rs`). `Manifest::verify` checks that `sha256` is 64 lowercase hex characters; it does not hash the zip. That sentence is the existing extraction check, not a second verifier.

### The `key_id` paragraph does not define U5 records

It says so: "This envelope does not define `key_id` for U5 rotation or revocation records." It does not say what `key_id` contains in a rotation record or a revocation record. That part of the corrected wording held.

Two gaps remain, and they are drift 2. The paragraph never says a manifest this tool signs uses the pin as `key_id`. And the parenthetical puts those records "in `update_pin.rs`". That file assigns them to U5 (`update_pin.rs` lines 4–6: the recovery key signs rotation and revocation records, "REV1 sec. 2.1, U5"). It does not contain the records.

### The canonical-form paragraph carries the corrected wording

Sign-manifest step 4 has each required piece, in the corrected words:

- the `signatures` key is omitted from the signed bytes
- `issued_at` and `valid_until` are Unix seconds
- each file entry is `path`, `sha256` (64 lowercase hex characters), and `size`
- `signature` is the 64-byte Ed25519 signature as 128 lowercase hex characters
- the tool preserves `version`, `min_version`, and `urls` from the input
- `version` and `min_version` must parse as the verifier's semver
- when the payload is hashed, every `urls` entry is HTTPS and carries a `sha256` query parameter equal to the SHA-256 of the whole zip, and those parameters agree (U3 `archive_targets`)
- output `signatures` are exactly the one signature from this invocation

`canonical_bytes` in `update_manifest.rs` is that form: sorted keys, no whitespace, no `signatures` key, Unix-second timestamps, file keys `path`, `sha256`, `size`. Not a drift.

## Corrected wordings that held

- **Payload (drift 3).** `--payload` is required, so there is no mode that signs an input `files[]` hashed elsewhere. Directory names ending in a slash are skipped, per `read_zip` (`ends_with('/')`, and a non-UTF-8 name is `BadZip` in that same function). `safe_relative` is stated as the four refusals: empty path, absolute path, backslash, dot-dot component. The entry set must match in both directions, named as the `place_members` rule, which also refuses duplicate zip names and duplicate manifest paths. The archive layout is `udm.exe`, `udm-cli.exe`, and `assets/`. An archive that cannot be opened, or whose contents cannot be hashed, is a refusal and writes nothing. The file-entry shape (`path`, `sha256`, `size`) is in the canonical paragraph.
- **One key (drift 5).** One `--key`, one signature. Dual signatures, rotation records, and revocation records are U5. The recovery key never signs a regular manifest. Test 9 refuses a second `--key`.
- **First-trust (drift 7).** The release-notes paragraph is the corrected wording.
- **Clock (drift 8).** `issued_at` is the current Unix time, `valid_until` is `issued_at` plus `14 * 86400`, and the input's old `valid_until` is overwritten rather than refused. Test 4 holds `issued_at`, `valid_until`, epoch, and `files` fixed and expects the same signature. Two runs that each sample "now" are not required to match. The extra sentence that the client still refuses an expired manifest and a window longer than 14 days matches `Manifest::verify` (`valid_until <= now`, and `valid_until - issued_at > MAX_VALIDITY_SECS`).
- **Gates (drift 9).** fmt, clippy, build, and the full workspace suite on a Windows run. Fresh TEST keypair per test. No checked-in key file. Darius gates the branch tip.
- **Sections 2.2, 3, and the rest of 4.** Still no network in the tool, no auto-install, no origin decision. The section 4 mock server and journal cuts stay with the client units. The Windows run is the slice obligation, and it is stated.

## Drifts

### 1. `--first-publish` is a mode the design does not name

> Sets `manifest_epoch`: from `--previous-manifest`, previous epoch + 1 (§2.5 always reads the previous published manifest). A sign with no previous manifest refuses and writes nothing — except the first published manifest, which is marked explicitly with `--first-publish` and sets epoch 1 (§2.1: epoch 1 is only the first published manifest). `--first-publish` together with `--previous-manifest` is refused.

Section 2.5: the operator runs `sign-manifest --manifest <path> --key <offline key>`, which reads the previous published manifest and sets `manifest_epoch` to previous + 1. Section 2.1: `manifest_epoch` starts at 1 for the first published manifest and then increases by 1. The corrected wording already said how those two sentences fit: epoch 1 is only that first manifest, the case with no previous published manifest, and a later sign with no previous manifest refuses and writes nothing. Omitting the file is not epoch 1.

`--first-publish` is a third state. It writes epoch 1 because the operator passed a flag, not because the invocation is the first published manifest. The tool does not learn that no previous published manifest exists. It learns that the flag was set and `--previous-manifest` was not. A later release can request epoch 1 by passing the flag. That is the replay epoch drift 2 was written to stop, moved onto a switch section 2.5 does not have.

Corrected wording:

> `sign-manifest` reads the previous published manifest and sets `manifest_epoch` to that epoch plus 1 (section 2.5). Epoch 1 is only the first published manifest, the one case with no previous published manifest (section 2.1). If a later sign has no previous published manifest, the tool refuses and writes nothing. Omitting the previous file does not mean epoch 1. There is no `--first-publish` flag. Section 2.5 does not name one. Remove it from the command surface and from test 2.

### 2. The tool's own `key_id` is unspecified, and U5 records are placed in the wrong file

> `key_id`: the U2 verifier matches `key_id` to the pin (`update_manifest.rs`); that is the verifier's choice, not a §2.1 decision. This envelope does not define `key_id` for U5 rotation or revocation records (those records are U5's, in `update_pin.rs`, and are not landed).

Section 2.1 names `signatures` as an array of `{key_id, signature}` and later says a revocation record names the compromised `key_id`. It never says what `key_id` contains. The pin bullet in the same section says the pin is a fingerprint, not the key. `Manifest::verify` accepts a signature only when `key_id` equals `trust.pin` (`update_manifest.rs`, the `find` on `s.key_id == trust.pin`). That is the verifier's choice. A manifest this tool emits has to use that encoding or the round-trip in the invariant fails. Rev.2 states the match and does not state the consequence for the bytes this tool writes. Step 4 says each signature is `{key_id, signature}` and defines `signature`. It does not define `key_id`.

The parenthetical is new, and it is wrong. `update_pin.rs` holds the compiled public keys and says the recovery key signs rotation and revocation records at U5. It does not define those records. Saying they are "in `update_pin.rs`" puts a record format where the chain does not have one. The non-definition of `key_id` for those records is the sentence that should stand alone.

Corrected wording:

> `signatures` is an array of `{key_id, signature}`. Section 2.1 does not define `key_id`. The pin is the SHA-256 fingerprint of the public key, lowercase hex, and section 2.1 says that fingerprint is not the key. The U2 verifier matches `key_id` to the pin (`crates/core/src/update_manifest.rs`). A manifest this tool signs for that verifier uses the pin as `key_id` because the verifier already does, and this envelope does not cite section 2.1 as the decision. This envelope does not define `key_id` for U5 rotation or revocation records.

## Checked, and not a drift

- The client's expiry and 14-day window sentence in the `valid_until` step. `Manifest::verify` refuses `valid_until <= now` and a span greater than `MAX_VALIDITY_SECS` (`14 * 86400`). The tool's job remains to overwrite the window, which rev.2 says.
- Test 6's file-entry check, as noted above. It is `place_members`, not a publisher-tool verifier.
- `keygen` file names, owner-only creation, and the refusal to overwrite. Those were already accepted on the draft. The new label, that `keygen` is not a section 2.5 command and not the generator of the real keys, is the corrected wording.
