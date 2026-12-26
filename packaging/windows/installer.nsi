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
;   5. The window is UDM.exe itself: `--setup` and `--setup-remove`
;      show the Cino UI setup scene and run this file again with /S
;      (crates/gui/src/setup). The pages below are what is left when
;      that window cannot open, with /CLASSIC, and before going back
;      to an older version, which needs its warning.
;
; Build on Windows:  makensis packaging\windows\installer.nsi
; (expects ..\..\target\x86_64-pc-windows-msvc\release\UDM.exe, UDM-cli.exe and UDM-host.exe,
;  or set QUIET_EXE_DIR / see build.py which stages dist\ first)
;
; Encoding contract: this file is UTF-8 WITH BOM. makensis reads a
; BOM-less script using the local ANSI codepage, which mojibake-corrupts
; the Vietnamese LangStrings below - so the BOM must stay. The repo
; build path (packaging/windows/build.py) additionally passes
; /INPUTCHARSET UTF8, so both the direct makensis run and the scripted
; build read UTF-8. tools/check-installer-encoding.py enforces this
; contract before makensis runs.

Unicode true
!define APPNAME        "UDM"
!ifndef VERSION
!define VERSION        "0.15.1"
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

; Installer UI language override (test lane): build.py passes
; /DUDM_INSTALLER_LANG=<default|en-US|vi-VN>. "default" keeps the shipped
; behavior (setup follows the Windows display language). "vi-VN" and
; "en-US" pin the UI to that language so the VI leg can run on en-US-only
; PCs. A direct makensis run without the define keeps "default".
!ifndef UDM_INSTALLER_LANG
!define UDM_INSTALLER_LANG "default"
!endif
!if "${UDM_INSTALLER_LANG}" == "default"
!else if "${UDM_INSTALLER_LANG}" == "en-US"
!else if "${UDM_INSTALLER_LANG}" == "vi-VN"
!else
!error "unknown UDM_INSTALLER_LANG '${UDM_INSTALLER_LANG}' (expected default|en-US|vi-VN): build via packaging/windows/build.py -InstallerLang"
!endif

Name "${APPNAME} ${VERSION}"
OutFile "..\..\dist\UDM-${VERSION}-setup.exe"
; No InstallDir on purpose: $INSTDIR is empty when .onInit starts
; unless the caller passed /D=<dir>, so .onInit can tell a /D folder
; apart from a default one (NSIS strips " /D=..." from $CMDLINE, so
; GetParameters never sees it). .onInit then points $INSTDIR at the /D
; folder, or else at the resolved scope's folder, before any page shows.
RequestExecutionLevel user          ; elevation is by relaunch, never by manifest
; Draw at the real display DPI. Without this Windows renders setup at
; 96 DPI and stretches the whole window as a bitmap at 125% and above,
; which blurs the logo art and every line of text. Every page here is
; laid out in dialog units, so it scales on its own; the art is swapped
; for a matching size in UdmArtLoad.
ManifestDPIAware true
SetCompressor /solid lzma
; Larger than the 8 MB default, so the app, the CLI and the host share
; one window: about 1.4 MB off the installer. Setup needs that much memory
; while it unpacks.
SetCompressorDictSize 64
ShowInstDetails show
ShowUninstDetails show

; Modern UI
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "nsDialogs.nsh"
!include "StrFunc.nsh"
!include "FileFunc.nsh"
!include "WordFunc.nsh"
${StrStr}
${UnStrStr}

; State for the uninstall full-removal opt-in (see un.DataPageCreate).
Var RemoveAllData
Var MachineKeysPresent
Var RemoveAllDataCheckbox
; Install-scope state (Unit 3), resolved in .onInit.
Var InstallScope
Var FailureStage
Var WasRunning
Var CloseExit
Var CloseDir
Var CloseMode
Var ExistingScope
Var OtherScopeDir
Var ScopeMachineRadio
Var ScopeUserRadio
; Existing-install detection (update flow), resolved in .onInit.
; $ExistingDir: InstallLocation of the $ExistingScope copy when that
; folder still exists. $ExistingVersion: the installed UDM.exe file
; version (x.y.z) - read from the binary, not DisplayVersion, because
; the in-app updater swaps binaries without touching the uninstall
; entry. $UpdateMode 1 = update in place (scope + folder pages skipped).
Var ExistingDir
Var ExistingVersion
Var ExistingCompare
Var UpdateMode
Var UpdateRadio
Var OtherWayRadio
; /D=<dir> from the command line ("" without one), captured at the top
; of .onInit. It wins over the installed copy's folder and the scope
; default in ApplyScope, in both scopes and in silent runs, and is
; passed on (last, as NSIS requires) when setup relaunches elevated.
; $CmdLineDirArg is " /D=<dir>" for that relaunch, or "".
Var CmdLineDir
Var CmdLineDirArg
; The uninstaller's own scope, resolved in un.onInit.
Var UnScope
; What the setup window ended with; ${NO_WINDOW} when there was none.
Var WindowExit
!define NO_WINDOW 99
; First in the archive: the window needs it before anything else.
ReserveFile "..\..\dist\${EXE}"
; Setup built in December wears the Christmas jumper, as UDM.exe does
; (crates/gui/src/season.rs).
!define /date UDM_MONTH "%m"
!if "${UDM_MONTH}" == "12"
  !define UDM_ICON "..\..\crates\gui\assets\icon-christmas.ico"
  !define UDM_ART "art\christmas"
!else
  !define UDM_ICON "..\..\crates\gui\assets\icon.ico"
  !define UDM_ART "art"
