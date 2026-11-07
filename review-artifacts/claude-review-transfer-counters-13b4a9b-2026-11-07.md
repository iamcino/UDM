# Independent review: transfer counters `13b4a9b`

**Date**: 2026-11-07
**Reviewer**: Claude (Usagi architecture role, covering for Zed; see the claim in `note_for_agents.md`)
**Target**: `13b4a9b` "fix(gui,engine): distinguish active requests from finished segments" (PR #16, merged into `main` via `cfb10c5`)
**Checked against**: `main` @ `c25931d`. The counter code in `crates/core/src/engine/{mod,task}.rs`, `crates/core/src/util.rs` and `crates/gui/src/state.rs` is unchanged from `13b4a9b` to `c25931d`; the later diffs under `crates/` touch only `finalize.rs`, `finalize_campaign_tests.rs` and the `7bd54a8` fixture lines in `e2e_checksum.rs`.
**Contract**: `zed-transport-counters-disposition-2026-11-07.md` (three decisions), `zed-transfer-counters-handoff-2026-11-07.md` (declared semantics)
**Purpose**: close the review gap recorded at the PR 16/17 merge. Darius's V1.3 covered only `7bd54a8`, and Zed reviewed his own diff.

**Overall**: **PASS** on all three disposition decisions and on the declared semantics. I found **one new finding (F1)**. It is a pre-existing pause/cancel responsiveness defect that `13b4a9b` makes visible. It was not introduced by `13b4a9b`, and it is filed below for disposition, not as a FAIL of this change.

## Environment and honesty limits

- Linux container (`rustc 1.97.0`, x86_64-unknown-linux-gnu), source review plus `cargo test -p udm-core --locked`. This is **not** the native Windows 11 reference environment.
- Native Windows build/tests, GUI visual check (EN/VI), H2/H3 runtime behaviour: **NOT RUN** by this review.
- No jobs run on garen-pc; PR #18 branch not touched.

## Scorecard

| # | Point | Method | Result |
|---|---|---|:---:|
| D1 | No invented denominator | Source: every `active_requests` consumer | **PASS** |
| D2 | Connections are shared; never summed per task | Source: GUI/engine aggregates | **PASS** |
| D3 | Test trust stays in dev harness | Source: TLS builders, test fixtures, Cargo features | **PASS** |
| S1 | Declared response-lifetime semantics match code | Source read of `run_segment` | **PASS** |
| S2 | Guard is leak-free on early exits | Source plus existing fixture | **PASS** (error path); cancel path see F1 |
| S3 | Planner change: no N+1 range, layout invariants hold | Source plus exhaustive scratch check | **PASS** |
| S4 | Completed-snapshot totals | Source | **PASS** |
| T1 | `cargo test -p udm-core --locked` (Linux) | Run | **PASS**, exit 0: 117 passed, 1 ignored (lib 88+1i, e2e 2, g2 9, integrity 9, telemetry 3, regression 6). Windows-only tests are not compiled here, so the count is lower than Darius's 120. |
| T2 | Native Windows / GUI / H2 / H3 | n/a | **NOT RUN** |
| F1 | Pause/cancel leave segment responses open up to `stall_timeout` | Scratch fixture, measured | **NEW FINDING**, pre-existing |

## Details

### D1: no invented denominator. PASS
The only consumers of `active_requests` are `crates/gui/src/state.rs:811-815` (detail: `"{done}/{total} done · {n} req"`) and `:917-920` (row: `"{n} req"`). Neither renders a `/max`. The `x/y` in the detail is segment completion over the planned segment count. It is labelled `done` and is not a connection cap. The old `segments_done/segments_total conn` row label is gone.
*Observation (not in `13b4a9b`, cosmetic):* `settings.slint:77` "Connections per task" and `add.slint:98` "CONNECTIONS" label what is really `segments_per_task`. They don't violate D1 because nothing is displayed against them. When real connection gauges land (§2.3), they should be relabelled as segments, so that a later reader doesn't take them for a connection budget.

### D2: shared connections, never summed per task. PASS
`active_requests` is a per-task `AtomicU32` on `TaskCell` (`engine/mod.rs:225`), exposed per snapshot (`:328`). There is no engine, status-bar or tray aggregate. A repo-wide grep finds no other read. The doc comment on `TaskSnapshot::active_requests` (`mod.rs:118-119`) says outright that this is not a socket count. Summing it across tasks would still be wrong as a connection total, but nothing does that.

### D3: test trust in dev harness only. PASS
`13b4a9b` adds no TLS code. Its fixture is plain-HTTP loopback. The production TLS builder `net/tls.rs:57-71` uses only `native_roots()`, with no `add_root_certificate`, custom verifier or `dangerous()` anywhere in `crates/*/src`. `udm-core` has no features, and its only dev-dependency is `tempfile`.

### S1: semantics match the handoff/disposition. PASS
The guard is created right after `ctx.state.net.open(...)` (`task.rs:703`), so it does not cover connect or headers wait. It does cover 416/status/`validate_response` handling and the body loop, including disk writes and the tail flush. It is dropped explicitly after `opened.body.abort()` (`task.rs:807`). Probes go through `net.probe` and are not counted. This matches Zed's corrected description in the disposition. Qwen's "stops at body terminal" reading does not hold, and the `req` label is properly marked interim.

### S2: leak-freedom. PASS on the error path
RAII guard (`task.rs:45-58`). Every `?`/`return` after construction drops it, and so do a panic during unwinding and an abort of the JoinSet task. Increments and decrements are paired, so it cannot underflow. `Relaxed` ordering is enough for a display gauge. The existing assertion `integrity_boundaries.rs:171` covers rejected responses. On cancel, the guard is correct but it is only reached late; see F1.

### S3: planner. PASS
The new `plan_segments` (`util.rs:346-367`) computes `count = clamp(total / min, 1, clamp(requested, 1, 64))`, and from that `size = total / count ≥ 1`. The last range takes the remainder. I copied the function into a standalone scratch program and checked 1,918,917 cases: total 1..2999 plus edge values up to `u64::MAX`, requested 0..70, min ∈ {0,1,2,7,64,128,1000,65536,u64::MAX}. All of these held: non-empty, `len ≤ clamp(requested,1,64)`, starts at 0, ends at `total-1`, contiguous, each range non-empty, and every range ≥ `min` when there is more than one. No overflow at `u64::MAX`.
Legacy layouts: `build_plan` reuses stored segments when only their outer bounds match (`task.rs:520-528`). A task planned by the old N+1 planner therefore keeps its stored layout and its progress. Nothing is re-planned because the planner changed.

### S4: snapshot totals. PASS
`segments_total` falls back to `record.segments_planned.max(1)` only while the layout is empty, and `Completed` reports `done == total` (`mod.rs:294-303`). Before probing, `segments_planned` holds the *requested* count, and `build_plan` overwrites it with the actual count (`task.rs:593`). A small file can therefore show `0/8` during probe and `0/3` after planning. That is acceptable for an interim label and noted only for the UI contract.

### F1: pause/cancel leave responses open for up to `stall_timeout`. NEW, pre-existing
**What:** `Command::Pause`/`Cancel` cancel the token and publish `Paused`/`Canceled` immediately (`engine/mod.rs:1244-1281`). `run_segment` checks the token only at the top of its loop. While it waits, it sits in `tokio::time::timeout(stall, opened.body.chunk())` (`task.rs:738-742`) and does not select on `token.cancelled()`. `transfer` joins every segment before it returns (`task.rs:630`). So when a body stalls, the response stays open, `running` stays true, and `active_requests` stays non-zero until data arrives or the stall timeout fires (default 30 s, clamp 5–3600 s, `config.rs:181,214`).
**Evidence:** a scratch copy of the `active_requests_are_independent_of_finished_segments` fixture, not committed. The server holds 8 responses after 1 byte each, and then `engine.pause(id)` is called:
`MEASURE paused_state_after=Some(5.18ms) active_zero_after=29.998s` (exit 0). The same fixture with `cancel` showed `state: Canceled, active_requests: 8` still at the 20 s deadline.
**Why it matters:**
1. The counter is *truthful*: those responses really are still open. But the GUI detail shows `Paused`/`Canceled` alongside `N req` for up to 30 s, and it says nothing about why.
2. Pause/cancel responsiveness on a stalled server is bounded by `stall_timeout`, not by the user's action.
3. A resume during that window is accepted. The task goes back to `Queued`, `spawn_task` refuses while `running` is set (`mod.rs:1217`), and the 200 ms supervisor tick admits it later. Two runs therefore never overlap, because the `running` flag fences them today. That fence is in-memory only, which is why this case belongs in the PR 3 permit/generation design.
4. It is the same "slow-disk / multi-job pause responsiveness" family the orientation pack lists as unmeasured (§7-D), but here the cause is on the network side.

**Not introduced by `13b4a9b`.** The loop shape predates it (`2b4f9f0` lineage), and `13b4a9b` only makes the open responses visible.
**Proposed disposition (architecture owner, for Cino):** fix it inside Usagi PR 3, since prompt revocation is part of the permit lifecycle. The fix is to `select!` the body read against `token.cancelled()` and add a deterministic fixture: held body → pause → `active_requests == 0` and run exit within a bound well below `stall_timeout`. Fixing it as its own small claimed package before PR 3 would also work. I won't touch source for this without a claim entry. Either route needs Darius's gate and Cino's merge.

## Verdict
`13b4a9b` satisfies Zed's three disposition decisions and its declared interim semantics. The known review gap for this change is **closed on source review and Linux tests**. The native Windows/GUI/H2/H3 rows stay **NOT RUN**, as they were in the original handoff. F1 is open for disposition.
