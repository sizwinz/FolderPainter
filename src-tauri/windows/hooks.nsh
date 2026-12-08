!macro NSIS_HOOK_POSTINSTALL
  ExecWait '"$INSTDIR\folderpainter.exe" --context-register-classic'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    ExecWait '"$INSTDIR\folderpainter.exe" --uninstall-cleanup'
  ${EndIf}
!macroend
