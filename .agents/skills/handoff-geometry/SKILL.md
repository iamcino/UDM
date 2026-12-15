---
name: handoff-geometry
description: Check browser-handoff Add Download and Detail geometry after layout changes.
---

Slint can expand an icon button beyond its preferred width when a row has spare space.
Hidden text can still occupy layout space and displace the glyph. Constrain compact
actions to their slot and collapse the hidden label. Sweep real clicks across Copy URL
and check its callback, including both edges (UX-TARGET-01).

A shared label floor plus the row gap can push values too far right. Long translations
can also exceed that floor. Keep intrinsic text fitting, use concise localized labels
and measure the rendered distance to the value in each row (UX-TEXT-01).

Run `cargo test --locked -p udm-gui --bin UDM handoff_geometry -- --nocapture`.
Inspect both themes and languages at minimum and default sizes. Native verification
uses the browser handoff and its separate Detail window.
