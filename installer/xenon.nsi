; Xenon installer (NSIS 3). Per-user install: no administrator rights needed.
; Build: makensis -DSRC=<distribution folder> -DICON=<xenon.ico> -DOUT=<Xenon-Setup.exe> installer/xenon.nsi
Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma
SetCompressorDictSize 64
RequestExecutionLevel user

!define APP "Xenon"
!define VERSION "1.6.0"
!define UNINST "Software\Microsoft\Windows\CurrentVersion\Uninstall\Xenon"

Name "${APP}"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\Xenon"
InstallDirRegKey HKCU "${UNINST}" "InstallLocation"
BrandingText "Xenon ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Xenon"
VIAddVersionKey "FileDescription" "Xenon Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Xenon contributors"

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
; First file or folder name in DIR into $R1, "" when it is empty.
!macro FirstIn DIR
  FindFirst $R0 $R1 "${DIR}\*.*"
  ${Do}
    ${If} $R1 != "."
    ${AndIf} $R1 != ".."
      ${ExitDo}
    ${EndIf}
    FindNext $R0 $R1
  ${Loop}
  FindClose $R0
!macroend
!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "Xenon"
!define MUI_WELCOMEPAGE_TEXT "Everything you need in a browser. Nothing you don't.$\r$\n$\r$\nXenon installs for your Windows account only and does not need administrator rights."
!define MUI_FINISHPAGE_RUN "$INSTDIR\Xenon.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Start Xenon"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; Xenon itself runs "Xenon-Setup.exe /S /UPDATE" and quits (xenon/src/update.rs);
; the profile to reopen is in XENON_UPDATE_PROFILE.
Var Update
Var XenonProfile
Var Tries

Function .onInit
  ${GetParameters} $0
  ReadEnvStr $XenonProfile XENON_UPDATE_PROFILE
  ClearErrors
  ${GetOptions} $0 "/UPDATE" $1
  ${IfNot} ${Errors}
    StrCpy $Update 1
    Banner::show /set 76 "Updating Xenon" "It opens again by itself."
  ${EndIf}
FunctionEnd

; Half a second to wait for a locked file; gives up after 30 seconds.
!macro WaitOrGiveUp
  IntOp $Tries $Tries + 1
  ${If} $Tries > 60
    MessageBox MB_OK|MB_ICONEXCLAMATION "Xenon is still running. Close all its windows, then run this setup again." /SD IDOK
    Call Rollback
    Abort
  ${EndIf}
  Sleep 500
!macroend

; Put the old files back.
Function Rollback
  ${Do}
    !insertmacro FirstIn "$INSTDIR\.old"
    ${If} $R1 == ""
      ${ExitDo}
    ${EndIf}
    RMDir /r "$INSTDIR\$R1"
    Delete "$INSTDIR\$R1"
    ClearErrors
    Rename "$INSTDIR\.old\$R1" "$INSTDIR\$R1"
  ${LoopUntil} ${Errors}
FunctionEnd

Section "Xenon" SecMain
  SectionIn RO
  ; Unpack beside the old files first, then swap: a full disk or a crash while unpacking leaves the old
  ; Xenon working. Only program files are replaced; user data lives in %LOCALAPPDATA%\Xenon and is kept.
  SetOutPath "$INSTDIR"
  RMDir /r "$INSTDIR\.new"
  RMDir /r "$INSTDIR\.old"
  SetOutPath "$INSTDIR\.new"
  ClearErrors
  File /r "${SRC}/*.*"
  ${If} ${Errors}
    Abort
  ${EndIf}
  SetOutPath "$INSTDIR"

  ; A running Xenon.exe cannot be opened for writing.
  ${DoWhile} ${FileExists} "$INSTDIR\Xenon.exe"
    ClearErrors
    FileOpen $0 "$INSTDIR\Xenon.exe" a
    ${IfNot} ${Errors}
      FileClose $0
      ${ExitDo}
    ${EndIf}
    !insertmacro WaitOrGiveUp
  ${Loop}

  CreateDirectory "$INSTDIR\.old"
  ${Do}
    !insertmacro FirstIn "$INSTDIR\.new"
    ${If} $R1 == ""
      ${ExitDo}
    ${EndIf}
    ClearErrors
    ${If} ${FileExists} "$INSTDIR\$R1"
      Rename "$INSTDIR\$R1" "$INSTDIR\.old\$R1"
    ${EndIf}
    ${IfNot} ${Errors}
      Rename "$INSTDIR\.new\$R1" "$INSTDIR\$R1"
    ${EndIf}
    ${If} ${Errors}
      !insertmacro WaitOrGiveUp
    ${EndIf}
  ${Loop}
  RMDir "$INSTDIR\.new"
  RMDir /r "$INSTDIR\.old"
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  ${If} $Update != 1 ; an update leaves shortcuts alone: the user may have deleted them
    CreateShortcut "$SMPROGRAMS\Xenon.lnk" "$INSTDIR\Xenon.exe" "" "$INSTDIR\Xenon.exe" 0
    CreateShortcut "$DESKTOP\Xenon.lnk" "$INSTDIR\Xenon.exe" "" "$INSTDIR\Xenon.exe" 0
  ${EndIf}

  ; Register as a browser candidate (http/https/.html) for this user; Windows asks the user to choose the default.
  ExecWait '"$INSTDIR\Xenon.exe" --register-browser'

  WriteRegStr HKCU "${UNINST}" "DisplayName" "Xenon"
  WriteRegStr HKCU "${UNINST}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST}" "Publisher" "Xenon"
  WriteRegStr HKCU "${UNINST}" "DisplayIcon" "$INSTDIR\Xenon.exe,0"
  WriteRegStr HKCU "${UNINST}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UNINST}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST}" "NoRepair" 1
  WriteRegDWORD HKCU "${UNINST}" "EstimatedSize" 460000
SectionEnd

Function .onInstSuccess
  ${If} $Update == 1
    Banner::destroy
    Exec '"$INSTDIR\Xenon.exe" "--xenon-profile=$XenonProfile" --restore-session'
  ${EndIf}
FunctionEnd

Function .onInstFailed
  SetOutPath "$INSTDIR"
  RMDir /r "$INSTDIR\.new"
  RMDir "$INSTDIR\.old" ; only if empty: it can hold old files that could not be put back
  ${If} $Update == 1
    Banner::destroy
    Exec '"$INSTDIR\Xenon.exe" "--xenon-profile=$XenonProfile" --restore-session --update-failed'
  ${EndIf}
FunctionEnd

Section "Uninstall"
  ExecWait '"$INSTDIR\Xenon.exe" --unregister-browser'
  Delete "$SMPROGRAMS\Xenon.lnk"
  Delete "$DESKTOP\Xenon.lnk"
  RMDir /r "$INSTDIR"
  DeleteRegKey HKCU "${UNINST}"
  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Also delete your Xenon data (bookmarks, history, saved passwords, settings)?$\r$\n$\r$\nChoose No to keep it for a future installation." /SD IDNO IDNO keep
    RMDir /r "$LOCALAPPDATA\Xenon"
  keep:
SectionEnd
