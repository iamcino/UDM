# Sona gate verdict — rebuttal gate on the merged IDM-parity spec (2026-12-02)

Seat: Sona (Muse family; independent of Zed/OpenAI-family and Yumi/Qwen-family).
Baseline verified: `adbc26beba6009f9d25b4781d342cbbd6226458d` in `C:\projects\UDM`
(`git rev-parse HEAD` = adbc26b; `git status` clean except the six known
pre-existing untracked updater files Zed left untouched). Read-only: no UDM
repo writes were made (only `git grep`/`git show` reads).

Inputs read in full: `spec-idm.md` (Zed, 308 lines), `yumi-spec.md` (Yumi,
228 lines), `idm-research.md` (140 lines), `yumi-research.md` (439 lines),
`merged-decision-brief.md` (Garen's merge).

## Verdict: REVISE — 11 numbered conditions below

The merged design is fundamentally sound and honestly priced. Both authors
disclose blind spots, price engine-sensitive units, and keep phase 1
additive. But it is **not** implementation-ready as written: Zed's spec
omits test pins that owner constraint 1 requires to be named, and several
load-bearing guards are stated in one section but not carried into the
unit that must enforce them. Each condition states the exact change
required plus the evidence. Conditions 1–6 and 8 are spec amendments that
must be folded before 0.4.0 implementation starts; condition 7 gates the
0.5.0 limiter; conditions 9–11 are phasing/evidence record.

---

### Condition 1 — Name the three SCHEMA_VERSION==3 pinning tests (Zed A3)

**Required change:** In `spec-idm.md`, in the A3 row and in the
Architecture § migration table, name the three existing Rust tests that pin
the schema default A3 intentionally changes, per owner constraint 1
("each named"):

- `crates/core/tests/handoff_gates.rs:158-159`
  (`schema_version_is_three_for_the_handoff_marker_fence`, asserts
  `SCHEMA_VERSION == 3`)
- `crates/core/tests/live_worker_chains.rs:365-366` (same assertion)
- `crates/core/tests/representation_gates.rs:368-369` (same assertion)

State that the 3→4 migration intentionally updates these three pins and
that no other existing test may be modified.

**Evidence (at adbc26b):** `SCHEMA_VERSION: u32 = 3`
(`crates/core/src/store/mod.rs:42`); store refuses newer schemas
(:225-232) and writes the version in one durable transaction (:240-244).
`git grep -n "schema_version_is_three"` hits exactly those three test
files. Neither spec names them — Zed's spec declares "schema 3 -> 4 for A"
without naming pins; Yumi's test-suite protection covers only
`extension/tests` (correct for her phase-1 scope, which needs no schema
change) and is silent on the Rust pins, which is fine only because her
units defer tables to Zed.

---

### Condition 2 — A3 migration acceptance is load-bearing, not boilerplate

**Required change:** A3 may persist column/sort layout in redb **only**
with the migration exactly as specced: refuse any newer schema before
reading feature records or launching workers; open the old schema,
validate its envelope, add `ui_preferences.v1` tables/defaults, and write
the new version in one durable redb transaction; failure leaves old
version/data intact. Upgrade fixtures must prove tasks, segments, durable
checkpoints, routes, finalization, and handoff markers unchanged. No
silent coercion of invalid policy records to permissive defaults. No
shell/config JSON sidecars as authoritative preference stores (DEC9 —
`Settings` already carries `deny_unknown_fields`,
`crates/core/src/config.rs:97`).

**Evidence:** `store/mod.rs:42,225-244`; `config.rs:97`
(`#[serde(default, deny_unknown_fields)]`); `records.rs:97-115`
frozen route snapshots. Downgrade opens must refuse cleanly (a 0.4.0-new
DB opened by an older build hits the unknown-field / newer-version
refusal — that is the designed behavior, not a bug to work around).

---

### Condition 3 — A5 manual correlation: handoff_tx is off-limits; queue inert until B1

**Required change:** Carry these three sentences from Zed's Architecture §
into the A5 unit itself (implementers read units, not architecture prose):

1. Never repurpose `handoff_tx` for manual tasks. It is the browser
   commit/task association marker (`crates/core/src/engine/mod.rs:177,230,1755`,
   `crates/core/src/handoff.rs:213,426-480`, `crates/core/src/store/mod.rs:438-491`).
2. The manual intake token lives in its own namespace, is stripped from
   display, reserves its prefix against collision/tampering, and
   zero/ambiguous token matches on restart stay unresolved — never
   duplicate-Add automatically. If the existing note surface cannot
   provide immutable exact correlation, the additive `add_managed` API
   (atomic task+association transaction) is required, not optional.
3. In 0.4.0, Later = `start_paused(true)` task only. The ancillary queue
   association is inert until B1 lands; no dead queue UI ships in 0.4.0.

**Evidence:** `AddRequest.handoff_tx: Option<String>` (engine/mod.rs:177);
commit binds `record.handoff_tx = request.handoff_tx.clone()` (:1755);
`delete_task_with_handoff_marker` (:2252-2278, store/mod.rs:438-491).
Manual detail identity must use the separate task-id book (A1), never
`(caller,tx)` — consistent with `detail_assoc.rs:1-56` (book keyed by
`AssocKey{caller,tx}`, only `HandoffDownload` opens; verified at adbc26b).

---

### Condition 4 — Extension harness guards must be code, not intent (U1/U2/U5)

**Required change:** Fold Yumi's harness constraints from prose into
acceptance checks the implementer must run:

- `menus.js` (U1): IIFE exposing **only** `globalThis.UdmMenus`; no
  top-level `api/H/client/flow/inFlight/...` (the Firefox shared-scope
  trap the test pins, `background-load.test.js:1-17`); **no**
  `downloads.onCreated.addListener` (exactly-one-listener asserted at
  :105-109 and :131-134); every `contextMenus` touch feature-detected.
- U2 shelf: `setShelfEnabled`/`setUiOptions` and `storage.onChanged`
  registration each guarded — the fake api has **neither**
  (`background-load.test.js:39-58` lists only `storage.local`,
  `downloads{onCreated,pause,resume,cancel,search,erase,download}`,
  `runtime{lastError,id,connectNative}`).
- U5 badge: `api.action` guarded in **both** `background.js` and
  `popup.js` — the popup fake (`popup-log.test.js:53-71`) has no `action`
  namespace and its `document.getElementById` knows exactly 7 ids
  (`title/enabledLabel/recentLabel/optionsLink/enabled/log/none`, :50-52).
- Acceptance = `extension/tests` green **unmodified** plus new files only
  (`menus.test.js`, `badge.test.js`).

**Evidence:** All harness facts in `yumi-spec.md` § Test-suite protection
verified verbatim against the test files at adbc26b (fake-api namespaces,
listener counts, id lists all match). The spec is accurate; this condition
makes its guards enforceable at implementation time.

---

### Condition 5 — U3: keep Add + hint; rename is not approved for 0.4.0

**Required change:** Ship Yumi option (a): keep the `Add` label
(`crates/gui/ui/handoff.slint:347`) plus the additive hint text. The
rename to "Download Later" (option b) is **not** approved for 0.4.0.

**Evidence:** No test pins the `Add` label (`git grep '"Add"'` hits only
the slint label and "Add category"; `handoff_dialog.rs` tests at :2171+
exercise draft/decision logic, not labels — Yumi's "none found" is
confirmed). The rename is still a visible-string change to a shipped
contract surface; owner constraint 3 requires explicit owner decisions
for contract-surface changes. Record the rename as a priced-but-deferred
option, not a 0.4.0 implementer choice.

---

### Condition 6 — U4 field lives in core Settings JSON, not in extension storage

**Required change:** Fix the attribution in Yumi's "Settings / schema
impact summary": `remember_dir_by_category: map<category_id, path>` is a
new core `Settings` JSON field (precedent: `recent_download_dirs`,
`config.rs:175-179`, written through `g.engine.update_settings` per
`handoff_dialog.rs:2046-2056`), with `#[serde(default)]`, `sanitize`,
`to_pairs`/`apply_pair` coverage, default off — **not** a field of
extension `udmSettings`, and **not** a `SCHEMA_VERSION` bump. (Yumi's
parenthetical "(U4 GUI-side actually)" already senses this; make it
explicit so no implementer writes it to browser storage.)

**Evidence:** `config.rs:92-98` (Settings serialised as JSON into the
settings table; `deny_unknown_fields` — new fields need struct-level
`default`, which exists, plus per-field defaults); `Default` impl
(:211-252) sets current defaults incl. `max_concurrent_tasks: 3`,
`segments_per_task: 8`, capture `enabled` default-on in extension
(`background.js:40`).

---

### Condition 7 — DEC5: honest-hook verdict with priced readings (B3)

**Gate answer:** Zed's byte-budget design is **honestly additive** —
with the strict reading priced, not smuggled. Both readings:

- **Strict reading** ("existing engine cannot be changed"): B3 defers;
  0.5.0 ships B1/B2 without a limiter. GUI pause/resume loops,
  worker-count reduction, or scheduler starvation are **not** speed caps
  (spec explicitly rejects fakes — correct: they change completion,
  fairness, and retry semantics without bounding bytes/sec).
- **Allowed-hooks reading** (new budget service + consuming read-path
  hooks, disabled path pass-through): shippable in 0.5.0 **only** with the
  full acceptance battery — fake-clock budget/cancellation invariants;
  concurrent segmented H1/H2/H3, 3 tasks × 8 segments, ≥20 s measurements
  after warmup within allowance + bounded burst (≤1 s allowance + one read
  buffer); tiny limits, cap edits, unlimited override, per-queue stop,
  zero-ready-workers, stalled origin, hash verification; limit-induced
  waits excluded from stall/retry accounting; policy edits wake sleepers
  without spinning. **Disabled-path proof required:** engine regression
  outputs/checksums and retry counts identical with the hook present but
  disabled.

**Required change:** No implementation without the declared transport QA
plus independent transport review; size stays L (not a GUI-only task).
Zero stays a tagged state, never ambiguously off-vs-unlimited; per-file
default vs aggregate vs per-queue budgets keep distinct labels (the
observed IDM menu setting is per-file — Zed's L01/M-adaptation is
accurate, not an aggregate claim).

**Evidence:** `crates/core/src/lib.rs:52` ("speed limit ... not
implemented here"); `engine/speed.rs` measures only (SpeedMeter, no
cap); `config.rs` has no limiter fields; segment workers
(`engine/task.rs:804-976, run_segment :1179+`) and H1/H2/H3 paths are the
consuming surface — engine-sensitive as specced.

---

### Condition 8 — DEC1: no pre-commit payload anywhere (A4/A5/A6/Later/queue)

**Gate answer:** Clean — **no** unit smuggles pre-commit payload transfer
back in, *provided* the stated guards are treated as acceptance criteria
rather than commentary:

- A5 optional "metadata preview" = `net.probe` only — HEAD/first-bytes
  metadata, never payload (`crates/core/src/net/stack.rs:569-570`
  "without downloading"; `probe_http12_client` HEAD-first). Label it as
  metadata in UI.
- A4 clipboard/drop: listener only after explicit opt-in; parses URL text;
  creates one review draft; **zero** requests before Start (server observes
  nothing); non-URL/private/self-copy/contended-owner cases covered; logs
  never contain clipboard contents. Drop target URL-lists route to Batch
  preview; file drops never execute.
- A6 batch: validate the whole plan (10,000-candidate cap, 100-preview,
  reverse/multiple-wildcard/invalid/overflow as errors, no auth
  extraction) with zero network before submission; existing literal
  multi-URL input must **not** reinterpret `*` retroactively; partial
  write failure reports exact accepted ids, retry only unresolved items.
- Later/queue admission: Later commits a **paused** task
  (`start_paused`, `handoff_dialog.rs:1789-1851` — Add path verified);
  transfer begins only on coordinator release within existing global
  capacity; crash leaves a paused task awaiting association, never a
  spontaneously started transfer; Cancel/lease-expiry terminalizes via
  existing Discarded/Expired (`handoff.rs:835-846,994-1059`;
  `handoff_boot.rs:30` 600 s floor; dialog tests `:2193,3004,3068-3076`).
- U2/C2 explicit-link intake uses a **separately named** prepare operation
  with its own quotas/caller auth — never a faked `browser_cancelled` on
  a source with no browser download (spec already requires this; enforce
  it in review).

**Evidence:** prepare creates a `Prepared` record with `engine_task_id:
None` (:774-798) — no engine Add, no payload; commit persists before
touching the engine (:801-807). IDM's warning-demonstrated pre-commit
transfer (Zed A04) is correctly **rejected** as a product-contract change
(ownership/cancellation/storage/crash-recovery), not a label.

---

### Condition 9 — Seams: no double-design, no gap, one default to lock

Verified pairwise at adbc26b; all consistent **with one lock-in**:

- **Queue admission (Zed B1/B2 ↔ Yumi U9):** single design (Zed owns
  tables/coordinator/CLI endpoint; Yumi U9 is a sheet referencing Zed's
  API by name). **Lock the observed defaults:** Later must not auto-start
  processing and must not suppress future prompts (IDM 1736=0, 1737=0 per
  burst 40b — Yumi M17/U9 evidence accepted). U9 "don't ask again" is a
  new settings field, default off.
- **Media streaming (Yumi U7 ↔ Zed C3):** both sides defer
  manifests/quality (M3U8/MPD) past direct-media; panel is in-page DOM
  (cino-ui, accessible), **never** IDM's cross-process child HWND
  (Yumi M11 mechanism finding accepted — do not copy it). C3 resolver is
  a separately gated subunit.
- **Hotkeys (U13):** Alt-click bypass only after Zed confirms desktop
  hotkey semantics; gesture evidence from the page click, one-shot
  skip flag consumed by onCreated — no global hooks, no persistent key
  state (consistent with Zed O13/C1-C2).
- **Browser policy (DEC4 ↔ U2/U12):** keep capture-all defaults-on +
  exclusions; IDM type-allowlist is an explicit opt-in preset only (U12
  option a — recommended); U2 shelf suppression is the one intentional
  visible-default change with no pinning test (verified — fake api
  exposes no shelf surface, so none *can* pin it; still name it in the
  U2 implementation notes per Yumi addendum-1 rule).

---

### Condition 10 — Phasing: 0.4.0 (A1–A6 + U1–U5) is coherent and shippable

**Gate answer:** Yes — with the condition-3 gating (Later queue-inert
until B1). Dependency check: U1–U5 ride the existing onCreated flow
(`background.js:264-292`: eligibility → same-tx resume → handoff; cancel
guard `handoff.js` reissue rules) with no engine/host/schema change —
verified against the fake-api surface. A1–A6 need only existing engine
APIs (`add`, `pause`, `resume`, `retry` at `engine/mod.rs:1713-1792`;
`AddRequest` :164-191; category validation; CLI Import) plus the declared
Settings-JSON fields and the A3 migration. C (0.6.0) correctly waits on
A5 intake + B1 membership; D (0.7.0) on detail/default decisions; E
(0.8.0) on queue foundations. Accept Zed's renumbering (old 0.4.0 queue
package subsumed by 0.5.0; B3 held for DEC5) — implement once, not twice.
No unit needs to move earlier; B1/B2 must not move into 0.4.0 without
recalculating table/schema versions (spec already warns).

