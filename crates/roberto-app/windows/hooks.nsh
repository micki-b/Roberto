; Roberto's additions to Tauri's installer (tauri.windows.conf.json).

; "Delete the application data" also deletes the saved list and its key, which
; keep Roberto's old name (docs/DESIGN.md). Not when updating.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext current
    RmDir /r "$APPDATA\Redactor"
    nsExec::Exec '"$SYSDIR\cmdkey.exe" /delete:saved-lists.Redactor'
    Pop $0
  ${EndIf}
!macroend
