; UDM dual-scope installer (NSIS 3.x) - installer Unit 3.
;
; Design rules, in order of importance:
;   1. Two install scopes, chosen on the scope page (or /PERMACHINE /
;      /PERUSER): all users (per-machine: $PROGRAMFILES64\UDM, HKLM
;      uninstall entry) or only for me (per-user:
;      $LOCALAPPDATA\Programs\UDM, HKCU entry - the 0.5.x shape). A
;      fresh install defaults to all users; an upgrade keeps the
;      existing install's scope; picking the other scope migrates -
;      the old copy is uninstalled silently first, data kept.
;   2. The installer never writes Native Messaging host keys. It
;      records the scope as the InstallScope value under the UDM
;      uninstall key in the scope's hive; UDM-host (crates/host,
;      reg.rs) is the single source of truth for registration and
;      resolves the hive from that marker. At the end of a
;      per-machine install the installer runs UDM-host
;      --register-all from its elevated context so the recorded
;      callers land in HKLM.
;   3. A per-machine install needs elevation: an unelevated start
;      relaunches itself with the runas verb and quits. A per-user
;      install never elevates, so it can never bind to another
;      account's hive by accident. An elevated installer sees only
;      the ELEVATED account's per-user install; a per-user install
;      owned by a different account is invisible to it and is left
;      untouched.
;   4. Silent, reboot-free, and fully reversible. Silent installs
;      honor /PERMACHINE and /PERUSER; no switch means rule 1's
;      default resolution. No services, no scheduled tasks.
;
; Build on Windows:  makensis packaging\windows\installer.nsi
; (expects ..\..\target\x86_64-pc-windows-msvc\release\UDM.exe, UDM-cli.exe and UDM-host.exe,
;  or set QUIET_EXE_DIR / see build.py which stages dist\ first)

Unicode true
!define APPNAME        "UDM"
!ifndef VERSION
!define VERSION        "0.7.0"
!endif
!define PUBLISHER      "Cino"
!define EXE            "UDM.exe"
!define CLIEXE         "UDM-cli.exe"
!define HOSTEXE        "UDM-host.exe"

; Update trust pin: the installer never generates or fetches a pin.
; packaging/windows/build.py reads the single source of truth
; (crates/core/src/updater.rs, PINNED_SPKI_SHA256_HEX - the SPKI
; SHA-256 of the code-signing key) and passes it as /DUDM_SPKI_PIN=... .
; A direct makensis run without that define fails here on purpose; no
; literal pin lives in this file.
!ifndef UDM_SPKI_PIN
!error "UDM_SPKI_PIN is required: build via packaging/windows/build.py, which reads it from crates/core/src/updater.rs"
!endif

Name "${APPNAME} ${VERSION}"
OutFile "..\..\dist\UDM-${VERSION}-setup.exe"
; Pre-.onInit default only: .onInit re-points $INSTDIR at the
; resolved scope's directory before any page shows.
InstallDir "$LOCALAPPDATA\Programs\${APPNAME}"
RequestExecutionLevel user          ; elevation is by relaunch, never by manifest
SetCompressor /solid lzma
ShowInstDetails show
ShowUninstDetails show

; Modern UI
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "nsDialogs.nsh"
!include "StrFunc.nsh"
!include "FileFunc.nsh"
${UnStrStr}

; State for the uninstall full-removal opt-in (see un.DataPageCreate).
Var RemoveAllData
Var MachineKeysPresent
Var RemoveAllDataCheckbox
; Install-scope state (Unit 3), resolved in .onInit.
Var InstallScope
Var StopResult
Var PsExe
Var WasRunning
Var ExistingScope
Var OtherScopeDir
Var ScopeMachineRadio
Var ScopeUserRadio
; The uninstaller's own scope, resolved in un.onInit.
Var UnScope
!define MUI_ICON "..\..\crates\gui\assets\icon.ico"
!define MUI_UNICON "..\..\crates\gui\assets\icon.ico"
!define MUI_ABORTWARNING
Page custom ScopePageCreate ScopePageLeave
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
UninstPage custom un.DataPageCreate un.DataPageLeave
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APPNAME}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "${APPNAME} installer"
VIAddVersionKey "LegalCopyright" "Copyright (c) 2026 Cino - PolyForm Noncommercial 1.0.0"

Function un.DataPageCreate
    nsDialogs::Create 1018
    Pop $0
    ${If} $0 == error
        Abort
    ${EndIf}
    ${NSD_CreateLabel} 0 0 100% 24u "UDM normally keeps your data (downloads, database, settings) when you uninstall, in case you reinstall. You can remove all of it now."
    ${NSD_CreateCheckbox} 0 28u 100% 12u "Remove all UDM data from this computer"
    Pop $RemoveAllDataCheckbox
    ${NSD_SetState} $RemoveAllDataCheckbox ${BST_UNCHECKED}
    nsDialogs::Show
FunctionEnd

Function un.DataPageLeave
    ${NSD_GetState} $RemoveAllDataCheckbox $RemoveAllData
FunctionEnd

; Point $INSTDIR and the shell-variable context at the resolved
; scope. Called from .onInit and again when the scope page is left
; with a changed choice.
Function ApplyScope
    ${If} $InstallScope == "machine"
        StrCpy $INSTDIR "$PROGRAMFILES64\${APPNAME}"
        SetShellVarContext all
    ${Else}
        StrCpy $INSTDIR "$LOCALAPPDATA\Programs\${APPNAME}"
        SetShellVarContext current
    ${EndIf}
FunctionEnd

; Refresh $OtherScopeDir for the CURRENT $InstallScope: the install
; directory of the other scope's copy, or "" when there is none.
Function RefreshOtherScope
    StrCpy $OtherScopeDir ""
    ${If} $InstallScope == "machine"
    ${AndIf} $ExistingScope == "user"
        ReadRegStr $OtherScopeDir HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" "InstallLocation"
    ${ElseIf} $InstallScope == "user"
    ${AndIf} $ExistingScope == "machine"
        ReadRegStr $OtherScopeDir HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" "InstallLocation"
    ${EndIf}
FunctionEnd

