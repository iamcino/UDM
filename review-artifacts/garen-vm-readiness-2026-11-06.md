# Garen VM readiness — G0 report (2026-11-06)

Writer: Garen. Scope: G0 from `review-artifacts/garen-windows-vm-preflight-2026-11-05.md` —
prove the Windows VM environment with executed evidence, no repo source changes.

## Baseline

- Repo baseline: `main` @ `491cde5262b98d039f11e44288b8c3185cd710c0` (expanded dispatch commit).
- Acquisition: the VM holds no GitHub credentials and Garen's own environment has no git
  remote auth for this private repo, so the tree was taken as the GitHub ZIP archive of
  `main`, SHA-256 `add21c2817a1120a6e90dc8e313ea45835c7caac6eff080afa0137576511f3b3`,
  hash re-verified after transfer to the VM, extracted to `C:\work\udm-main`.
  No credentials in any log. No U1 local branch assumed or present (U1 `0a41cca`
  remains local-only on Darius's machine, per dispatch).

## Machine (all values executed/collected on the VM)

- Windows 11 Pro, build 26300.9457; 8 vCPU (Xeon E-2286M); 31.9 GB RAM;
  C: 198.9 GB total, ~153 GB free at check time.
- Access: SSH (OpenSSH for Windows) over the owner's self-hosted NetBird mesh;
  account `Garen`, administrative (`net session` succeeds).
- Display: Red Hat VirtIO GPU DOD controller + Microsoft Remote Display Adapter;
  current resolution 1280x800. DPI scaling: NOT RUN (no interactive desktop session used).

## Toolchain (executed, not merely present)

- git 2.56.0.windows.4; rustc/cargo 1.99.1; host `x86_64-pc-windows-msvc`;
  workspace `rust-version = "1.92"` satisfied; Slint locked at **1.18.1** (`Cargo.lock`).
- Visual Studio 2022 Build Tools with VCTools workload, MSVC 14.44.35207 —
  installed by Garen via winget during this G0 (the earlier background install had
  never completed; no Visual Studio directory existed). Verified by
  `vswhere -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64` and by the
  successful MSVC link of the full workspace below.
- NSIS present: `makensis.exe` under `C:\Program Files (x86)\NSIS` (not on PATH).
- Inno Setup **6.7.4** installed by Garen during this G0 (official jrsoftware
  GitHub release, silent install); `ISCC.exe` verified present. (7.1.1 exists;
  6.x chosen deliberately — revisit at G7.)
- Signing: no certificates imported, nothing self-signed, per preflight rules.

## Baseline verification (commands + exit codes, logs kept on the VM)

- `cargo test --workspace` (run via Task Scheduler batch, log `C:\work\cargo-test.log`):
  **exit 0**. Suite totals: 55 + 1 + 9 + 3 + 6 + 2 = **76 passed, 0 failed**
  (remaining suites have 0 tests). Matches Darius's Phase 3 count of 76/76.
- `cargo build --workspace --release` (log `C:\work\cargo-build-release.log`):
  **exit 0**. Artifacts: `target\release\udm.exe` 23,353,344 bytes,
  SHA-256 `CFB39206C981311F9EDF44AB5D9B21CA1D9219EF09B4FD1EA5212794D89A9FD6`;
  `udm-cli.exe` 8,961,536 bytes. Debug test profile + release profile are the
  two build modes run. No `.slint` files were modified; no regeneration needed.
- Noted, not fixed (preflight forbids environment-driven source fixes): Slint
  compile warnings from the downloads view around line 542
  (`max(scroll.viewport-width, root.table-width)`).

## Network and browsers

- LAN IPv4 172.16.1.21; global IPv6 present (2001:ee0:…), so the VM itself is
  dual-stack; NetBird 10.47.45.21 / fd10:47:32::3caa. Dependency download from
  crates.io worked from the VM during the builds.
- WAN UDP/QUIC/HTTP/3 throughput: **NOT RUN** — no claim made (relay/loopback
  evidence is not WAN evidence, per preflight).
- Microsoft Edge 156.0.4314.58 present (Chromium engine; owner approved Edge in
  place of Chrome for engine purposes). Chrome not installed.
- Firefox **159.0.1** installed by the owner on 2026-11-06; version verified by Garen.
- No browser extensions installed, no certificates imported, no adapter/route/
  proxy/firewall changes made.

## NOT RUN

- Native GUI launch, screenshots, keyboard/mouse interaction: SSH-only session;
  no desktop interaction performed and none claimed. GUI visual QA remains
  Darius's gate (or an owner RDP session).
- Installer/portable smoke: belongs to the Release Gate QA with a clean
  snapshot/user — separate gate, unchanged.

## Incidents during G0 (for the record)

- Garen-side NetBird client state had been lost in an agent-VM replacement
  (a single-use setup key was burned). Owner issued a fresh key; Garen rejoined
  and now keeps a durable peer-identity backup, a restore script and a watchdog
  on his side so this cannot recur silently.
- First remote `cargo test` launch via SSH `Start-Process` failed silently
  (quoting); re-run via a Task Scheduler batch file, which is the method used
  for both verification builds above.

## Remaining risks / next

- G0 environment: READY for build/test work. GUI evidence is the one gap and
  stays with Darius/owner desktop access.
- G1 is still blocked on the accessible U1 baseline handover (Codex/Darius),
  unchanged by G0. Next writer: Codex/Darius for that handover; Garen proceeds
  to G1 immediately once the baseline lands on GitHub.
