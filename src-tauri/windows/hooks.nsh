!macro NSIS_HOOK_POSTINSTALL
  ExecWait '"$INSTDIR\folderpainter.exe" --context-register-classic'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ExecWait '"$INSTDIR\folderpainter.exe" --uninstall-cleanup'
!macroend