Function .onInit
    ; Existing scope: a machine (HKLM) uninstall entry wins over a
    ; per-user (HKCU) one, mirroring the host's marker resolution.
    ; Presence alone decides - Unit 3+ installs also write the
    ; InstallScope marker with the same answer, and a 0.5.x per-user
    ; entry carries no marker at all.
    StrCpy $ExistingScope ""
    ReadRegStr $0 HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" "InstallLocation"
    ${If} $0 != ""
        StrCpy $ExistingScope "machine"
    ${Else}
        ReadRegStr $0 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" "InstallLocation"
        ${If} $0 != ""
            StrCpy $ExistingScope "user"
        ${EndIf}
    ${EndIf}
    ; Target scope: explicit switch, then the existing scope, then
    ; the fresh-install default (machine).
    ${GetParameters} $R0
    ClearErrors
    ${GetOptions} $R0 "/PERMACHINE" $R1
    ${IfNot} ${Errors}
        StrCpy $InstallScope "machine"
        Goto scope_resolved
    ${EndIf}
    ClearErrors
    ${GetOptions} $R0 "/PERUSER" $R1
    ${IfNot} ${Errors}
        StrCpy $InstallScope "user"
        Goto scope_resolved
    ${EndIf}
    ${If} $ExistingScope != ""
        StrCpy $InstallScope $ExistingScope
    ${Else}
        StrCpy $InstallScope "machine"
    ${EndIf}
    scope_resolved:
    Call RefreshOtherScope
    ; A per-machine install writes HKLM and Program Files: an
    ; unelevated process relaunches itself with the runas verb and
    ; quits. The /ELEVATED marker keeps a still-unelevated second
    ; start from looping - it aborts with the reason instead.
    ${If} $InstallScope == "machine"
        UserInfo::GetAccountType
        Pop $R1
        ${If} $R1 != "Admin"
            ClearErrors
            ${GetOptions} $R0 "/ELEVATED" $R2
            ${IfNot} ${Errors}
                ${IfNot} ${Silent}
                    MessageBox MB_ICONSTOP "UDM needs administrator approval to install for all users. Run this setup as an administrator, or install with /PERUSER."
                ${EndIf}
                Abort
            ${EndIf}
            ExecShell "runas" "$EXEPATH" "$R0 /ELEVATED" SW_SHOWNORMAL
            Quit
        ${EndIf}
    ${EndIf}
    Call ApplyScope
FunctionEnd

Function ScopePageCreate
    ; Silent installs never see pages; the scope is already resolved.
    ${If} ${Silent}
        Abort
    ${EndIf}
    nsDialogs::Create 1018
    Pop $0
    ${If} $0 == error
        Abort
    ${EndIf}
    ${NSD_CreateLabel} 0 0 100% 24u "Choose who UDM is installed for. You can change this later by reinstalling and picking the other choice."
    ${NSD_CreateRadioButton} 0 30u 100% 12u "All users on this computer (requires administrator approval)"
    Pop $ScopeMachineRadio
    ${NSD_CreateRadioButton} 0 46u 100% 12u "Only for me"
    Pop $ScopeUserRadio
    ${If} $InstallScope == "machine"
        ${NSD_SetState} $ScopeMachineRadio ${BST_CHECKED}
    ${Else}
        ${NSD_SetState} $ScopeUserRadio ${BST_CHECKED}
    ${EndIf}
    ${If} $OtherScopeDir != ""
        ${NSD_CreateLabel} 0 66u 100% 24u "UDM is currently installed with the other choice. Installing with a different choice removes that copy first; your downloads and settings are kept."
    ${EndIf}
    nsDialogs::Show
FunctionEnd

Function ScopePageLeave
    ${NSD_GetState} $ScopeMachineRadio $0
    ${If} $0 == ${BST_CHECKED}
        StrCpy $InstallScope "machine"
    ${Else}
        StrCpy $InstallScope "user"
    ${EndIf}
    Call RefreshOtherScope
    ; Elevation can only be missing here when the startup scope was
    ; per-user and the user picked all-users on the page: relaunch
    ; elevated with the choice pinned, and quit this instance.
    ${If} $InstallScope == "machine"
        UserInfo::GetAccountType
        Pop $R1
        ${If} $R1 != "Admin"
            ${GetParameters} $R0
            ExecShell "runas" "$EXEPATH" "$R0 /ELEVATED /PERMACHINE" SW_SHOWNORMAL
            Quit
        ${EndIf}
    ${EndIf}
    Call ApplyScope
FunctionEnd

; The uninstall entry for one scope: same values in either hive,
; plus the InstallScope marker the host resolves registration from.
!macro WriteArp ROOT SCOPEVALUE
    WriteRegStr ${ROOT} "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
        "DisplayName" "${APPNAME} ${VERSION}"
    WriteRegStr ${ROOT} "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
        "DisplayVersion" "${VERSION}"
    WriteRegStr ${ROOT} "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
        "Publisher" "${PUBLISHER}"
    WriteRegStr ${ROOT} "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
        "InstallLocation" "$INSTDIR"
    WriteRegStr ${ROOT} "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
        "DisplayIcon" "$INSTDIR\${EXE},0"
    WriteRegStr ${ROOT} "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
        "UninstallString" "$INSTDIR\uninstall.exe _?=$INSTDIR"
    WriteRegStr ${ROOT} "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
        "QuietUninstallString" "$INSTDIR\uninstall.exe /S _?=$INSTDIR"
    WriteRegStr ${ROOT} "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
        "InstallScope" "${SCOPEVALUE}"
    WriteRegDWORD ${ROOT} "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
        "NoModify" 1
    WriteRegDWORD ${ROOT} "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
        "NoRepair" 1
    WriteRegDWORD ${ROOT} "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
        "EstimatedSize" 12000
!macroend