!endif
!define MUI_ICON "${UDM_ICON}"
!define MUI_UNICON "${UDM_ICON}"
!define MUI_ABORTWARNING
; Brand art (light theme only), rendered by make-installer-art.py from the
; app icon: welcome/finish side image and the logo in the page header.
!define MUI_WELCOMEFINISHPAGE_BITMAP "${UDM_ART}\welcome.bmp"
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_RIGHT
!define MUI_HEADERIMAGE_BITMAP "${UDM_ART}\header.bmp"
!define MUI_HEADERIMAGE_UNBITMAP "${UDM_ART}\header.bmp"
; Swap the 100% art above for the size drawn for this display's DPI.
!define MUI_CUSTOMFUNCTION_GUIINIT UdmArtGuiInit
!define MUI_CUSTOMFUNCTION_UNGUIINIT un.UdmArtGuiInit
BrandingText "UDM · Cino"

!define MUI_PAGE_CUSTOMFUNCTION_PRE WelcomePre
!insertmacro MUI_PAGE_WELCOME
Page custom UpdatePageCreate UpdatePageLeave
Page custom ScopePageCreate ScopePageLeave
!define MUI_PAGE_CUSTOMFUNCTION_PRE DirectoryPre
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
; Finish page: "Open UDM", always ticked. A silent run has no pages and
; opens a copy it closed by itself (see the WasRunning relaunch).
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_TEXT "$(UdmOpen)"
!define MUI_FINISHPAGE_RUN_FUNCTION LaunchUdm
!insertmacro MUI_PAGE_FINISH
UninstPage custom un.DataPageCreate un.DataPageLeave
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
; English and Vietnamese; setup follows the Windows display language
; (anything other than Vietnamese gets English). Deep error paths that
; tools/test-installer-replace.py lifts into its rig stay English-only.
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Vietnamese"

LangString UdmOpen ${LANG_ENGLISH} "Open UDM"
LangString UdmOpen ${LANG_VIETNAMESE} "Mở UDM"
LangString UdmScopeTitle ${LANG_ENGLISH} "Install for"
LangString UdmScopeTitle ${LANG_VIETNAMESE} "Cài cho ai"
LangString UdmScopeSub ${LANG_ENGLISH} "Choose who can use UDM on this computer."
LangString UdmScopeSub ${LANG_VIETNAMESE} "Chọn ai được dùng UDM trên máy này."
LangString UdmScopeIntro ${LANG_ENGLISH} "Choose who UDM is installed for. You can change this later by reinstalling and picking the other choice."
LangString UdmScopeIntro ${LANG_VIETNAMESE} "Chọn cài UDM cho ai dùng. Sau này bạn có thể đổi bằng cách cài lại và chọn mục còn lại."
LangString UdmScopeMachine ${LANG_ENGLISH} "All users on this computer (requires administrator approval)"
LangString UdmScopeMachine ${LANG_VIETNAMESE} "Mọi người dùng trên máy này (cần quyền quản trị)"
LangString UdmScopeUser ${LANG_ENGLISH} "Only for me"
LangString UdmScopeUser ${LANG_VIETNAMESE} "Chỉ mình tôi"
LangString UdmScopeOther ${LANG_ENGLISH} "UDM is currently installed with the other choice. Installing with a different choice removes that copy first; your downloads and settings are kept."
LangString UdmScopeOther ${LANG_VIETNAMESE} "UDM đang được cài theo lựa chọn còn lại. Cài theo lựa chọn khác sẽ gỡ bản đó trước; lượt tải và cài đặt của bạn vẫn được giữ."
LangString UdmUpdateTitle ${LANG_ENGLISH} "UDM is already installed"
LangString UdmUpdateTitle ${LANG_VIETNAMESE} "UDM đã được cài"
LangString UdmUpdateSub ${LANG_ENGLISH} "Update the installed copy, or install a different way."
LangString UdmUpdateSub ${LANG_VIETNAMESE} "Cập nhật bản đang có, hoặc cài theo cách khác."
LangString UdmUpdateIntro ${LANG_ENGLISH} "UDM $ExistingVersion is installed in $ExistingDir"
LangString UdmUpdateIntro ${LANG_VIETNAMESE} "UDM $ExistingVersion đang được cài trong $ExistingDir"
LangString UdmUpdateNewer ${LANG_ENGLISH} "Update to ${VERSION} in the same folder (recommended)"
LangString UdmUpdateNewer ${LANG_VIETNAMESE} "Cập nhật lên ${VERSION} trong thư mục này (nên chọn)"
LangString UdmUpdateSame ${LANG_ENGLISH} "Reinstall ${VERSION} in the same folder"
LangString UdmUpdateSame ${LANG_VIETNAMESE} "Cài lại ${VERSION} trong thư mục này"
LangString UdmUpdateOlder ${LANG_ENGLISH} "Replace it with the older version ${VERSION} in the same folder"
LangString UdmUpdateOlder ${LANG_VIETNAMESE} "Thay bằng bản cũ hơn ${VERSION} trong thư mục này"
LangString UdmUpdateOther ${LANG_ENGLISH} "Install a different way (choose who it is for and the folder)"
LangString UdmUpdateOther ${LANG_VIETNAMESE} "Cài theo cách khác (chọn cài cho ai và thư mục)"
LangString UdmUpdateKeep ${LANG_ENGLISH} "Your downloads and settings are kept. If UDM is running, setup closes it and opens it again when it is done."
LangString UdmUpdateKeep ${LANG_VIETNAMESE} "Lượt tải và cài đặt của bạn được giữ nguyên. Nếu UDM đang chạy, trình cài đặt sẽ đóng rồi mở lại sau khi xong."
LangString UdmUpdateOlderNote ${LANG_ENGLISH} "The installed version is newer than this setup. Go back to an older version only if you need to."
LangString UdmUpdateOlderNote ${LANG_VIETNAMESE} "Bản đang cài mới hơn bản này. Chỉ nên quay về bản cũ khi bạn thật sự cần."
LangString UdmUpdateButton ${LANG_ENGLISH} "&Update"
LangString UdmUpdateButton ${LANG_VIETNAMESE} "&Cập nhật"
LangString UdmNeedsAdmin ${LANG_ENGLISH} "UDM needs administrator approval to install for all users. Run this setup as an administrator, or install with /PERUSER."
LangString UdmNeedsAdmin ${LANG_VIETNAMESE} "UDM cần quyền quản trị để cài cho mọi người dùng. Hãy chạy trình cài đặt với quyền quản trị, hoặc cài với /PERUSER."
LangString UdmOldNotRemoved ${LANG_ENGLISH} "The previous UDM install could not be removed, so this install cannot continue."
LangString UdmOldNotRemoved ${LANG_VIETNAMESE} "Không gỡ được bản UDM cũ nên không thể cài tiếp."
LangString UdmScopeNotRecorded ${LANG_ENGLISH} "Cannot record installation scope."
LangString UdmScopeNotRecorded ${LANG_VIETNAMESE} "Không ghi được phạm vi cài đặt."
LangString UdmDataTitle ${LANG_ENGLISH} "Your data"
LangString UdmDataTitle ${LANG_VIETNAMESE} "Dữ liệu của bạn"
LangString UdmDataSub ${LANG_ENGLISH} "Keep or remove your downloads, database and settings."
LangString UdmDataSub ${LANG_VIETNAMESE} "Giữ hoặc xóa lượt tải, cơ sở dữ liệu và cài đặt."
LangString UdmDataIntro ${LANG_ENGLISH} "UDM normally keeps your data (downloads, database, settings) when you uninstall, in case you reinstall. You can remove all of it now."
LangString UdmDataIntro ${LANG_VIETNAMESE} "Khi gỡ cài đặt, UDM thường giữ lại dữ liệu của bạn (lượt tải, cơ sở dữ liệu, cài đặt) phòng khi bạn cài lại. Bạn có thể xóa hết ngay bây giờ."
LangString UdmDataRemoveAll ${LANG_ENGLISH} "Remove all UDM data from this computer"
LangString UdmDataRemoveAll ${LANG_VIETNAMESE} "Xóa toàn bộ dữ liệu UDM khỏi máy này"
LangString UdmMachineKeysLeft ${LANG_ENGLISH} "The machine-wide browser integration keys could not be removed (administrator approval was not granted). Everything stored per-user has been removed."
LangString UdmMachineKeysLeft ${LANG_VIETNAMESE} "Không xóa được khóa tích hợp trình duyệt dùng chung cho cả máy (chưa được cấp quyền quản trị). Mọi dữ liệu lưu riêng cho tài khoản của bạn đã được xóa."

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APPNAME}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "${APPNAME} installer"
VIAddVersionKey "LegalCopyright" "Copyright (c) 2026 Cino - PolyForm Noncommercial 1.0.0"

