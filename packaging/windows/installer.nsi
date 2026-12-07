; UDM per-user installer (NSIS 3.x).
;
; Design rules, in order of importance:
;   1. RequestExecutionLevel user   -> the UAC shield never appears.
;   2. Install to $LOCALAPPDATA\Programs\UDM (per user, writable without
;      elevation). Never $PROGRAMFILES, never $PROGRAMDATA.
;   3. Registry writes only under HKCU (uninstall entry, start-menu shortcut
;      metadata). No services, no scheduled tasks, no HKLM.
;   4. Silent, reboot-free, and fully reversible.
;
; Build on Windows:  makensis packaging\windows\installer.nsi
; (expects ..\..\target\x86_64-pc-windows-msvc\release\UDM.exe, UDM-cli.exe and UDM-host.exe,
;  or set QUIET_EXE_DIR / see build.ps1 which stages dist\ first)

Unicode true
!define APPNAME        "UDM"
!ifndef VERSION
!define VERSION        "0.5.3"
!endif
!define PUBLISHER      "Cino"
!define EXE            "UDM.exe"
!define CLIEXE         "UDM-cli.exe"
!define HOSTEXE        "UDM-host.exe"

; Update trust pin: the installer never generates or fetches a pin.
; packaging/windows/build.ps1 reads the single source of truth
; (crates/core/src/updater.rs, PINNED_SPKI_SHA256_HEX - the SPKI
; SHA-256 of the code-signing key) and passes it as /DUDM_SPKI_PIN=... .
; A direct makensis run without that define fails here on purpose; no
; literal pin lives in this file.
!ifndef UDM_SPKI_PIN
!error "UDM_SPKI_PIN is required: build via packaging/windows/build.ps1, which reads it from crates/core/src/updater.rs"
!endif

Name "${APPNAME} ${VERSION}"
OutFile "..\..\dist\UDM-${VERSION}-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\${APPNAME}"
RequestExecutionLevel user          ; <-- no admin, ever
SetCompressor /solid lzma
ShowInstDetails show
ShowUninstDetails show

; Modern UI
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "nsDialogs.nsh"
!include "StrFunc.nsh"
${UnStrStr}

; State for the uninstall full-removal opt-in (see un.DataPageCreate).
Var RemoveAllData
Var MachineKeysPresent
Var RemoveAllDataCheckbox
!define MUI_ICON "..\..\crates\gui\assets\icon.ico"
!define MUI_UNICON "..\..\crates\gui\assets\icon.ico"
!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
UninstPage custom un.DataPageCreate un.DataPageLeave
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APPNAME}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "${APPNAME} installer (per-user, no admin)"
VIAddVersionKey "LegalCopyright" "Copyright (c) 2026 Cino - MIT OR Apache-2.0"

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

Section "UDM" SecMain
    SectionIn RO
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

    ; If an older copy is running, ask politely instead of failing midway.
    File /oname=${EXE}        "..\..\dist\${EXE}"
    File /oname=${CLIEXE}     "..\..\dist\${CLIEXE}"
    File /oname=${HOSTEXE}    "..\..\dist\${HOSTEXE}"
    File /oname=LICENSE.txt   "..\..\LICENSE"
    File /oname=PRIVACY.md    "..\..\docs\PRIVACY.md"
    File /oname=CINO-UI-LICENSE.txt "..\..\crates\gui\vendor\cino-ui\LICENSE"
    File /oname=BE-VIETNAM-PRO-OFL.txt "..\..\crates\gui\vendor\cino-ui\ui\fonts\OFL.txt"

    File /oname=FLUENT-ICONS-LICENSE.txt "..\..\crates\gui\assets\glyphs\sources\LICENSE-Fluent.txt"
    File /oname=BROWSER-MARKS-NOTICE.txt "..\..\crates\gui\assets\glyphs\sources\BROWSER-MARKS-NOTICE.txt"

    ; Browser extension bundles (Settings > Browser points here): one
    ; self-contained folder per browser, staged by build.ps1 into dist.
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

    ; Per-user start menu + desktop shortcut (user profile, not all users).
    CreateDirectory "$SMPROGRAMS\${APPNAME}"
    CreateShortcut "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\${EXE}" 0
    CreateShortcut "$SMPROGRAMS\${APPNAME}\Uninstall ${APPNAME}.lnk" "$INSTDIR\uninstall.exe" "_?=$INSTDIR"
    CreateShortcut "$DESKTOP\${APPNAME}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\${EXE}" 0

    ; Uninstall entry under HKCU only. Registry value/key names and
    ; shortcut paths are case-insensitive on Windows, so an upgrade over
    ; a lowercase 0.4.0 install reuses the same Uninstall key and shortcut
    ; files (no duplicate entries); lowercase exe files left by an upgrade
    ; are flipped to caps by the app's startup rename.
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
        "DisplayName" "${APPNAME} ${VERSION}"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
        "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
        "Publisher" "${PUBLISHER}"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
        "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
        "DisplayIcon" "$INSTDIR\${EXE},0"
    ; _?=$INSTDIR: the uninstaller runs in place instead of from
    ; an NSIS temp copy. The temp-copy structure is what lingered
    ; windowless after checked uninstalls (Rig10: ~nsuN.tmp\Un.exe
    ; alive 30+ min, uninstall.exe left behind); in place, NSIS
    ; self-delete removes the exe and the install dir at exit.
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
        "UninstallString" "$INSTDIR\uninstall.exe _?=$INSTDIR"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
        "QuietUninstallString" "$INSTDIR\uninstall.exe /S _?=$INSTDIR"
    WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
        "NoModify" 1
    WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
        "NoRepair" 1
    WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
        "EstimatedSize" 12000

    WriteUninstaller "$INSTDIR\uninstall.exe"
