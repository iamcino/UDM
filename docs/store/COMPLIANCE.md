# Extension store compliance audit

Scope: preparation for 0.6.2. Audited source baseline b07df64357c1ab81181414b1ef7eea1c06031935 (0.6.1), 2026-12-10. Final 0.6.2 bytes require a new audit at hotfix close.

The complete requirement inventory was pushed at the first checkpoint. Final 0.6.2 bytes require re-audit after hotfix close. PASS means personally inspected source or completed preparation, not store approval or runtime verification.

## Examined verdicts

| Requirement | Chrome | AMO | Edge | Evidence / cheapest action |
|---|---|---|---|---|
| MV3 and background model | PASS worker | PASS scripts + Gecko ID | PASS worker | Both manifests inspected; real store-browser load due at submission |
| Single purpose and truthful listing | PASS draft | PASS draft | PASS draft | LISTINGS.md, Windows companion dependency explicit |
| downloads | PASS | PASS | PASS | Eligibility, cancel, erase and reissue in background.js/integration.js |
| downloads.shelf | PASS | PASS absent | PASS | Code prefers setUiOptions, detects legacy fallback; deprecated setShelfEnabled is not the only path [C4] |
| contextMenus | PASS | PASS | PASS | menus.js explicit link/image/page URL actions |
| nativeMessaging | PASS | PASS | PASS | Fixed host names in integration.js; local bridge |
| storage | PASS | PASS | PASS | Settings, pending intents and bounded attention log, not settings alone |
| Least privilege / host permissions | PASS | PASS | PASS | No host_permissions, content scripts, cookies, tabs, webRequest, debugger or all_urls |
| Remote code and readable source | PASS static | PASS static | PASS static | All runtime JS/HTML inspected: local imports/scripts only, no fetch/XHR, eval, Function constructor, WASM, remote libraries or minification. Default MV3 CSP. Native replies consumed as data [C1,F1,E1] |
| Privacy EN/VI drafts | PASS | PASS | PASS | PRIVACY.en.md / PRIVACY.vi.md; final Referer behavior still needs hotfix verification |
| Public policy URL | GAP HOST | GAP HOST | GAP HOST | Coordinator publishes final text and verifies public access; RUNBOOK.md has URL recommendations |
| Data-use forms | PASS mapping | GAP FF-CONSENT | PASS mapping | Mapping below; local processing does not exempt disclosure [C2,F1,E1] |
| Native-app consent | PASS disclosure plan | GAP FF-CONSENT | PASS disclosure plan | New AMO submission lacks data_collection_permissions. Firefox minimum 115 also requires legacy consent handling. Coordinator routes implementation; minimum-version change needs owner ruling [F1,F2] |
| Private browsing persistence | GAP PRIVATE | GAP PRIVATE | GAP PRIVATE | No incognito guard observed. Pending/log records can persist if private access is enabled. Coordinator verifies delivery and disables private operation or prevents private persistence. Do not enable private access during setup; AMO prohibits private-session data storage [F1] |
| 0.7 context delta separated | PASS | PASS | PASS | CAPTURE-0.7-DRAFT.md is unpublished and separate |
| Screenshots / promo tiles | GAP SHOTS | GAP SHOTS | GAP SHOTS | Final 0.6.2 captures due; ASSETS.md has dimension-verified placeholders, not final shots |
| Icons | GAP ICON 16/32 | PASS runtime; GAP listing 32/64 | PASS minimum 128; GAP runtime 16/32 | 48/128 present. Coordinator derives missing sizes from existing art. Missing small sizes alone do not prove store rejection |
| Package/version/exclusions | PASS preparation | PASS preparation | PASS preparation | tools/package-extension.py; dry-run hashes in task report; final version must be 0.6.2 |
| Source reproduction | PASS | PASS | PASS | Source bundle includes extension, script, minimal version input, BUILD.md [F3] |
| Store identity / native registration | GAP IDS | PASS stable ID; runtime pairing due | GAP IDS | Firefox ID udm-integration@cino.pw. Chrome and Edge assign distinct IDs; native registration permits one ID per family at baseline. Coordinator resolves coexistence before claiming it |
| Reviewer install / testing | GAP HOST-TEST | GAP HOST-TEST | GAP HOST-TEST | RUNBOOK journey ready; final installer URL/hash and shipped-build runtime proof due at hotfix close |
| EN/VI metadata localization | GAP LOCALE | PASS draft translations | GAP LOCALE | No _locales/default_locale in manifests; strings.js is not manifest localization. Coordinator adds standard localization if dashboard requires it |
| Accounts and identity | GAP ACCOUNT | GAP ACCOUNT | GAP ACCOUNT | Owner account runbook; no Agent account creation/payment |
| Timing, updates, rollback | PASS plan | PASS plan | PASS plan | Hold until hotfix closes; update same item IDs; fix-forward |

## Paste-ready purpose and permissions

Single purpose: Hand eligible browser downloads and explicitly selected link, image or page URLs to the user's locally installed UDM desktop download manager, with capture controls and exclusions.