Function un.DataPageCreate
    !insertmacro MUI_HEADER_TEXT "$(UdmDataTitle)" "$(UdmDataSub)"
    nsDialogs::Create 1018
    Pop $0
    ${If} $0 == error
        Abort
    ${EndIf}
    ${NSD_CreateLabel} 0 0 100% 24u "$(UdmDataIntro)"
    ${NSD_CreateCheckbox} 0 28u 100% 12u "$(UdmDataRemoveAll)"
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
    ; Same scope as the copy already installed: keep its folder, so an
    ; upgrade over a custom location lands there instead of in the
    ; scope's default folder (which would leave the old copy behind).
    ${If} $ExistingDir != ""
    ${AndIf} $InstallScope == $ExistingScope
        StrCpy $INSTDIR $ExistingDir
    ${EndIf}
    ; An explicit /D=<dir> always wins: test rigs and scripted installs
    ; must never land on top of the installed copy.
    ${If} $CmdLineDir != ""
        StrCpy $INSTDIR $CmdLineDir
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

;--------------------------------
; Sharp art at every display scale (make-installer-art.py SCALES).
; MUI2 has already unpacked the 100% files to $PLUGINSDIR when the
; GUIInit hook runs; this overwrites them with the variant drawn for the
; system DPI (smallest one at least as large as the image control, so
; the fit-to-control load only shrinks a few percent, never enlarges)
; and reloads the header. Pages load modern-wizard.bmp when they open.
!macro UdmArtPick OUT BASE
    ${If} $0 > 240
        File "/oname=$PLUGINSDIR\${OUT}" "${UDM_ART}\${BASE}-300.bmp"
    ${ElseIf} $0 > 192
        File "/oname=$PLUGINSDIR\${OUT}" "${UDM_ART}\${BASE}-250.bmp"
    ${ElseIf} $0 > 168
        File "/oname=$PLUGINSDIR\${OUT}" "${UDM_ART}\${BASE}-200.bmp"
    ${ElseIf} $0 > 144
        File "/oname=$PLUGINSDIR\${OUT}" "${UDM_ART}\${BASE}-175.bmp"
    ${ElseIf} $0 > 120
        File "/oname=$PLUGINSDIR\${OUT}" "${UDM_ART}\${BASE}-150.bmp"
    ${ElseIf} $0 > 96
        File "/oname=$PLUGINSDIR\${OUT}" "${UDM_ART}\${BASE}-125.bmp"
    ${EndIf}
!macroend

