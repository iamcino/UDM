# Zed Transport S2 claim — 2026-11-10

Owner-approved dispatch: Cino via Garen. Writer: Zed on garen-pc.
Branch: zed/transport-s2. Base: 60775eccd3f9b7e1d19d3d4e2f83a8f38041ea10 (S1 merged, Darius PASS).

Scope: confirmed transport design S2 only: bounded H3 IPv4 / Http12 IPv6 paths with R1 option a; logical/effective URL routing and persistence compatibility; snapshots; A13 migration. Maximum two paths, one per family. I5 remains Unavailable. No S5 mux, merge, push, tag, or release.

Acceptance: R1 positive/negative matrix and attributable A1/A6/A7/A8/A13 evidence, explicit NOT RUN for unexecuted cases; formatting, workspace clippy/tests, native Windows build and required dual-family CLI checksum. Darius independent gates follow READY.

Work units: 1/5 claim; 2/5 design and implementation; 3/5 fixture acceptance; 4/5 standard gates; 5/5 evidence and READY handoff. Report each checkpoint and blockers to Garen through gateway.
