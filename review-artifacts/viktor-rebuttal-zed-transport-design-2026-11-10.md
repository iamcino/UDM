# Viktor rebuttal — Zed transport design

R1 option (a) stands. Unit 0 countersigned the Shen-Viktor joint note as written (gateway `20261110T022052-0bbfaa`, no correction posted; scribed at `988bfe2`). This rebuttal builds on that basis: H3 stays eligible on IPv4, the IPv6 path is explicit Http12, and the Http12-only narrower definition is not the basis.

| | |
|---|---|
| Verdict | **REVISE** |
| Date | 2026-11-10 |
| Reviewer | Viktor (reviewer seat; no edits on `zed/transport-design`) |
| Delivery | `zed/transport-design` @ `12ab06ae20e1e5ba142c941f345a44bb46218d97` (`12ab06a`) |
| Base checked | `bcdb55fbab2d3f91fb72c1e5ceb4b0145b863bc4` (`bcdb55f`). Diff `bcdb55f..12ab06a` is the design artifact, `note_for_agents.md`, and the cleanup manifest. Engine sources are the audited tree. |
| Tree read | `C:\projects\UDM-tdesign` at `12ab06a` for the design and the engine. Pins read from that tree's `Cargo.lock` and the local crates.io checkout of reqwest 0.13.5, hyper-util 0.1.21, hyper 1.12.0, hyper-rustls 0.27.10. |
| Artifact | `review-artifacts/zed-transport-design-2026-11-10.md` |
| Joint note | `review-artifacts/shen-viktor-joint-comparison-note-2026-11-10-FINAL.md`, countersigned as written |

## Verdict

**REVISE.** The shape is right and can be cited once the contract text matches the rulings below: two paths, one per family; option (a); proofs not run; six lanes unrealistic; `EngineConnections` stays Unavailable; three owner decisions and no implementation start. It is not ready to put those three decisions to Cino. Three load-bearing readings would authorize the wrong slice: the Alt-Svc route can be implemented as a URL rewrite, reclaim can resume from live `segment.done`, and the 20 percent gate can be scored on one serial request against two concurrent requests and then called family-cap evidence.

Garen's acceptance as a design is the process fact that the package is reviewable. This rebuttal is the technical gate. The Zed branch was not modified. Nothing was merged.

## What holds

Checked against `crates/core/src/net/stack.rs`, `h3.rs`, `http12.rs`, `altsvc.rs`, `crates/core/src/engine/task.rs`, `crates/core/src/engine/mod.rs`, `crates/core/src/durability.rs`, and `crates/core/src/store/records.rs` at `12ab06a`.

Option (a) matches the countersigned gate. `NetStack::open` returns on H3 success and does not call `open_http12` for that segment (`stack.rs:639-664`). `rewrite_for_h3` changes the port (`stack.rs:834-842`; the test at `961-964` rewrites `https://cdn.example/f.bin` to `https://cdn.example:8443/f.bin`). `confirm_segment_representation` rejects a different `final_url` (`task.rs:1379`). Splitting the logical URL from the alternate endpoint is the required fix, and stripping ports or ignoring URL inequality is correctly forbidden.

The lane vocabulary holds. A path is a family route. A lane is an allocation record. A connection is a TCP or QUIC association. H1 parallel connections are path-local windows, and aggregate H1 above a family cap stays measurement-only. Six independent congestion, loss, and limit identities stay unrealistic. S3, S4, and S5 stay candidates behind the correctness spine. Proofs are marked not run. The path-count recommendation, at most two paths per task and one per family, is fit to decide. It is a request and admission cap.

`EngineConnections` is Unavailable because H1 and H2 gauges are `Unknown` (`stack.rs:415-431`). The lane table's request counts, its refusal to sum lanes into a connection total, and its separation from N1 are the honest I5 stance. The one sentence in finding 5 has to be rewritten so that stance cannot be quoted backwards.

## Findings

### 1. Route and URL contract

