# Independent QA Review: UI Text-Truncation Fixes (garen/ui-text-fixes)

**Reviewer:** Darius, UDM Independent QA  
**Date:** 2026-11-09  
**Branch Under Review:** `garen/ui-text-fixes`  
**Ready Head SHA:** `6515a78`  
**Base SHA:** `9c35c08` (canonical `main` post-release sync)  
**Worktree Location:** `C:\projects\UDM-uireview`  
**Governing Package Record:** Garen READY entry in `note_for_agents.md` on branch `garen/ui-text-fixes`  

---

## 1. Executive Summary & Verdict

Independent Windows native QA review of Garen's UI text-truncation fix package on branch `garen/ui-text-fixes` (claim `e6ee88e`, code `5b3fbe3` and `ed57ea0`, ready head `6515a78`, base `9c35c08`).

### Context & Defect Under Test
Following owner screenshot review on 2026-11-09 at 21:22, several UI text-truncation issues were identified:
1. **Status Column Elision:** In the downloads table, the Status column (previously fixed at 120px in English and 140px in Vietnamese) was shared by status text, percentage, and a progress bar. Because active status labels such as "Downloading" (~68px at 11px font) combined with "100%" (~30px at 10px), spacing, and padding exceeded 120px, the status label elided to `"Downl..."` across all window widths.
2. **Detail Panel Timestamps Concatenation & Elision:** In the task detail pane, Created, Started, and Finished timestamps were concatenated into a single string on one `KeyValue` row (`Created: <ts> · Started <ts> · Finished <ts>`). This single line elided persistently on typical display widths.
3. **Detail Panel Sibling Column Starvation:** In `widgets.slint`, `KeyValue`'s value `Text` component omitted an explicit `preferred-width`. By default in Slint, an eliding `Text` element demands its full unclipped text length as its preferred width. When the concatenated timestamp row was split into three shorter rows, the left column (holding long unclipped URL and file path strings) asserted a massive preferred width, starving the sibling right column down to its minimum label width (150px) and collapsing all right-column values (Speed, Segments, Transport, Timestamps) to 0px width.
4. **Name Column Budget:** The Name column operates as the residual of the fixed/probed columns and elided early at narrower window widths.

### The Fix
1. **Dynamic Font-Metric Probes for Status Column:** In `crates/gui/ui/views/downloads.slint`, `status-width` is now computed dynamically using hidden font-metric probes of the widest state label per language (EN "Contacting server", VI "Đang kết nối máy chủ" at 11px/500) plus a 10px "100%" percent probe, 6px label/percent spacing, 16px cell insets, and 4px slack. The formula is floored at the previous fixed widths (120px EN / 140px VI).
2. **Probed Added Column:** The Added column timestamp is probed against its fixed 16-character format (`"2026-11-09 14:17"` at 11px) with a 104px floor (was fixed 125px), returning approximately 21px of slack to the residual Name column.
3. **Split Detail Timestamps:** In `crates/gui/ui/app.slint`, the concatenated Created row was replaced with three separate `KeyValue` rows for Created, Started, and Finished, bound respectively to `root.detail.created-text`, `root.detail.started-text`, and `root.detail.finished-text`.
4. **KeyValue Preferred-Width Clamping:** In `crates/gui/ui/widgets.slint`, `preferred-width: 0px;` was added to `KeyValue`'s value `Text` component while retaining `horizontal-stretch: 1;`, `min-width: 0px;`, and `overflow: elide;`. This neutralizes content-driven layout inflation, allowing two-column layouts to divide space equally by stretch without starving sibling columns.

### Review Verdict
All 6 gates evaluated: **5 PASS, 1 NOT RUN (purely visual coordinator screenshot inspection), 0 FAIL**.  
Branch `garen/ui-text-fixes` at ready head `6515a78` is verified, technically sound, and cleared for owner merge decision. Per product conventions and reviewer mandate, no merge is performed.

---

## 2. Gate-by-Gate Verification & Evidence

### Gate (a): Scope & Diff Audit — PASS
**Requirement:** The diff from `9c35c08` to `6515a78` touches strictly `crates/gui/ui/views/downloads.slint`, `crates/gui/ui/app.slint`, `crates/gui/ui/widgets.slint`, and `note_for_agents.md`; no Rust source, no tests, no other files changed.

