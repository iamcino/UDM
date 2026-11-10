# Viktor confirmation — Zed transport design revision

| | |
|---|---|
| Verdict | **CONFIRMED** |
| Date | 2026-11-10 |
| Reviewer | Viktor (reviewer seat; no edits on `zed/transport-design`) |
| Delivery | `zed/transport-design` @ `6ce198cba83c3d1494ef8f201522ec6ce9e8ce5c` (`6ce198c`) |
| Parent | `12ab06ae20e1e5ba142c941f345a44bb46218d97` (`12ab06a`) |
| Prior verdict | REVISE at local main `57c2bf0` against `12ab06a` |
| Tree read | `C:\projects\UDM-tdesign` at `6ce198c`. Full revised `review-artifacts/zed-transport-design-2026-11-10.md` (blob `5edfc4f`), plus the diff `12ab06a..6ce198c`. |
| Diff scope | That design artifact and `note_for_agents.md` only. Engine sources unchanged. |

## Verdict

**CONFIRMED.** The revised text matches findings 1, 2, 4, and 5 from the rebuttal at `57c2bf0`, and it names the finding 3 acquisition. The three owner decisions may go to Cino in the reframed form below. No slice starts from this confirmation. Proof A and Proof B stay NOT RUN. Option (a) stays the countersigned basis. The Zed branch was not modified. Nothing was merged.

The sentences that would have authorized the wrong slice are gone: Alt-Svc is no longer a URL rewrite, reclaim no longer reads live `segment.done`, and the 20 percent gate no longer compares one serial request with two concurrent requests. Searched the revised artifact for `never substituted`, `implies a new connection`, `n=5 completed`, `one aggregate limiter`, `obeys one aggregate`, and `publishing live progress`. None remain.

## Finding by finding

### 1. Route and URL contract — matched

Section 2.3 states the split the rebuttal required. The logical URL is the request URI, the `:authority`, and the redirect join base. The dial address and port are the frozen alternate endpoint, applied on every hop of the H3 exchange. Passing the logical URL through today's port-derived dial is named as dropping that route. The TLS server name stays the logical host.

The Alt-Svc cache key is the logical origin, including its logical port. The advertised port is the alternative stored in the entry. Learning uses the logical URL even when the response arrived on the alternate port. `AltSvcEntry::new(host, alt_port)` is forbidden as that key. An advertisement that names a different host is rejected, and it is not reduced to a port on the origin host. A TLS failure stays a failure of the endpoint that was dialed. Same-family Http12 fallback after an H3 transport failure does not ignore a failed certificate check (section 2.2 item 4 and section 2.3).

Both `RepresentationBound.final_url` and `record.final_url` store the logical URL, so the checkpoint fingerprint follows that identity.

Proof A grew the three assertions. A6 includes an absolute `Location` whose authority is the alternate port and calls that a logical change that fails closed; a relative `Location` uses the logical join base, and every H3 hop still dials the frozen endpoint. A7 rejects a different-host advertisement without reducing it to an origin-host port, keeps both stored URL fields and the fingerprint logical, and keeps a TLS failure on the alternate endpoint. A8 keeps a new advertisement, including one learned on the alternate port, on the logical-origin key during a frozen epoch, and it does not migrate the active route.

A6's "fails closed" means that alternate-port `Location` is not accepted as the same logical URL. The one-restart budget for a real logical URL, validator, or length mismatch is section 2.3 and A13, which is finding 2's split. A6 does not create a second budget.

### 2. Range durability and the allocation epoch — matched

Section 5 keys reclaim on the committed progress checkpoint only: `durability::prepare` (backing-file sync) followed by a successful redb commit. Live `segment.done` is the flushed cursor, including after the worker returns, and it is never the handoff offset. `mark_finished` updates memory without syncing. `cell.received` may advance for the UI and cannot publish reusable coverage. The withheld last byte is refetched until `finished` is in the same committed snapshot. The two handoffs are the new prepare-plus-redb commit, or the previous successful checkpoint with its uncommitted tail overwritten. A failed `prepare` leaves the previous checkpoint. A failed redb commit after sync leaves the previous redb snapshot. Storage failure stops the task. Switching families does not repair it.

The run generation stays put. The affected worker is joined, including its final coverage update and outstanding file writes, before the allocation epoch increments. Epoch checks are added in the worker before `write_all` and inside `note_flushed_progress` and `mark_finished`. The run-generation fence is stated not to exclude a second writer in the same run. Ownership stays scheduler-owned range ownership, not a new global write-permit registry. If the join cannot be guaranteed, reclaim stays blocked.

A9 asserts the sibling outcome: the surviving path keeps its run generation and finishes its own range, `representation_restarts` stays 0, `reset_progress` is not called, and the reclaimed range resumes at the last committed checkpoint prefix. A task-wide restart is an A9 fail even when the final hash is correct. A10 still injects sync and redb failures.

The synthetic stored URL has its own case. Section 2.3 migrates it as an unbound discard via `reset_progress(..., false)` and does not spend `representation_restarts`. A13 requires that result, then a real logical URL, validator, or length mismatch spends the one restart, and a second mismatch fails closed. A3 is not the migration path.

### 3. Peer family on this pin — matched