!macro UdmArtLoad WIZARD
    Push $0
    Push $1
    InitPluginsDir
    ; LOGPIXELSX of the screen: the system DPI that a DPI-aware setup
    ; is drawn at (96 = 100%, 120 = 125%, 144 = 150%, ...).
    System::Call 'user32::GetDC(p 0)p.r1'
    System::Call 'gdi32::GetDeviceCaps(p r1, i 88)i.r0'
    System::Call 'user32::ReleaseDC(p 0, p r1)'
    ${If} $0 > 96
        !if ${WIZARD} == 1
            !insertmacro UdmArtPick "modern-wizard.bmp" "welcome"
        !endif
        !insertmacro UdmArtPick "modern-header.bmp" "header"
        SetBrandingImage /IMGID=1046 /RESIZETOFIT "$PLUGINSDIR\modern-header.bmp"
    ${EndIf}
    Pop $1
    Pop $0
!macroend

Function UdmArtGuiInit
    !insertmacro UdmArtLoad 1
FunctionEnd

; The uninstaller has no welcome/finish page, only the header.
Function un.UdmArtGuiInit
    !insertmacro UdmArtLoad 0
FunctionEnd

; Existing copy of the $ExistingScope scope ($0 holds its
; InstallLocation from .onInit): its folder when that folder still
; exists, and its UDM.exe version when the binary is there. A stale
; entry whose folder is gone falls back to the scope's default folder.
Function DetectExisting
    StrCpy $ExistingDir ""
    StrCpy $ExistingVersion ""
    StrCpy $ExistingCompare ""
    StrCpy $UpdateMode 0
    ${If} $ExistingScope == ""
        Return
    ${EndIf}
    ; Normalise a trailing backslash so folder comparisons stay exact.
    StrCpy $1 $0 1 -1
    ${If} $1 == "\"
        StrCpy $0 $0 -1
    ${EndIf}
    ${IfNot} ${FileExists} "$0\*.*"
        Return
    ${EndIf}
    StrCpy $ExistingDir $0
    ${IfNot} ${FileExists} "$ExistingDir\${EXE}"
        Return
    ${EndIf}
    ClearErrors
    ${GetFileVersion} "$ExistingDir\${EXE}" $1
    ${If} ${Errors}
    ${OrIf} $1 == ""
        Return
    ${EndIf}
    ; x.y.z.0 -> x.y.z for display; compare on all four parts.
    ${VersionCompare} $1 "${VERSION}.0" $ExistingCompare
    StrCpy $2 $1 2 -2
    ${If} $2 == ".0"
        StrCpy $1 $1 -2
    ${EndIf}
    StrCpy $ExistingVersion $1
FunctionEnd

; Update page: shown when a copy of the resolved scope is installed and
; its version could be read. The default choice updates in place (same
; scope, same folder, data kept) and skips the scope and folder pages;
; the other choice is the full flow, with the folder page prefilled with
; the existing folder. A downgrade is allowed, with a note.
Function UpdatePageCreate
    StrCpy $UpdateMode 0
    ${If} ${Silent}
        Abort
    ${EndIf}
    ${If} $ExistingVersion == ""
    ${OrIf} $InstallScope != $ExistingScope
        Abort
    ${EndIf}
    ; /D names another folder: this is not an update of the installed
    ; copy, so the full flow runs with the /D folder prefilled.
    ${If} $CmdLineDir != ""
    ${AndIf} $CmdLineDir != $ExistingDir
        Abort
    ${EndIf}
    ; An instance relaunched elevated from the scope page already left
    ; this page with the other choice.
    ${GetParameters} $R0
    ClearErrors
    ${GetOptions} $R0 "/ELEVATED" $R1
    ${IfNot} ${Errors}
        ClearErrors
        ${GetOptions} $R0 "/PERMACHINE" $R1
        ${IfNot} ${Errors}
            Abort
        ${EndIf}
    ${EndIf}
    !insertmacro MUI_HEADER_TEXT "$(UdmUpdateTitle)" "$(UdmUpdateSub)"
    nsDialogs::Create 1018
    Pop $0
    ${If} $0 == error
        Abort
    ${EndIf}
    ${NSD_CreateLabel} 0 0 100% 30u "$(UdmUpdateIntro)"
    ${If} $ExistingCompare == 2
        StrCpy $1 "$(UdmUpdateNewer)"
    ${ElseIf} $ExistingCompare == 1
        StrCpy $1 "$(UdmUpdateOlder)"
    ${Else}
        StrCpy $1 "$(UdmUpdateSame)"
    ${EndIf}
    ${NSD_CreateRadioButton} 0 34u 100% 12u $1
    Pop $UpdateRadio
    ${NSD_OnClick} $UpdateRadio UpdatePageChoice
    ${NSD_CreateRadioButton} 0 50u 100% 12u "$(UdmUpdateOther)"
    Pop $OtherWayRadio
    ${NSD_OnClick} $OtherWayRadio UpdatePageChoice
    ${NSD_SetState} $UpdateRadio ${BST_CHECKED}
    ${NSD_CreateLabel} 0 70u 100% 24u "$(UdmUpdateKeep)"
    ${If} $ExistingCompare == 1
        ${NSD_CreateLabel} 0 96u 100% 24u "$(UdmUpdateOlderNote)"
    ${EndIf}
    Push 0 ; stands in for the control NSD_OnClick passes
    Call UpdatePageChoice
    nsDialogs::Show
FunctionEnd