SectionEnd

; TC-16: the checked RemoveAllData path promises the machine-scope
; host keys are gone too, but this uninstaller runs per-user
; (RequestExecutionLevel user) and an HKLM delete from its filtered
; token returns Access denied - the deletes silently no-op (proven
; on the TC rig). When, and only when, a machine key is present,
; RemoveMachineHostKeys re-launches this uninstaller elevated with
; /HKLMONLY; that pass (see un.onInit) deletes just the two keys
; and quits. The prompt appears only inside the explicit checked
; opt-in; silent and unchecked uninstalls never reach this code.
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
    ReadRegStr $0 HKLM "Software\Google\Chrome\NativeMessagingHosts\pw.cino.udm.handoff.chrome" ""
    IfErrors +2
    StrCpy $MachineKeysPresent 1
    ReadRegStr $0 HKLM "Software\Mozilla\NativeMessagingHosts\pw.cino.udm.handoff.firefox" ""
    IfErrors +2
    StrCpy $MachineKeysPresent 1
    SetRegView 32
    ReadRegStr $0 HKLM "Software\Google\Chrome\NativeMessagingHosts\pw.cino.udm.handoff.chrome" ""
    IfErrors +2
    StrCpy $MachineKeysPresent 1
    ReadRegStr $0 HKLM "Software\Mozilla\NativeMessagingHosts\pw.cino.udm.handoff.firefox" ""
    IfErrors +2
    StrCpy $MachineKeysPresent 1
FunctionEnd

Function un.RemoveMachineHostKeys
    Call un.MachineKeyPresent
    StrCmp $MachineKeysPresent 0 rmhk_done
    ClearErrors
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
        MessageBox MB_ICONEXCLAMATION "The machine-wide browser integration keys could not be removed (administrator approval was not granted). Everything stored per-user has been removed."
    rmhk_done:
    Delete "$TEMP\udm-hklm-uninstall.exe"
FunctionEnd

Function un.onInit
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
    SetRegView 64
    DeleteRegKey HKLM "Software\Google\Chrome\NativeMessagingHosts\pw.cino.udm.handoff.chrome"
    DeleteRegKey HKLM "Software\Mozilla\NativeMessagingHosts\pw.cino.udm.handoff.firefox"
    SetRegView 32
    DeleteRegKey HKLM "Software\Google\Chrome\NativeMessagingHosts\pw.cino.udm.handoff.chrome"
    DeleteRegKey HKLM "Software\Mozilla\NativeMessagingHosts\pw.cino.udm.handoff.firefox"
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
    Delete "$DESKTOP\${APPNAME}.lnk"
    Delete "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk"
    Delete "$SMPROGRAMS\${APPNAME}\Uninstall ${APPNAME}.lnk"
    RMDir "$SMPROGRAMS\${APPNAME}"

    DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}"

    ; Browser handoff sweep (item 5): unregister both browsers through
    ; the installed host while it still exists. That deletes exactly
    ; this build's host key, strips the browser's entries from
    ; <data>\handoff\callers.json (per-user data root, and the portable
    ; data folder when the host runs from one), and removes
    ; udm-host.caller when it names that browser. The two DeleteRegKey
    ; lines are the guarantee behind it: they remove the keys even if
    ; the host binary is missing or its unregister fails. Each key is
    ; the leaf host key itself - never a parent key, never another
    ; product's key. The journal, udm.redb and downloads are user data
    ; and stay behind, like the rest of %LOCALAPPDATA%\UDM.
    IfFileExists "$INSTDIR\${HOSTEXE}" host_exists host_missing
    host_exists:
    ExecWait '"$INSTDIR\${HOSTEXE}" --unregister chrome'
    ExecWait '"$INSTDIR\${HOSTEXE}" --unregister firefox'
    host_missing:
    DeleteRegKey HKCU "Software\Google\Chrome\NativeMessagingHosts\pw.cino.udm.handoff.chrome"
    DeleteRegKey HKCU "Software\Mozilla\NativeMessagingHosts\pw.cino.udm.handoff.firefox"

    ; Opt-in full removal (checkbox on the data page; default
    ; unchecked, and silent uninstalls never see the page, so they
    ; keep data too): the per-user data root, the autostart entry,
    ; and the machine-scope browser host keys. The HKCU host keys
    ; above are swept unconditionally, as before. Portable data
    ; beside the exe is covered by the recursive install-dir
    ; removal at the end of this section - in portable mode the
    ; data root IS the exe dir.
    ${If} $RemoveAllData == 1
        DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "UDM"
        Call un.RemoveMachineHostKeys
        RMDir /r "$LOCALAPPDATA\${APPNAME}"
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
