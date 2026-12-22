# Store listing text

The text is in `listing/`, one source for all three stores:

- `listing.json`: summary and picture captions in English and Vietnamese, and `reviewed_for`, the version someone last reread the texts for.
- `description.en.txt`, `description.vi.txt`: the full description. A line that starts with `[chromium]` is left out for Firefox. `{version}` and `{whats_new}` are filled from the manifest and `patch-notes/<version>.json`.

`python tools/store_listing.py --pack <folder>` writes the finished texts and pictures per language. Links used everywhere:

- Privacy - https://github.com/iamcino/UDM/blob/main/docs/store/PRIVACY.en.md
- Homepage - https://github.com/iamcino/UDM
- Support - https://github.com/iamcino/UDM/issues
