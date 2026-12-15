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