; Next reads "Update" while the update choice is ticked.
Function UpdatePageChoice
    Pop $0 ; the clicked control, when called from NSD_OnClick
    GetDlgItem $1 $HWNDPARENT 1
    ${NSD_GetState} $UpdateRadio $2
    ${If} $2 == ${BST_CHECKED}
        SendMessage $1 ${WM_SETTEXT} 0 "STR:$(UdmUpdateButton)"
    ${Else}
        SendMessage $1 ${WM_SETTEXT} 0 "STR:$(^NextBtn)"
    ${EndIf}
FunctionEnd

Function UpdatePageLeave
    ${NSD_GetState} $UpdateRadio $0
    ${If} $0 == ${BST_CHECKED}
        StrCpy $UpdateMode 1
        StrCpy $InstallScope $ExistingScope
        Call RefreshOtherScope
        Call ApplyScope
    ${Else}
        StrCpy $UpdateMode 0
    ${EndIf}
FunctionEnd

; The folder page is skipped on an update in place.
Function DirectoryPre
    ${If} $UpdateMode == 1
        Abort
    ${EndIf}
FunctionEnd

; The welcome page shows once: an instance relaunched elevated from the
; scope page (/ELEVATED /PERMACHINE) goes straight back to that page.
Function WelcomePre
    ${GetParameters} $R0
    ClearErrors
    ${GetOptions} $R0 "/ELEVATED" $R1
    ${IfNot} ${Errors}
        ClearErrors
        ${GetOptions} $R0 "/PERMACHINE" $R1
        ${IfNot} ${Errors}
            Abort
        ${EndIf}
    ${EndIf}
FunctionEnd

; A per-machine install runs elevated: open through explorer so UDM runs
; as the signed-in user. Used by "Open UDM" and by a silent run that closed
; a running copy.
Function LaunchUdm
    ${If} $InstallScope == "machine"
        Exec '"$WINDIR\explorer.exe" "$INSTDIR\${EXE}"'
    ${Else}
        Exec '"$INSTDIR\${EXE}"'
    ${EndIf}
FunctionEnd

; Ask and show in UDM's own window, which runs this file again with /S.
; $WindowExit is ${NO_WINDOW} when the pages have to do it.
Function ShowSetupWindow
    StrCpy $WindowExit ${NO_WINDOW}
    ${GetParameters} $R0
    ClearErrors
    ${GetOptions} $R0 "/CLASSIC" $R1
    ${IfNot} ${Errors}
        Return
    ${EndIf}
    ; An elevated relaunch comes from the pages.
    ClearErrors
    ${GetOptions} $R0 "/ELEVATED" $R1
    ${IfNot} ${Errors}
        Return
    ${EndIf}
    ; The pages warn before an older version replaces a newer one.
    ${If} $ExistingCompare == 1
        Return
    ${EndIf}
    StrCpy $R2 ""
    ${If} $InstallScope == "machine"
        StrCpy $R2 " --everyone"
    ${EndIf}
    ${If} $ExistingVersion != ""
    ${AndIf} $InstallScope == $ExistingScope
        StrCpy $R2 "$R2 --update"
    ${EndIf}
    ${If} $CmdLineDir != ""
        StrCpy $R2 "$R2 --fixed-dir"
    ${EndIf}
    ClearErrors
    ${GetOptions} $R0 "/ALONE" $R1
    ${IfNot} ${Errors}
        StrCpy $R2 "$R2 --alone"
    ${EndIf}
    ; Where UDM goes for everyone, and for this person only.
    StrCpy $R3 $InstallScope
    StrCpy $InstallScope "machine"
    Call ApplyScope
    StrCpy $R4 $INSTDIR
    StrCpy $InstallScope "user"
    Call ApplyScope
    StrCpy $R5 $INSTDIR
    StrCpy $InstallScope $R3
    InitPluginsDir
    ClearErrors
    File "/oname=$PLUGINSDIR\${EXE}" "..\..\dist\${EXE}"
    ${If} ${Errors}
        Return
    ${EndIf}
    ExecWait '"$PLUGINSDIR\${EXE}" --setup "$EXEPATH"$R2 --everyone-dir "$R4" --own-dir "$R5"' $WindowExit
    ${If} ${Errors}
        StrCpy $WindowExit ${NO_WINDOW}
    ${EndIf}
FunctionEnd

Function .onInit
    ; /D=<dir> first, before anything assigns $INSTDIR (see the note
    ; at the removed InstallDir). Drop a trailing backslash so folder
    ; comparisons with $ExistingDir stay exact.
    StrCpy $CmdLineDir $INSTDIR
    StrCpy $CmdLineDirArg ""
    ${If} $CmdLineDir != ""
        StrCpy $1 $CmdLineDir 1 -1
        ${If} $1 == "\"
            StrCpy $CmdLineDir $CmdLineDir -1
        ${EndIf}
        StrCpy $CmdLineDirArg " /D=$CmdLineDir"
    ${EndIf}
    ; Language pin (test lane): the build-time UDM_INSTALLER_LANG choice
    ; wins over the Windows display language; "default" changes nothing.
!if "${UDM_INSTALLER_LANG}" == "vi-VN"
    StrCpy $LANGUAGE ${LANG_VIETNAMESE}
!else if "${UDM_INSTALLER_LANG}" == "en-US"
    StrCpy $LANGUAGE ${LANG_ENGLISH}