---

### Condition 11 — Evidence spot-checks: six rows verified, none wrong

Zed half (UDM-side claims at adbc26b — all **correct**):

- **M05 sorting:** `downloads.slint:12` ColumnHeader owns resize + fit
  (verified :12-42); `store/mod.rs:419` orders by creation;
  `state.rs:1870` "No priority, referer, per-segment speed, or history
  is invented" — matches "lacks referer/history."
- **M10/M11 clipboard/drop:** `state.rs:3322-3326` copy-out only;
  `app.slint:582` declares `add-from-clipboard` with **no** Rust
  wiring; no watcher in GUI event entries — matches "no clipboard
  watcher / unconnected callback."
- **L01 limiter:** `lib.rs:52` no global speed limit; no limiter/cap
  fields anywhere in `config.rs` Settings; `speed.rs` measures only —
  matches "no read limiter or cap fields."

Yumi half (all **correct**):

- **M15/M17 dialog:** `handoff.slint:342/347/352` Cancel/Add/Download, no
  Later button; `handoff_dialog.rs:1845-1851` Add = `start_paused`
  commit, only Download opens detail — matches "Add already commits
  start-paused."
- **M06/M09/M10 menus:** both manifests carry exactly
  `downloads,nativeMessaging,storage` — no `contextMenus` (verified);
  `isEligible` (`handoff.js:80-108`: http/https, in_progress-only,
  enabled, substring/host/glob/.ext) matches the matrix.
