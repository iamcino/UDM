# cino-ui / appearance / EN-VI — Antigravity review handoff

Author: Codex. Local commits5c89844 +74b4ebd, based on21de40f. No push. User explicitly
redirected the in-progress theme work to their shared library atD:\projects\slint-ui.
Qwen brief: qwen-popup-tray-extension-research-2026-11-04.md (research only).

## Integration decisions

- Use the actual cino-ui0.1.0 Theme/Lang/AppearanceGroup/TextField and bundled
  Be Vietnam Pro fonts. UDM's old token names bridge to the shared Theme.
- The supplied library targets Slint1.18 and was not a Git repository. UDM stays
  on1.6 for this bounded Windows phase: licensed vendored UI snapshot, a small
  compatible entry and build.rs library-path mapping. No second Slint runtime,
  dependency download, or activation of the Rust window/tray/registry helpers.
- Original sibling directory untouched. Provenance, source SHA256 manifest and
  exact local adjustments documented in vendor/cino-ui/UDM-INTEGRATION.md.
- Local library adjustments: optional AppearanceGroup accent model; constrained
  TextField placeholder/input height; selected Swatch ring uses Theme.label so
  it remains visible in light mode. Original gallery was not modified or tested;
  those extensions can be offered upstream after independent acceptance.
- Retain UDM's native framed window and rabbit branding; no cino/Yeager logo,
  custom window chrome, tray or extension is silently enabled by this integration.

## Behaviour

Manual dark/light, five accent hues and English/Vietnamese switch immediately
through library controls and persist locally in the existing settings record.
Existing theme field reused; new language/accent fields default for old JSON.
Unknown settings still rejected; invalid language/accent values sanitized. Legacy
theme auto is displayed deterministically as dark; OS theme following is not added.

Five app-supplied fills: blue#0969da, green#16743e, orange#ae4c00, pink#b83268,
purple#7141bb. White-text contrast measured5.19/5.83/5.48/5.68/6.61 respectively.
This verifies those opaque fills only, not every component/theme's accessibility.
Status success/warning/error remain semantic. Native Slint control colour scheme
tracks dark/light; platform shell dialogs/title bar can retain OS styling.

UI translations use cino Lang as the language source, with a tiny pure Slint
callback bridge to a Rust catalog. This avoids the compiler stack overflow seen
with a large inline Slint catalog. Labels/forms/menus/statuses/About text translate;
file paths, URLs, protocol names, logs and raw diagnostic details remain verbatim.
Column fitting translates status labels; VI action space widens to260px and the
table remains horizontally scrollable. A painted full shell forces complete
software-renderer repaint, avoiding stale light/dark bands in transparent gaps.

Appearance updates read all current controls. Save also reads current appearance,
so a queued immediate change cannot be followed by an older appearance snapshot.
The pre-existing settings command remains asynchronous; failure reporting/ack
semantics are not redesigned here. Empty Add now asks for a URL instead of claiming
0 downloads added. No download scheduling/transport algorithm changes.

## Build, packaging and licensing

Font and image include_bytes paths in checked-in generated Rust are crate-relative.
New packaging/regenerate-slint.ps1 compiles source, strictly decodes UTF-8 and
normalizes embedded includes. It rejects assets outside the GUI crate. Windows
workflow uses this script; the older shell recipe remains unchanged and should
not be assumed to produce the same normalized output automatically.

Review portable, normal Windows portable, GNU portable and NSIS recipes now include
cino MIT and font OFL notices. No NSIS installer was executed; no claims about its
existing registration behaviour or complete stable-release policy compliance.

## Verification completed before final candidate

-74 core tests PASS (55 unit,1 checksum e2e,9 integrity,3 privacy,6 regressions).
  New tests cover legacy settings defaults and appearance round-trip/sanitization.
  cino-core-tests.log. Final GUI-only Save helper does not change core source.
-2 GUI catalog tests PASS: coverage of all actual engine state labels (including
  Contacting server) and preserving unknown URLs/paths/diagnostics verbatim.
  cino-locale-tests.log. Generated-path check: cino-locale-generated-check.log.
-Source/generated GUI check paths PASS; final logs cino-final-source-check.log and
  cino-final-generated-check.log. Strict UTF-8 normalized generation passed.
-Native debug visually checked library AppearanceGroup, Switch, swatches, segmented
  languages, dark/light, EN/VI, four TextFields, table/header/action translations.
  Restart preserved light/purple/VI. Switching back English and dark/VI checked.
  Final debug repaint fix removed the previously observed stale background band.
-CLI release downloaded2,097,169-byte loopback payload; engine expected SHA256 and
  independent digest matched b057f26faa652e9916aa08eed7e50906151f83de0e878173e9d06e359c0dd75e.
  cino-cli-checksum.log. Four requested segments; effective count uses min size.
-No Linux/Xvfb, GNU cross toolchain, full DPI/performance matrix or extension/tray
  implementation. Native Windows verification is the platform evidence this turn.

## Independent acceptance checklist

1. Inspect the source-library snapshot against its manifest and local-delta doc;
   check no Rust Windows/registry helpers or second runtime are linked.
2. Source/generated builds and font embedding from a different checkout path;
   verify candidate includes MIT/OFL notices. Review script asset-path safety.
3. Every theme/language pair and all swatches, open/close/restart persistence;
   repeat rapid theme/accent/language changes followed immediately by Save.
4. TextField focus, paste, long Unicode paths/checksum, placeholders, Enter; test
   forms at minimum window sizes and DPI100/125/150/200 where available.
5. Software rendering: no stale palette patches/white flash/panic on view switch,
   maximize/restore, menus, blank-URL validation, or repeated appearance changes.
6. Translated headers/actions/status fit, horizontal scroll clamp, offscreen rows,
   keyboard and raw error-detail presentation. Do not infer full VI diagnostics.
7. Measure visible/hidden idle and active footprint before declaring performance
   budgets or claiming the imported font/components have zero cost.

Final release build, candidate hashes and native smoke results appended below.