TLS for a same-host alternate port already follows the logical host. `H3Pool::connect_to` calls `endpoint.connect(addr, host)` (`h3.rs:512-514`). `host` is the URL host. A port-only rewrite leaves the rustls server name on that host, under the existing root store. The exchange does not send origin authority. `build_request` sets the request URI to `spec.url` (`h3.rs:732-735`). After `rewrite_for_h3`, `:authority` carries the alternate port. That URI is also what `h3_exchange` stores as `current` and returns as `final_url` (`stack.rs:764-769`).

Redirect resolution has the same base. The loop joins `Location` onto `current` (`stack.rs:777`) and then assigns `spec.url` to the result with no further rewrite (`stack.rs:802-803`). A relative `Location` is resolved against the alternate-port URL. A corrected join base that then flows into `request` dials the logical port on the next hop, because `request` takes the port from the URL (`h3.rs:314-316`). The frozen endpoint has to be applied on every hop of that exchange. The logical URL is the URI, the `:authority`, and the join base. The dial address and port are the frozen alternative. The TLS server name stays the logical host.

The Alt-Svc cache key is the advertised port. `AltSvcEntry::new` sets `origin` with `origin_key(host, port)` using the port argument (`altsvc.rs:36-44`). `alt_svc_from` passes the QUIC port from the header (`net/mod.rs:133-136`). `h3_target` looks up `host` plus the URL port (`stack.rs:727-730`). An advertisement `h3=":8443"` learned for `https://cdn.example/file` is stored as `cdn.example:8443` and is missed by the lookup `cdn.example:443`. S2 cannot call `AltSvcEntry::new(host, alt_port)` and then look the entry up by the logical origin. The cache key is the logical origin. `AltSvcEntry.port` is the alternative. Learning from a response uses the logical URL, including a response that arrived on the alternate port.

The parser drops an alternate host. `parse_alt_svc_h3` keeps the token after the last colon (`util.rs:276-280`). `h3="other.example:8443"` becomes port 8443 on the origin host. Alternate-host expansion is out. The implementation of that exclusion is a reject when the authority names a host and the host differs from the logical host. Reducing it to a port is a same-host dial of a port that was advertised for a different host.

Both stored URL fields are the logical URL. Resume probes `record.final_url` (`task.rs:217-223`). The checkpoint fingerprint hashes `record.final_url` and the segments, and it does not hash `representation_bound` (`durability.rs:59-74`). Segment admission compares `opened.final_url` with `bound.final_url` (`task.rs:1379`). Writing the logical URL into the bound and leaving `record.final_url` on the synthetic port makes the next run request the synthetic URL, and the fingerprint treats that synthetic URL as the identity of the bytes.

Proof A has to grow three assertions before it locks this contract. A6 includes an absolute `Location` whose authority is the alternate port: that is a logical URL change and fails closed. A7 rejects an advertisement that names a different host, and a TLS failure on the alternate endpoint stays a failure of that endpoint. Same-family Http12 fallback after an H3 transport failure remains the rule in section 2.2; it is a protocol fallback on the same family, and it is not a license to ignore a failed certificate check on the endpoint that was dialed. A8 keeps the cache key on the logical origin when a new advertisement arrives during a frozen epoch.

The design's prerequisite sentence is right: extend the H3 exchange, and do not normalize the mismatch away. The extension is the split above. A URL with the alternate port removed, then passed through today's `request`, dials the logical port and drops the Alt-Svc route.

### 2. Range durability and the allocation epoch

The durable prefix is the progress checkpoint. `note_flushed_progress` advances `segment.done` when the worker buffer is flushed (`task.rs:1163-1178`). The worker comment records the meaning of that flush: the OS has accepted the write (`task.rs:899-900`). `durability::prepare` syncs the claimed partial handle and only then fills `progress_checkpoint` (`durability.rs:78-110`). `save_locked` runs that prepare and then the redb write (`engine/mod.rs:727-744`). `SegmentState` documents `done` as bytes on disk from `start` (`records.rs:206-219`). That field is the live resume cursor. It is ahead of the checkpoint between flush and commit. The last byte is withheld from the checkpoint until the segment is finished (`task.rs:1174-1176`). `mark_finished` sets `done` to the full length in memory (`task.rs:1097-1108`) and does not sync.

