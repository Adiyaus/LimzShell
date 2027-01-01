; LimzShell v2.1.0 Native - Per-User NSIS MUI2 Installer (Zero UAC)
Unicode True

!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"

!ifndef APP_VERSION
  !define APP_VERSION "2.1.0"
!endif
!ifndef OUT_FILE
  !define OUT_FILE "..\..\dist-v2\LimzShell_${APP_VERSION}_x64-setup.exe"
!endif
!ifndef BIN_DIR
  !define BIN_DIR "..\..\crates\target\release"
!endif
!ifndef ICON_FILE
  !define ICON_FILE "..\..\crates\limzshell-native\assets\icon.ico"
!endif

!define APP_NAME "LimzShell"
!define APP_PUBLISHER "LimzShell"
!define APP_EXE "limzshell-native.exe"
!define WATCHDOG_EXE "limzshell-watchdog.exe"
!define UNINSTALL_REG_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\LimzShell"
!define AUTOSTART_REG_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define STARTUP_APPROVED_REG_KEY "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"

Name "${APP_NAME} ${APP_VERSION}"
OutFile "${OUT_FILE}"
InstallDir "$LOCALAPPDATA\LimzShell"
InstallDirRegKey HKCU "${UNINSTALL_REG_KEY}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!define MUI_ABORTWARNING
!define MUI_ICON "${ICON_FILE}"
!define MUI_UNICON "${ICON_FILE}"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Launch ${APP_NAME}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_UNPAGE_FINISH

!insertmacro MUI_LANGUAGE "English"

; Helper macro to gracefully stop running LimzShell processes without killing child app trees.
!macro StopLimzShellProcesses
  Push $0
  Push $1
  Push $2

  ; Request graceful restore & quit from running LimzShell v2 tray window (WM_COMMAND=0x0111, MENU_RESTORE_AND_QUIT=1004).
  System::Call 'user32::FindWindowW(w "LimzShellNativeTray", i 0) p .r0'
  ${If} $0 != 0
    System::Call 'user32::PostMessageW(p r0, i 0x0111, p 1004, p 0)'
  ${EndIf}

  ; Poll up to ~5s until limzshell-native.exe actually exits (tray window closing alone is not enough).
  StrCpy $2 0
  ${Do}
    nsExec::ExecToStack 'cmd.exe /C tasklist /FI "IMAGENAME eq limzshell-native.exe" /NH | findstr /I /C:"limzshell-native.exe"'
    Pop $0
    Pop $1
    ${If} $0 != 0
      ${ExitDo}
    ${EndIf}
    IntOp $2 $2 + 1
    ${If} $2 >= 20
      ${ExitDo}
    ${EndIf}
    Sleep 250
  ${Loop}

  ; Fallback: force-stop only limzshell-native.exe (no /T), giving watchdog time to restore taskbar & work area.
  ${If} $0 == 0
    nsExec::ExecToStack 'taskkill /F /IM limzshell-native.exe'
    Pop $0
    Pop $1
    Sleep 1200
  ${EndIf}

  ; Stop watchdog (if still alive) and legacy v1 limzshell.exe without /T process-tree kill.
  nsExec::ExecToStack 'taskkill /F /IM limzshell-watchdog.exe'
  Pop $0
  Pop $1
  nsExec::ExecToStack 'taskkill /IM limzshell.exe'
  Pop $0
  Pop $1
  Sleep 400
  nsExec::ExecToStack 'taskkill /F /IM limzshell.exe'
  Pop $0
  Pop $1
  Sleep 200

  Pop $2
  Pop $1
  Pop $0
!macroend

; Helper macro to ensure native Windows Taskbar windows are visible.
!macro RestoreWindowsTaskbar
  System::Call 'user32::FindWindowW(w "Shell_TrayWnd", i 0) p .r0'
  ${If} $0 != 0
    System::Call 'user32::ShowWindow(p r0, i 5)'
  ${EndIf}
  System::Call 'user32::FindWindowW(w "Shell_SecondaryTrayWnd", i 0) p .r1'
  ${If} $1 != 0
    System::Call 'user32::ShowWindow(p r1, i 5)'
  ${EndIf}
!macroend

Section "LimzShell Core (Required)" SecCore
  SectionIn RO

  !insertmacro StopLimzShellProcesses

  SetOutPath "$INSTDIR"
  File "${BIN_DIR}\${APP_EXE}"
  File "${BIN_DIR}\${WATCHDOG_EXE}"
  File /oname=icon.ico "${ICON_FILE}"

  ; Start Menu shortcut
  CreateDirectory "$SMPROGRAMS\${APP_NAME}"
  CreateShortCut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\icon.ico" 0
  CreateShortCut "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk" "$INSTDIR\Uninstall.exe" "" "$INSTDIR\icon.ico" 0

  ; Write uninstaller and Add/Remove Programs metadata (HKCU)
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0

  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "DisplayIcon" "$INSTDIR\icon.ico"
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTALL_REG_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_REG_KEY}" "NoRepair" 1
  WriteRegDWORD HKCU "${UNINSTALL_REG_KEY}" "EstimatedSize" "$0"

  ; Refresh existing autostart entry on upgrade so moved installs stay valid
  ReadRegStr $0 HKCU "${AUTOSTART_REG_KEY}" "${APP_NAME}"
  nsExec::ExecToStack 'schtasks /Query /TN LimzShellAutoStart'
  Pop $1
  Pop $2
  ${If} $0 != ""
  ${OrIf} $1 == 0
    nsExec::ExecToStack '"$INSTDIR\${APP_EXE}" --register-autostart'
    Pop $3
    Pop $4
  ${EndIf}
SectionEnd

Section "Desktop Shortcut" SecDesktop
  CreateShortCut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\icon.ico" 0
SectionEnd

Section "Start LimzShell with Windows" SecAutostart
  nsExec::ExecToStack '"$INSTDIR\${APP_EXE}" --register-autostart'
  Pop $0
  Pop $1
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecCore} "Installs LimzShell v${APP_VERSION} Native Shell and detached Watchdog."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "Creates a Desktop shortcut to launch LimzShell."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecAutostart} "Automatically starts LimzShell when you sign in to Windows."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  !insertmacro StopLimzShellProcesses
  !insertmacro RestoreWindowsTaskbar

  ; Remove autostart entries (HKCU Run + legacy v1.7.x Scheduled Task)
  DeleteRegValue HKCU "${AUTOSTART_REG_KEY}" "${APP_NAME}"
  DeleteRegValue HKCU "${STARTUP_APPROVED_REG_KEY}" "${APP_NAME}"
  nsExec::ExecToStack 'schtasks /Delete /TN LimzShellAutoStart /F'
  Pop $0
  Pop $1

  ; Remove installed binaries & shortcuts
  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\${WATCHDOG_EXE}"
  Delete "$INSTDIR\icon.ico"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"

  Delete "$DESKTOP\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk"
  RMDir "$SMPROGRAMS\${APP_NAME}"

  DeleteRegKey HKCU "${UNINSTALL_REG_KEY}"

  ; Optional user config removal
  MessageBox MB_YESNO|MB_ICONQUESTION "Remove your LimzShell settings and configuration in %APPDATA%\LimzShell?" /SD IDNO IDYES remove_cfg IDNO keep_cfg
  remove_cfg:
    RMDir /r "$APPDATA\LimzShell"
    RMDir /r "$APPDATA\com.limzshell.app"
  keep_cfg:
SectionEnd
