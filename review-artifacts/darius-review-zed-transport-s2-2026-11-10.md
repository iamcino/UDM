# Independent QA Review: Transport Slice S2 (`zed/transport-s2`)

**Reviewer:** Darius, UDM Independent Windows QA & Review Seat  
**Date:** 2026-11-10  
**Branch Under Review:** `zed/transport-s2`  
**Package Head SHA:** `674b598` (`674b598b9f4705574044be25da44f6f3661eb3a7`)  
**Source Delivery SHA:** `22cdb45` (`22cdb45a90adfb09d06bcfbc5c4a9616d2551509`)  
**Base SHA:** `60775ec` (`60775eccd3f9b7e1d19d3d4e2f83a8f38041ea10`)  
**Author Worktree:** `C:\projects\UDM-s2` (read-only audit, never edited)  
**Reviewer Worktree:** `C:\projects\UDM-s2gate` (independent review worktree created from branch `zed/transport-s2` at `674b598`)  
**Governing Design Spec:** `review-artifacts/zed-transport-design-2026-11-10.md` (`6ce198c`, Viktor CONFIRMED `3b41e2b`, Cino authorized)  
**Author Evidence Artifact:** `review-artifacts/zed-transport-s2-evidence-2026-11-10.md`  

---

## 1. Executive Summary & Verdict

Independent Windows native QA review of Zed's Transport Slice S2 implementation on branch `zed/transport-s2` at head `674b598` (source commit `22cdb45`, base `60775ec`).

All verification commands, test suites, CLI scenarios, and headless UI rendering passes were executed on the dedicated, isolated review worktree `C:\projects\UDM-s2gate`. The author's worktree `C:\projects\UDM-s2` was audited in read-only mode and kept strictly unedited. Sequential execution hygiene was strictly maintained (no concurrent cargo processes).

### Verdict Table

| Gate | Description | Status | Evidence Summary |
|:---:|---|:---:|---|
| **Gate 1** | **Workspace Tooling & Build** | **PASS** | `cargo fmt --all -- --check` clean (exit 0); `cargo clippy --workspace --all-targets --locked --offline` clean (exit 0, baseline Slint deprecations only); `cargo test --workspace --locked --offline` clean (exit 0, **286 passed, 0 failed, 3 ignored** across 23 test summaries); `cargo build --workspace --locked --offline` clean (exit 0, native PE x86-64 `usagi`, `udm-cli`, `udm-gui`, `udm-host`). |
| **Gate 2** | **S2 Proof Suite Rerun** | **PASS** | `cargo test -p usagi --test transport_s2 --locked --offline -- --nocapture` executed with exit 0: **10 parent tests passed**, **102 scenario PASS outcomes** independently verified. |
| **Gate 3** | **Dual-Family CLI E2E Checksum** | **PASS** | Native debug `udm-cli.exe` configured with `dual_stack_paths=true use_system_proxy=false http3_enabled=false min_segment_bytes=65536 segments_per_task=4`. Downloaded 262,281-byte payload over local dual-stack HTTP/1.1 listeners (`v4` and `v6`). Exit code 0, SHA-256 match `fb3d5a35c00c26e01976ea5a7b9bcab564b72c90ff2a36eda06a05f391152be1`. Server trace verified 1-byte conditional probes on v4 and v6, followed by disjoint range requests on v4 and v6 with `If-Range`. |
| **Gate 4** | **Visual Evidence (Headless Slint)** | **PASS** | `cargo test -p udm-gui s2_mixed_family_detail_headless_render --locked --offline -- --nocapture` executed with exit 0. Generated 12 headless PNG renders across 3 resolutions (800x640, 1040x720, 1600x900), 2 languages (English, Vietnamese), and 2 themes (dark, light). Palette contrast confirmed (`palette_samples[0] != palette_samples[1]`). Family status and protocol detail labels verified. |
| **Gate 5** | **Design Contract & Invariant Audit** | **PASS** | R1 positive and negative matrix verified (H3 on IPv4 succeeds while IPv6 Http12 opens; same-family fallback; never-H3 and H3-only policies enforced; TLS crypto alert fails closed without fallback). Logical vs effective URL handling per design §2.3 verified (both stored URL fields logical, logical Alt-Svc cache key, alternate-host and foreign-origin redirect rejected). A13 synthetic-URL migration case verified (ambiguous legacy rows discarded without spending restarts; exact legacy rows preserve proven checkpoint). Two-path cap enforced (at most 2 paths, 1 queue slot). I5 `EngineConnections::Unavailable` untouched. |
| **Gate 6** | **Proof A Ledger & Honesty Audit** | **PASS** | Proof A cases A1 (mixed), A6, A7, A8, A13 genuinely covered and passing. Declared ignores (3 total: `campaign_actor`, `a12_probe_not_pass_case`, `s1_crash_actor`) honest and attributed. Remaining Proof A lifecycle variants, WAN campaigns, and S3-S5 features honestly attributed as NOT RUN. Zero false claims. |

