# UDM 0.6.2 store submission runbook

Preparation only. No accounts created, fees paid, policies hosted or store submissions made by this package. The owner creates accounts and performs final submission. The coordinator closes technical gaps, prepares all draft fields/files and obtains the required spot-check before handing the owner a submit-ready dashboard. Do not pass unresolved engineering work to the owner as a click-only task.

## Handoff packet

| Item | Prepared input | Before final submit |
|---|---|---|
| S1 | COMPLIANCE.md, purpose/permissions/data-use mapping | Coordinator resolves blocking gaps and spot-checks F2 against live Mozilla policy |
| S2 | PRIVACY.en.md, PRIVACY.vi.md | Verify final Referer behavior, remove draft banner, publish both and test URLs without authentication |
| Future capture | CAPTURE-0.7-DRAFT.md | Keep unpublished for 0.6.2; acknowledge future plans where Edge explicitly asks |
| S3 | LISTINGS.md, ASSETS.md | Add required manifest locales/icons, capture real 0.6.2 scenes and export final assets |
| S4 | tools/package-extension.py, test-package-extension.py | Run from clean committed final 0.6.2 tree, rerun/source-rebuild, attach hashes and CI URL |
| App prerequisite | Owner-approved shipped Windows installer | Coordinator records exact release URL, installer SHA256, signature/QA evidence and install instructions |
| Browser identity | AMO udm-integration@cino.pw; CWS/Edge IDs assigned after draft upload | Record each ID, verify actual native-host pairing and multiple-store coexistence constraints |

All relative documents above live in docs/store/. No 0.6.1 artifact from this dry run may be uploaded as the 0.6.2 submission.

## Policy hosting recommendation

Keep policies at `docs/store/PRIVACY.en.md` and `PRIVACY.vi.md`. Preferred after owner-authorized Pages setup: rendered HTML at `https://iamcino.github.io/UDM/store/PRIVACY.en.html` and corresponding VI path, if Pages serves the repo docs directory. These are recommended destinations, NOT verified active URLs. Existing GitHub Pages/custom-domain configuration must be checked before setup; no shared hosting/DNS change is authorized by this runbook.

Without new hosting, after the files land publicly, test the rendered GitHub URL `https://github.com/iamcino/UDM/blob/main/docs/store/PRIVACY.en.md` and its VI equivalent. Raw fallback: `https://raw.githubusercontent.com/iamcino/UDM/main/docs/store/PRIVACY.en.md`. Prefer a readable rendered page. Confirm an unauthenticated GET succeeds and contains the exact policy, with visible EN/VI cross-links; never submit a private-repo or draft-branch link. Verify contact/support access too. The general `docs/PRIVACY.md` currently describes older application behavior; use the extension-specific policy for this submission, linked to the desktop policy for desktop features.

## Owner account actions

### Chrome Web Store