Section 5 allows two handoffs, and both are valid only against that checkpoint. Finish a `prepare` plus redb commit of the quiesced writer, and resume from the committed `done` (the withheld last byte refetches until `finished` is in that same committed snapshot). Or resume from the previous successful checkpoint and overwrite the tail. After the worker returns, live `segment.done` is the flushed cursor, because the worker calls `note_flushed_progress` before it exits. Reclaim that reads it treats a flush as durability.

The phrase "before publishing live progress" covers reusable coverage. `cell.received` still advances in the chunk loop for the UI. A later run, and a reclaim, may reuse only the committed checkpoint.

The allocation epoch is a same-run fence. The run generation stays put. `spawn_task` bumps the generation only after the previous run has drained, under the segments lock (`engine/mod.rs:1670-1677`). A bump makes the sibling path's `cell.fence` return `StaleGeneration` and can drive `reset_progress`. Section 5's "retain the task run generation" is the whole mechanism that keeps the healthy path alive. Joining the affected worker, including its final coverage update, and only then incrementing the epoch, matches the worker as written: `write_all` is awaited, and cancel still flushes before return (`task.rs:908-988`). The epoch check belongs in the worker before `write_all` (`task.rs:944-949`, where the generation check does not hold the segments lock), and inside `note_flushed_progress` and `mark_finished`. Those two coverage writes are what a joined worker still performs on the way out. The run-generation fence does not exclude a second writer inside the same run. This is scheduler-owned range ownership. It is not a new global write-permit registry, and it is new production behavior in those three sites. If the join cannot be guaranteed, reclaim stays blocked, as the design already says.

A9 has to assert the sibling outcome. The surviving path keeps its run generation, finishes its own range, `representation_restarts` stays 0, and `reset_progress` is not called. The reclaimed range resumes at the last committed checkpoint prefix. A task-wide restart that then hashes correctly is a fail for A9. A10 already covers sync and redb faults. A disk failure stops the task. A family change does not repair it. That part matches PR5: a failed `prepare` leaves the previous checkpoint, and a failed store after a successful sync leaves the previous redb snapshot.

A stored synthetic H3 final URL is one invalidation, on the unbound-discard budget. `reset_progress(..., false)` clears unbound progress and does not spend `representation_restarts` (`task.rs:1323-1326`, `1798-1819`). The one restart is the `RemoteChanged` / `RangeIgnored` budget (`records.rs:341-344`, `task.rs:112-137`). Migrating a row whose stored URL differs from the logical URL by an Alt-Svc port rewrite invalidates bound and coverage and does not spend that restart. A real logical URL, validator, or length mismatch still spends it, and the second mismatch fails closed. A3 covers the real mismatch. The migration needs its own case, or A3 will be implemented as the migration path and a legacy row will burn the only restart.

### 3. I5 dependency and peer family on this pin

S1 is not blocked on connector-level family evidence. The pin can supply the peer family of the connection that delivered the response. A worker's requested family still does not qualify, and a missing peer address fails the pin.

`Cargo.lock` pins reqwest 0.13.5 (line 4494), hyper-util 0.1.21 (line 2218), and hyper 1.12.0 (line 2182). The workspace client is rustls, HTTP/2, no default features (`Cargo.toml` workspace `reqwest` features). On that client:

- `HttpConnector`'s `TcpStream::connected` inserts `HttpInfo` from `peer_addr()` and `local_addr()` (`hyper-util` `connect/http.rs:587-598`).
- The rustls wrapper returns that same `Connected`, adding `negotiated_h2()` when ALPN is h2 (`reqwest` `connect.rs:1712-1724`; `hyper-rustls` `stream.rs:22-32` does the same for `MaybeHttpsStream`). `negotiated_h2` changes the ALPN flag and keeps the extras.
- The pool copies those extras onto every response, including a reused connection (`hyper-util` `client.rs:343-345`).
- `reqwest::Response::remote_addr` reads `HttpInfo` (`reqwest` `async_impl/response.rs:115-120`).

