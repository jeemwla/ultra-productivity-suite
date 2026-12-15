!include "${__FILEDIR__}\installer-welcome.nsh"
; Ultra Suite installer hooks (Tauri NSIS)

; Optional full hardware sensors step (sensor helper service plus the PawnIO driver), see installer-sensors.nsh
!include "${__FILEDIR__}\installer-sensors.nsh"

!macro NSIS_HOOK_PREINSTALL
  EnumRegValue $0 HKCU "Software\UltraSuite\Standalone" 0
  ${If} $0 != ""
    MessageBox MB_OK|MB_ICONSTOP "Individual apps are installed. Update those apps separately instead of installing the bundle." /SD IDOK
    Abort
  ${EndIf}
  ; Updating over a running copy: quit it cleanly first, so Ultra Dock puts every taskbar button back
  IfFileExists "$INSTDIR\${MAINBINARYNAME}.exe" 0 +3
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --quit'
    Sleep 1500
  ; --quit only stops a background core that this window started. A core left from an earlier session keeps running
  ; and locks its files, so stop it (as the uninstaller does). Alarms are back as soon as the new version starts.
  nsExec::Exec 'taskkill /IM ultrasuite-core.exe /F'
  Sleep 1000
  ; Remove the previous version's bundled program files, so files dropped from the package do not linger after an
  ; upgrade. Only the program's own core folder is removed; alarms and settings live in %LOCALAPPDATA%\UltraSuite and
  ; %APPDATA%\UltraSuite, which are separate folders. Guard against an empty install path.
  StrCmp "$INSTDIR" "" ultra_skip_clean
  IfFileExists "$INSTDIR\${MAINBINARYNAME}.exe" 0 ultra_skip_clean
    RMDir /r "$INSTDIR\core"
    RMDir /r "$INSTDIR\appicons"
  ultra_skip_clean:
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro COMPLETE_WELCOME
  ; Start menu entries for each app
  CreateDirectory "$SMPROGRAMS"
  CreateShortCut "$SMPROGRAMS\Code Red Alarm.lnk" "$INSTDIR\${MAINBINARYNAME}.exe" "--open alarm" "$INSTDIR\appicons\alarm.ico" 0
  CreateShortCut "$SMPROGRAMS\PC Sentinel.lnk" "$INSTDIR\${MAINBINARYNAME}.exe" "--open sentinel" "$INSTDIR\appicons\sentinel.ico" 0
  CreateShortCut "$SMPROGRAMS\Ultra Dock.lnk" "$INSTDIR\${MAINBINARYNAME}.exe" "--show-dock" "$INSTDIR\appicons\dock.ico" 0

  ; Clean up what older versions left behind: the separate Laptop Pack add-on
  ; (its battery features are built into PC Sentinel now)
  RMDir /r "$APPDATA\UltraSuite\addons\laptop_pack"
  RMDir "$APPDATA\UltraSuite\addons"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\UltraSuiteLaptopPack"

  ; Full hardware sensors for PC Sentinel: asked once, Yes by default, one Windows permission prompt
  !insertmacro ULTRA_SENSOR_SETUP "Public" "UltraSuiteSensorHelper" "Ultra Suite Sensor Helper" "$APPDATA\UltraSuite" "$LOCALAPPDATA\UltraSuite"

  ; Ask once about anonymous stats (never in silent installs)
  CreateDirectory "$APPDATA\UltraSuite"
  IfSilent ultra_no_consent
  MessageBox MB_YESNO|MB_ICONQUESTION "Help make Ultra Suite better?$\r$\n$\r$\nSend anonymous install and uninstall counts. No names, files or personal data are collected, and you can turn this off at any time." IDYES ultra_yes
  ultra_no_consent:
    FileOpen $0 "$APPDATA\UltraSuite\consent.txt" w
    FileWrite $0 "no"
    FileClose $0
    Goto ultra_done
  ultra_yes:
    FileOpen $0 "$APPDATA\UltraSuite\consent.txt" w
    FileWrite $0 "yes"
    FileClose $0
    Exec '"$INSTDIR\${MAINBINARYNAME}.exe" --background --event install'
  ultra_done:
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Optional "why are you leaving?" survey (skipped in silent uninstalls)
  IfSilent +2
  ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --uninstall-survey'
  ; Quit cleanly first so every taskbar button Ultra Dock tucked away comes back; force only as a last resort
  ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --quit'
  Sleep 1500
  nsExec::Exec 'taskkill /IM "${MAINBINARYNAME}.exe" /F'
  nsExec::Exec 'taskkill /IM ultrasuite-core.exe /F'
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "UltraSuite"
  ; This edition's sensor helper service goes too (not during /UPDATE). PawnIO stays for other programs.
  !insertmacro ULTRA_SENSOR_REMOVE "Public" "UltraSuiteSensorHelper" "Ultra Suite Sensor Helper" "$LOCALAPPDATA\UltraSuite"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  Delete "$SMPROGRAMS\Code Red Alarm.lnk"
  Delete "$SMPROGRAMS\PC Sentinel.lnk"
  Delete "$SMPROGRAMS\Ultra Dock.lnk"
!macroend