**Overall Package Verdict:** **PASS** across all gates.  
Branch `zed/transport-s2` remains unmerged on local disk. Merge authority rests exclusively with Cino.

---

## 2. Gate-by-Gate Independent Verification

### Gate 1: Workspace Tooling & Build Hygiene — PASS
- **Format:** `cargo fmt --all -- --check` returned exit code 0.
- **Clippy:** `cargo clippy --workspace --all-targets --locked --offline` returned exit code 0. No warnings in new or modified S2 files; baseline Slint `viewport-width`/`viewport-height` property deprecation warnings only.
- **Workspace Tests:** `cargo test --workspace --locked --offline` returned exit code 0.
  - Total passed: **286**
  - Total failed: **0**
  - Total ignored: **3** (`campaign_actor`, `a12_probe_not_pass_case`, `s1_crash_actor`)
  - Test summaries: **23**
- **Native Build:** `cargo build --workspace --locked --offline` completed with exit code 0 in 49.06s, producing PE x86-64 binaries for `usagi.lib`, `udm.exe`, `udm-cli.exe`, `udm-host.exe`.

---

### Gate 2: S2 Dedicated Proof Suite Rerun — PASS
Command: `cargo test -p usagi --test transport_s2 --locked --offline -- --nocapture`  
Execution time: 21.90s. Result: **10 passed, 0 failed, 0 ignored**.

#### Verified Parent Tests & Scenarios
1. `a1_a7_a8_s2_mixed_success_keeps_v6_and_frozen_endpoint`: PASS (reps 0-2). Verified mixed H3-v4 + Http2-v6 concurrent download, retaining frozen endpoints.
2. `r1_s2_never_h3_h3_only_and_same_family_transport_fallback`: PASS (reps 0-2). Verified Never-H3 omits H3, H3-only fails closed without fallback, and transport failure on H3 falls back to same-family (v4) Http12.
3. `a6_s2_relative_redirect_uses_logical_base_on_every_hop`: PASS (reps 0-2). Verified relative redirects join on logical base URI across all hops.
4. `a6_a7_s2_alternate_port_redirect_and_certificate_fail_closed`: PASS (reps 0-2). Verified alternate port redirects and TLS certificate failures fail closed.
5. `a13_s2_synthetic_url_discards_coverage_without_spending_restart`: PASS (reps 0-2). Verified ambiguous pre-S2 records discard coverage via `reset_progress(..., false)` without spending `representation_restarts`.
6. `r1_s2_mixed_representation_negatives_both_paths`: PASS (reps 0-2). Verified validator, status, total, and coding mismatches reject bad responses without writing corrupted data.
7. `a7_s2_committed_checkpoint_fingerprint_uses_logical_url`: PASS (reps 0-2). Verified committed checkpoint fingerprint uses logical URL.
8. `r1_s2_h3_only_failure_and_disabled_h3_do_not_fallback`: PASS (reps 0-2). Verified globally disabled H3 and H3-only configurations refuse Http12 fallback.
9. `r1_s2_success_then_same_family_fallback_retains_one_path_and_history`: PASS (reps 0-2). Verified successful H3 attempt followed by transport failure falls back to same family Http12 while retaining path history.
10. `s2_exact_original_legacy_url_preserves_proven_checkpoint_prefix`: PASS (reps 0-2). Verified pre-S2 legacy records with exact match between `url` and `final_url` preserve proven checkpoint progress.

**Counted Scenario Outcomes:** Exactly **102** scenario PASS outcomes independently enumerated.

---