That address is the connector's peer, observed on the response that is admitted. `None` fails the pin. An IPv4-mapped IPv6 address is not IPv6 evidence. A proxy's peer is the proxy; a configured proxy keeps the task on today's single path, as section 2.2 already says.

The filter is a family-scoped resolver on a client built for that family (`ClientBuilder::dns_resolver`, `reqwest` `async_impl/client.rs:2327-2331`), so every redirect hop on that client resolves inside the family. `local_address` is a second filter only while Happy Eyeballs is on. `split_by_preference` drops the other family when one local family is set (`hyper-util` `connect/dns.rs:210-217`), and `ConnectingTcp::new` uses that split only when `happy_eyeballs_timeout` is `Some` (`connect/http.rs:731-757`). The connector default is `Some(300 ms)` (`connect/http.rs:228`), and reqwest does not clear it. With the timeout cleared, the unfiltered branch is taken, and `bind_local_address` on Windows falls through to an any-address bind of the destination family (`connect/http.rs:813-835`). S1 must not disable Happy Eyeballs and treat `local_address` as the pin. Binding `0.0.0.0` or `::` is the family bind. A specific LAN address is not required.

Two separately built clients are what isolates the pools. The pool key is still the origin. This evidence is not a checkout, idle, or close gauge, and it is not a socket total. H3 does not use this client. An IPv4 H3 dial is the `SocketAddr` `H3Pool::connect` passes to `endpoint.connect` (`h3.rs:494-514`), filtered to IPv4 before the dial. The IPv4-only UDP bind remains. H3/IPv6 stays excluded under (a).

Section 2.2's block applies when the pin cannot supply the evidence. On these pins it can. The design text should name this acquisition (`Response::remote_addr` / `HttpInfo`, fail closed on absence) so the block sentence is not re-read as an open question. I5 stays `EngineConnections=Unavailable`. Lane counts stay out of that total. S1 still waits on finding 2 and on Cino's start. The N1 budget remains an owner decision.

### 4. Proof A holes and the Proof B gate

The A1–A12 matrix covers the existing single-path edges: identical strong ETag and total, both fallback directions, validator and length mismatch, 200 at a nonzero offset, 416, coding and Vary, cancel, generation change, process kill, sync and store faults, missing AAAA, pin violation, proxy, and missing strong ETag. Under (a), A7 and A8 are required cases. A12 is the (b) matrix and is not a pass case. The holes that leave the matrix short are the ones in findings 1 and 2: alternate-port `Location`, different-host Alt-Svc, logical cache key, sibling generation across a reclaim, checkpoint prefix as the resume offset, and a synthetic stored URL that does not spend `representation_restarts`. A case that only checks the final hash can pass a task-wide restart. A9's sibling assertions are what make it a reclaim test. Three runs, both directions, missing barriers reported as blocked: that discipline holds.

The Mann-Whitney procedure is the right exact test for two pre-specified samples of five. State the arithmetic in the text so a later run cannot swap in a normal approximation. Rank sum `W` is the sum of the dual sample's midranks. Midranks are computed once on the ten observations and still sum to 55, so the null expectation stays `5 * 11 / 2 = 27.5`. Enumerate all `C(10,5) = 252` assignments of the ten observations. `p = (number of assignments with |W - 27.5| at least the observed deviation) / 252`, and the observed assignment counts. `U` for the dual sample is `W - 15`. Ties use those midranks. The ratio supplies the direction on top of the two-sided `p`. Choosing the single-family arm with the larger median, tie to v4, is the disclosed baseline. Using that maximum makes the 20 percent ratio harder to clear than a comparison against a pre-named family. Report both dual-versus-single `p` values and every cell. Do not combine layers into one `p`, and do not replace this enumeration with a continuity-corrected normal test. The minimum two-sided `p` on this enumeration is `2/252`, so `p < 0.05` is attainable. That part of the plan can stand.

