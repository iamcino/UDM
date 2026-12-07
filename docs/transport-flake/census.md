# Unit 1 census at f1f27d9

S1:48, S2:62, S3:60 are already condition polls (120/30/120s) with generic expiry errors. No 2s terminal wait exists at this base. S2:50 is an H3 connection timeout, not an assertion deadline. S3:722 is the sole sleep-then-assert. Proof A has duplicated 30s barrier/terminal polls and a 5s killed-request join. S1:930 is a 5s proxy-server join. Actor joins are 120s. Fixture:97 is a condition-based watch barrier; :565 configures an HTTP client deadline.

| Site | Source |
|---|---|
| crates/core/tests/transport_proof_a.rs:66 | `tokio::time::timeout(std::time::Duration::from_secs(30), async {` |
| crates/core/tests/transport_proof_a.rs:219 | `let reached = tokio::time::timeout(Duration::from_secs(30), async {` |
| crates/core/tests/transport_proof_a.rs:221 | `tokio::time::sleep(Duration::from_millis(5)).await;` |
| crates/core/tests/transport_proof_a.rs:247 | `tokio::time::timeout(Duration::from_secs(30), async {` |
| crates/core/tests/transport_proof_a.rs:260 | `tokio::time::sleep(Duration::from_millis(5)).await;` |
| crates/core/tests/transport_proof_a.rs:309 | `tokio::time::timeout(std::time::Duration::from_secs(30), async {` |
| crates/core/tests/transport_proof_a.rs:331 | `tokio::time::timeout(std::time::Duration::from_secs(5), victim_request)` |
| crates/core/tests/transport_s1.rs:48 | `async fn until(mut predicate: impl FnMut() -> bool) {` |
| crates/core/tests/transport_s1.rs:49 | `tokio::time::timeout(Duration::from_secs(120), async {` |
| crates/core/tests/transport_s1.rs:51 | `tokio::time::sleep(Duration::from_millis(5)).await;` |
| crates/core/tests/transport_s1.rs:66 | `until(&#124;&#124; e.task(id).unwrap().state.is_terminal()).await;` |
| crates/core/tests/transport_s1.rs:99 | `until(&#124;&#124; (0..2).all(&#124;i&#124; payload_events(&f, i, 1))).await;` |
| crates/core/tests/transport_s1.rs:100 | `until(&#124;&#124; e.task(id).unwrap().active_requests == 2).await;` |
| crates/core/tests/transport_s1.rs:102 | `until(&#124;&#124; (0..2).all(&#124;i&#124; payload_events(&f, i, stage))).await;` |
| crates/core/tests/transport_s1.rs:169 | `until(&#124;&#124; (0..2).all(&#124;i&#124; payload_events(&f, i, 1))).await;` |
| crates/core/tests/transport_s1.rs:172 | `until(&#124;&#124; payload_events(&f, victim, next + 1)).await;` |
| crates/core/tests/transport_s1.rs:175 | `until(&#124;&#124; gate.entered()).await;` |
| crates/core/tests/transport_s1.rs:254 | `until(&#124;&#124; e.task(id).unwrap().state.is_terminal()).await;` |
| crates/core/tests/transport_s1.rs:319 | `until(&#124;&#124; (0..2).all(&#124;i&#124; payload_events(&f, i, 1))).await;` |
| crates/core/tests/transport_s1.rs:325 | `until(&#124;&#124; {` |
| crates/core/tests/transport_s1.rs:365 | `until(&#124;&#124; e.task(id).unwrap().state.is_terminal()).await;` |
| crates/core/tests/transport_s1.rs:396 | `until(&#124;&#124; {` |
| crates/core/tests/transport_s1.rs:457 | `until(&#124;&#124; {` |
| crates/core/tests/transport_s1.rs:467 | `until(&#124;&#124; (0..2).all(&#124;i&#124; payload_events(&f, i, 1))).await;` |
| crates/core/tests/transport_s1.rs:471 | `until(&#124;&#124; (0..2).all(&#124;i&#124; payload_events(&f, i, 2))).await;` |
| crates/core/tests/transport_s1.rs:472 | `until(&#124;&#124; barrier.entered()).await;` |
| crates/core/tests/transport_s1.rs:534 | `until(&#124;&#124; gate.entered()).await;` |
| crates/core/tests/transport_s1.rs:603 | `until(&#124;&#124; e.task(id).unwrap().state.is_terminal()).await;` |
| crates/core/tests/transport_s1.rs:630 | `until(&#124;&#124; gate.entered()).await;` |
| crates/core/tests/transport_s1.rs:673 | `until(&#124;&#124; (0..2).all(&#124;i&#124; payload_events(&f, i, 1))).await;` |
| crates/core/tests/transport_s1.rs:677 | `until(&#124;&#124; (0..2).all(&#124;i&#124; payload_events(&f, i, 2))).await;` |
| crates/core/tests/transport_s1.rs:681 | `let output = tokio::time::timeout(Duration::from_secs(120), actor)` |
| crates/core/tests/transport_s1.rs:749 | `until(&#124;&#124; e.settings().max_concurrent_tasks == 1).await;` |
| crates/core/tests/transport_s1.rs:760 | `until(&#124;&#124; e.task(first).unwrap().active_requests == 2).await;` |
| crates/core/tests/transport_s1.rs:762 | `until(&#124;&#124; e.task(second).unwrap().state == TaskState::Queued).await;` |
| crates/core/tests/transport_s1.rs:793 | `until(&#124;&#124; e.settings().persist_interval_ms == 200).await;` |
| crates/core/tests/transport_s1.rs:798 | `until(&#124;&#124; (0..2).all(&#124;i&#124; payload_events(&f, i, 1))).await;` |
| crates/core/tests/transport_s1.rs:802 | `until(&#124;&#124; e.task(id).unwrap().state.is_terminal()).await;` |
| crates/core/tests/transport_s1.rs:916 | `let output = tokio::time::timeout(` |
| crates/core/tests/transport_s1.rs:930 | `let requests = tokio::time::timeout(Duration::from_secs(5), server)` |
| crates/core/tests/transport_s2.rs:62 | `async fn until(mut p: impl FnMut() -> bool) {` |
| crates/core/tests/transport_s2.rs:63 | `tokio::time::timeout(Duration::from_secs(30), async {` |
| crates/core/tests/transport_s2.rs:65 | `tokio::time::sleep(Duration::from_millis(5)).await;` |
| crates/core/tests/transport_s2.rs:88 | `until(&#124;&#124; e.task(id).unwrap().state.is_terminal()).await;` |
| crates/core/tests/transport_s2.rs:92 | `until(&#124;&#124; e.store().get_task(id).unwrap().unwrap().state == expected).await;` |
| crates/core/tests/transport_s2.rs:147 | `until(&#124;&#124; payload(&f, 1) && payload(&f, 2)).await;` |
| crates/core/tests/transport_s2.rs:148 | `until(&#124;&#124; e.task(id).unwrap().paths.len() == 2).await;` |
| crates/core/tests/transport_s2.rs:434 | `until(&#124;&#124; {` |
| crates/core/tests/transport_s2.rs:448 | `until(&#124;&#124; e.transport_open_evidence(1).unwrap().observations.len() >= 2).await;` |
| crates/core/tests/transport_s2.rs:572 | `until(&#124;&#124; payload(&f, 1) && payload(&f, 2)).await;` |
| crates/core/tests/transport_s2.rs:576 | `until(&#124;&#124; gate.entered()).await;` |
| crates/core/tests/transport_s2.rs:616 | `until(&#124;&#124; !e.net().settings().http3_enabled).await;` |
| crates/core/tests/transport_s2.rs:643 | `until(&#124;&#124; gate.entered() && payload(&f, 1)).await;` |
| crates/core/tests/transport_s2.rs:652 | `until(&#124;&#124; payload(&f, 0)).await;` |
| crates/core/tests/transport_s3.rs:60 | `async fn until(mut predicate: impl FnMut() -> bool) {` |
| crates/core/tests/transport_s3.rs:61 | `tokio::time::timeout(Duration::from_secs(120), async {` |
| crates/core/tests/transport_s3.rs:63 | `tokio::time::sleep(Duration::from_millis(5)).await;` |
| crates/core/tests/transport_s3.rs:97 | `until(&#124;&#124; {` |
| crates/core/tests/transport_s3.rs:148 | `until(&#124;&#124; e.task(id).unwrap().state.is_terminal()).await;` |
| crates/core/tests/transport_s3.rs:178 | `until(&#124;&#124; events(&f, family, 1).len() == 2 && e.task(id).unwrap().active_requests == 2)` |
| crates/core/tests/transport_s3.rs:182 | `until(&#124;&#124; events(&f, family, stage).len() == 2).await;` |
| crates/core/tests/transport_s3.rs:234 | `until(&#124;&#124; events(&f, family, 1).len() == 2).await;` |
| crates/core/tests/transport_s3.rs:238 | `until(&#124;&#124; events(&f, family, next + 1).len() == 2).await;` |
| crates/core/tests/transport_s3.rs:241 | `until(&#124;&#124; barrier.entered()).await;` |
| crates/core/tests/transport_s3.rs:311 | `until(&#124;&#124; e.task(id).unwrap().state.is_terminal()).await;` |
| crates/core/tests/transport_s3.rs:371 | `until(&#124;&#124; events(&f, family, 1).len() == 2).await;` |
| crates/core/tests/transport_s3.rs:377 | `until(&#124;&#124; {` |
| crates/core/tests/transport_s3.rs:404 | `until(&#124;&#124; e.settings().max_retries == 2).await;` |
| crates/core/tests/transport_s3.rs:408 | `until(&#124;&#124; e.task(id).unwrap().state.is_terminal()).await;` |
| crates/core/tests/transport_s3.rs:411 | `until(&#124;&#124; e.store().get_task(id).unwrap().unwrap().state == TaskState::Failed).await;` |
| crates/core/tests/transport_s3.rs:443 | `until(&#124;&#124; e.net().settings().use_system_proxy).await;` |
| crates/core/tests/transport_s3.rs:446 | `until(&#124;&#124; e.task(id).unwrap().state.is_terminal()).await;` |
| crates/core/tests/transport_s3.rs:482 | `until(&#124;&#124; events(&f, family, 1).len() == 2).await;` |
| crates/core/tests/transport_s3.rs:485 | `until(&#124;&#124; events(&f, family, 2).len() == 2 && barrier.entered()).await;` |
| crates/core/tests/transport_s3.rs:532 | `until(&#124;&#124; barrier.entered()).await;` |
| crates/core/tests/transport_s3.rs:585 | `until(&#124;&#124; barrier.entered()).await;` |
| crates/core/tests/transport_s3.rs:624 | `until(&#124;&#124; events(&f, family, 1).len() == 2).await;` |
| crates/core/tests/transport_s3.rs:627 | `until(&#124;&#124; events(&f, family, 2).len() == 2).await;` |
| crates/core/tests/transport_s3.rs:631 | `let output = tokio::time::timeout(Duration::from_secs(120), actor)` |
| crates/core/tests/transport_s3.rs:718 | `until(&#124;&#124; events(&f, Family::V4, 1).len() == 2).await;` |
| crates/core/tests/transport_s3.rs:720 | `until(&#124;&#124; e.task(second).unwrap().state == TaskState::Downloading).await;` |
| crates/core/tests/transport_s3.rs:722 | `tokio::time::sleep(Duration::from_millis(100)).await;` |
| crates/core/tests/transport_s3.rs:756 | `until(&#124;&#124; events(&f, family, 1).len() == 2).await;` |
| crates/core/tests/transport_s3.rs:843 | `until(&#124;&#124; e.task(id).unwrap().state.is_terminal()).await;` |
| crates/core/tests/transport_s3.rs:878 | `until(&#124;&#124; e.task(id).unwrap().state.is_terminal()).await;` |
| crates/core/tests/transport_s3.rs:907 | `until(&#124;&#124; e.task(id).unwrap().state.is_terminal()).await;` |

Helpers: common/transport_fixture.rs:97,565; common/dev_tls.rs:433,459,506,558,567,707,709,712. dev_tls read deadlines serve HTTP fixture traffic; 2s joins are best-effort shutdowns with discarded results, not assertion waits. common/b3_origin.rs is not imported by this family (common/mod.rs exports dev_tls only). No wait_term exists in this family.

## Follow-up readiness census from the routed CI failure

| Base site | Readiness gap / disposition |
|---|---|
| transport_s3.rs:143,178 | A1 asserts path.active_ranges==2 after observing only server events and global active_requests. Those precede per-path admission. Wait for the two admitted ranges on the one path; keep the assertion. |
| transport_s3.rs:718,722 | Serialization also initially observes only server events before later asserting first-task activity. Use the same actual admission condition before resuming the second task; retain the metadata boundary and all assertions. |
| transport_s2.rs:148 | Already waits for both per-family path entries, each inserted and incremented under the admission lock; no equivalent immediate per-path readiness gap. |
| transport_s1.rs:99 | Corresponding path/open evidence is asserted after completion, not immediately after server/global readiness; no equivalent early per-path assertion. |
