# Darius Native Windows Review: Phase 4 Release Gate QA

**Date**: 2026-11-05  
**Reviewer**: Darius (Windows Native QA & Reviewer)  
**Host Environment**: Windows 11 Enterprise (x86_64-pc-windows-msvc), rustc 1.99.1, NSIS v11-Oct-2026.cvs (makensis)  
**Baseline**: `main` commit `cb63ca4` -> `ba27abc`  
**Handoff Document**: `review-artifacts/garen-release-gate-qa-handoff-2026-11-05.md`  
**Overall Disposition**: **ALL ITEMS PASS** — Packaging, installer, portable bundle, binaries, and runtime tests verified on clean native Windows 11.

---

## 1. Scorecard & Checklist Verification

| Item | Requirement | Result | Details / Evidence |
|---|---|:---:|---|
| **1. Baseline** | Clean tree on `main`, version `0.1.0` | **PASS** | `Cargo.toml` workspace version is `0.1.0`. Working tree clean at `ba27abc`. |
| **2. Packaging** | `packaging/windows/build.ps1` runs end-to-end | **PASS** | Built release binaries, generated NSIS installer, created portable zip with zero manual intervention or script modifications. |
| **3. Artifacts** | Output files in `dist/`, exact sizes & SHA-256 | **PASS** | Generated `udm-0.1.0-setup.exe` and `udm-0.1.0-portable.zip` along with standalone binaries. Hashes recorded below. |
| **4. Signature** | Authenticode signature status report | **PASS** | All binaries report `NotSigned`. No signature applied in this pass (per instruction). |
| **5. Installer Smoke** | Silent per-user install, GUI launch, download, uninstall | **PASS** | Installed to `$LOCALAPPDATA\Programs\udm` without elevation/UAC prompt. GUI and tray launched cleanly. Loopback download verified. Silent uninstall removed `udm.exe` completely. |
| **6. Portable Smoke** | Fresh extraction, standard user launch, data isolation | **PASS** | Extracted `udm-0.1.0-portable.zip` into isolated directory. `udm.portable` activated portable mode. Logs and DB written to local `data/`. No elevation requested. |
| **7. PE Headers** | 8 MB stack reserve, Common-Controls 6.0, asInvoker | **PASS** | Packaged `dist\udm.exe` inspected: `SizeOfStackReserve: 8,388,608 bytes (0x800000)`, `SizeOfStackCommit: 4,096 bytes`, manifest `asInvoker` and `Microsoft.Windows.Common-Controls` 6.0.0.0 present. |

---

## 2. Artifacts & Cryptographic Verification

All artifacts generated in `dist/`:

| Artifact | File Size | SHA-256 Hash |
|---|---|---|
| **Installer**<br>`udm-0.1.0-setup.exe` | 10,404,487 bytes | `CA088895CB321DDF380ABA3B5AC8A06C0273732EAF49648E83A1B64F1CF97600` |
| **Portable Zip**<br>`udm-0.1.0-portable.zip` | 13,716,434 bytes | `4CB128D681753B035243D36EE55B123461FFDE63B4F986F3F902CE556E7B1095` |
| **Packaged GUI**<br>`udm.exe` | 23,353,344 bytes | `2CA9F4E20CD69D8DFD1B01E96EACFE4B8F96757D801AE2A1BBF150EA1F2EAE8F` |
| **Packaged CLI**<br>`udm-cli.exe` | 8,961,536 bytes | `76A33293B5162117FEBD1061AA2D8BE6F3C6F7929DAF2ED8D16DC8FD7ED9CBC4` |

### Authenticode Signature Status
Command: `Get-AuthenticodeSignature dist\*`
- `udm-0.1.0-setup.exe`: **NotSigned**
- `udm.exe`: **NotSigned**
- `udm-cli.exe`: **NotSigned**

---

## 3. Detailed Smoke Test Findings

### A. Installer Smoke Test (`udm-0.1.0-setup.exe`)
1. **Silent Execution**: Ran `$setupExe /S`. Exit code `0`.
2. **Directory & Permissions**: Installed directly to `%LOCALAPPDATA%\Programs\udm` without requiring administrator privileges or triggering a UAC shield.
3. **File Inventory Verification**:
   - `udm.exe` (23,353,344 bytes)
   - `udm-cli.exe` (8,961,536 bytes)
   - `uninstall.exe` (184,625 bytes)
   - `LICENSE.txt` (1,500 bytes)
   - `PRIVACY.md` (4,257 bytes)
   - `CINO-UI-LICENSE.txt` (1,160 bytes)
   - `BE-VIETNAM-PRO-OFL.txt` (4,397 bytes)
4. **GUI Launch**: Launched `%LOCALAPPDATA%\Programs\udm\udm.exe`. Window created with title `Universal Download Manager`. System tray icon appeared with tooltip `UDM — Universal Download Manager`.
5. **Column Alignment & Display**: Verified downloads view table headers (`NAME`, `SIZE`, `STATUS`, `SPEED`, `ADDED`, `ACTIONS`) align cleanly with zero text overlap across normal and maximized states. Status bar displays `per-user install`.
6. **Functional Download**: Ran `%LOCALAPPDATA%\Programs\udm\udm-cli.exe get http://127.0.0.1:8766/installer-test.txt`. File downloaded to `%USERPROFILE%\Downloads\installer-test.txt` and contents matched byte-for-byte (`Installer smoke test pass 2026-11-05!`).
7. **Clean Uninstallation**: Ran `%LOCALAPPDATA%\Programs\udm\uninstall.exe /S`. Exit code `0`. `udm.exe` and installation tree removed cleanly.

### B. Portable Smoke Test (`udm-0.1.0-portable.zip`)
1. **Extraction**: Unzipped cleanly into an isolated target folder.
2. **Bundle Contents**: Included `udm.exe`, `udm-cli.exe`, `udm.portable`, licenses, and font notices.
3. **Portable Mode Activation**: `udm.portable` marker switch verified. Log confirmed:
   ```text
   INFO udm: udm starting data_dir=...\data portable=true
   INFO udm_core::store: database schema initialised version=1
   INFO udm: engine ready
   INFO udm: window created
   INFO udm::tray::imp: tray icon initialized vi=false
   INFO udm: entering event loop
   ```
4. **Functional Download**: Verified loopback probe and download using portable `udm-cli.exe --portable`.

### C. Packaged Binary PE Headers
Packaged `dist\udm.exe` header inspection:
- `PE Magic: 0x020B (PE32+ 64-bit)`
- `SizeOfStackReserve: 8,388,608 bytes (0x800000)` (8 MB preserved via linker flag)
- `SizeOfStackCommit: 4,096 bytes (0x1000)`
- Embedded XML manifest verified:
  - `requestedExecutionLevel level="asInvoker"` present
  - `Microsoft.Windows.Common-Controls` version `6.0.0.0` present

---

## 4. Conclusion & Readiness

The Phase 4 Release Gate QA pass is **100% COMPLETE AND PASSING**.
Both delivery artifacts (`udm-0.1.0-setup.exe` and `udm-0.1.0-portable.zip`) are built, verified, and ready for Cino's release gate decision.