- **Harness facts** (condition 4): all four claims verified verbatim.

**Docs-only fix required with the schema change:** `records.rs:319`
comment still says "`SCHEMA_VERSION` stays 2" while the executable
constant is 3 (`store/mod.rs:42`) — Zed's U5 dictionary already flags
this; correct the comment in the migration commit so the next gate does
not re-litigate it.

---

## Per-question summary

1. **Additive (phase 1):** Yes for all eleven units *with* conditions
   1–6 (schema pins named, A3 migration as specced, no handoff_tx reuse,
   harness guards as code, Add label kept, U4 in Settings JSON).
2. **DEC5:** Honest as framed; both readings priced (condition 7).
3. **DEC1:** No smuggling found; guards listed are acceptance criteria
   (condition 8).
4. **Seams:** No double-design/gap/contradiction; lock U9/U12 defaults
   (condition 9).
5. **Test-suite protection:** Yumi's four harness claims verified exact;
   phase-1 units break no harness assumption *if* guards hold — but Zed
   failed to name the three SCHEMA_VERSION pins (condition 1). No other
   Rust-suite breakage found (defaults 3/8 displayed, never rewritten).
6. **Phasing:** 0.4.0 coherent and shippable with Later queue-inert
   (condition 10).
7. **Evidence:** Six rows spot-checked, zero UDM-side claims wrong; one
   stale comment to fix (condition 11).

## What implementation may start

After conditions 1–6 and 8 are folded into the specs as binding text
(not advisory prose), Yumi may implement **0.4.0 extension phase 1
(U1–U5)** and the 0.4.0 desktop GUI units (A1–A6) may proceed under
Cino's assignment, with Darius QA-gating each phase per the merged
brief. B3 work stays held for the DEC5 decision and independent
transport QA. Zed's cannot-see closure continues in parallel and lands
as spec amendments where evidence changes a verdict — it does not
unblock or re-block 0.4.0 beyond the conditions above.