The failed-attempt rule is a closed set of 15 scheduled attempts per cell, five per arm. A failure stays in its slot. It is not dropped, and it is not redrawn inside the campaign. The cell is scored only when all 15 are valid. Otherwise it is incomplete or invalid, and a rerun is a new campaign. "n=5 completed attempts" has to say five scheduled slots. Read as five successes, it is the replacement rule the next sentence forbids.

The 20 percent gate on the disclosed arms is an honest comparison of admission policies and is not an honest family-cap test. Singles run four ranges one at a time on one path. Dual runs two ranges at once, one per family. The design says so, and it forbids putting the equal-concurrency control into the gate. A shared bucket that simply rewards two in-flight requests can clear 20 percent against one in-flight request. That result does not answer the joint note's hypothesis that the two families are separate caps. Decision 1 asks Cino to confirm that standing criterion.

The cap gate therefore uses the equal-concurrency control as its denominator. Each single-family arm runs two in-flight range requests on that one family. Dual runs one in-flight request on each family. Same bytes, same binary, H3 off in this campaign, observed ALPN recorded per run. The ratio is `median(dual) / max(median(v4 at two), median(v6 at two))`, with the same permutation test. The serial one-request arm stays in the report as the product-policy baseline. A pass on the serial comparison alone does not meet the cap gate. On H2, two requests on one family share a session and the two families are two sessions, so equal request concurrency still leaves a session-count difference. Record that residual. It is not a socket census, and it does not put the serial arm back in the denominator. Layer A and Layer B stay separate. A pass is still not a PPPoE proof and not a server-cap proof beyond the signals the design already limits itself to.

The sentence that says the equal-concurrency control is never substituted into the gate has to come out. Until it does, decision 1 would ask Cino to accept a confounded test as the standing benefit gate.

### 5. Lane table

The table is honest about requests versus sockets, with one sentence that says the opposite. Request counts, pending opens, and the admission cap of two in-flight range requests are application bounds. Pool idle, reconnect, Happy Eyeballs, and H1 are correctly excluded from a two-connection claim. H1/H2 absence stays absence. H3 `stable_id` is optional diagnostics. Retired rows are not live membership. `EngineConnections` stays Unavailable, and lane counts are not summed into it. The I5 revisit is a list of which observations a slice needs and where they come from. Finding 3 is that list for peer family. It does not turn the lane table into a connection census.

This sentence has to be replaced: "No response from a reused pool member implies a new connection event." As written, the subject is the absence of a response, and the claim is that the absence implies a new connection. The rule the rest of the section states is that a response served by a reused pool member records no new connection. A reused H2 stream is another request on the lane. It is not another socket, and it is not another session.

There is no task speed limiter in `crates/core`. "One aggregate limiter" is a constraint on a future limit: one task-level limit, covering probes and both paths. S1 does not have to build a limiter to satisfy the sentence. Proof B's "same aggregate limiter" is the absent limiter, held the same in every arm.

## Owner decisions

Hold all three until the design text matches findings 1, 2, 4, and 5, and names the finding 3 acquisition. After that:

1. Benefit gate. Confirm 20 percent and `p < 0.05` on the equal-concurrency arms, with the serial arm reported as the product-policy baseline and not as the denominator. Cloudflare plus a second CDN, Layer A and Layer B separate, every cell reported, Qwen rebuttal still required. A numeric pass is not a gate pass. Cino decides.
2. Per-slice starts. S0, S1, S2, and later S3/S4/S5 stay separate yes/no decisions. Under (a), S2 is a real decision and is not pre-deferred. A7 and A8 are required. A12 is not a pass case. S1 includes the peer-family check from finding 3 and the reclaim fence from finding 2. No slice starts from this rebuttal.
3. Path count. The recommendation can be put to Cino unchanged: at most two paths per task, one per family, opt-in, one in-flight range request per path, one task slot, one aggregate limit if a limit exists. The cap is not two sockets and not two sessions per transport. N1 stays a separate decision. S3 and S4 stay outside the cap.

## Out of scope

No production code was changed. The Zed branch was not modified. No proof was run, no WAN measurement, no merge, no push. This rebuttal does not pass Proof A or Proof B, and it does not authorize a slice.