**Verification & Evidence:**
- File list check in `C:\projects\UDM-uireview` via `git diff --name-status 9c35c08..6515a78`:
  ```text
  M	crates/gui/ui/app.slint
  M	crates/gui/ui/views/downloads.slint
  M	crates/gui/ui/widgets.slint
  M	note_for_agents.md
  ```
- Diff stat audit via `git diff --stat 9c35c08..6515a78`:
  ```text
   crates/gui/ui/app.slint             |  4 +++-
   crates/gui/ui/views/downloads.slint | 18 ++++++++++++++++--
   crates/gui/ui/widgets.slint         |  5 +++++
   note_for_agents.md                  |  3 +++
   4 files changed, 27 insertions(+), 3 deletions(-)
  ```
- Strict audit:
  - Exactly 4 files modified.
  - Zero Rust source files (`crates/**/*.rs`) touched.
  - Zero test files (`crates/core/tests/*`, `tests/*`) touched.
  - Zero build scripts (`build.rs`) or manifests (`Cargo.toml`, `Cargo.lock`) touched.
- **Verdict: PASS.**

---

### Gate (b): Status Column Sizing & Residual Preservation — PASS
**Requirement:** In `downloads.slint`, `status-width` is computed from hidden font-metric probes of the widest state label per language plus a 100 percent probe, spacing, cell insets, and slack, floored at the previous fixed 120px EN and 140px VI; `added-width` is probed from the fixed-format timestamp literal with a 104px floor; `name-width` remains the residual formula and no column formula lost its floor.

**Verification & Evidence:**
- Code inspection in `crates/gui/ui/views/downloads.slint`:
  ```slint
  status-m := Text { visible: false; font-size: 11px; font-weight: 500; text: I18n.language == 1 ? "Đang kết nối máy chủ" : "Contacting server"; }
  percent-m := Text { visible: false; font-size: 10px; text: "100%"; }
  property <length> status-width: max(I18n.language == 1 ? 140px : 120px,
      status-m.preferred-width + percent-m.preferred-width + 26px);
  ```
  - Probes match row state label styling: 11px, `font-weight: 500`.
  - Widest labels per language probed: English `"Contacting server"` and Vietnamese `"Đang kết nối máy chủ"`.
  - Percent probe: 10px `"100%"`.
  - Insets/spacing budget: 6px spacing + 16px cell inner padding + 4px slack = 26px.
  - Flooring: `max(I18n.language == 1 ? 140px : 120px, ...)` preserves the exact pre-existing floors.
- Added column probing:
  ```slint
  added-m := Text { visible: false; font-size: 11px; text: "2026-11-09 14:17"; }
  property <length> added-width: max(104px, added-m.preferred-width + 20px);
  ```
  - Fixed format probed: 16 characters (`"2026-11-09 14:17"`) at 11px.
  - Floored at 104px (reclaiming 21px from the old fixed 125px).
- Name column residual formula and column floors check:
  ```slint
  property <length> name-width: max(140px, root.width - 2 * Theme.pad - 64px - root.size-width - root.status-width - root.speed-width - root.added-width - root.actions-width);
  ```
  - `name-width` strictly preserves its residual calculation and 140px floor.
  - All column widths maintain non-zero floors: `size-width` (95px/75px), `status-width` (140px/120px), `speed-width` (75px), `added-width` (104px), `actions-width` (190px/165px), `name-width` (140px). No column formula lost its floor.
- **Verdict: PASS.**

---

### Gate (c): Detail Timestamps Separation — PASS
**Requirement:** In `app.slint`, the old single KeyValue row that concatenated Created, Started, and Finished into one value is gone; there are separate Created, Started, and Finished rows bound to `detail.created-text`, `detail.started-text`, and `detail.finished-text`.

**Verification & Evidence:**
- In `crates/gui/ui/app.slint` lines 687-689:
  ```slint
  - KeyValue { key: I18n.tr("Created"); value: root.detail.created-text + "  ·  " + I18n.tr("Started") + " " + root.detail.started-text + "  ·  " + I18n.tr("Finished") + " " + root.detail.finished-text; }
  + KeyValue { key: I18n.tr("Created"); value: root.detail.created-text; }
  + KeyValue { key: I18n.tr("Started"); value: root.detail.started-text; }
  + KeyValue { key: I18n.tr("Finished"); value: root.detail.finished-text; }
  ```