Open [Developer Dashboard](https://chrome.google.com/webstore/devconsole/) with the owner's chosen long-lived Google publishing account. Accept the developer agreement and pay the one-time registration fee. Budget USD 5 from the owner dispatch; Google's public registration guide confirms a one-time fee but does not display a current amount, so read the actual charge before paying. Account email cannot simply be changed later. In Account, enter publisher name, Add email / Verify email and complete the emailed verification. Enable Google account two-step verification when required. Choose trader/non-trader truthfully and complete any requested legal-name/contact/document verification; the owner supplies these details, never an Agent guess. See [registration](https://developer.chrome.com/docs/webstore/register), [account setup](https://developer.chrome.com/docs/webstore/set-up-account), [trader verification](https://developer.chrome.com/docs/webstore/program-policies/trader-disclosure).

### Firefox AMO

At [AMO](https://addons.mozilla.org/), choose Register or Log in with the owner's Mozilla account, verify email and accept the Developer Agreement when prompted. Open [Developer Hub](https://addons.mozilla.org/developers/). No registration payment step is part of the documented submission flow; budget zero per dispatch. Complete any account verification requested by the live service. See [AMO submission guide](https://extensionworkshop.com/documentation/publish/submitting-an-add-on/). Do not claim that email verification guarantees acceptance or that no additional checks can occur.

### Microsoft Edge Add-ons

At [Partner Center](https://partner.microsoft.com/dashboard/microsoftedge/overview), sign in with the owner's Microsoft account as Primary Owner. Enroll in the Microsoft Edge program, select country/region and Individual or Company according to the owner's real status, enter publisher/contact information and accept the agreement. No Edge program registration fee. For Company, supply company approver and matching legal documents when requested; monitor Account settings > Legal info and answer verification email. Company verification normally takes 3-5 business days; escalate through Microsoft support if it exceeds five. Do not assume a Windows Store developer purchase is needed. See [enrollment](https://learn.microsoft.com/en-us/microsoft-edge/extensions/publish/create-dev-account), [company verification](https://learn.microsoft.com/en-us/microsoft-edge/extensions/publish/verify-microsoft-edge-program).

## Coordinator prepares store drafts

The following is the documented click path, not a claim that the owner's live UI was inspected. Labels may change; reconcile against the linked official guide and record differences.

| Store | Draft path and files | Final owner action |
|---|---|---|
| Chrome | Items > New item > Choose file > upload `udm-extension-chromium-0.6.2.zip`. Save assigned ID. Store listing: paste title/description, choose language/category, add verified icon, final shots and small promo. Privacy practices: paste purpose, each permission justification, No remote code, actual data categories and limited-use certifications, verified policy URL. Distribution: owner-approved markets/public visibility. Add reviewer instructions under test instructions when available. Save draft and resolve field errors. | Review concrete draft and hashes, then Submit for review. Choose deferred publishing if offered and coordinated; publish only on owner decision. |
| AMO | Developer Hub > Submit a New Add-on > On this site > Continue > Select a file > upload unsigned `udm-extension-firefox-0.6.2.xpi`. Resolve validation errors and review warnings. Choose Windows desktop only. Source code: Yes > Browse > `udm-extension-firefox-source-0.6.2.zip`; BUILD.md is inside. Describe Add-on: title/summary/description, Download Management, support, license matching repo LICENSE, privacy policy, Notes for Reviewers. Add VI translation, icons and final shared screenshot set/captions. Confirm data-collection declaration/consent matches actual final manifest. | Submit Version after all gaps close. AMO may publish after validation/signing and review later; do not assume a separate final publication hold exists. |
| Edge | Partner Center > Edge > Create new extension > Upload package > Chromium ZIP. Record assigned ID. Availability: owner-approved visibility/markets. Properties: category/support/dependency. Privacy: purpose, permissions, No remote code, data usage including honestly declared future context plan, public policy URL. Store listings > Edit details per language: EN/VI long description and logo, final shots; optional tiles. Save draft / Save & Continue until complete. | Publish opens the submission page; inspect Notes for certification, then the second Publish submits to certification. |

Chrome/Edge localization uses standard `_locales/<language>/messages.json`, `default_locale` and `__MSG_...__` manifest values when necessary. The current custom EN/VI UI strings alone do not expose translated store metadata. Close LOCALE before promising two-language listings. [Chrome listing](https://developer.chrome.com/docs/webstore/cws-dashboard-listing), [AMO submission](https://extensionworkshop.com/documentation/publish/submitting-an-add-on/), [Edge publishing](https://learn.microsoft.com/en-us/microsoft-edge/extensions/publish/publish-extension).

## Reviewer test instructions to bind at hotfix close

Coordinator fills in the actual installer URL/hash, approved QA evidence, final source SHA and store ID before copying these steps. No dummy credentials are required: test public unauthenticated files. Do not leave placeholder fields in a submitted reviewer note.

1. On supported Windows, install the exact approved UDM 0.6.2 desktop build and start it. Install this store's extension. Keep private-browsing access disabled.
2. In UDM Settings > Browser integration, register the extension ID for the actual browser/store, then enable integration. If the current Settings UI does not expose store-ID entry, coordinator supplies the verified registration route. The host CLI supports `UDM-host.exe --register chrome <actual-ID>` and `--register firefox udm-integration@cino.pw` compatibility forms; verify the final build's `--help`/usage before providing a command. Do not substitute a development unpacked ID.
3. With capture on, start an in-progress public HTTP(S) file download. Confirm the UDM decision/destination interface, accept download, and compare the resulting file with the source. Browser copy is cancelled/erased; this is expected.
4. Use the link/image/page context menu on controlled public URLs. Confirm the same handoff path. Page action downloads the selected URL; it is not a page-content scraper.
5. Turn capture off; confirm browser retains a new download. Turn on and add an exclusion; confirm matching downloads remain with browser. Test the Chromium hide-download-UI preference where supported; no Firefox shelf claim.
6. Stop UDM before a fresh handoff; confirm browser reissue/fallback before host acceptance. Exercise an attention outcome and Clear, checking active pending records are retained. Do not infer guaranteed recovery from one fallback test.
7. For the 0.6.2 Referer hotfix, use the hotfix owner's controlled server fixture/logs to verify Referer reaches probes and segments. Verify no cookies/Authorization are forwarded; attach the existing hotfix QA evidence rather than self-gating engine behavior here.
8. Firefox: verify new install/legacy consent or owner-approved new minimum, decline behavior and private-data safeguards. Test the store-signed installed build after approval. Chromium: test final store-installed ID and native allowlist; separate Edge/Chrome IDs must each work under the supported pairing policy.

Native host note: pw.cino.udm.integration.chrome / .firefox, separately installed by UDM, JSON framing and local IPC only. The app engine makes requested network downloads. This package changes no native registration privilege mechanism; any host change returns to its independent QA gate.

## Final 0.6.2 checklist

- [ ] Hotfix coordinator confirms 0.6.2 closed with exact landed SHA and release/QA evidence. No speculative version bump in this package.
- [ ] Rebase packaging/docs onto final clean tree; author identity readback Cino <duongtheson@proton.me>; strict full-range check passes before any authorized land.
- [ ] S1 re-audit final wire/permissions and close FF-CONSENT, PRIVATE, IDS, LOCALE, HOST-TEST as applicable. Coordinator's independent F2 spot-check recorded by URL and verdict.
- [ ] S2 verified actual Referer scope and storage, truthful EN/VI policy hosted publicly with draft banners removed. Do not publish CAPTURE-0.7-DRAFT as current policy.
- [ ] S3 icon inventory remediated as needed; shipped-build screenshots exported to exact dimensions; required tiles complete, no placeholders, no secrets. UI evidence labelled by UX code; unavailable observations stay UNVERIFIED.
- [ ] S4 run `python tools/test-package-extension.py` then `python tools/package-extension.py --out <fresh-output>`. Read both package manifests: version exactly 0.6.2, correct background and Gecko ID, no tests/dev files.
- [ ] Run packaging again into a second fresh directory; SHA256SUMS identical. Extract AMO source ZIP and run its BUILD.md command; compare all archive hashes. XPI remains unsigned until AMO signing.
- [ ] Exact-tip GitHub packaging CI green and logs/artifacts saved. No unsupported claim of full app battery from a packaging-only job.
- [ ] Owner account verifications complete. All form fields, store IDs, installer URL/hash, policy URLs and package hashes in coordinator handoff. Owner only reviews account/legal choices and final submit clicks once technical preparation is complete.
- [ ] Record submission IDs/timestamps, store statuses, approved versions, public listing URLs and installed extension IDs after approval; verify native handoff using each store-installed package.

## Review windows, updates and rollback posture

Chrome says most reviews finish in a few days but can take weeks; contact support after more than three weeks pending ([review process](https://developer.chrome.com/docs/webstore/review-process)). Edge documents up to seven business days for certification. AMO submission can become listed after validation/signing with later review; no guaranteed human-review turnaround is asserted here. Account verification and requests for native-app setup can extend overall time. Do not promise all three stores on the app release date.

Extension version tracks the workspace app version. Submit an update to each existing store item for every app release changing extension code; use the package script's workspace version. App releases with no extension change need no new store upload. Never create a new item for an update, change the stable Firefox ID, or add a sideload update_url to a store-managed item. Record which extension version is approved in each store; app and extension can be temporarily out of sync during review and must remain protocol-compatible.

House recovery posture is fix-forward: normal store version numbers increase. Restore safe behavior in a new higher app/extension version and submit through the same items. Do not try to upload a lower-version ZIP as a rollback, delete/recreate listings, or promise that unpublishing removes installed extensions. Some stores offer special rollback controls; using them is a separate owner decision, not this package's routine path. For 0.7 capture, update policy/disclosures and validate protocol compatibility before submitting the new wire version.