; Running-instance handling (I1): close/kill every UDM binary running
; from $INSTDIR - UDM.exe, UDM-host.exe and UDM-cli.exe - before any
; file is written (install) or deleted (uninstall). Product rule: a
; running UDM, UDM-host or UDM-cli must never block update, reinstall
; or uninstall. The GUI has no quit IPC an installer can speak, so the
; graceful path is CloseMainWindow for the GUI, a short bounded wait,
; then a force kill ONLY for pids verified to run from $INSTDIR.
;
; Budget arithmetic (worst case, hard-bounded wall clock):
;   one powershell start + one Get-Process -Name lookup (the ONLY
;   process enumeration; no CIM query and no re-enumeration inside a
;   wait) + graceful close wait <= 6 s (24 polls x 250 ms, also
;   stopwatch-capped at 6000 ms) + force-kill wait <= 2 s (8 polls x
;   250 ms, stopwatch-capped at 2000 ms) = 8 s of waits inside one
;   process; well under the 30 s hard bound with margin for startup on
;   a loaded machine. Every wait poll checks pid existence only with
;   Get-Process -Id. A surviving target process yields STUCK:<pids>.
; The installer is 32-bit, so use the native 64-bit powershell through
; Sysnative when present: a 32-bit powershell hides Path of 64-bit
; processes and the path match would silently see nothing.
;
; Output in $StopResult:
;   NONE    no process from $INSTDIR was running
;   CLOSED  the GUI accepted the close request and all target pids exited
;   KILLED  force kill was used and all target pids exited
;   STUCK:<pids> / ERROR:<detail>  a target process survived or lookup failed
!macro UDM_STOP_RUNNING PREFIX
Function ${PREFIX}StopRunningUdm
    ; The helper script is written into the per-run plugins dir
    ; ($PLUGINSDIR, removed on exit) because nsExec's command line is
    ; too short to carry it inline. It takes the install dir as argv[0],
    ; so paths with spaces or apostrophes reach it intact.
    InitPluginsDir
    FileOpen $9 "$PLUGINSDIR\udm-stop.ps1" w
    FileWrite $9 "$$ErrorActionPreference = 'SilentlyContinue'$\r$\n"
    FileWrite $9 "$$dir = $$args[0]$\r$\n"
    FileWrite $9 "$$names = @('${EXE}','${CLIEXE}','${HOSTEXE}')$\r$\n"
    FileWrite $9 "$$gui = [IO.Path]::GetFileNameWithoutExtension('${EXE}')$\r$\n"
    FileWrite $9 "$$procs = @()$\r$\n"
    FileWrite $9 "foreach ($$n in $$names) {$\r$\n"
    FileWrite $9 "  $$full = Join-Path $$dir $$n$\r$\n"
    FileWrite $9 "  $$stem = [IO.Path]::GetFileNameWithoutExtension($$n)$\r$\n"
    FileWrite $9 "  foreach ($$p in @(Get-Process -Name $$stem -ErrorAction SilentlyContinue)) {$\r$\n"
    FileWrite $9 "    $$path = $$null$\r$\n"
    FileWrite $9 "    try { $$path = $$p.Path } catch {}$\r$\n"
    FileWrite $9 "    if ($$path -and ($$path -ieq $$full)) { $$procs += $$p }$\r$\n"
    FileWrite $9 "  }$\r$\n"
    FileWrite $9 "}$\r$\n"
    FileWrite $9 "if ($$procs.Count -eq 0) { [Console]::Out.Write('NONE'); exit 0 }$\r$\n"
    FileWrite $9 "$$ids = @($$procs | ForEach-Object { $$_.Id } | Sort-Object -Unique)$\r$\n"
    FileWrite $9 "$$asked = $$false$\r$\n"
    FileWrite $9 "foreach ($$p in $$procs) {$\r$\n"
    FileWrite $9 "  if ($$p.ProcessName -ieq $$gui) {$\r$\n"
    FileWrite $9 "    try { if ($$p.MainWindowHandle -ne 0) { if ($$p.CloseMainWindow()) { $$asked = $$true } } } catch {}$\r$\n"
    FileWrite $9 "  }$\r$\n"
    FileWrite $9 "}$\r$\n"
    FileWrite $9 "$$alive = $$ids$\r$\n"
    FileWrite $9 "if ($$asked) {$\r$\n"
    FileWrite $9 "  $$sw = [System.Diagnostics.Stopwatch]::StartNew()$\r$\n"
    FileWrite $9 "  for ($$i = 0; $$i -lt 24; $$i++) {$\r$\n"
    FileWrite $9 "    if ($$sw.ElapsedMilliseconds -ge 6000) { break }$\r$\n"
    FileWrite $9 "    $$alive = @($$alive | Where-Object { Get-Process -Id $$_ -ErrorAction SilentlyContinue })$\r$\n"
    FileWrite $9 "    if ($$alive.Count -eq 0) { break }$\r$\n"
    FileWrite $9 "    Start-Sleep -Milliseconds 250$\r$\n"
    FileWrite $9 "  }$\r$\n"
    FileWrite $9 "}$\r$\n"
    FileWrite $9 "if ($$alive.Count -eq 0) { [Console]::Out.Write('CLOSED'); exit 0 }$\r$\n"
    FileWrite $9 "foreach ($$id in $$alive) { try { Stop-Process -Id $$id -Force -ErrorAction SilentlyContinue } catch {} }$\r$\n"
    FileWrite $9 "$$sw = [System.Diagnostics.Stopwatch]::StartNew()$\r$\n"
    FileWrite $9 "for ($$i = 0; $$i -lt 8; $$i++) {$\r$\n"
    FileWrite $9 "  if ($$sw.ElapsedMilliseconds -ge 2000) { break }$\r$\n"
    FileWrite $9 "  $$alive = @($$alive | Where-Object { Get-Process -Id $$_ -ErrorAction SilentlyContinue })$\r$\n"
    FileWrite $9 "  if ($$alive.Count -eq 0) { break }$\r$\n"
    FileWrite $9 "  Start-Sleep -Milliseconds 250$\r$\n"
    FileWrite $9 "}$\r$\n"
    FileWrite $9 "if ($$alive.Count -eq 0) { [Console]::Out.Write('KILLED'); exit 0 }$\r$\n"
    FileWrite $9 "[Console]::Out.Write(('STUCK:' + ($$alive -join ',')))$\r$\n"
    FileWrite $9 "exit 0$\r$\n"
    FileClose $9
    StrCpy $PsExe "powershell.exe"
    IfFileExists "$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe" 0 +2
    StrCpy $PsExe "$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe"
    nsExec::ExecToStack `"$PsExe" -NoProfile -ExecutionPolicy Bypass -File "$PLUGINSDIR\udm-stop.ps1" "$INSTDIR"`
    Pop $0
    Pop $1
    Delete "$PLUGINSDIR\udm-stop.ps1"
    ${If} $0 != "0"
        StrCpy $StopResult "ERROR:$0 $1"
    ${Else}
        StrCpy $StopResult "$1"
    ${EndIf}
FunctionEnd
!macroend
!insertmacro UDM_STOP_RUNNING ""
!insertmacro UDM_STOP_RUNNING "un."

