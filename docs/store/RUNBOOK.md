# UDM extension store updates after 0.7.0

Use existing listings. Check the [dated store snapshot](COMPLIANCE.md) and confirm the item and native host pairing in each browser. Track submission, review and publication separately.

## Prepare the update

1. Compare both manifests and capture code with [permissions and disclosures](COMPLIANCE.md). Check both policies for request bodies, login data and storage. Open the [Chrome policy URL](https://github.com/iamcino/UDM/blob/main/docs/store/PRIVACY.en.md) while signed out and follow the Vietnamese link.
2. On the clean release commit run `python tools/test-package-extension.py` and `python tools/package-extension.py --out <fresh-output>`. Repeat in a separate directory. Compare hashes, versions, background scripts, locales, icons and Firefox ID. Check that installable archives exclude tests and native binaries.
3. Prepare [localized copy](LISTINGS.md), extension-only patch notes in English and Vietnamese for the next submission, and [screenshots](ASSETS.md) from the candidate. Keep the later repository footer links out of 0.7.0 screenshots.

## Reviewer checks on Windows

1. Install UDM and the matching extension. Enable browser integration for the actual store ID. Verify private browsing remains disabled.
2. Start a public HTTP(S) download. Accept in UDM and compare the file with the source. Check for duplicates. Repeat using the link, image and page menus.
3. Turn capture off and confirm the browser handles the download. Test exclusions, the Chromium download UI preference and the popup's Clear action with a pending transfer.
4. Use a controlled download with synthetic credentials. Check Cookie and Authorization with context on and after the off setting reaches the extension. Verify referrer and form handling separately. Keep sensitive values out of evidence.
5. Check behavior when UDM cannot start and when a transfer returns to the browser. Record manual recovery steps.

## Prepare existing listings for review

| Store | Package and checks |
|---|---|
| Chrome | Chromium ZIP, host and permission justifications, four data categories, certifications, policy URL and reviewer instructions |
| Edge | Chromium ZIP, current data use, dependency, policy, localized listing and certification notes |
| Firefox AMO | Unsigned XPI and matching source ZIP with BUILD.md, Windows instructions, required data declarations and localized listing |

Record the commit, CI result, archive hashes and reviewer evidence. Review the exact drafts before authorized submission. For corrections, prepare a higher version on the same items.

## Extension store submit: patch notes and review states

House rule (Cino 2026-12-15): every extension version change submits with EN+VI patch notes on the store listing, extension scope only, in the same submit. The app changelog does not substitute.

**Plan input.** `tools/store-submit.py -PatchNotesPlan <plan.json>`. The workflow input is `patch_notes_plan` on `.github/workflows/store-submit.yml`: a repo-relative path at the dispatched head, for example `docs/store/patch-notes/0.7.1.json`. The shape is the orch gate plan (`tools/extension_patch_notes.py` in orch):

```json
{
  "extension": {"version": "0.7.1", "previous_version": "0.7.0", "changed": true},
  "stores": ["chrome", "edge", "amo"],
  "patch_notes": {
    "version": "0.7.1",
    "surface": "store-listing",
    "scope": "extension",
    "en": "Footer links to GitHub and GitLab on the popup and options pages.",
    "vi": "Liên kết GitHub và GitLab ở chân trang popup và trang tùy chọn."
  },
  "amo_pending_version": null,
  "amo_supersede_pending": false
}
```

**Dry run validates.** Every run validates the plan before packaging and before any network call, dry run included. The validation is the orch gate rules, plus: `extension.version` must equal the extension version being submitted, and every store in the run must be named in `stores`. A bad plan (missing, empty or placeholder notes, wrong version, unchanged extension, store outside the plan, undeclared AMO supersede) refuses every store with `refused [notes] patch notes refused: <reason>`. Without a plan, `amo` is refused `[notes]` and makes zero AMO requests, while `chrome` and `edge` proceed. Run a `submit=false` dispatch with the plan first. A `submit=true` dispatch re-runs the same validation before any upload.

**Where the notes land.**
- AMO: the version-create request carries `release_notes` `{"en-US": <en>, "vi": <vi>}` as JSON together with the upload uuid. AMO v5 cannot take an object field in the multipart source request, so the source archive is attached by a PATCH on the new version in the same submit.
- Chrome: the Chrome Web Store API has no release-notes field. Listing notes are dashboard-only: paste the plan's EN/VI text into the listing in the developer dashboard.
- Edge: the publish call already sends a `notes` field (`UDM extension <version>`, notes for certification). Listing text stays in Partner Center.

**Review states.**
- Chrome: when the publish response acknowledges the submission (`PENDING_REVIEW`, `STAGED`, `PUBLISHED`) and fetchStatus shows an accepted submitted revision at the extension version, or one with no version listed, the status is `submitted (<version>, PENDING_REVIEW)` on the first sighting. A `REJECTED` state refuses `[review]` at once. No submitted revision at the target version still times out as `refused [review]`, and the timeout names the last state truthfully (`unset` when the store showed none, plus any crxVersion seen).
- Edge: an operation `Succeeded` means the store accepted it into certification. An operation still `InProgress` at the deadline stays a `[review]` or `[package]` failure.
- AMO: success means the version was created. The only poll is upload validation (an in-progress operation). Review happens later and is not polled.