### Gate 3: Dual-Family CLI E2E Checksum — PASS
Executed native debug `udm-cli.exe` against local dual-stack HTTP/1.1 listeners (`127.0.0.1` and `[::1]` on dynamic port):
- Configuration: `dual_stack_paths=true use_system_proxy=false http3_enabled=false min_segment_bytes=65536 segments_per_task=4`.
- Download Target: `http://localhost:<port>/proof.bin` (262,281 bytes, seeded pattern `($i * 31 + 17) % 251`).
- Download Hash Expected: `sha256:fb3d5a35c00c26e01976ea5a7b9bcab564b72c90ff2a36eda06a05f391152be1`.
- CLI Exit Code: **0**.
- Downloaded File Size: **262,281 bytes**.
- Downloaded File SHA-256: `fb3d5a35c00c26e01976ea5a7b9bcab564b72c90ff2a36eda06a05f391152be1` (**exact match**).
- Server Event Trace:
  1. `v6 HEAD /proof.bin HTTP/1.1 range= if-range= bytes=262281`
  2. `v4 GET /proof.bin HTTP/1.1 range=bytes=0-0 if-range="fixed" bytes=1` (v4 probe)
  3. `v6 GET /proof.bin HTTP/1.1 range=bytes=0-0 if-range="fixed" bytes=1` (v6 probe)
  4. `v4 GET /proof.bin HTTP/1.1 range=bytes=0-65569 if-range="fixed" bytes=65570` (v4 range 0)
  5. `v6 GET /proof.bin HTTP/1.1 range=bytes=65570-131139 if-range="fixed" bytes=65570` (v6 range 1)
  6. `v4 GET /proof.bin HTTP/1.1 range=bytes=131140-196709 if-range="fixed" bytes=65570` (v4 range 2)
  7. `v6 GET /proof.bin HTTP/1.1 range=bytes=196710-262280 if-range="fixed" bytes=65571` (v6 range 3)

---

### Gate 4: Visual Headless Rendering — PASS
Command: `cargo test -p udm-gui s2_mixed_family_detail_headless_render --locked --offline -- --nocapture`  
Output directory: `C:\projects\UDM-s2gate\target\render-gate1`.  
Result: **1 passed, 0 failed**.

All 12 PNG renders generated and inspected:
- `mixed-en-0-800.png`, `mixed-en-0-1040.png`, `mixed-en-0-1600.png` (English, Dark theme)
- `mixed-en-1-800.png`, `mixed-en-1-1040.png`, `mixed-en-1-1600.png` (English, Light theme)
- `mixed-vi-0-800.png`, `mixed-vi-0-1040.png`, `mixed-vi-0-1600.png` (Vietnamese, Dark theme)
- `mixed-vi-1-800.png`, `mixed-vi-1-1040.png`, `mixed-vi-1-1600.png` (Vietnamese, Light theme)

Theme palette contrast affirmed (`palette_samples[0] != palette_samples[1]`). Family status and protocol history lines verified:
- Detail view shows dual lines: `IPv4: H3 (active)` and `IPv6: H2 (active)`.
- Status transitions to `IPv4: H3/H2 (ready)` upon fallback and task retirement.
- Minimum window width (800px) does not clip or wrap the compact `Mixed` label.

---

### Gate 5: Design Contract & Invariant Audit — PASS

1. **R1 Positive & Negative Matrix:**
   - **Positive Matrix:** When Alt-Svc is available and H3 is enabled, IPv4 route freezes the H3 pool and Alt-Svc entry; IPv6 dispatches directly to Http12. Both paths run concurrently across disjoint ranges.
   - **Negative Matrix:**
     - `Never-H3` policy completely omits H3 and keeps dual Http12 paths.
     - `Http3Only` policy remains single-path and strictly fails closed without Http12 fallback.
     - Ordinary transport loss on H3 falls back to the same family's (v4) Http12 client under strict pre-write representation validation.
     - TLS crypto-alert errors (quinn transport errors `0x100..0x200`) remain strict TLS failures (`Error::Tls`) and never trigger fallback. Handshake waiters also receive `SharedFailure` with `tls: true`.

