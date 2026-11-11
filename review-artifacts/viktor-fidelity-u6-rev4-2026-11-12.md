# Viktor fidelity review — U6 publisher-tool rev.4

| | |
|---|---|
| Verdict | **U6 CONFIRM. 0 drifts.** |
| Date | 2026-11-12 |
| Reviewer | Viktor (paper reviewer). Rev.4 not edited. Nothing dispatched. |
| Rev.4 | `C:\projects\u6-envelope-rev4.md` (outside the repo) |
| Prior verdict | `review-artifacts/viktor-fidelity-u6-rev3-2026-11-12.md`, commit `cbdfba3`, 1 drift |
| Authority | U2 design REV1 `review-artifacts/shen-u2-design-2026-11-09.md`, sections 2.1, 2.2, 2.5, 3, and 4. U2 verifier `crates/core/src/update_manifest.rs`. |
| Landing | Docs-only commit on main. Rev.4 is not in this clone. |

Rev.4 says it applies the one corrected wording verbatim. The epoch rule does. The release-directory scan is gone. `--previous-manifest` is required. Test 2 asserts the refusal cases. The out-of-scope note names no tool mechanism for epoch 1. Zero drifts. Rev.4 is dispatchable.

## Particular checks

### The release-directory scan is gone from the epoch rule and from test 2

The scan sentence in rev.3 was: "The tool reads the previous published manifest from the release directory (the directory holding the published manifests); if the directory holds no published manifest, this is the first published manifest and epoch is 1." Test 2 said an empty release directory sets epoch 1. Neither sentence is in rev.4.

Step 1 now carries the corrected denial, which is part of the wording this check asked to apply: "§2.5 does not name a release directory; a directory that holds no published manifest is not epoch 1, and the tool does not discover the first published manifest by scanning one." That sentence forbids a scan. It does not send the tool to a directory. Test 2 has no release-directory sentence.

The rest of step 1 is the corrected wording, with the same meaning. `sign-manifest` reads the previous published manifest and sets `manifest_epoch` to that epoch plus 1 (§2.5). Epoch 1 is only the first published manifest, the one case with no previous published manifest (§2.1). If a later sign has no previous published manifest, the tool refuses and writes nothing. Omitting the previous file does not mean epoch 1. There is no `--first-publish` flag (§2.5 does not name one). The two flag sentences are both present; the second is the parenthetical.

Section 2.5 names the command `sign-manifest --manifest <path> --key <offline key>` and says it reads the previous published manifest to set `manifest_epoch` to previous + 1. The directory layouts in that section are the client's install directories. Section 2.1 starts `manifest_epoch` at 1 for the first published manifest and then increases by 1. The epoch rule now follows those two sentences and does not add a scan.

### `--previous-manifest` is required on the command surface

The command is `sign-manifest --manifest <path> --key <keyfile> --previous-manifest <path> [--payload <zip>]`. `--previous-manifest` is not in brackets. Step 1 says it stays on the command surface and is required: omitting it refuses and writes nothing, and a missing or unparsable file refuses and writes nothing. Neither case sets epoch 1.

Section 2.5 does not name the flag. The corrected wording allowed the path argument to stay, and required that omission and a bad file both refuse and write nothing, and that neither case set epoch 1. Rev.4 does that. The flag is not a mode that writes epoch 1.

### Test 2 asserts the refusal cases and no epoch-1-by-omission case

Test 2: "`sign-manifest` with a previous manifest at epoch N sets N+1; omitting `--previous-manifest` refuses and writes nothing; a missing or unparsable previous file refuses and writes nothing; neither case sets epoch 1."

The N+1 clause is section 2.5. The two refusal clauses are the corrected wording, including "writes nothing" on both, and the closing clause that neither case sets epoch 1. There is no empty-directory case, no omitted-file success case, and no `--first-publish` case. The only occurrence of `--first-publish` in the file is the sentence that the flag does not exist.

### The out-of-scope note stays inside the design

The added clause is: "producing the first published manifest (epoch 1) — the design names no tool mechanism for it, so the operator's release process handles the first publish and the tool never sets epoch 1 by discovery."

Section 2.1 names epoch 1 as the first published manifest. Section 2.5 names one signing command, and that command reads the previous published manifest and sets `manifest_epoch` to previous + 1. It names no flag, no scan, and no other tool step that writes epoch 1. The note states that fact. It names no command, no flag, no directory, and no file the tool writes in order to produce epoch 1. "The tool never sets epoch 1 by discovery" restates the ban on scanning. "The operator's release process" is the release operator already named in section 2.5, and "who runs a release, and when, is an owner decision; this step specifies only the mechanics." The note does not specify a mechanic for the first publish. Producing epoch 1 stays out of this tool.

## What else the rewrite touched

Against rev.3, the body changes are the header, the command signature, step 1, test 2, and that one out-of-scope clause. Steps 2, 3, 4, 5, 6, and 7, the first-trust paragraph, the invariants, tests 1 and 3–10, and the gates are the text the rev.3 review already accepted. No new drift there. Sections 2.2, 3, and 4 are still untouched: no network in the tool, no auto-install, no origin decision, and the section 4 mock server stays with the client units.

## Checked, and not a drift

- The `key_id` paragraph is unchanged. The pin-as-`key_id` sentence is there. The no-definition sentence is there. Section 2.1 is not cited as the decision. `update_pin.rs` is not cited. The verifier match is the `find` on `s.key_id == trust.pin` in `update_manifest.rs` (the module comment at lines 19–21 says `key_id` is the signer's pin).
- `[--payload <zip>]` remains in brackets on the signature while step 3 says `--payload` is required. That bracket was already on the rev.2 signature and was not a drift. Step 3 still says required.
- The canonical-form paragraph, payload hashing, one key, first-trust, the clock window, and the gates. Unchanged from the wording the rev.3 review accepted.

## Verdict

**U6 CONFIRM. 0 drifts.** Rev.4 is dispatchable.