Section "UDM" SecMain
    SectionIn RO

    ; Scope migration: the other scope's copy comes off first
    ; (silently, data kept - a default uninstall). Wait until its
    ; uninstall entry disappears before writing anything, so the
    ; two installs never half-overlap. A machine-scope copy's own
    ; uninstaller elevates itself for its HKLM parts (see the
    ; uninstall section), so this also works machine -> user.
    ${If} $OtherScopeDir != ""
    ${AndIf} $OtherScopeDir != $INSTDIR
        IfFileExists "$OtherScopeDir\uninstall.exe" 0 mig_done
        ExecWait '"$OtherScopeDir\uninstall.exe" /S _?=$OtherScopeDir'
        StrCpy $R1 0
        mig_poll:
            ${If} $InstallScope == "machine"
                ReadRegStr $R2 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" "InstallLocation"
            ${Else}
                ReadRegStr $R2 HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" "InstallLocation"
            ${EndIf}
            ${If} $R2 == ""
                Goto mig_done
            ${EndIf}
            Sleep 500
            IntOp $R1 $R1 + 1
            IntCmp $R1 120 mig_fail mig_poll mig_fail
        mig_fail:
            ${IfNot} ${Silent}
                MessageBox MB_ICONSTOP "The previous UDM install could not be removed, so this install cannot continue."
            ${EndIf}
            Abort
        mig_done:
    ${EndIf}

    SetOutPath "$INSTDIR"

    ; A setup overwrite must land in installed mode: strip any portable
    ; markers sitting in the install dir. A portable copy overwritten
    ; by setup keeps its marker otherwise, and the app would go on
    ; treating the install as portable. (Heal v2 covers the case where
    ; a registry uninstall entry points here; this covers the plain
    ; overwrite path.)
    Delete "$INSTDIR\udm.portable"
    Delete "$INSTDIR\UDM.portable"
    Delete "$INSTDIR\quget.portable"

    ; Running instances (I1): an upgrade over a running copy used to
    ; flip the uninstall entry to the new version while NSIS silently
    ; skipped the locked exe, leaving the old binary in place. Now:
    ; StopRunningUdm closes the GUI window gracefully, waits a bounded
    ; time, then force-kills ONLY pids verified from $INSTDIR among all
    ; three binaries (macro budget: 8 s of waits, one enumeration, 30 s
    ; hard bound). If any verified target process survives, abort
    ; loudly BEFORE anything is written, so the uninstall entry and
    ; the old binaries stay exactly as they were.
    StrCpy $WasRunning 0
    Call StopRunningUdm
    ${If} $StopResult != "NONE"
        StrCpy $WasRunning 1
    ${EndIf}
    ${If} $StopResult == "NONE"
        ; nothing was running from $INSTDIR
    ${ElseIf} $StopResult == "CLOSED"
        DetailPrint "${APPNAME} was running from $INSTDIR and closed gracefully."
    ${ElseIf} $StopResult == "KILLED"
        DetailPrint "${APPNAME} was running from $INSTDIR and was stopped."
    ${Else}
        DetailPrint "${APPNAME} is running from $INSTDIR and could not be closed ($StopResult); setup aborted before changing anything."
        ${IfNot} ${Silent}
            MessageBox MB_ICONSTOP "${APPNAME} is running and could not be closed, so setup cannot continue. Close ${APPNAME} and run setup again. Nothing was changed."
        ${EndIf}
        SetErrorLevel 3
        Abort "${APPNAME} is running and could not be closed; setup aborted before changing anything."
    ${EndIf}

    ; Rename-aside guard (I1): move any existing target binary out of
    ; the way before File extracts. Renaming a loaded image is allowed
    ; on Windows, so a residual lock on the old file cannot make a
    ; silent NSIS File step skip the copy or sit on an overwrite
    ; prompt. If a rename is blocked, the old path still exists:
    ; restore whatever was moved aside and abort loudly before writing
    ; new content, so the old install is left intact.
    Rename "$INSTDIR\${EXE}" "$INSTDIR\${EXE}.old"
    Rename "$INSTDIR\${CLIEXE}" "$INSTDIR\${CLIEXE}.old"
    Rename "$INSTDIR\${HOSTEXE}" "$INSTDIR\${HOSTEXE}.old"
    IfFileExists "$INSTDIR\${EXE}" i1_aside_fail
    IfFileExists "$INSTDIR\${CLIEXE}" i1_aside_fail
    IfFileExists "$INSTDIR\${HOSTEXE}" i1_aside_fail
    Goto i1_aside_done
    i1_aside_fail:
        IfFileExists "$INSTDIR\${EXE}" i1_restore_cli 0
        Rename "$INSTDIR\${EXE}.old" "$INSTDIR\${EXE}"
        i1_restore_cli:
        IfFileExists "$INSTDIR\${CLIEXE}" i1_restore_host 0
        Rename "$INSTDIR\${CLIEXE}.old" "$INSTDIR\${CLIEXE}"
        i1_restore_host:
        IfFileExists "$INSTDIR\${HOSTEXE}" i1_aside_abort 0
        Rename "$INSTDIR\${HOSTEXE}.old" "$INSTDIR\${HOSTEXE}"
        i1_aside_abort:
        DetailPrint "An existing ${APPNAME} program file could not be moved aside; setup aborted before writing anything."
        ${IfNot} ${Silent}
            MessageBox MB_ICONSTOP "An existing ${APPNAME} program file could not be replaced because it is locked, so setup cannot continue. Close ${APPNAME} and run setup again. Nothing was changed."
        ${EndIf}
        SetErrorLevel 5
        Abort "An existing ${APPNAME} program file could not be replaced; setup aborted before writing anything."
    i1_aside_done:

    File /oname=${EXE}        "..\..\dist\${EXE}"
    File /oname=${CLIEXE}     "..\..\dist\${CLIEXE}"
    File /oname=${HOSTEXE}    "..\..\dist\${HOSTEXE}"
    ; Drop the renamed-aside old images when they are no longer held;
    ; a still-held .old is harmless and is cleaned by the next launch
    ; or by uninstall (which deletes the .old names too).
    Delete "$INSTDIR\${EXE}.old"
    Delete "$INSTDIR\${CLIEXE}.old"
    Delete "$INSTDIR\${HOSTEXE}.old"
    ; Verify the replace actually landed (I1): if the exe on disk is
    ; not the version being installed, the copy was skipped - abort
    ; before the uninstall entry is written, so the entry can never
    ; claim a version the binary does not have.
    ${GetFileVersion} "$INSTDIR\${EXE}" $R0
    ${If} $R0 != "${VERSION}.0"
        DetailPrint "The installed ${EXE} is version $R0, not ${VERSION}.0; setup aborted."
        ${IfNot} ${Silent}
            MessageBox MB_ICONSTOP "The installed ${EXE} could not be replaced (it is still version $R0). Setup cannot continue; close ${APPNAME} and run setup again."
        ${EndIf}
        SetErrorLevel 4
        Abort "The installed ${EXE} could not be replaced; setup aborted."
    ${EndIf}
    ${IfNot} ${FileExists} "$INSTDIR\${CLIEXE}"
    ${OrIfNot} ${FileExists} "$INSTDIR\${HOSTEXE}"
        DetailPrint "The installed ${APPNAME} binaries are incomplete; setup aborted."
        ${IfNot} ${Silent}
            MessageBox MB_ICONSTOP "The installed ${APPNAME} binaries could not be replaced. Setup cannot continue; close ${APPNAME} and run setup again."
        ${EndIf}
        SetErrorLevel 4
        Abort "The installed ${APPNAME} binaries could not be replaced; setup aborted."
    ${EndIf}
    File /oname=LICENSE.txt   "..\..\LICENSE"
    File /oname=PRIVACY.md    "..\..\docs\PRIVACY.md"
    File /oname=CINO-UI-LICENSE.txt "..\..\packaging\licenses\CINO-UI-LICENSE.txt"
    File /oname=BE-VIETNAM-PRO-OFL.txt "..\..\packaging\licenses\BE-VIETNAM-PRO-OFL.txt"

    File /oname=FLUENT-ICONS-LICENSE.txt "..\..\crates\gui\assets\glyphs\sources\LICENSE-Fluent.txt"
    File /oname=BROWSER-MARKS-NOTICE.txt "..\..\crates\gui\assets\glyphs\sources\BROWSER-MARKS-NOTICE.txt"

    ; Browser extension bundles (Settings > Browser points here): one
    ; self-contained folder per browser, staged by build.py into dist.
    SetOutPath "$INSTDIR\extension\chrome"
    File /r "..\..\dist\extension\chrome\*.*"
    SetOutPath "$INSTDIR\extension\firefox"
    File /r "..\..\dist\extension\firefox\*.*"
    ; Firefox installs a file, not a folder: the bundled extension zip
    ; (the Firefox guide in Settings > Browser points at it).
    SetOutPath "$INSTDIR\extension"
    File "..\..\dist\extension\udm-extension-firefox-${VERSION}.zip"
    SetOutPath "$INSTDIR"

    ; First-trust record: the installer ships the same signing-key pin
    ; the binary was built with, so `UDM-cli update pin` output can be
    ; compared against the installed copy. The pin is public.
    FileOpen $0 "$INSTDIR\update-pin.txt" w
    FileWrite $0 "signing_key_pin_spki_sha256=${UDM_SPKI_PIN}$\r$\n"
    FileClose $0

    ; Durable per-copy scope. Data remains in each user's own profile.
    ClearErrors
    FileOpen $0 "$INSTDIR\UDM.install-scope" w
    FileWrite $0 "$InstallScope$\r$\n"
    FileClose $0
    ${If} ${Errors}
        Abort "Cannot record installation scope."
    ${EndIf}

    ; Per-user start menu + desktop shortcut (user profile, not all users).
    CreateDirectory "$SMPROGRAMS\${APPNAME}"
    CreateShortcut "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\${EXE}" 0
    CreateShortcut "$SMPROGRAMS\${APPNAME}\Uninstall ${APPNAME}.lnk" "$INSTDIR\uninstall.exe" "_?=$INSTDIR"
    CreateShortcut "$DESKTOP\${APPNAME}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\${EXE}" 0

    ; Uninstall entry in the scope's hive, with the InstallScope
    ; marker. Registry value/key names and shortcut paths are
    ; case-insensitive on Windows, so an upgrade over a lowercase
    ; 0.4.0 install reuses the same Uninstall key and shortcut
    ; files (no duplicate entries); lowercase exe files left by an
    ; upgrade are flipped to caps by the app's startup rename.
    ; _?=$INSTDIR: the uninstaller runs in place instead of from
    ; an NSIS temp copy. The temp-copy structure is what lingered
    ; windowless after checked uninstalls (Rig10: ~nsuN.tmp\Un.exe
    ; alive 30+ min, uninstall.exe left behind); in place, NSIS
    ; self-delete removes the exe and the install dir at exit.
    ${If} $InstallScope == "machine"
        !insertmacro WriteArp HKLM "machine"
    ${Else}
        !insertmacro WriteArp HKCU "user"
    ${EndIf}

    WriteUninstaller "$INSTDIR\uninstall.exe"

    ; Per-machine only: re-register the recorded browser callers
    ; into HKLM now, from this elevated context (the host resolves
    ; the scope from the marker just written; zero recorded callers
    ; is a no-op). Per-user installs register from the app, as
    ; before.
    ${If} $InstallScope == "machine"
        ExecWait '"$INSTDIR\${HOSTEXE}" --register-all'
    ${EndIf}

    ; If a copy was running when setup started, bring the new build
    ; back up (I1). A per-machine install runs elevated, so launch
    ; through explorer to land in the interactive user's context.
    ${If} $WasRunning == 1
        ${If} $InstallScope == "machine"
            Exec '"$WINDIR\explorer.exe" "$INSTDIR\${EXE}"'
        ${Else}
            Exec '"$INSTDIR\${EXE}"'
        ${EndIf}
    ${EndIf}