!endif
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
    Call DetectExisting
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
    ${IfNot} ${Silent}
        Call ShowSetupWindow
        ${If} $WindowExit != ${NO_WINDOW}
            SetErrorLevel $WindowExit
            Quit
        ${EndIf}
    ${EndIf}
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
                    MessageBox MB_ICONSTOP "$(UdmNeedsAdmin)"
                ${EndIf}
                StrCpy $FailureStage "elevation"
                Call LogSetupFailure
                Abort
            ${EndIf}
            ExecShell "runas" "$EXEPATH" "$R0 /ELEVATED$CmdLineDirArg" SW_SHOWNORMAL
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
    ; An update in place keeps the installed copy's scope.
    ${If} $UpdateMode == 1
        Abort
    ${EndIf}
    !insertmacro MUI_HEADER_TEXT "$(UdmScopeTitle)" "$(UdmScopeSub)"
    nsDialogs::Create 1018
    Pop $0
    ${If} $0 == error
        Abort
    ${EndIf}
    ${NSD_CreateLabel} 0 0 100% 24u "$(UdmScopeIntro)"
    ${NSD_CreateRadioButton} 0 30u 100% 12u "$(UdmScopeMachine)"
    Pop $ScopeMachineRadio
    ${NSD_CreateRadioButton} 0 46u 100% 12u "$(UdmScopeUser)"
    Pop $ScopeUserRadio
    ${If} $InstallScope == "machine"
        ${NSD_SetState} $ScopeMachineRadio ${BST_CHECKED}
    ${Else}
        ${NSD_SetState} $ScopeUserRadio ${BST_CHECKED}
    ${EndIf}
    ${If} $OtherScopeDir != ""
        ${NSD_CreateLabel} 0 66u 100% 24u "$(UdmScopeOther)"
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
            ExecShell "runas" "$EXEPATH" "$R0 /ELEVATED /PERMACHINE$CmdLineDirArg" SW_SHOWNORMAL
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

; Running-instance handling (I1, bounded-wall fix 2026-12-15): the
; GUI has no quit IPC an installer can speak (single-instance is a
; database lock; the only named pipe is the browser-integration
; channel, which needs the pairing secret), and since 0.7.0 closing
; the window hides it to the tray instead of exiting. The old shape
; polled with a fresh powershell + full Win32_Process CIM enumeration
; per poll (16 spawns worst case at 5-8 s each on a loaded machine),
; so an upgrade over a running copy took 201-285 s and blew the
; 180 s journey timeout; UDM-host/cli were not closed at all and
; their locked images were silently skipped by the overwrite.
; Now ONE powershell invocation runs close-running-udm.ps1, which
; finds UDM.exe / UDM-host.exe / UDM-cli.exe processes whose image
; directory is exactly $INSTDIR, asks the GUI window to close, waits
; to a wall-clock deadline, force-terminates only those verified
; install-dir pids (identity re-verified before terminate), and
; reports WAS_RUNNING + exit 0 (clear) / 3 (still running). A UDM
; copy outside $INSTDIR and unrelated processes are never touched.
; Output: $WasRunning = 1 when the GUI was running, $CloseExit =
; the script exit code. Restores SetOutPath to $INSTDIR.
!macro CloseRunningUdmFunc UN STRUN
Function ${UN}LogSetupFailure
    ; Replace the previous record. Never include user paths or helper output.
    ClearErrors
    FileOpen $8 "$TEMP\UDM-setup-failure.log" w
    IfErrors +3
    FileWrite $8 "version=${VERSION} stage=$FailureStage$\r$\n"
    FileClose $8
FunctionEnd
Function ${UN}CloseRunningUdm
    StrCpy $CloseMode ""
    Call ${UN}RunImageHelper
FunctionEnd
Function ${UN}RunImageHelper
    InitPluginsDir
    SetOutPath "$PLUGINSDIR"
    File "close-running-udm.ps1"
    ; NSIS is x86. WOW64 PowerShell cannot read native process paths.
    StrCpy $R7 "powershell.exe"
    IfFileExists "$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe" 0 +2
    StrCpy $R7 "$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe"
    nsExec::ExecToStack /TIMEOUT=20000 '"$R7" -NoProfile -ExecutionPolicy Bypass -File "$PLUGINSDIR\close-running-udm.ps1" -InstallDir "$CloseDir" $CloseMode'
    Pop $CloseExit
    Pop $R9
    DetailPrint $R9
    ${${STRUN}StrStr} $R8 $R9 "WAS_RUNNING=1"
    ${If} $R8 != ""
        StrCpy $WasRunning 1
    ${EndIf}
    ${If} $CloseExit != "0"
        DetailPrint "Could not close or unlock UDM in $CloseDir."
        ${IfNot} ${Silent}
            MessageBox MB_ICONSTOP "Close UDM and retry. Files in $CloseDir are still in use or inaccessible."
        ${EndIf}
        StrCpy $FailureStage "close-images helper=$CloseExit mode=$CloseMode"
        Call ${UN}LogSetupFailure
        SetErrorLevel 3
        ${If} $CloseMode != ""
            SetErrorLevel 5
        ${EndIf}
        Abort
    ${EndIf}
FunctionEnd
!macroend
; File writes directly to a locked destination can abort silently. Stage
; once and retry a failed copy once after the bounded, path-scoped close.
!macro ReplaceImage NAME
    StrCpy $FailureStage "copy-${NAME}"
    System::Call 'kernel32::CopyFileW(w "$PLUGINSDIR\${NAME}", w "$INSTDIR\${NAME}", i 0) i.r0'
    ${If} $0 == 0
        StrCpy $CloseDir "$INSTDIR"
        Call CloseRunningUdm
        System::Call 'kernel32::CopyFileW(w "$PLUGINSDIR\${NAME}", w "$INSTDIR\${NAME}", i 0) i.r0'
        StrCmp $0 "0" install_failed
    ${EndIf}
!macroend

!insertmacro CloseRunningUdmFunc "" ""
!insertmacro CloseRunningUdmFunc "un." "Un"

