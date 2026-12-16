!include nsDialogs.nsh
Var WelcomeDialog
Var WelcomeSource
Var WelcomeConsent
Var WelcomeAnswer

; This include precedes the Tauri welcome page. Never display a survey in the app.
Page custom FirstInstallWelcome FirstInstallLeave
Function FirstInstallWelcome
  StrCpy $WelcomeAnswer ""
  IfSilent skipWelcome
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/UPDATE" $R1
  IfErrors +2
  Goto skipWelcome
  ClearErrors
  ${GetOptions} $R0 "/P" $R1
  IfErrors +2
  Goto skipWelcome
  ClearErrors
  ReadRegStr $R0 HKCU "Software\UltraSuite\Setup" "Welcomed"
  StrCmp $R0 "yes" skipWelcome
  IfFileExists "$APPDATA\UltraSuite\consent.txt" skipWelcome
  IfFileExists "$LOCALAPPDATA\Ultra Suite\Ultra Suite.exe" skipWelcome
  EnumRegValue $R0 HKCU "Software\UltraSuite\Standalone" 0
  StrCmp $R0 "" +2
  Goto skipWelcome
  nsDialogs::Create 1018
  Pop $WelcomeDialog
  ${If} $WelcomeDialog == error
    Abort
  ${EndIf}
  ${NSD_CreateLabel} 0 2u 100% 22u "Welcome! How did you hear about us?"
  Pop $R0
  ${NSD_CreateDropList} 0 28u 90% 120u ""
  Pop $WelcomeSource
  ${NSD_CB_AddString} $WelcomeSource "A friend"
  ${NSD_CB_AddString} $WelcomeSource "Web search"
  ${NSD_CB_AddString} $WelcomeSource "A video"
  ${NSD_CB_AddString} $WelcomeSource "Reddit or a forum"
  ${NSD_CB_AddString} $WelcomeSource "Social media"
  ${NSD_CB_AddString} $WelcomeSource "GitHub"
  ${NSD_CB_AddString} $WelcomeSource "Other"
  ${NSD_CreateCheckbox} 0 60u 100% 22u "Share this answer, app name and version with the developer."
  Pop $WelcomeConsent
  ${NSD_CreateLabel} 0 88u 100% 36u "Optional. Select Next to skip. No answer is sent unless you check the box and finish installing."
  Pop $R0
  nsDialogs::Show
  Return
  skipWelcome:
  ClearErrors
  Abort
FunctionEnd
Function FirstInstallLeave
  StrCpy $WelcomeAnswer ""
  ${NSD_GetState} $WelcomeConsent $R0
  ${If} $R0 == ${BST_CHECKED}
    SendMessage $WelcomeSource ${CB_GETCURSEL} 0 0 $R0
    ${If} $R0 >= 0
    ${AndIf} $R0 < 7
      StrCpy $WelcomeAnswer $R0
    ${EndIf}
  ${EndIf}
FunctionEnd
!macro COMPLETE_WELCOME
  WriteRegStr HKCU "Software\UltraSuite\Setup" "Welcomed" "yes"
  ${If} $WelcomeAnswer != ""
    Exec '"$INSTDIR\${MAINBINARYNAME}.exe" --referral $WelcomeAnswer'
    StrCpy $WelcomeAnswer ""
  ${EndIf}
!macroend