2. **Logical vs Effective URL Handling (Design §2.3):**
   - Both `TaskRecord::final_url` and `RepresentationBound::final_url` store the logical URL identity.
   - The committed checkpoint fingerprint uses the logical URL (`checkpoint_fingerprint(&record.final_url, ...)`).
   - Alt-Svc cache key is keyed by logical origin (`origin_key(&host, https_port)`). Advertisements learned on alternate ports update the logical origin entry.
   - Alternate-host rejection: `entry.host.eq_ignore_ascii_case(&host)` verified; foreign host Alt-Svc advertisements fail with `Error::Tls("alternate host is not authorized")`.
   - Origin redirects: changing origin in an Alt-Svc redirect fails as `Error::RemoteChanged` and is never followed as an Alt-Svc hop.

3. **A13 Synthetic-URL Migration & Persistence Compatibility:**
   - Additive schema-2 field `logical_url_identity: bool` (defaults to `false` on legacy records).
   - In `TaskRecord::needs_logical_url_discard`: divergence between `url` and `final_url` or `bound.final_url` flags ambiguity.
   - Ambiguous legacy records discard unverified coverage via `reset_progress(ctx, cell, false)` without spending `representation_restarts` before rewriting identity to logical.
   - Legacy records with exact identity equality keep proven checkpoint progress intact.

4. **Resource Bounds & Queue Slot Safety:**
   - At most 2 paths admitted per task (1 per family).
   - Exactly 1 in-flight range per family path.
   - Exactly 1 scheduler queue slot consumed.

5. **I5 Connection-Total Reporting Untouched:**
   - `NetStack::engine_connections` returns `EngineConnections::from_protocols(ProtocolGauge::Unknown, ProtocolGauge::Unknown, h3)`.
   - `EngineConnections::active()` remains `None` (`Unavailable`).

---

### Gate 6: Proof Ledger & NOT RUN Honesty Audit — PASS

| Case | Status | Attribution | Verification & Finding |
|:---:|:---:|:---:|---|
| **A1** | **PASS** (Http12 + Mixed) | **S1** / **S2** | Both Http12 (S1) and mixed H3-v4 + Http2-v6 (S2) fully verified across disjoint ranges with exact SHA-256. |
| **A2–A5** | **PASS** (S1 Http12) / **NOT RUN** (Mixed variants) | **S1** / **S2** | S1 Http12 suite passes in workspace tests. Mixed lifecycle variants beyond named R1 controls honestly attributed as `NOT RUN`. |
| **A6** | **PASS** | **S2** | Verified in `a6_s2_relative_redirect_uses_logical_base_on_every_hop` and `a6_a7_s2_alternate_port_redirect_and_certificate_fail_closed`. |
| **A7** | **PASS** | **S2** | Verified in `a7_s2_committed_checkpoint_fingerprint_uses_logical_url` and alternate-host rejection tests. |
| **A8** | **PASS** | **S2** | Verified frozen endpoint and logical Alt-Svc cache key retention in `a1_a7_a8_s2_mixed_success_keeps_v6_and_frozen_endpoint`. |
| **A9–A11** | **PASS** (S1 Http12) / **NOT RUN** (Mixed variants) | **S1** / **S2** | S1 suite passes in workspace tests. Mixed lifecycle extensions beyond named controls honestly attributed as `NOT RUN`. |
| **A12** | **NOT RUN** | **Historical (b)** | Retained as explicitly ignored historical option-b probe. |
| **A13** | **PASS** | **S2** | Verified in `a13_s2_synthetic_url_discards_coverage_without_spending_restart` and `s2_exact_original_legacy_url_preserves_proven_checkpoint_prefix`. |

**Audit Conclusion:** All NOT RUN attributions are accurate, honest, and properly scoped to S2 boundaries. Zero false PASS claims.

---

## 3. Deliverables & Actions Taken

1. **Review Artifact:** Filed on local `main` at [`review-artifacts/darius-review-zed-transport-s2-2026-11-10.md`](file:///C:/projects/UDM/review-artifacts/darius-review-zed-transport-s2-2026-11-10.md).
2. **Manifest Tracking:** Registered artifact in [`PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md`](file:///C:/projects/UDM/PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md).
3. **Agent Handoff Journal:** Appended complete review verdict and gate details to [`note_for_agents.md`](file:///C:/projects/UDM/note_for_agents.md).
4. **Review Worktree:** `C:\projects\UDM-s2gate` retained for audit trail. Author worktree `C:\projects\UDM-s2` left unmodified.
5. **Branch Disposition:** Branch `zed/transport-s2` remains **unmerged**; merge authority belongs solely to Cino.
6. **Gateway Dispatch:** Posted verdict report to `garen` via `gw post`.
