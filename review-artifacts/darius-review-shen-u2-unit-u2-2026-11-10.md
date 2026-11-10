# Independent QA Review: U2 Unit U2 Manifest Model and Ed25519 Verification (`shen/u2-implementation`)

**Reviewer:** Darius, UDM Independent Windows QA & Review Seat  
**Date:** 2026-11-10  
**Branch Under Review:** `shen/u2-implementation`  
**Commit SHA:** `3d4b097` (`3d4b0972b6d0857f42749ae3da490d27a38903f2`)  
**Base Commit SHA:** `74c7fcb` (`74c7fcb23ef038a3d4fe6c49baa291f1f9030690`)  
**Preceding Verdict:** [`b91872b`](file:///C:/projects/UDM/review-artifacts/darius-review-shen-u2-unit-u1-fix-2026-11-10.md) (Unit U1 Finding U1-1 Fix: PASS)  
**Author Worktree:** `C:\projects\UDM-u2` (read-only audit, never edited)  
**Reviewer Worktree:** `C:\projects\UDM-u2gate` (independent review worktree at commit `3d4b097`)  
**Governing Design Spec:** `docs/shen-u2-design-2026-11-09-REV1.md` / `review-artifacts/shen-u2-design-2026-11-09.md` (REV1 sec. 2.1)  

---

## 1. Executive Summary & Verdict

Independent Windows native QA review of Shen's implementation of Unit U2 on branch `shen/u2-implementation` at commit `3d4b097` (5 files changed, 813 insertions, adding `crates/core/src/update_manifest.rs`, wiring workspace dependency `ring = "0.17"`, and registering `pub mod update_manifest;` in `crates/core/src/lib.rs`).

Unit U2 delivers the signed manifest data model and Ed25519 signature verification layer per confirmed design specification REV1 §2.1. The implementation is purely functional and memory-contained: it accepts manifest bytes, reproduces canonical sorted JSON representation, verifies cryptographic signatures via `ring` against the pinned publisher key from Unit U1 (or injected test keys), checks version and epoch monotonicity, enforces validity windows (at most 14 days) and clock-skew bounds (at most 1 day ahead), and encapsulates verified output within a strict `VerifiedManifest` type. Every refusal path produces a typed `Refusal` enum with zero side-effects.

All standard workspace quality gates and targeted verification suites passed with exit code 0 on real Windows on seat `garen-pc`.

### Unit Verdict

| Target | Commit | Scope | Gate Status | Verdict |
|---|---|---|:---:|:---:|
| **U2 Unit U2** | `3d4b097` | Manifest model & Ed25519 verification (`crates/core/src/update_manifest.rs`, `ring` dependency) | **All gates clean (exit 0)** | **PASS** |

---

## 2. Standard Workspace Quality Gates (Commit `3d4b097`)

Executed on `C:\projects\UDM-u2gate` on Windows (`garen-pc`):

| Gate | Command | Exit Code | Details / Output Summary |
|---|---|:---:|---|
| **Format** | `cargo fmt --all -- --check` | `0` | Clean. Zero formatting discrepancies across workspace. |
| **Clippy** | `cargo clippy --workspace --all-targets` | `0` | Clean. Zero warnings in `crates/core` or `update_manifest.rs` (pre-existing Slint UI property deprecations only). |
| **Tests** | `cargo test --workspace` | `0` | **263 passed, 0 failed, 1 ignored** (`campaign_actor`) across 19 suites. (Includes all 13 `update_manifest` tests and 4 `update_pin` tests). |
| **Build** | `cargo build --workspace` | `0` | Clean build across all crates (`usagi`, `udm-cli`, `udm-gui`, `udm-host`). |

---

## 3. Targeted Verification & Invariant Audit

### 3.1. Targeted Manifest Unit Tests (`update_manifest`)
Executed `cargo test -p usagi update_manifest` on `C:\projects\UDM-u2gate`:
- **Result:** **13 passed, 0 failed, 0 ignored** (exit code 0):
  - `update_manifest::tests::semver_ordering` — PASS
  - `update_manifest::tests::canonical_bytes_are_sorted_and_compact` — PASS
  - `update_manifest::tests::boundary_values_accepted` — PASS
  - `update_manifest::tests::bad_file_hash_is_malformed` — PASS
  - `update_manifest::tests::unknown_field_is_malformed` — PASS
  - `update_manifest::tests::unsigned_is_refused` — PASS
  - `update_manifest::tests::json_round_trip` — PASS
  - `update_manifest::tests::tampered_after_signing_is_bad_signature` — PASS
  - `update_manifest::tests::epoch_must_strictly_increase` — PASS
  - `update_manifest::tests::freshness_window_enforced` — PASS
  - `update_manifest::tests::valid_manifest_accepted` — PASS
  - `update_manifest::tests::version_must_increase_and_meet_minimum` — PASS
  - `update_manifest::tests::wrong_key_is_refused` — PASS

### 3.2. Cryptographic Verification & Key Wiring
- **Trust Root & Pinned Keys:**
  - `TrustRoot::pinned()` delegates directly to `update_pin::publisher_public_key()` and `update_pin::publisher_pin()`.
  - Self-consistency check enforced: when `trust.pin == update_pin::publisher_pin()`, it validates `update_pin::pins_self_consistent()`. Any transcribed or corrupted pin constant results in immediate refusal (`Refusal::PinsInconsistent`).
  - Production verification accepts `&TrustRoot`. No hardcoded test keys exist in production execution paths.
  - Test suites instantiate ephemeral keys via `ring::rand::SystemRandom` and `Ed25519KeyPair::generate_pkcs8`, injecting them cleanly via `TrustRoot`.
- **Ed25519 Engine:**
  - Employs `ring::signature::UnparsedPublicKey::new(&signature::ED25519, trust.public_key).verify(&self.canonical_bytes(), &sig_bytes)`.
  - Signatures are 64-byte Ed25519 hex-encoded strings, matching key ID pins.

### 3.3. Canonical JSON Encoding
- Keys are sorted lexicographically by construction: `"files"`, `"issued_at"`, `"manifest_epoch"`, `"min_version"`, `"urls"`, `"valid_until"`, `"version"`.
- Nested `files` entries format fields in sorted order: `"path"`, `"sha256"`, `"size"`.
- Compact format: strictly no extraneous whitespace, newlines, or formatting padding.
- Excludes `signatures` array from canonical bytes calculation to prevent circular dependency.
- Verified by unit tests (`canonical_bytes_are_sorted_and_compact` and `json_round_trip`).

### 3.4. Negative & Refusal Cases Coverage
Audited implementation and confirmed comprehensive negative path tests:
1. **Bad Signature:** Manifest payload tampering after signing returns `Refusal::BadSignature` (`tampered_after_signing_is_bad_signature`). Signature generated by foreign key claiming local key_id returns `Refusal::BadSignature` (`wrong_key_is_refused`).
2. **Bad File Hash:** File entry with non-64-character or non-hex SHA-256 returns `Refusal::Malformed` (`bad_file_hash_is_malformed`).
3. **Stale Epoch:** Stored epoch 8 vs manifest epoch 7 returns `Refusal::EpochNotIncreasing` (`epoch_must_strictly_increase`).
4. **Equal Epoch:** Replay of epoch 7 against stored epoch 7 returns `Refusal::EpochNotIncreasing`. Epoch 0 against initial state 0 returns `Refusal::EpochNotIncreasing`.
5. **Expired Manifest:** Manifest with `valid_until <= now` returns `Refusal::Expired` (`freshness_window_enforced`).
6. **Far-Future Issued-At:** Manifest with `issued_at > now + 1 day` (clock skew) returns `Refusal::IssuedTooFarAhead` (`freshness_window_enforced`).
7. **Non-Canonical / Malformed JSON:**
   - Unknown JSON fields rejected via `#[serde(deny_unknown_fields)]` returning `Refusal::Malformed` (`unknown_field_is_malformed`).
   - Invalid JSON syntax rejected with `Refusal::Malformed`.
   - Signatures computed over non-canonical bytes fail signature verification.
8. **Unsigned Manifest:** Missing signatures array returns `Refusal::Unsigned` (`unsigned_is_refused`).
9. **Unknown Key:** Signatures present but none matching the pinned trust root return `Refusal::UnknownKey` (`wrong_key_is_refused`).
10. **Version Monotonicity / Minimum:** Equal or lower version returns `Refusal::VersionNotIncreasing`; installed version lower than `min_version` returns `Refusal::BelowMinVersion` (`version_must_increase_and_meet_minimum`).
11. **Validity Window Span:** Manifest validity window exceeding 14 days (`valid_until - issued_at > 14 * 86_400`) returns `Refusal::ValidityWindowTooLong` (`freshness_window_enforced`).

---

## 4. Scope & Isolation Audit (No Leaked Transport / Staging)

- **Total Refusal Guarantee:**
  - Verification returns `Result<VerifiedManifest, Refusal>`.
  - The `VerifiedManifest` struct encapsulates `Manifest` with a private field, ensuring unverified manifests cannot be passed to downstream components.
  - Refusals have zero side-effects: no file writes, no staging actions, no network traffic, and no UI prompts.
- **Zero Network / Fetcher / Staging Leaks:**
  - Audited `crates/core/src/update_manifest.rs` for network, filesystem, or staging dependencies.
  - Contains zero references to `reqwest`, `tokio::net`, `std::net`, `quinn`, `hyper`, `h3`, `std::fs`, or `tokio::fs`.
  - `VerifyContext` takes explicit parameters (`now_unix`, `last_seen_epoch`, `installed_version`), avoiding any direct clock, disk, or network calls.
- **Diff Footprint:**
  - Exactly 5 files, 813 insertions:
    - `Cargo.lock` (+1 line, ring crate dependency)
    - `Cargo.toml` (+1 line, `ring = "0.17"`)
    - `crates/core/Cargo.toml` (+1 line, `ring = { workspace = true }`)
    - `crates/core/src/lib.rs` (+1 line, `pub mod update_manifest;`)
    - `crates/core/src/update_manifest.rs` (+809 lines)

---

## 5. Honest Accounting of Unrun / Deferred Work

1. **Full NSIS Installer Generation:** `packaging/windows/build.ps1` was validated with `-Profile debug -SkipInstaller` and passed cleanly; full NSIS binary generation was not executed as NSIS is external to unit U2 code review. `tools/check-update-pin.py` was executed and all 28 assertion checks passed cleanly.
2. **Network Fetching & Atomic Swap:** End-to-end download and held staging execution was NOT RUN because fetcher (U3) and staging/swap (U4/U5) modules are not yet implemented (by design, out of scope for Unit U2).

---

## 6. Deliverables & Actions Taken

1. **Review Artifact:** Generated and committed at [`review-artifacts/darius-review-shen-u2-unit-u2-2026-11-10.md`](file:///C:/projects/UDM/review-artifacts/darius-review-shen-u2-unit-u2-2026-11-10.md).
2. **Manifest Tracking:** Added artifact to [`PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md`](file:///C:/projects/UDM/PRIVATE_DOCS_REMOVE_BEFORE_PUBLIC.md).
3. **Agent Notes:** Updated [`note_for_agents.md`](file:///C:/projects/UDM/note_for_agents.md) with Unit U2 PASS review record.
4. **Verdict Commit on Local `main`:** Committed to local `main` (`C:\projects\UDM`) per established QA pattern (no push, no merge).
5. **Gateway Dispatch:** Dispatched verdict report to `garen` via gateway `gw post`.
6. **Branch Disposition:** Branch `shen/u2-implementation` remains **unmerged** pending owner merge authority.
