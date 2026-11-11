# Viktor fidelity review — U6 publisher-tool rev.3

| | |
|---|---|
| Verdict | **U6 REVISE. 1 drift.** |
| Date | 2026-11-12 |
| Reviewer | Viktor (paper reviewer). Rev.3 not edited. Nothing dispatched. |
| Rev.3 | `C:\projects\u6-envelope-rev3.md` (outside the repo) |
| Prior verdict | `review-artifacts/viktor-fidelity-u6-rev2-2026-11-12.md`, commit `68c8462`, 2 drifts |
| Authority | U2 design REV1 `review-artifacts/shen-u2-design-2026-11-09.md`, sections 2.1, 2.2, 2.5, 3, and 4. U2 verifier `crates/core/src/update_manifest.rs`. |
| Landing | Docs-only commit on main. Rev.3 is not in this clone. |

Rev.3 says it applies the two corrected wordings verbatim. The `key_id` paragraph does. The epoch paragraph does not: the required sentences are in it, then a release-directory scan is inserted that sets epoch 1 when the directory is empty. `--first-publish` is gone. One new drift.

## Particular checks

### `--first-publish` is gone from the command surface and from every test

The command is `sign-manifest --manifest <path> --key <keyfile> [--previous-manifest <path>] [--payload <zip>]`. The flag is not on that line. Test 2 does not pass it. The only occurrence in the file is the sentence "There is no `--first-publish` flag."

### The epoch rule does not read as the corrected wording

The corrected wording is: `sign-manifest` reads the previous published manifest and sets `manifest_epoch` to that epoch plus 1 (section 2.5). Epoch 1 is only the first published manifest, the one case with no previous published manifest (section 2.1). If a later sign has no previous published manifest, the tool refuses and writes nothing. Omitting the previous file does not mean epoch 1. There is no `--first-publish` flag. Section 2.5 does not name one.

Rev.3 step 1 keeps those sentences except "Section 2.5 does not name one.", and between the epoch-1 sentence and the later-sign refusal it inserts: "The tool reads the previous published manifest from the release directory (the directory holding the published manifests); if the directory holds no published manifest, this is the first published manifest and epoch is 1." It also adds an optional `--previous-manifest` that "may name the previous manifest explicitly." Test 2 says an empty release directory sets epoch 1, and that a later sign with no previous published manifest refuses. Drift 1 below.

### The `key_id` paragraph carries both sentences, and the file citation is gone

Step 5 is the corrected wording, with a `key_id` label in front:

> `signatures` is an array of `{key_id, signature}`. Section 2.1 does not define `key_id`. The pin is the SHA-256 fingerprint of the public key, lowercase hex, and section 2.1 says that fingerprint is not the key. The U2 verifier matches `key_id` to the pin (`crates/core/src/update_manifest.rs`). A manifest this tool signs for that verifier uses the pin as `key_id` because the verifier already does, and this envelope does not cite section 2.1 as the decision. This envelope does not define `key_id` for U5 rotation or revocation records.

The pin-as-`key_id` sentence is there. The no-definition sentence is there. Section 2.1 is not cited as the decision. `update_pin.rs` is not cited. That file only assigns rotation and revocation records to U5 (lines 4–6). The verifier match is the `find` on `s.key_id == trust.pin` in `update_manifest.rs`. This corrected wording held.

## What else the rewrite touched

Against rev.2, the body changes are the header, the command signature, step 1, step 5, and test 2. Steps 2, 3, 4, 6, and 7, the first-trust paragraph, the invariants, tests 1 and 3–10, the gates, and the out-of-scope list are the text the rev.2 review already accepted. No new drift there. Sections 2.2, 3, and 4 are still untouched: no network in the tool, no auto-install, no origin decision, and the section 4 mock server stays with the client units.

## Drift

### 1. An empty release directory signs epoch 1

> The tool reads the previous published manifest from the release directory (the directory holding the published manifests); if the directory holds no published manifest, this is the first published manifest and epoch is 1. If a later sign has no previous published manifest, the tool refuses and writes nothing. `--previous-manifest` may name the previous manifest explicitly; when it names a file that does not exist or does not parse, the tool refuses. Omitting the previous file does not mean epoch 1.

Section 2.5: the operator runs `sign-manifest --manifest <path> --key <offline key>`, which reads the previous published manifest and sets `manifest_epoch` to previous + 1. Section 2.1: `manifest_epoch` starts at 1 for the first published manifest and then increases by 1. The corrected wording already said how those two sentences fit, and it named no directory.

The inserted rule is the `--first-publish` hole moved onto a directory listing. Epoch 1 is written because the directory the tool scanned held no manifest, not because the invocation is the first published manifest. A later release can request epoch 1 by pointing the tool at a directory that holds none. That is "omitting the previous file means epoch 1," which the same paragraph says it does not.

The two rules cannot both be implemented. "The directory holds no published manifest" and "a later sign has no previous published manifest" are the same observation, and the paragraph assigns epoch 1 to the first and a refusal to the second. Test 2 asserts both: an empty release directory sets epoch 1, and a later sign with no previous published manifest present refuses and writes nothing. Section 2.5 does not name a release directory. The install layouts in that section are the client's directories, not a publisher scan target.

`--previous-manifest` is now optional on the command surface. Naming a missing or unparsable file refuses, which is the right refusal, but that sentence does not say the tool writes nothing, and the absence of the flag falls through to the directory scan. Section 2.5 does not name the flag. Keeping a path argument is not this drift. Treating its absence, or an empty directory, as epoch 1 is.

Corrected wording:

> `sign-manifest` reads the previous published manifest and sets `manifest_epoch` to that epoch plus 1 (section 2.5). Epoch 1 is only the first published manifest, the one case with no previous published manifest (section 2.1). If a later sign has no previous published manifest, the tool refuses and writes nothing. Omitting the previous file does not mean epoch 1. There is no `--first-publish` flag. Section 2.5 does not name one. Section 2.5 does not name a release directory. A directory that holds no published manifest is not epoch 1, and the tool does not discover the first published manifest by scanning one. Remove the release-directory sentences from the epoch rule and from test 2. If `--previous-manifest` stays on the command surface, omitting it refuses and writes nothing, and a missing or unparsable file refuses and writes nothing. Neither case sets epoch 1.

## Checked, and not a drift

- `--first-publish` removed from the signature and from the tests, as above.
- The `key_id` paragraph, as above. The verifier's own comment (`update_manifest.rs` lines 19–21) says `key_id` is the signer's pin. Rev.3 follows the verifier, and it does not cite section 2.1 as that decision.
- The canonical-form paragraph, payload hashing, one key, first-trust, the clock window, and the gates. Unchanged from the wording the rev.2 review accepted.
- `[--payload <zip>]` remains in brackets on the signature while step 3 says `--payload` is required. That bracket was already on the rev.2 signature and was not a drift. Step 3 still says required.