| Permission | Text for Chrome/Edge justification and AMO reviewer notes |
|---|---|
| downloads | Detect eligible in-progress HTTP(S) downloads, read URL and filename/size metadata, cancel and erase the browser copy during handoff, and reissue a browser download when the local app is unavailable before handoff acceptance. These operations implement download-manager integration. |
| downloads.shelf | Apply the user's preference to hide duplicate Chromium download UI while capture is enabled. Use downloads.setUiOptions where available, with a feature-detected setShelfEnabled fallback. Restore the preference when capture is disabled. Not requested on Firefox. |
| contextMenus | Provide explicit Download with UDM actions for links, images and current page/frame URLs. Route the selected URL through the same download handoff flow without scraping page contents. |
| nativeMessaging | Exchange download intents and transaction status with the separately installed local UDM-host. Chromium uses pw.cino.udm.integration.chrome; Firefox uses pw.cino.udm.integration.firefox. The host bridges to the user's running UDM app over local Windows IPC. It is not downloaded or executed as remote extension code. |
| storage | Keep capture/exclusion/download-UI settings, pending transaction intents for crash recovery, and up to 20 attention outcomes in storage.local. Records may contain URL, filename/size hints, download/transaction IDs, time, status and task reference. No storage.sync or developer telemetry endpoint is used. |

Remote code: select No. Runtime source is included; native host is a separately installed local companion. Downloaded files are never evaluated by the extension.

## Store-form mapping

These are conservative source-to-form mappings based on public documentation, not observations of the owner's authenticated dashboard. Reconcile changed labels at submission. Chrome requires local handling disclosure [C2]. Edge asks about current OR future collection: because context capture is planned, its future-use answer must acknowledge planned authentication/context categories and explain the version distinction [E1].

| Data / answer | Chrome Privacy practices | AMO | Edge Privacy |
|---|---|---|---|
| Download/selected URL and Referer when final 0.6.2 supplies it | Web history; Website content for request/referrer metadata | browsingActivity; websiteContent for request metadata | Web history + Website content |
| Filename/size hints, transaction/download IDs, local outcomes | User activity for download action; Website content for resource metadata; explain local-only use | websiteActivity; websiteContent as applicable | User activity + Website content |
| Extension version sent in native requests | Explain local compatibility metadata, no analytics | Ask reviewer whether technicalAndInteraction applies; if it does, implement optional opt-out transmission, never falsely declare it required | Explain compatibility metadata, no fingerprint |
| Cookies / Authorization | Absent from inspected baseline; confirm final 0.6.2 before leaving Authentication information unchecked | Absent at baseline; reclassify for capture | Current absent; planned capture requires future Authentication information / Website content disclosure |
| Identity, health, finance, communications, location | Not intentionally accessed as separate categories; URLs may contain sensitive tokens | Same; never promise URLs contain no personal information | Same |
| Sale, unrelated use, credit decisions | Certify no unrelated sale/transfer, no unrelated use, no credit/lending use | No ads, analytics, resale or unrelated transmission | Equivalent limited-purpose certifications |
| Privacy policy / controls | Public EN URL, VI link; capture off/exclusions/local clear | Policy text/URL plus required consent; Windows desktop only | Public URL, capture off/exclusions |

Do not select no data merely because the developer receives nothing. UDM performs network downloads after local handoff. The policy must not claim all data stays on the machine or that storage contains settings only.

## Native-host reviewer note

Windows UDM companion required. Obtain the final owner-approved 0.6.2 installer URL/hash in the submission handoff. Start UDM, register the actual store extension identity, and enable capture. No UDM account, paid unlock or cloud service is required. Test public HTTP(S) file, context menu, excluded URL, capture off and app-unavailable fallback. Confirm UDM's destination/decision dialog and resulting file. `crates/host/src/main.rs`, `launch.rs`, `reg.rs` show framing, caller validation and registration. Host replies are data; app engine contacts destinations after commitment. Registration/IPC code is unchanged here. Runtime and privilege claims depend on shipped-build QA, not this static docs audit.

## Live policy sources, checked 2026-12-10

- C1: [Chrome policies](https://developer.chrome.com/docs/webstore/program-policies/policies), [privacy fields](https://developer.chrome.com/docs/webstore/cws-dashboard-privacy).
- C2: [Chrome User Data FAQ, local handling and native programs](https://developer.chrome.com/docs/webstore/program-policies/user-data-faq).
- C3: [Chrome image requirements](https://developer.chrome.com/docs/webstore/images).
- C4: [Chrome downloads API](https://developer.chrome.com/docs/extensions/reference/api/downloads).
- F1: [Mozilla Add-on Policies, sections 3/4/6](https://extensionworkshop.com/documentation/publish/add-on-policies/).
- F2: [Firefox built-in consent/taxonomy](https://extensionworkshop.com/documentation/develop/firefox-builtin-data-consent/). Required for new extensions from November 3, 2025; desktop support starts at Firefox 140; older compatibility needs custom consent.
- F3: [AMO source submission](https://extensionworkshop.com/documentation/publish/source-code-submission/).
- F4: [AMO listing guidance](https://extensionworkshop.com/documentation/develop/create-an-appealing-listing/).
- E1: [Edge publication/privacy forms](https://learn.microsoft.com/en-us/microsoft-edge/extensions/publish/publish-extension).
- E2: [Edge developer policies](https://learn.microsoft.com/en-us/legal/microsoft-edge/extensions/developer-policies).

Coordinator spot-check requested: compare F2's new-extension requirement against FF-CONSENT and manifest.firefox.json. Pending independent evidence; author cannot self-sign it.