Section "UDM" SecMain
    SectionIn RO

    StrCpy $WasRunning 0
    StrCpy $CloseDir "$INSTDIR"
    Call CloseRunningUdm

    ; Scope migration: the other scope's copy comes off first
    ; (silently, data kept - a default uninstall). Wait until its
    ; uninstall entry disappears before writing anything, so the
    ; two installs never half-overlap. A machine-scope copy's own
    ; uninstaller elevates itself for its HKLM parts (see the
    ; uninstall section), so this also works machine -> user.
    ${If} $OtherScopeDir != ""
    ${AndIf} $OtherScopeDir != $INSTDIR
        IfFileExists "$OtherScopeDir\uninstall.exe" 0 mig_done
        ; Older uninstallers may miss native processes.
        StrCpy $CloseDir "$OtherScopeDir"
        Call CloseRunningUdm
        nsExec::Exec /TIMEOUT=90000 '"$OtherScopeDir\uninstall.exe" /S _?=$OtherScopeDir'
        Pop $CloseExit
        StrCmp $CloseExit "0" 0 mig_fail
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
            StrCpy $FailureStage "migration"
            Call LogSetupFailure
            ${IfNot} ${Silent}
                MessageBox MB_ICONSTOP "$(UdmOldNotRemoved)"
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

    StrCpy $FailureStage "stage-images"
    ClearErrors
    SetOutPath "$PLUGINSDIR"
    File /oname=${EXE}        "..\..\dist\${EXE}"
    File /oname=${CLIEXE}     "..\..\dist\${CLIEXE}"
    File /oname=${HOSTEXE}    "..\..\dist\${HOSTEXE}"
    IfErrors install_failed
    SetOutPath "$INSTDIR"
    IfErrors install_failed
    !insertmacro ReplaceImage ${EXE}
    !insertmacro ReplaceImage ${CLIEXE}
    !insertmacro ReplaceImage ${HOSTEXE}
    ; Verify the replace actually landed (I1): if the exe on disk is
    ; not the version being installed, the copy was skipped - abort
    ; before the uninstall entry is written, so the entry can never
    ; claim a version the binary does not have.
    ; A scanner may briefly deny reads just after copy. Never accept
    ; an unreadable or mismatched image, even on the last attempt.
    StrCpy $R1 10
    verify_image:
    ClearErrors
    StrCpy $R0 ""
    ${GetFileVersion} "$INSTDIR\${EXE}" $R0
    ${If} $R0 == ""
        IntOp $R1 $R1 - 1
        ${If} $R1 > 0
            Sleep 150
            Goto verify_image
        ${EndIf}
    ${EndIf}
    ${If} $R0 != "${VERSION}.0"
        DetailPrint "The installed ${EXE} is version $R0, not ${VERSION}.0; setup aborted."
        ${IfNot} ${Silent}
            MessageBox MB_ICONSTOP "The installed ${EXE} could not be replaced (it is still version $R0). Setup cannot continue; close ${APPNAME} and run setup again."
        ${EndIf}
        StrCpy $FailureStage "verify-image observed=$R0"
        Call LogSetupFailure
        SetErrorLevel 4
        Abort "The installed ${EXE} could not be replaced; setup aborted."
    ${EndIf}
    ClearErrors
    StrCpy $FailureStage "resources"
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

    IfErrors install_failed
    ; First-trust record: the installer ships the same signing-key pin
    ; the binary was built with, so `UDM-cli update pin` output can be
    ; compared against the installed copy. The pin is public.
    StrCpy $FailureStage "update-pin"
    FileOpen $0 "$INSTDIR\update-pin.txt" w
    FileWrite $0 "signing_key_pin_spki_sha256=${UDM_SPKI_PIN}$\r$\n"
    FileClose $0

    IfErrors install_failed
    ; Durable per-copy scope. Data remains in each user's own profile.
    ClearErrors
    StrCpy $FailureStage "scope"
    FileOpen $0 "$INSTDIR\UDM.install-scope" w
    FileWrite $0 "$InstallScope$\r$\n"
    FileClose $0
    ${If} ${Errors}
        Call LogSetupFailure
        Abort "$(UdmScopeNotRecorded)"
    ${EndIf}

    ; Per-user start menu + desktop shortcut (user profile, not all users).
    CreateDirectory "$SMPROGRAMS\${APPNAME}"
    CreateShortcut "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\${EXE}" 0
    CreateShortcut "$SMPROGRAMS\${APPNAME}\Uninstall ${APPNAME}.lnk" "$INSTDIR\uninstall.exe" "_?=$INSTDIR"
    CreateShortcut "$DESKTOP\${APPNAME}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\${EXE}" 0

    ClearErrors
    StrCpy $FailureStage "uninstall-entry"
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

    IfErrors install_failed
    StrCpy $FailureStage "uninstaller"
    WriteUninstaller "$INSTDIR\uninstall.exe"

    IfErrors install_failed
    ; Per-machine only: re-register the recorded browser callers
    ; into HKLM now, from this elevated context (the host resolves
    ; the scope from the marker just written; zero recorded callers
    ; is a no-op). Per-user installs register from the app, as
    ; before.
    ${If} $InstallScope == "machine"
        StrCpy $FailureStage "register-all"
        ExecWait '"$INSTDIR\${HOSTEXE}" --register-all' $R0
        IfErrors install_failed
        StrCpy $FailureStage "register-all exit=$R0"
        StrCmp $R0 "0" 0 install_failed
    ${EndIf}

    ; A silent run that closed a running copy brings the new build back
    ; up (I1). With pages, "Open UDM" on the last page does it.
    ${If} $WasRunning == 1
    ${AndIf} ${Silent}
        ${GetParameters} $R0
        ClearErrors
        ${GetOptions} $R0 "/NOLAUNCH" $R1
        ${If} ${Errors}
            Call LaunchUdm
        ${Else}
            ; The setup window opens it; 10 says that UDM was running.
            SetErrorLevel 10
        ${EndIf}
        ClearErrors
    ${EndIf}
    Goto install_done
    install_failed:
        Call LogSetupFailure
        SetErrorLevel 4
        Abort
    install_done:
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
        MessageBox MB_ICONEXCLAMATION "$(UdmMachineKeysLeft)" /SD IDOK
    rmhk_done:
    Delete "$TEMP\udm-hklm-uninstall.exe"
    Delete "$TEMP\udm-hklm-only.ini"
