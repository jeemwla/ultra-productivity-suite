!include "${__FILEDIR__}\installer-welcome.nsh"
; Standalone applications must never kill a sibling's process by image name.
!include "${__FILEDIR__}\installer-sensors.nsh"

; Tauri includes this file before defining MAINBINARYNAME. Resolve the app
; when Tauri expands the first hook, not while it reads the include.
!macro NSIS_HOOK_PREINSTALL
!if "${MAINBINARYNAME}" == "PC Sentinel"
  !define APP_RUN_NAME "PCSentinel"
!else if "${MAINBINARYNAME}" == "Code Red Alarm"
  !define APP_RUN_NAME "CodeRedAlarm"
!else if "${MAINBINARYNAME}" == "Ultra Dock"
  !define APP_RUN_NAME "UltraDock"
!else
  !error "Unknown standalone app"
!endif

  ReadRegStr $0 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Ultra Suite" "UninstallString"
  ${If} $0 != ""
  ${OrIf} ${FileExists} "$LOCALAPPDATA\Ultra Suite\Ultra Suite.exe"
    MessageBox MB_OK|MB_ICONSTOP "Ultra Suite is already installed. Keep using the bundle, or back up your alarms and remove the bundle before switching to individual apps." /SD IDOK
    Abort
  ${EndIf}
  ${If} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --quit'
    Sleep 1500
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro COMPLETE_WELCOME
  WriteRegStr HKCU "Software\UltraSuite\Standalone" "${APP_RUN_NAME}" "$INSTDIR"
  !if "${MAINBINARYNAME}" == "PC Sentinel"
    !insertmacro ULTRA_SENSOR_SETUP "Public" "UltraSuiteSensorHelper" "Ultra Suite Sensor Helper" "$APPDATA\UltraSuite" "$LOCALAPPDATA\UltraSuite"
  !endif
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --quit'
  Sleep 1500
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${APP_RUN_NAME}"
  !if "${MAINBINARYNAME}" == "PC Sentinel"
    !insertmacro ULTRA_SENSOR_REMOVE "Public" "UltraSuiteSensorHelper" "Ultra Suite Sensor Helper" "$LOCALAPPDATA\UltraSuite"
  !endif
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegValue HKCU "Software\UltraSuite\Standalone" "${APP_RUN_NAME}"
!macroend
