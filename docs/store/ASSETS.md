# Store asset plan - no final screenshots yet

Final shots are captured from the shipped 0.6.2 extension plus UDM build after hotfix close. Placeholder files prove canvas dimensions only; never upload them to a store. Use existing approved UDM artwork for promotional images, with no invented browser marks or ratings.

| Store | Icon/logo | Screenshots | Promotional tiles | Source |
|---|---|---|---|---|
| Chrome | 128x128 PNG store icon | At least 1, maximum 5; 1280x800 planned, 640x400 accepted fallback; PNG/JPEG, no alpha for shots | Small 440x280 required by dedicated Images guide; marquee 1400x560 optional | [Images](https://developer.chrome.com/docs/webstore/images), [listing fields](https://developer.chrome.com/docs/webstore/cws-dashboard-listing) |
| AMO | Listing guidance names 32x32 and 64x64 PNG/JPEG; retain shipped 128 master | 1280x800 recommended, 1.6:1 for other sizes; one shared image set, localized captions; no practical count limit documented, plan 4 | No Chrome-style promotional tile required by cited AMO listing guide | [AMO guide](https://extensionworkshop.com/documentation/develop/create-an-appealing-listing/) |
| Edge | Square logo minimum 128x128; 300x300 recommended | Optional, maximum 6; 1280x800 planned or 640x480 accepted | Small 440x280 optional; large 1400x560 PNG optional | [Edge publishing fields](https://learn.microsoft.com/en-us/microsoft-edge/extensions/publish/publish-extension) |

Chrome documentation differs on whether small promo tiles are optional. Prepare 440x280 to satisfy the stricter dedicated Images page. A video is omitted unless the dashboard requires it; the dedicated image guide does not make one a prerequisite. Do not invent an AMO mandatory screenshot size: 1280x800 is its recommendation.

## Screenshot sequence and localized captions

| File slot (1280x800 PNG) | Real scene | EN caption | VI caption |
|---|---|---|---|
| 01-handoff | Browser public test download and UDM destination/decision interface | Choose how UDM handles your download | Chọn cách UDM xử lý lượt tải |
| 02-popup | Extension popup, capture toggle and attention outcome using harmless test URL | Control capture and review outcomes | Điều khiển tiếp nhận và xem kết quả |
| 03-options | Options with sample host and .ext exclusions; Chromium preference where present | Keep selected downloads in your browser | Giữ lượt tải đã chọn trong trình duyệt |
| 04-context-menu | Real right-click Download with UDM menu on a public file link | Send a link to your local download manager | Gửi liên kết đến trình quản lý tải trên máy |

Chrome/Edge: capture each locale if text differs. AMO: one common set without marketing text baked into the image, localize captions. Firefox images must not show Chromium-only UI. No real cookies, credentials, private URLs, personal filenames or invented success states. Use the store's actual package and extension ID, not a different unpacked identity.

## Evidence to collect at 0.6.2 submission

Record extension/app SHA and artifact hashes, browser/version, theme, locale, logical surface size, image pixel size, DPI and text scale separately. Keep original lossless captures and exported final images with dimension readback. Capture both light/dark and EN/VI at supported minimum sizes for internal evidence; choose clear representative shots for the listing.

UI pin applied: ui_ux_discipline v1. UX-TEXT-01 / UX-TEXT-02: no silently clipped essential labels, filenames or URL identity. UX-CONTRAST-01: text >=4.5:1 and meaningful boundaries/icons >=3:1, measured from actual screenshots. UX-TARGET-01: interactive hit areas >=28x28 logical px and gaps >=8 logical px, verified on live UI rather than artwork alone. UX-ICON-01: approved real icon. UX-FOCUS-01 / UX-IME-01 require live keyboard and composition checks and cannot pass from a screenshot. All these UI observations are UNVERIFIED in this preparation package; dimensions do not imply visual or behavioral approval.

## Icon inventory

`extension/icons/icon48.png` and `icon128.png` are present; PNG IHDR checks record 48x48 and 128x128. Both manifests declare 48 and 128. The requested 16/32/48/128 set is incomplete: 16 and 32 are absent. AMO listing 32/64 variants and Edge recommended 300 are not present. Cheapest fix: derive missing sizes from the approved existing master, then declare runtime 16/32 variants and inspect small-size clarity. No icon or manifest is changed by this plan.

Generate dimension-only SVG placeholders with `python tools/store-asset-placeholders.py --out C:/projects/udm-store-prep/asset-placeholders`. SVG width/height/viewBox are checked by the script and recorded in the task report. These code-native planning canvases are deliberately labelled PLACEHOLDER; they are not PNG screenshots or final promo art.