FunctionEnd

; As ShowSetupWindow. A copy of UDM.exe shows it, since the real one goes.
Function un.ShowSetupWindow
    StrCpy $WindowExit ${NO_WINDOW}
    ${UnStrStr} $R1 $CMDLINE "/CLASSIC"
    ${If} $R1 != ""
        Return
    ${EndIf}
    StrCpy $R2 ""
    ${If} $UnScope == "machine"
        StrCpy $R2 " --everyone"
    ${EndIf}
    ${UnStrStr} $R1 $CMDLINE "/ALONE"
    ${If} $R1 != ""
        StrCpy $R2 "$R2 --alone"
    ${EndIf}
    ; The updater replaces UDM.exe and not this file, so UDM.exe may be newer.
    ; An older one may have no such window.
    ${GetFileVersion} "$INSTDIR\${EXE}" $R3
    ${VersionCompare} "$R3" "${VERSION}.0" $R3
    ${If} $R3 == 2
        Return
    ${EndIf}
    InitPluginsDir
    ClearErrors
    CopyFiles /SILENT "$INSTDIR\${EXE}" "$PLUGINSDIR\${EXE}"
    ${If} ${Errors}
        Return
    ${EndIf}
    ExecWait '"$PLUGINSDIR\${EXE}" --setup-remove "$INSTDIR"$R2' $WindowExit
    ${If} ${Errors}
        StrCpy $WindowExit ${NO_WINDOW}
    ${EndIf}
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
            ; Ten minutes: the setup window may stay open on "Removed".
            IntCmp $R2 1200 sd_gone sd_poll sd_gone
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
    ${UnStrStr} $R1 $CMDLINE "/REMOVEDATA"
    ${If} $R1 != ""
        StrCpy $RemoveAllData 1
    ${EndIf}
    ${IfNot} ${Silent}
        Call un.ShowSetupWindow
        ${If} $WindowExit != ${NO_WINDOW}
            SetErrorLevel $WindowExit
            Quit
        ${EndIf}
    ${EndIf}
FunctionEnd

Function un.RemoveImages
    StrCpy $CloseMode "-RemoveImages"
    Call un.RunImageHelper
    ; Helper emits ASIDE=<32 hex digits> first. Only retry the exact
    ; names it used this run, never a wildcard over user files.
    StrCpy $R8 $R9 6
    ${If} $R8 == "ASIDE="
        StrCpy $R8 $R9 32 6
        Delete /REBOOTOK "$INSTDIR\${EXE}.$R8.old"
        Delete /REBOOTOK "$INSTDIR\${CLIEXE}.$R8.old"
        Delete /REBOOTOK "$INSTDIR\${HOSTEXE}.$R8.old"
    ${EndIf}
FunctionEnd

Section "Uninstall"
    StrCpy $WasRunning 0
    StrCpy $CloseDir "$INSTDIR"
    Call un.CloseRunningUdm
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
    Call un.RemoveImages
    Delete "$DESKTOP\${APPNAME}.lnk"
    Delete "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk"
    Delete "$SMPROGRAMS\${APPNAME}\Uninstall ${APPNAME}.lnk"
    RMDir "$SMPROGRAMS\${APPNAME}"
    ; The toast AppUserModelID registration UDM writes for itself
    ; (crates/gui/src/toast.rs). Per user, like the app writes it.
    DeleteRegKey HKCU "Software\Classes\AppUserModelId\Cino.UDM"
    ; The class that answers a click on a notification, same file.
    DeleteRegKey HKCU "Software\Classes\CLSID\{E06DA550-1BFC-4C32-AFE1-43388E899B72}"

    ; The uninstall entry lives in this install's scope hive. The
    ; HKLM delete from an unelevated run fails silently - the
    ; elevated /HKLMONLY pass below removes it for real (it is told
    ; to via its INI whenever this uninstall is the machine one).
    ${If} $UnScope == "machine"
        DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}"
    ${Else}
        DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}"
    ${EndIf}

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
    ; updater appends update.log on every outcome (up to 0.15.0:
    ; update-check.log) and
    ; writes the update-checks-enabled flag when checks are toggled
    ; (crates/core/src/updater.rs LOG_FILE / CHECKS_FLAG_FILE,
    ; both joined onto the install base = this dir); an update swap
    ; steps each binary aside to a <name>.old or .old-1 sibling that finalize
    ; cleans on the next launch - a machine that never relaunches
    ; still holds them at uninstall time. Each is deleted by name so
    ; the plain RMDir below stays fail-loud for any future runtime
    ; file. These deletes run before the self-delete handoff below,
    ; so the detached helper inherits an already-emptied dir.
    Delete "$INSTDIR\update.log"
    Delete "$INSTDIR\update-check.log"
    Delete "$INSTDIR\update-checks-enabled"
    Delete "$INSTDIR\${EXE}.old"
    Delete "$INSTDIR\${CLIEXE}.old"
    Delete "$INSTDIR\${HOSTEXE}.old"
    Delete "$INSTDIR\*.old-*"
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
