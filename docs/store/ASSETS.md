# Store pictures

`node tools/store-pictures.js` draws every picture from the real extension, in English and Vietnamese, and stamps `pictures/version.txt`. It needs Playwright with Chromium and runs on Linux or macOS. The sample page, film and host are made up; no real site, cookie or file name appears.

| File | Size | Used by |
|---|---|---|
| `pictures/<en, vi>/1-button.png` to `4-options.png` | 1280x800 | Chrome and Edge per language; Firefox gets the English set with captions in both |
| `pictures/tile-440x280.png` | 440x280 | Chrome and Edge small tile |
| `pictures/tile-1400x560.png` | 1400x560 | Chrome marquee and Edge large tile |
| `pictures/app/handoff-<en, vi>.png` | 560x760 | Source of `2-quality`: the app's own window |

The app's window is rendered by the GUI test `a_playlist_link_offers_its_qualities_and_starts_the_picked_one`. When that window changes, run the test with `UDM_MEDIA_RENDER_DIR` set and copy `handoff-en.png` and `handoff-vi.png` to `pictures/app`.

Captions live in `listing/listing.json`. Look at every picture before a submission: the checks read sizes, not looks.

Limits: Chrome takes 1 to 5 screenshots without transparency ([images](https://developer.chrome.com/docs/webstore/images)), Edge up to 6 ([publishing](https://learn.microsoft.com/en-us/microsoft-edge/extensions/publish/publish-extension)), Firefox names no limit ([listing guide](https://extensionworkshop.com/documentation/develop/create-an-appealing-listing/)).
