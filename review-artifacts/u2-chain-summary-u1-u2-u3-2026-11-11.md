# U2 authenticated updater chain — summary through unit U3

**Branch:** `shen/u2-implementation`, tip `7d04f4c` (landed by Garen, pushed to origin)
**Date:** 2026-11-11
**Status:** units U1, U2, U3 all PASS; chain tip is merge-eligible per the owner's standing instruction (Discord #udm, 2026-11-11 ~15:00). The merge itself remains the owner's decision.

## Units

| Unit | Implementer | Landed commit | Darius verdict |
|---|---|---|---|
| U1 pin module | Shen | `c7ea060` (+ U1-1 fix `74c7fcb`) | PASS `b91872b` (re-gate after U1-1 fix) |
| U2 manifest model + Ed25519 | Shen | `3d4b097` | PASS `471a209` |
| U3 fetch layer | Viktor (fallback after Shen LXC power loss, owner word 2026-11-11 12:05) | `7d04f4c` (impl `b5afde4` on `viktor/u3-fetch`) | PASS `360c6fd` |

## U3 gate evidence (Darius, worktree UDM-u3gate @ 7d04f4c)

- fmt 0, clippy 0, test 0 (20/20 `update_fetch::tests`), build 0, independent probes 0.
- Every envelope rule verified: two origins only, GitHub-first with per-attempt GitLab fallback, durable `last_seen_epoch` write before any payload byte, nonce on interactive manifest GETs, HTTPS-only with OS trust store, pin never consulted as a TLS trust root (test-proven), retry rules (transient <=2, 4xx never, 5xx once), cancellation discards partials, Range resume requires HTTP 206 else restart, whole-file SHA-256 then per-file verification with exact set match both directions.
- Staging / rename swap / rollback remain absent (U4 scope); no polling or background behaviour.

## Remaining

- U4 (held staging + NTFS rename swap + rollback journal) through U8: envelopes U5–U8 not yet drafted; U4 envelope draft exists and goes through Viktor fidelity review before dispatch.
- Shen's LXC site lost power 2026-11-11 ~09:00–13:38 (owner count >3h); he is back on gateway as of 13:38. His U3 stand-down is recorded; his recovery checkpoint for the outage is still owed.
- Public snapshot: `8f77a3c` (private main `91236d9`, S3+P1) on both public hosts.