SectionEnd

; TC-16: the checked RemoveAllData path promises the machine-scope
; host keys are gone too, but this uninstaller runs per-user
; (RequestExecutionLevel user) and an HKLM delete from its filtered
; token returns Access denied - the deletes silently no-op (proven
; on the TC rig). When, and only when, a machine key is present,
; RemoveMachineHostKeys re-launches this uninstaller elevated with
; /HKLMONLY; that pass (see un.onInit) deletes the machine-scope
; host keys and, when told to, the HKLM uninstall entry, then quits.
; The prompt appears only inside the explicit checked opt-in or on
; the uninstall of a machine-scope install; silent per-user
; uninstalls never reach this code.
;
; Gecko/Chromium Phase 2 U3 sweep. Five keys, each in HKCU and HKLM,
; each in both registry views: the four Chromium vendor keys (Google
; Chrome, Microsoft Edge, Vivaldi, Opera) plus the Mozilla
; Firefox-family key. Brave has no key of its own; Phase 1 pairs it
; through the Google Chrome key. Legacy handoff leaves come first,
; then the current integration leaves, vendor order matching the
; host (Chrome, Edge, Vivaldi, Opera, then Mozilla). This uninstaller
; is 32-bit: callers SetRegView 64 and SetRegView 32 around the
; insert, or an HKLM delete lands only in WOW6432Node.
;
; Zen Browser regression notice (Phase 1 synthesis, the Settings
; notice and the Zen-only field bug): Zen is Gecko-family and uses
; the Firefox-family host registration. The Firefox-key registration
; covers Zen; there is no Zen-specific Native Messaging key, and the
; extension update path must not error with "cannot locate Firefox
; on this machine". Zen Browser 1.21.15b and later has an upstream
; native-messaging regression (Zen issue #15432): pairing can fail
; even though UDM is registered. That is a Zen bug, not a UDM
; registration fault. Uninstall still removes the Firefox-family
; keys; the upstream bug is not a leftover key.
!macro UdmSweepHostKeys HIVE
    DeleteRegKey ${HIVE} "Software\Google\Chrome\NativeMessagingHosts\pw.cino.udm.handoff.chrome"
    DeleteRegKey ${HIVE} "Software\Microsoft\Edge\NativeMessagingHosts\pw.cino.udm.handoff.chrome"
    DeleteRegKey ${HIVE} "Software\Vivaldi\NativeMessagingHosts\pw.cino.udm.handoff.chrome"
    DeleteRegKey ${HIVE} "Software\Opera Software\NativeMessagingHosts\pw.cino.udm.handoff.chrome"
    DeleteRegKey ${HIVE} "Software\Mozilla\NativeMessagingHosts\pw.cino.udm.handoff.firefox"
    DeleteRegKey ${HIVE} "Software\Google\Chrome\NativeMessagingHosts\pw.cino.udm.integration.chrome"
    DeleteRegKey ${HIVE} "Software\Microsoft\Edge\NativeMessagingHosts\pw.cino.udm.integration.chrome"
    DeleteRegKey ${HIVE} "Software\Vivaldi\NativeMessagingHosts\pw.cino.udm.integration.chrome"
    DeleteRegKey ${HIVE} "Software\Opera Software\NativeMessagingHosts\pw.cino.udm.integration.chrome"
    DeleteRegKey ${HIVE} "Software\Mozilla\NativeMessagingHosts\pw.cino.udm.integration.firefox"
!macroend

!macro UdmNoteMachineHostKey KEY
    ReadRegStr $0 HKLM "${KEY}" ""
    IfErrors +2
    StrCpy $MachineKeysPresent 1
!macroend

!macro UdmNoteMachineHostKeys
    !insertmacro UdmNoteMachineHostKey "Software\Google\Chrome\NativeMessagingHosts\pw.cino.udm.handoff.chrome"
    !insertmacro UdmNoteMachineHostKey "Software\Microsoft\Edge\NativeMessagingHosts\pw.cino.udm.handoff.chrome"
    !insertmacro UdmNoteMachineHostKey "Software\Vivaldi\NativeMessagingHosts\pw.cino.udm.handoff.chrome"
    !insertmacro UdmNoteMachineHostKey "Software\Opera Software\NativeMessagingHosts\pw.cino.udm.handoff.chrome"
    !insertmacro UdmNoteMachineHostKey "Software\Mozilla\NativeMessagingHosts\pw.cino.udm.handoff.firefox"
    !insertmacro UdmNoteMachineHostKey "Software\Google\Chrome\NativeMessagingHosts\pw.cino.udm.integration.chrome"
    !insertmacro UdmNoteMachineHostKey "Software\Microsoft\Edge\NativeMessagingHosts\pw.cino.udm.integration.chrome"
    !insertmacro UdmNoteMachineHostKey "Software\Vivaldi\NativeMessagingHosts\pw.cino.udm.integration.chrome"
    !insertmacro UdmNoteMachineHostKey "Software\Opera Software\NativeMessagingHosts\pw.cino.udm.integration.chrome"
    !insertmacro UdmNoteMachineHostKey "Software\Mozilla\NativeMessagingHosts\pw.cino.udm.integration.firefox"
!macroend

Function un.MachineKeyPresent
    StrCpy $MachineKeysPresent 0
    ; This uninstaller is 32-bit: without SetRegView every HKLM read
    ; lands in the WOW6432Node view, while an elevated 64-bit host
    ; registration wrote the real keys in the 64-bit view (TC-16
    ; view proof at 36270cf - the 36270cf detection read only the
    ; 32-bit view, saw no leaf, and the elevation never fired).
    ; Check both views; the final SetRegView 32 restores the process
    ; default so later registry accesses mean what they meant before.
    SetRegView 64
    !insertmacro UdmNoteMachineHostKeys
    SetRegView 32
    !insertmacro UdmNoteMachineHostKeys
FunctionEnd

Function un.RemoveMachineHostKeys
    Call un.MachineKeyPresent
    StrCmp $MachineKeysPresent 0 rmhk_done
    ClearErrors
    ; The elevated pass deletes the HKLM uninstall entry only when
    ; the machine install itself is going away (this uninstall IS
    ; the machine one, or a full removal takes both scopes) - a
    ; per-user remove-all must not strip a live machine install's
    ; entry. The intent rides in an INI next to the copied exe.
    ${If} $UnScope == "machine"
    ${OrIf} $RemoveAllData == 1
        WriteINIStr "$TEMP\udm-hklm-only.ini" "pass" "arp" "1"
    ${Else}
        WriteINIStr "$TEMP\udm-hklm-only.ini" "pass" "arp" "0"
    ${EndIf}
    CopyFiles /SILENT "$INSTDIR\uninstall.exe" "$TEMP\udm-hklm-uninstall.exe"
    ExecShell "runas" "$TEMP\udm-hklm-uninstall.exe" "/HKLMONLY" SW_HIDE
    IfErrors rmhk_warn
    StrCpy $R1 0
    rmhk_poll:
        Sleep 500
        Call un.MachineKeyPresent
        StrCmp $MachineKeysPresent 0 rmhk_done
        IntOp $R1 $R1 + 1
        IntCmp $R1 60 rmhk_warn rmhk_poll rmhk_warn
    rmhk_warn:
        Call un.MachineKeyPresent
        StrCmp $MachineKeysPresent 0 rmhk_done
        ${IfNot} ${Silent}
            MessageBox MB_ICONEXCLAMATION "The machine-wide browser integration keys could not be removed (administrator approval was not granted). Everything stored per-user has been removed."
        ${EndIf}
    rmhk_done:
    Delete "$TEMP\udm-hklm-uninstall.exe"
    Delete "$TEMP\udm-hklm-only.ini"
FunctionEnd

Function un.onInit
    ; Resolve this install's own scope first: the hive whose
    ; uninstall entry points at this directory. The shell-variable
    ; context follows, so the shortcut deletes in the section land
    ; in the same profile set that created them. (The /SELFDELETE
    ; and /HKLMONLY instances run this too; for them it is a
    ; read-only no-op in practice - their $INSTDIR is $TEMP.)
    StrCpy $UnScope "user"
    ReadRegStr $R5 HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" "InstallLocation"
    ${If} $R5 == $INSTDIR
        StrCpy $UnScope "machine"
    ${EndIf}
    ${If} $UnScope == "machine"
        SetShellVarContext all
    ${Else}
        SetShellVarContext current
    ${EndIf}
    ; /SELFDELETE: this instance is the detached self-removal helper,
    ; copied to $TEMP by the main uninstaller at the end of its section
    ; (see the section tail). The main process holds its own image open
    ; with reader-only sharing while it runs, so the in-section Rename
    ; of the running image always failed (rig12: 4 of 4 legs, including
    ; the clean-exit silent leg). The helper therefore polls from a
    ; separate process: once the main process exits and releases the
    ; image, the Delete lands, the install dir is removed with the same
    ; semantics the section would have used, and Quit in onInit keeps
    ; every page from showing. WITHOUT _?=, NSIS runs a generated temp
    ; child and exits the named helper launcher. NSIS schedules that
    ; child for reboot cleanup, NOT our named helper (rig12 rerun-2).
    ; The child must explicitly delete the named launcher below.
    ${UnStrStr} $R1 $CMDLINE "SELFDELETE"
    StrCmp $R1 "" selfdelete_absent
        ReadINIStr $R3 "$TEMP\udm-uninstaller-self.ini" "self" "dir"
        ReadINIStr $R4 "$TEMP\udm-uninstaller-self.ini" "self" "all"
        StrCpy $R2 0
        sd_poll:
            Delete "$R3\uninstall.exe"
            IfFileExists "$R3\uninstall.exe" 0 sd_gone
            Sleep 500
            IntOp $R2 $R2 + 1
            IntCmp $R2 120 sd_gone sd_poll sd_gone
        sd_gone:
        StrCmp $R4 "1" sd_all sd_plain
        sd_all:
            RMDir /r "$R3"
            Goto sd_cleanup
        sd_plain:
            RMDir "$R3"
        sd_cleanup:
        Delete "$TEMP\udm-uninstaller-self.ini"
        ; We execute from the NSIS-generated temp child, so the named
        ; helper is no longer our running image. Retry briefly in case
        ; its launcher has not exited yet; never wait on our own process.
        StrCpy $R2 0
        sd_helper_poll:
            Delete "$TEMP\udm-uninstaller-self.exe"
            IfFileExists "$TEMP\udm-uninstaller-self.exe" 0 sd_done
            Sleep 500
            IntOp $R2 $R2 + 1
            IntCmp $R2 10 sd_done sd_helper_poll sd_done
        sd_done:
        Quit
    selfdelete_absent:
    ${UnStrStr} $R1 $CMDLINE "HKLMONLY"
    StrCmp $R1 "" hklm_only_absent
    ReadINIStr $R6 "$TEMP\udm-hklm-only.ini" "pass" "arp"
    SetRegView 64
    !insertmacro UdmSweepHostKeys HKLM
    ${If} $R6 == "1"
        DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}"
    ${EndIf}
    SetRegView 32
    !insertmacro UdmSweepHostKeys HKLM
    ${If} $R6 == "1"
        DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}"
    ${EndIf}
    Delete "$TEMP\udm-hklm-only.ini"
    Quit
    hklm_only_absent:
    ; A direct launch (double-click, a driver running the file)
    ; executes as an NSIS temp copy under %TEMP%\~nsu*.tmp, whose
    ; exit on interactive legs outlives the process-settle line
    ; even though every script wait is bounded (Rig11c). Relaunch
    ; in place with _?= - the registered launch shape, whose exit
    ; is prompt - and quit before any page shows. The in-place
    ; instance sees its own path here and proceeds.
    StrCmp $EXEPATH "$INSTDIR\uninstall.exe" relaunch_done
    ${If} ${Silent}
        ExecShell "" "$INSTDIR\uninstall.exe" "/S _?=$INSTDIR"
    ${Else}
        ExecShell "" "$INSTDIR\uninstall.exe" "_?=$INSTDIR"
    ${EndIf}
    Quit
    relaunch_done:
FunctionEnd

Section "Uninstall"
    ; Running instances (I1): uninstall over a running GUI, host or CLI
    ; used to leave locked binaries and the install dir behind. Use the
    ; same bounded close/kill mechanism as install (macro
    ; UDM_STOP_RUNNING: 8 s of waits, one enumeration, 30 s hard bound;
    ; only pids verified from $INSTDIR) BEFORE any delete. Silent
    ; uninstall never waits on a dialog; data is kept by default below,
    ; unchanged.
    Call un.StopRunningUdm
    ${If} $StopResult == "NONE"
    ${OrIf} $StopResult == "CLOSED"
    ${OrIf} $StopResult == "KILLED"
        ; no verified target-dir process remains
    ${Else}
        DetailPrint "${APPNAME} is running from $INSTDIR and could not be closed ($StopResult); uninstall aborted before deleting anything."
        ${IfNot} ${Silent}
            MessageBox MB_ICONSTOP "${APPNAME} is running and could not be closed, so uninstall cannot continue. Close ${APPNAME} and run uninstall again. Nothing was changed."
        ${EndIf}
        SetErrorLevel 5
        Abort "${APPNAME} is running and could not be closed; uninstall aborted before deleting anything."
    ${EndIf}
    Delete "$DESKTOP\${APPNAME}.lnk"
    Delete "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk"
    Delete "$SMPROGRAMS\${APPNAME}\Uninstall ${APPNAME}.lnk"
    RMDir "$SMPROGRAMS\${APPNAME}"

    ; The uninstall entry lives in this install's scope hive. The
    ; HKLM delete from an unelevated run fails silently - the
    ; elevated /HKLMONLY pass below removes it for real (it is told
    ; to via its INI whenever this uninstall is the machine one).
    ${If} $UnScope == "machine"
        DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}"
    ${Else}
        DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}"
    ${EndIf}

    ; Browser host sweep: unregister both families through the
    ; installed host while it still exists. chromium/gecko are the
    ; family tokens; chrome/firefox remain accepted aliases and sweep
    ; the same keys. That deletes every vendor key the host wrote,
    ; strips the family's entries from callers.json, and removes
    ; udm-host.caller when it names that family. The DeleteRegKey
    ; list is the guarantee behind it: the same five keys, legacy
    ; leaf first, in both registry views, even if the host binary is
    ; missing or its unregister fails. Each key is the leaf host key
    ; itself - never a parent key, never another product's key.
    ; HKCU\Software is shared across views; both views are still
    ; named, and SetRegView 32 restores the process default. The
    ; journal, udm.redb and downloads are user data and stay behind,
    ; like the rest of %LOCALAPPDATA%\UDM.
    IfFileExists "$INSTDIR\${HOSTEXE}" host_exists host_missing
    host_exists:
    ExecWait '"$INSTDIR\${HOSTEXE}" --unregister-local chromium'
    ExecWait '"$INSTDIR\${HOSTEXE}" --unregister-local gecko'
    ExecWait '"$INSTDIR\${HOSTEXE}" --unregister-local chrome'
    ExecWait '"$INSTDIR\${HOSTEXE}" --unregister-local firefox'
    host_missing:
    SetRegView 64
    !insertmacro UdmSweepHostKeys HKCU
    SetRegView 32
    !insertmacro UdmSweepHostKeys HKCU

    ; Opt-in full removal (checkbox on the data page; default
    ; unchecked, and silent uninstalls never see the page, so they
    ; keep data too): the per-user data root, the autostart entry,
    ; the machine-scope browser host keys, and the OTHER scope's
    ; install directory and uninstall entry. The HKCU host keys
    ; above are swept unconditionally, as before. Portable data
    ; beside the exe is covered by the recursive install-dir
    ; removal at the end of this section - in portable mode the
    ; data root IS the exe dir.
    ${If} $RemoveAllData == 1
        DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "UDM"
        ; The data root belongs to the uninstalling user, but a
        ; machine-scope uninstall runs with SetShellVarContext all
        ; (un.onInit), where $LOCALAPPDATA names the all-users
        ; profile instead - the machine remove-all deleted that
        ; (empty) path and left the real %LOCALAPPDATA%\UDM behind
        ; (Unit 3 CP3 rig, TC16-REMOVEALL "data root absent" FAIL).
        ; Capture the root in the current-user context, restore the
        ; scope context, then remove the captured path.
        SetShellVarContext current
        StrCpy $R7 "$LOCALAPPDATA\${APPNAME}"
        ${If} $UnScope == "machine"
            SetShellVarContext all
        ${EndIf}
        RMDir /r "$R7"
        ${If} $UnScope == "machine"
            ReadRegStr $R6 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" "InstallLocation"
            DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}"
        ${Else}
            ReadRegStr $R6 HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" "InstallLocation"
        ${EndIf}
        ${If} $R6 != ""
        ${AndIf} $R6 != $INSTDIR
            RMDir /r "$R6"
        ${EndIf}
    ${EndIf}

    ; The elevated machine-key pass fires for a full removal (as
    ; before, TC-16) and for ANY uninstall of a machine-scope
    ; install - its HKLM keys and uninstall entry cannot be removed
    ; by this unelevated process.
    ${If} $RemoveAllData == 1
    ${OrIf} $UnScope == "machine"
        Call un.RemoveMachineHostKeys
    ${EndIf}

    Delete "$INSTDIR\${EXE}"
    Delete "$INSTDIR\${CLIEXE}"
    Delete "$INSTDIR\${HOSTEXE}"
    Delete "$INSTDIR\udm-host.caller"
    Delete "$INSTDIR\LICENSE.txt"
    Delete "$INSTDIR\PRIVACY.md"
    Delete "$INSTDIR\CINO-UI-LICENSE.txt"
    Delete "$INSTDIR\BE-VIETNAM-PRO-OFL.txt"
    Delete "$INSTDIR\FLUENT-ICONS-LICENSE.txt"
    Delete "$INSTDIR\BROWSER-MARKS-NOTICE.txt"
    RMDir /r "$INSTDIR\extension"
    Delete "$INSTDIR\update-pin.txt"
    Delete "$INSTDIR\UDM.install-scope"
    Delete "$INSTDIR\integration\host-manifest-chromium.json"
    Delete "$INSTDIR\integration\host-manifest-gecko.json"
    RMDir "$INSTDIR\integration"
    ; Runtime-written files in $INSTDIR (census D3, 2026-12-08): the
    ; updater appends update-check.log on every check outcome and
    ; writes the update-checks-enabled flag when checks are toggled
    ; (crates/core/src/updater.rs CHECK_LOG_FILE / CHECKS_FLAG_FILE,
    ; both joined onto the install base = this dir); an update swap
    ; steps each binary aside to a <name>.old sibling that finalize
    ; cleans on the next launch - a machine that never relaunches
    ; still holds them at uninstall time. Each is deleted by name so
    ; the plain RMDir below stays fail-loud for any future runtime
    ; file. These deletes run before the self-delete handoff below,
    ; so the detached helper inherits an already-emptied dir.
    Delete "$INSTDIR\update-check.log"
    Delete "$INSTDIR\update-checks-enabled"
    Delete "$INSTDIR\${EXE}.old"
    Delete "$INSTDIR\${CLIEXE}.old"
    Delete "$INSTDIR\${HOSTEXE}.old"
    ; Update staging dirs carry an unpredictable suffix
    ; (updater.rs STAGING_DIR_PREFIX, update-staging-<name>) and can
    ; survive an interrupted update. They are removed by ENUMERATION
    ; (D5): RMDir does not expand wildcards in NSIS - a globbed
    ; RMDir /r silently removes nothing (micro-proof on NSIS 3.13,
    ; Viktor A4 rerig 2026-12-08). Walk the FindFirst/FindNext
    ; matches and remove each enumerated dir by name; non-matching
    ; directories are never touched.
    FindFirst $R8 $R9 "$INSTDIR\update-staging-*"
    d3_staging_loop:
        StrCmp $R9 "" d3_staging_done
        RMDir /r "$INSTDIR\$R9"
        FindNext $R8 $R9
        Goto d3_staging_loop
    d3_staging_done:
    FindClose $R8
    Delete "$INSTDIR\uninstall.exe"
    ; On an in-place (_?=) run the Delete above cannot remove the
    ; running image, and neither can a Rename: this process holds its
    ; own image open with reader-only sharing, so MoveFile fails
    ; while the process lives (rig12, 4 of 4 legs - the exe and the
    ; install dir survived even the silent leg whose process exited
    ; cleanly on its own). Hand the removal to a detached copy of
    ; this uninstaller in $TEMP (the /SELFDELETE branch of un.onInit):
    ; it polls until this process exits and the image is released,
    ; then deletes the exe and removes the install dir with the same
    ; branch semantics as the RMDir below. The RMDir below still runs
    ; first and covers every case where the exe is already gone.
    IfFileExists "$INSTDIR\uninstall.exe" 0 self_handed_off
        WriteINIStr "$TEMP\udm-uninstaller-self.ini" "self" "dir" "$INSTDIR"
        ${If} $RemoveAllData == 1
            WriteINIStr "$TEMP\udm-uninstaller-self.ini" "self" "all" "1"
        ${Else}
            WriteINIStr "$TEMP\udm-uninstaller-self.ini" "self" "all" "0"
        ${EndIf}
        CopyFiles /SILENT "$INSTDIR\uninstall.exe" "$TEMP\udm-uninstaller-self.exe"
        Exec '"$TEMP\udm-uninstaller-self.exe" /S /SELFDELETE'
    self_handed_off:
    ${If} $RemoveAllData == 1
        RMDir /r "$INSTDIR"
    ${Else}
        RMDir "$INSTDIR"
    ${EndIf}

    ; NOTE: user data (%LOCALAPPDATA%\UDM) is deliberately left behind
    ; unless the user ticked the full-removal checkbox on the data
    ; page. Uninstalling the program must not delete your downloads
    ; or database by accident.
SectionEnd