Section 2.2 item 1 names the acquisition: `reqwest::Response::remote_addr` / `HttpInfo` on the response being admitted, including a reused connection, fail closed on absence. IPv4-mapped IPv6 is not IPv6 evidence. The text says this acquisition is available on reqwest 0.13.5 / hyper-util 0.1.21 and is not an unresolved S1 blocker. The pin is a family-scoped `ClientBuilder::dns_resolver` on a separately built client per family, plus that admitted peer check. `local_address` is not the pin. Happy Eyeballs is not disabled in order to treat a local bind as evidence. `0.0.0.0` or `::` is the family bind. A configured proxy keeps today's single path (section 2.2 item 2 and A11).

Section 4 keeps `EngineConnections` Unavailable and does not sum lane counts into it. H3 dial-family evidence is the IPv4-filtered `SocketAddr` passed to `endpoint.connect`. H3/IPv6 stays excluded. S1 waits on finding 2's reclaim fences and on Cino's start. The N1 budget stays an owner decision. A11 fails closed on an absent peer address and on an IPv4-mapped address offered as IPv6.

### 4. Proof B gate — matched

The cap-gate cell is three equal-request-concurrency arms: `v4-at-two` and `v6-at-two` run two in-flight range requests on that one family, and `dual-simultaneous` runs one per family. The ratio is `median(dual) / max(median(v4 at two), median(v6 at two))`, threshold `>= 1.20` and two-sided `p < 0.05`, tie to v4. The serial one-request arms stay in the report as the product-policy baseline, in a separately labeled schedule, and they are never the denominator. A serial-comparison pass alone does not meet the cap gate. The sentence that forbade substituting the equal-concurrency control into the gate is removed. H3 is off in this campaign. Observed ALPN is recorded per run. The H2 residual is recorded: two requests on one family share a pooled session, and two families are two sessions. That residual does not put the serial arm back in the denominator and is not a socket census. Layer A and Layer B stay separate. A numeric pass is not a gate pass.

`n=5` is five scheduled slots per arm, a closed set of 15 attempts per cell. A failure stays in its slot. It is not dropped and not redrawn. The cell scores only when all 15 are valid. Otherwise it is incomplete or invalid, and a rerun is a new campaign.

The Mann-Whitney arithmetic is the exact test from the rebuttal. Midranks are computed once on the ten observations and sum to 55 with ties. `W` is the sum of the dual sample's midranks. The null expectation is `5 * 11 / 2 = 27.5`. All `C(10,5) = 252` assignments are enumerated. `p` counts assignments whose `|W - 27.5|` is at least the observed deviation, and the observed assignment counts. `U = W - 15` for the dual sample. The ratio supplies direction. Both dual-versus-equal-concurrency-single `p` values and every cell are reported. Layers are not combined into one `p`. No normal approximation and no continuity correction. The minimum two-sided `p` is stated as `2/252`.

### 5. Lane table and the limiter — matched

The reused-member sentence is replaced. A response served by a reused pool member records no new connection. A reused H2 stream is another request on the lane, not another socket and not another session. Request counts stay application bounds. Pool idle, reconnect, Happy Eyeballs, and H1 stay outside a two-connection claim. H1/H2 absence stays absence. `EngineConnections` stays Unavailable.

The limiter sentences in section 2.2 item 6, section 4, the S1 row, and Proof B now say no task speed limiter exists in `crates/core`. One aggregate task limit, covering probes and both paths, is a constraint on a future limit if one is introduced. S1 does not implement one. Proof B holds that absent limiter the same in every arm.

## Decisions that may go to Cino

These are the three decisions from the rebuttal, which the revised text can now carry.

1. Benefit gate. Confirm 20 percent and `p < 0.05` on the equal-concurrency arms, with the serial arm reported as the product-policy baseline and not as the denominator. Cloudflare plus a second CDN, Layer A and Layer B separate, every cell reported, Qwen rebuttal still required. A numeric pass is not a gate pass. Cino decides.
2. Per-slice starts. S0, S1, S2, and later S3/S4/S5 stay separate yes/no decisions. Under (a), S2 is a real decision and is not pre-deferred. A7 and A8 are required. A12 is not a pass case. A13 is required migration coverage. S1 includes the peer-family check from finding 3 and the reclaim fence from finding 2. No slice starts from this confirmation.
3. Path count. At most two paths per task, one per family, opt-in, one in-flight range request per path, one task slot, one aggregate limit if a limit exists. The cap is not two sockets and not two sessions per transport. N1 stays a separate decision. S3 and S4 stay outside the cap.

Section 8 items 1 and 2 already ask those questions. Section 8 item 3 still says "aggregate limiting" in one phrase. Read that phrase through section 2.2 item 6, section 4, and section 6.2: no limiter exists today, and a future limit is one aggregate task limit if one is introduced. Section 7 states the cap is not two sockets or two sessions per transport, and that S3 and S4 stay outside this default. That is decision 3. It is not a remaining finding, because those sentences are in the package and the old "obeys one aggregate limiter" requirement is gone.

## Out of scope

No production code was changed. The Zed branch was not modified. No proof was run, no WAN measurement, no merge, no push. This confirmation does not pass Proof A or Proof B, and it does not authorize a slice.