- The old concatenated expression is completely removed.
- Three distinct `KeyValue` rows exist for Created, Started, and Finished, each properly localized with `I18n.tr()` and bound to its corresponding model field (`root.detail.created-text`, `root.detail.started-text`, `root.detail.finished-text`).
- Absent timestamps default to `"-"` via the existing model formatter.
- **Verdict: PASS.**

---

### Gate (d): KeyValue Root Cause & Sibling Column Layout Safety — PASS
**Requirement:** In `widgets.slint`, the value Text now sets `preferred-width 0px` while keeping `horizontal-stretch 1`, `min-width 0`, and `overflow elide`, and the label stays `150px`; judge whether this correctly stops a long eliding value (URL or file path) from inflating the row preferred width and starving a sibling column, and whether the About view, which also uses KeyValue, is adversely affected.

**Verification & Evidence:**
- Code inspection in `crates/gui/ui/widgets.slint`:
  ```slint
  export component KeyValue inherits HorizontalLayout {
      in property <string> key;
      in property <string> value;
      in property <color> value-color: Theme.text;
      spacing: 12px;
      height: max(k.preferred-height, v.preferred-height) + 4px;
      k := Text {
          width: 150px;
          text: root.key;
          color: Theme.text-faint;
          font-size: 12px;
      }
      v := Text {
          horizontal-stretch: 1;
          min-width: 0px;
          preferred-width: 0px;
          text: root.value;
          color: root.value-color;
          font-size: 12px;
          overflow: elide;
      }
  }
  ```
- **Root Cause & Detail Panel Impact:**
  - The detail pane layout in `app.slint` comprises a `HorizontalLayout` holding two child `VerticalLayout` columns, each configured with `horizontal-stretch: 1;`.
  - When child elements omit `preferred-width`, Slint computes preferred width from the intrinsic text bounds. For long URL and filesystem paths, `v` reported massive preferred widths (e.g. 600px–1200px), causing the left `VerticalLayout` column to demand disproportionate layout allocation and squeezing the right `VerticalLayout` column down to its minimum width (`k` at 150px, forcing `v` to 0px).
  - Setting `preferred-width: 0px;` on `v` restricts `KeyValue`'s row preferred width to `k.width (150px) + spacing (12px) = 162px`. Both left and right columns now present balanced, modest preferred widths, allowing Slint's layout engine to distribute available space equally (50%/50%) according to `horizontal-stretch: 1`. Within each column, `v` expands into all space remaining beyond 150px and cleanly elides when text overflows.
- **About View Impact:**
  - In `crates/gui/ui/views/about.slint`, `KeyValue` rows are used to display Mode, Data Directory, and Database path inside a single-column `VerticalLayout` with `width: 100%`.
  - Because there are no competing horizontal sibling columns, the row occupies the full parent width. `k` takes its 150px, and `v` expands across the remainder of the 100% width via `horizontal-stretch: 1;`. Setting `preferred-width: 0px;` does not constrain expansion in single-column layouts. The About view renders identically and is not adversely affected.
- **Verdict: PASS.**

---

### Gate (e): Independent Worktree Verification — PASS
**Requirement:** In `C:\projects\UDM-uireview`, `cargo build --release -p udm-gui --locked --offline` exits 0, and `cargo test --workspace --locked --offline` exits 0.

**Verification & Evidence:**
- **Release GUI Build:**
  - Command: `cargo build --release -p udm-gui --locked --offline`
  - Result: Exit code 0.
  - Build timing: `Finished release profile [optimized] target(s) in 5m 45s`.
- **Full Workspace Test Suite:**
  - Command: `cargo test --workspace --locked --offline`
  - Result: Exit code 0.
  - Detailed suite breakdown:
    - `udm-cli`: 0 tests (pass)
    - `udm-gui`: 2 passed, 0 failed
    - `usagi` (unit): 3 passed, 0 failed
    - `usagi` (tests): 124 passed, 0 failed, 1 ignored (`loopback_dual_range_split_and_assemble`)
    - `usagi` (doc tests): 0 tests (pass)
    - `h3_instrumentation`: 12 passed, 0 failed (21.57s)
    - `integrity_boundaries`: 9 passed, 0 failed (2.60s)
    - `live_worker_chains`: 13 passed, 0 failed (0.63s)
    - `no_telemetry`: 3 passed, 0 failed (0.14s)
    - `regression_integrity`: 6 passed, 0 failed (4.22s)
    - `representation_gates`: 18 passed, 0 failed (8.54s)
    - `state_matrix`: 10 passed, 0 failed (2.32s)
    - All other integration harnesses: 30 passed, 0 failed
    - Total: **230 passed, 0 failed, 1 ignored**.
