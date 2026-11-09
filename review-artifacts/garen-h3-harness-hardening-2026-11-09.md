# H3 instrumentation harness hardening — package record (Garen, 2026-11-09)

Branch `garen/h3-harness-hardening`, base `8553b90` (canonical main after the
v0.1.0 release sync). Owner acceptance: Cino, 2026-11-09 15:41 (post-release
backlog package); sequence position: item 3 of the 2026-11-09 21:10 order
(4-3-2-1).

## Problem

The `h3_instrumentation` suite (12 tests, dev H3/TLS harness from I1–I3)
flaked four times on 2026-11-09, always under machine load and across three
different trees, pristine main included:

- "timed out waiting for flush held after network EOF"
- "timed out waiting for request is on the network"
- "timed out waiting for eight held streams"

Standalone or on an idle machine the suite passes 12/12, each rendezvous
condition arriving in ~0.1–0.2 s. Classification: test-harness robustness
under load, not a product regression. The waits were condition polls with
tight ceilings (4–20 s), `expect_known` allowed only ~200 ms for the pool
gauge to leave `Unknown`, and `wait_for_count` only ~500 ms; on top of that,
the file's 12 tests run concurrently inside one test-binary process and
contend for the same cores — and one test installs a process-wide panic
hook, so a neighbour test's panic could in principle be recorded against it.

## Change (one file: `crates/core/tests/h3_instrumentation.rs`)

1. **Rendezvous budget.** A `RENDEZVOUS` constant (30 s) now backs every
   condition/operation wait whose success path returns the moment its
   condition holds: all `wait_until` rendezvous sites, the two raw-probe
   capture flows (QUIC/H3 handshakes, send/recv, the GOAWAY surfacing
   polls), `accepted_response`, `fetch`, and the GOAWAY test's request
   timeouts. `expect_known` waits out the full budget while the gauge is
   `Unknown`, then judges a concrete gauge immediately, exactly as before.
   `wait_for_count` polls to the same budget. Longer ceilings cost nothing
   on the passing path: every one of these waits exits on its condition.
2. **Serialised suite.** A process-wide `SERIAL` mutex is taken as the
   first statement of all 12 tests (poison-tolerant). The file's tests no
   longer run concurrently with each other; cross-binary contention is
   covered by the budget above.

## Deliberately NOT changed

- The cancel promptness pair in
  `cancel_drops_in_use_without_waiting_out_stall_timeout` (4 s wait, 2 s
  elapsed assertion against the 5 s stall timeout) — a semantic deadline,
  and the test never flaked.
- Pool connect-timeout configurations (`harness_pool` 5 s / 2 s) — scenario
  parameters, not waits.
- Fixture servers' lifetimes (listen/serve deadlines and read timeouts).
- No production code; no assertion weakened; no test removed or ignored.

## Verification

- tapir (Linux, 2 vCPU): `cargo test -p usagi --locked --offline` full core
  suite green (236 passed, 0 failed) at the branch head; the
  `h3_instrumentation` suite alone passed 12/12 in three consecutive idle
  runs (~21 s each, serialised).
- tapir under load: with three CPU burner loops saturating the 2-vCPU box,
  the full core suite passed with 0 failures and `h3_instrumentation`
  passed 12/12 — harsher load than the conditions that produced the flakes.
- garen-pc (Windows): full workspace run at the branch head in a dedicated
  worktree — see the ready note in `note_for_agents.md` for the result line.
- `rustfmt --edition 2024 --check` clean for the touched file.

## Remaining risk

A rendezvous that is truly broken now takes up to 30 s to report instead of
4–20 s. That is the accepted trade: failure latency in exchange for not
failing healthy code under load. If a future flake appears, the failure
message still names the exact condition that never arrived.
