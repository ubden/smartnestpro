; winget and other tools remove the program with this command, without opening a window.
!macro NSIS_HOOK_POSTINSTALL
  WriteRegStr SHCTX "${UNINSTKEY}" "QuietUninstallString" "$\"$INSTDIR\uninstall.exe$\" /S"
!macroend

; Installing over an older copy makes the "previous" owner of .snest our own class,
; so the stock uninstaller would leave the extension pointing at nothing.
!macro NSIS_HOOK_POSTUNINSTALL
  ReadRegStr $R0 SHCTX "Software\Classes\.snest" ""
  ${If} $R0 == ""
  ${OrIf} $R0 == "SmartNestPro projesi"
    DeleteRegKey SHCTX "Software\Classes\.snest"
  ${EndIf}
!macroend