- **Verdict: PASS.**

---

### Gate (f): Evidence Consistency — PASS / NOT RUN (Visual Component)
**Requirement:** The READY note entry describes the same change the diff shows, and its screenshot claims are consistent with the code read; the screenshots themselves live in the coordinator workspace, so mark any purely visual claim you cannot independently confirm as NOT RUN rather than PASS.

**Verification & Evidence:**
- **Diff vs. READY Note Consistency (PASS):**
  - The READY note in `note_for_agents.md` on branch `garen/ui-text-fixes` documents:
    - Status column font-metric probes (EN "Contacting server", VI "Đang kết nối máy chủ" + "100%" + 26px, floored at 120px/140px). Matches diff.
    - Added column probed against `"2026-11-09 14:17"` with 104px floor. Matches diff.
    - Detail timestamps split into three `KeyValue` rows. Matches diff.
    - `widgets.slint` `KeyValue` `preferred-width: 0px` fix. Matches diff.
- **Code vs. Screenshot Claim Consistency (PASS):**
  - Claim: "Downloading" + percent fully visible at ~1100px. Probed status width (~151px) provides ample clearance for `"Downloading"` (~68px) and `"100%"` (~30px). Consistent with code.
  - Claim: Detail panel displays separate rows with full timestamps and restored right-column values (Speed/Segments/Transport). Directly explained by `preferred-width: 0px` and stretch balancing. Consistent with code.
  - Claim: About view unchanged. Consistent with single-column layout behavior.
- **Direct Visual Screenshot Confirmation (NOT RUN):**
  - Visual artifacts referenced (`rdp-shots/uiqa-6-downloading.png`, `uiqa-9-detail3.png`, `uiqa-12-vi-max.png`, `uiqa-14-en-narrow.png`) reside in the coordinator workspace on `garen-pc` and are not present in this independent QA review clone/worktree.
  - Per review instructions ("mark any purely visual claim you cannot independently confirm as NOT RUN rather than PASS"), direct visual inspection of coordinator screenshots is formally marked **NOT RUN**.
- **Verdict: PASS (Evidence & Code Consistency: PASS / Direct Visual Inspection: NOT RUN).**

---

## 3. Findings & Observations

| ID | Gate | Area | Description | Severity | Status |
|:---|:---:|:---|:---|:---:|:---:|
| F-01 | (a) | Scope | Strictly confined to 3 Slint UI files + `note_for_agents.md`; zero Rust or test changes | Informational | Verified |
| F-02 | (b) | Layout | Probed status column prevents label truncation while preserving floors | Informational | Verified |
| F-03 | (c) | Detail Pane | Created, Started, Finished split into clean individual rows | Informational | Verified |
| F-04 | (d) | Layout Engine | `preferred-width: 0px` resolves sibling column collapse in `HorizontalLayout` | Informational | Verified |
| F-05 | (e) | Build & Tests | GUI release build exit 0; 230/230 workspace tests pass exit 0 | Informational | Verified |
| F-06 | (f) | Visual Evidence | Screenshots reside on coordinator host; visual inspection marked NOT RUN per protocol | Note | Policy Compliance |

---

## 4. Final Review Verdict & Disposition

- **Gate (a) Scope:** PASS
- **Gate (b) Status Column:** PASS
- **Gate (c) Detail Timestamps:** PASS
- **Gate (d) KeyValue Root Cause:** PASS
- **Gate (e) Independent Verification:** PASS
- **Gate (f) Evidence Consistency:** PASS (Direct Visual Inspection: NOT RUN)

**Overall Verdict: PASS (5 PASS, 1 NOT RUN on visual inspection, 0 FAIL).**  
Branch `garen/ui-text-fixes` at ready head `6515a78` successfully resolves the owner-reported UI text truncation defects without engine or test regressions. The package is cleared for owner merge decision. Branch left unmerged; no push performed.
