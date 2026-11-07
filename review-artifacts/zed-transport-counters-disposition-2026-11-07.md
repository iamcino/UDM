# Transport counters: Zed disposition

2026-11-07. Product: Universal Download Manager (UDM); core engine: Usagi.
Source branch remains `codex/gui-transfer-counters`, implementation `13b4a9b`.

## Input and authority

Received [Qwen research](qwen-transport-counters-response-2026-11-07.md) and
[revised contract](qwen-transport-counters-revised-contract-2026-11-07.md).
These are archived research, including Qwen's account of Cino's directions;
they are not independent merge consent, source ownership changes, or runtime evidence.
Qwen marks runtime NOT RUN and exact-version APIs UNKNOWN. Accept the conceptual
separation of segment, response, stream, connection and network path.

## Three implementation decisions

1. No invented denominator. Until an explicit enforced connection budget exists,
   do not display `/8`, or any other cap derived from segment count or idle-pool
   configuration. When complete connection instrumentation exists, display a
   global count without `/max`. Until then, hide the connection metric or show
   unavailable. A measured H3 subset must not masquerade as the total engine count.
2. Connections are shared engine resources. Do not sum per-task connection counts.
   Task detail retains segment progress and explicitly defined response activity.
   A future task-to-connection association means shared use, not exclusive ownership.
3. H2/H3 test trust belongs in a dev-only harness/client configuration. Test CA
   trust must not reach production builders or the Windows trust store. A feature
   flag alone is not proof of separation: inspect dependency/build configuration
   and client construction. No TLS verification bypass is needed.

## Corrections to the research

- Current `active_requests` begins immediately after `NetStack::open`, BEFORE
  status/range validation. It ends after the worker's body/buffer handling and
  explicit abort, or on scope exit. It can include invalid-response handling,
  local write stalls and tail flush after network EOF. It excludes opening/headers
  wait and probes. Thus it measures segment-response processing lifetimes, not
  pure network reception, all in-flight requests, HTTP streams or connections.
  Qwen's description that it stops at body terminal without waiting for disk
  does not match this implementation. The existing `req` label is an interim
  logical activity label; it does not fulfill the desired real-connection UI.
  Renaming it to `receiving` without changing its boundaries would remain imprecise.
- Draining and active may overlap: a GOAWAY connection can still serve accepted
  requests. Model lifecycle and request-use as independent axes. Never add active,
  idle, connecting and draining as if all four were disjoint populations.
- Dropping a response or canceling a task does not prove a shared physical
  connection closed or became idle; other requests can still use it.
- Concurrent non-pipelined H1 responses generally need separate connections.
  Sequential reuse and concurrent multiplexing are different test scenarios;
  controlled fixtures must declare concurrency/pipelining and log ground truth.
- A trust scope/partition may constrain pooling, but Range/ETag/checksum normally
  belong to representation assignment, not a separate pool entry per validator.

## Exact-version source checks completed locally

Read installed registry source, not latest online docs. These are source-level
checks, not runtime validation or a complete API audit.

| Version / source | Finding | Consequence |
|---|---|---|
| reqwest 0.13.5 `src/async_impl/client.rs:1509` | `pool_max_idle_per_host` configures idle entries | Not the active connection budget |
| reqwest 0.13.5 `src/async_impl/client.rs:2475` | `connector_layer` wraps the connection-establishment service | Hook exists; it alone does not establish request association, pool reuse, idle or close accounting |
| hyper-util 0.1.21 `src/client/legacy/mod.rs:10`, `pool.rs` | Pool module is public, with checkout/pooled/reuse implementation | Do not claim it is categorically private; public module does not establish that reqwest exposes its live pool or complete metrics |
| quinn 0.11.12 `src/connection.rs:602` | `stable_id()` is fixed for the connection lifetime even when addresses/connection IDs change | Usable live-process identity; not a persistent identity across restarts or necessarily forever after connection destruction |
| quinn 0.11.12 `src/connection.rs:526,539,554` | `remote_address`, `local_ip`, `stats` exist; `local_ip` documented as None for clients | Do not invent `Connection::local_address()` or assume exact client source address is observable from `local_ip` |
| UDM `crates/core/src/net/h3.rs:76` | `pooled_connections` counts healthy map entries; returns zero when try_lock fails | Neither an active-request connection count nor trustworthy global-zero evidence |

Detailed H2 pool integration, H3 stream terminal semantics and migration hooks
remain unverified. No code changes to those paths are made by this disposition.

## Next implementation gate

Keep the existing correction separate from full connection instrumentation.
Before implementing counters, supply connection identity plus request association
and lifecycle hooks for H1/H2/H3, including shared tasks and fallback. Define
snapshot availability/completeness explicitly; missing coverage is not zero.
Track accepted/request-terminal events separately from worker response processing.

Then build H2/H3 loopback with isolated rustls test trust and server-side accepted
connection/request counters. At a held-body barrier, demonstrate eight responses
on one H2/H3 connection, shared tasks counted once, cancel/error cleanup,
GOAWAY with accepted requests, and mixed fallback. Only advertise migration
behavior if that fixture actually runs. Capture raw samples and server logs.

Prior 121/121 workspace PASS and H1 GUI evidence belong to `13b4a9b` only.
H2/H3 runtime verification, revised labels, real connection gauges and this new
harness are NOT RUN / NOT IMPLEMENTED. Documentation-only intake does not rerun
or strengthen those results. Zed retains source; Garen validates candidates,
Darius reviews independently, Cino decides merge. Usagi PR 3 remains separate.
