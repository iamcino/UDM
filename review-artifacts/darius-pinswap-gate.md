# UDM Pin-Swap Package — Independent Gate Report (Darius)

- **Verdict:** **PASS**
- **Candidate:** `yumi/pinswap` at `1a6989c937cd3299b81f8d0c67bf1e294a90ebe8`
- **Base:** `main` at `d9b0e1b`
- **Gate Branch / Worktree:** `darius/pinswap-gate` in `C:\projects\UDM-psgate`
- **Envelope:** `C:\projects\pinswap-envelope.md` (rev.5)

## Per-Check Evidence

### 1. Provenance & Scope (`git diff --stat d9b0e1b..1a6989c9`)
- **Result:** PASS
- Exactly 4 files changed, 32 insertions(+), 28 deletions(-):
  - `crates/core/src/engine/task.rs` (2 lines, comment-only)
  - `crates/core/src/update_apply.rs` (14 lines, comment-only)
  - `crates/core/src/update_pin.rs` (36 lines, 6 pin constants + comments)
  - `note_for_agents.md` (8 lines appended)
- No production code behaviour changes anywhere; the only code-adjacent changes are the six pin constants and comments.

### 2. Workspace Gates (on `C:\projects\UDM-psgate`)
- **Result:** PASS
- `cargo fmt --check`: exit 0
- `cargo build --workspace --locked`: exit 0
- `cargo test --workspace --locked --no-default-features`: exit 0 — **451 passed, 0 failed, 4 ignored** across 34 test suites (including `transport_s1`: 14 passed, 0 failed, 1 ignored; no flakes observed).

### 3. Independent Pin Recomputation & K2 Check
- **Result:** PASS
- Recomputed directly from `crates/core/src/update_pin.rs`:
  - `PUBLISHER_PUBLIC_KEY` (32 bytes) == `PUBLISHER_PUBLIC_KEY_HEX` (`f2149ae9e4c3f63585655a957e96c7de29d99ae924e347a1f34b5f6d8ef3ca35`): `True`
  - `SHA-256(PUBLISHER_PUBLIC_KEY)` == `PUBLISHER_PIN_SHA256` (`da86f60bcae67a20f22ca12ec78fee3e4aab653bc504e0c853c60286c7f629df`): `True`
  - `RECOVERY_PUBLIC_KEY` (32 bytes) == `RECOVERY_PUBLIC_KEY_HEX` (`d7210ae90f956714ebb7aba2e0164772ffeb5577e3495141e58afa41af3797dc`): `True`
  - `SHA-256(RECOVERY_PUBLIC_KEY)` == `RECOVERY_PIN_SHA256` (`b50f72a93e0bd36d4be7c0eb28b78d03053f810478a6666b025adc2a0efb1fc9`): `True`
- `git grep "c731521bd5a5f4d6b4fda9c7794c900745910331b5682dc0be7adbb91f7ee6fc"`: appears only in `note_for_agents.md` (records-only); appears in no code file and is compiled nowhere.

### 4. Consistency Checker
- **Result:** PASS
- `python tools/check-update-pin.py`: exit 0 (`28` `ok` checks; `update-pin consistency: all checks passed`).

### 5. Public-Safe Comments
- **Result:** PASS
- `crates/core/src/update_pin.rs`: module docs contain no ticket IDs, seat/agent/gateway language, machine names, local paths, or commit SHAs. Provenance states only 2026-11-10 provisioning and 2026-11-14 re-provisioning by the project owner, private keys never in the repo or on CI runners, and pins equal SHA-256 of raw public keys. The `NOT the trust root` technical warning is preserved.
- `crates/core/src/engine/task.rs` (`resume_during_drain_is_not_overwritten_by_stop` doc) and `crates/core/src/update_apply.rs` (`STAGE_COPY_ATTEMPTS` and `STAGE_FINISH_ATTEMPTS` docs): machine name (`garen-pc`) and internal failure statistics (`2/20`, `13`) removed; technical lessons intact.

### 6. Agent Note
- **Result:** PASS
- `note_for_agents.md` gains an appended superseding provenance note (date `2026-11-14`, reason, new pins, envelope rev.5); historical O3 entries are untouched; no new document files exist in the diff.

### 7. Invariants
- **Result:** PASS
- `SCHEMA_VERSION` in `crates/core/src/store/mod.rs` remains `2`.
- No manifest signed and no epoch change (no manifest or epoch files in the diff).
- No test embeds a production pin literal (`git grep` confirms new pin literals appear only in `crates/core/src/update_pin.rs` and `note_for_agents.md`).
