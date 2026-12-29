; Uninstalling never deletes the recorded meetings, whatever the checkbox on the uninstall page says.
!macro NSIS_HOOK_PREUNINSTALL
  StrCpy $DeleteAppDataCheckboxState 0
!macroend
