; Xenon installer (NSIS 3). Per-user install: no administrator rights needed.
; Build: makensis -DSRC=<distribution folder> -DICON=<xenon.ico> -DOUT=<Xenon-Setup.exe> installer/xenon.nsi
Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma
SetCompressorDictSize 64
RequestExecutionLevel user

!define APP "Xenon"
!define VERSION "1.1.0"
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

Section "Xenon" SecMain
  SectionIn RO
  SetOutPath "$INSTDIR"
  ; Replace the program files only; user data lives in %LOCALAPPDATA%\Xenon and is kept.
  File /r "${SRC}/*.*"
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  CreateShortcut "$SMPROGRAMS\Xenon.lnk" "$INSTDIR\Xenon.exe" "" "$INSTDIR\Xenon.exe" 0
  CreateShortcut "$DESKTOP\Xenon.lnk" "$INSTDIR\Xenon.exe" "" "$INSTDIR\Xenon.exe" 0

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

Section "Uninstall"
  ExecWait '"$INSTDIR\Xenon.exe" --unregister-browser'
  Delete "$SMPROGRAMS\Xenon.lnk"
  Delete "$DESKTOP\Xenon.lnk"
  RMDir /r "$INSTDIR"
  DeleteRegKey HKCU "${UNINST}"
  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Also delete your Xenon data (bookmarks, history, saved passwords, settings)?$\r$\n$\r$\nChoose No to keep it for a future installation." IDNO keep
    RMDir /r "$LOCALAPPDATA\Xenon"
  keep:
SectionEnd
