Unicode true
RequestExecutionLevel user
SetCompressor /SOLID lzma
!include x64.nsh

!define TITLE_PCSentinel "PC Sentinel"
!define TITLE_CodeRedAlarm "Code Red Alarm"
!define TITLE_UltraDock "Ultra Dock"
!define TITLE_UltraSuite "Ultra Suite"
!define DISPLAY "${TITLE_${PRODUCT}} 4 Alpha"
!define HOME "$LOCALAPPDATA\Programs\${PRODUCT}4-Alpha"
!define MENU "$SMPROGRAMS\${DISPLAY}"
!define ARP "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT}4-Alpha"
Name "${DISPLAY} (${VERSION})"
OutFile "${SETUP}"
Icon "${ICON_${PRODUCT}}"
UninstallIcon "${ICON_${PRODUCT}}"
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

; Never accept /D or an uninstaller's working directory as a deletion root.
!macro Init
    SetShellVarContext current
    StrCpy $INSTDIR "${HOME}"
!macroend

Function .onInit
    !insertmacro Init
    ${IfNot} ${RunningX64}
        MessageBox MB_OK|MB_ICONSTOP "64-bit Windows is required." /SD IDOK
        Abort
    ${EndIf}
FunctionEnd

Function un.onInit
    !insertmacro Init
FunctionEnd

!macro AddMode ID
    File "/oname=${ID}4.exe" "${BINARY}"
    File "/oname=${ID}4.ico" "${ICON_${ID}}"
    CreateShortcut "${MENU}\${TITLE_${ID}} 4 Alpha.lnk" "$INSTDIR\${ID}4.exe" "" "$INSTDIR\${ID}4.ico"
    IfErrors failed
!macroend

!macro RemoveMode ID
    Delete "${MENU}\${TITLE_${ID}} 4 Alpha.lnk"
    Delete "$INSTDIR\${ID}4.exe"
    Delete "$INSTDIR\${ID}4.ico"
!macroend

!macro Modes action
    !insertmacro ${action} ${PRODUCT}
    !if "${PRODUCT}" == "UltraSuite"
        !insertmacro ${action} PCSentinel
        !insertmacro ${action} CodeRedAlarm
        !insertmacro ${action} UltraDock
    !endif
!macroend

Var Rollback
Section "Install"
    ; Fresh installs only. Never merge with another installation or Start group.
    IfFileExists "$INSTDIR\*.*" occupied
    IfFileExists "${MENU}\*.*" occupied
    ClearErrors
    ReadRegStr $0 HKCU "${ARP}" "UninstallString"
    IfErrors fresh occupied
  occupied:
    MessageBox MB_OK|MB_ICONSTOP "${DISPLAY} already exists. Uninstall that alpha first." /SD IDOK
    Abort
  fresh:
    StrCpy $Rollback 1
    ClearErrors
    SetOutPath "$INSTDIR"
    CreateDirectory "${MENU}"
    IfErrors failed
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    IfErrors failed
    !insertmacro Modes AddMode
    WriteRegStr HKCU "${ARP}" "DisplayName" "${DISPLAY}"
    WriteRegStr HKCU "${ARP}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${ARP}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${ARP}" "DisplayIcon" "$INSTDIR\${PRODUCT}4.ico"
    WriteRegStr HKCU "${ARP}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegDWORD HKCU "${ARP}" "NoModify" 1
    WriteRegDWORD HKCU "${ARP}" "NoRepair" 1
    IfErrors failed
    Goto done
  failed:
    Abort "Could not install ${DISPLAY}."
  done:
SectionEnd

Function .onInstFailed
    StrCmp $Rollback 1 0 skip
    SetOutPath "$TEMP"
    !insertmacro Modes RemoveMode
    Delete "$INSTDIR\Uninstall.exe"
    DeleteRegKey HKCU "${ARP}"
    RMDir "${MENU}"
    RMDir "$INSTDIR"
  skip:
FunctionEnd

Section "Uninstall"
    SetOutPath "$TEMP"
    ClearErrors
    !insertmacro Modes RemoveMode
    IfErrors 0 removed
    MessageBox MB_OK|MB_ICONSTOP "Close ${DISPLAY} and retry uninstall." /SD IDOK
    Abort
  removed:
    Delete "$INSTDIR\Uninstall.exe"
    DeleteRegKey HKCU "${ARP}"
    RMDir "${MENU}"
    RMDir "$INSTDIR"
SectionEnd
