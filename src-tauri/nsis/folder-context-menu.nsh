!define FP_FOLDER_VERB "Software\Classes\Directory\shell\FolderPainter.EditIcon"

LangString FolderPainterEditIcon 1033 "Edit folder icon with FolderPainter"
LangString FolderPainterEditIcon 2052 "使用 FolderPainter 编辑图标"

!macro NSIS_HOOK_POSTINSTALL
  WriteRegStr SHCTX "${FP_FOLDER_VERB}" "MUIVerb" "$(FolderPainterEditIcon)"
  WriteRegStr SHCTX "${FP_FOLDER_VERB}" "Icon" '$\"$INSTDIR\${MAINBINARYNAME}.exe$\",0'
  WriteRegStr SHCTX "${FP_FOLDER_VERB}" "MultiSelectModel" "Single"
  WriteRegStr SHCTX "${FP_FOLDER_VERB}\command" "" '$\"$INSTDIR\${MAINBINARYNAME}.exe$\" --edit-folder $\"%1$\"'
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  Push $0
  ReadRegStr $0 SHCTX "${FP_FOLDER_VERB}\command" ""
  StrCmp $0 '$\"$INSTDIR\${MAINBINARYNAME}.exe$\" --edit-folder $\"%1$\"' 0 +2
  DeleteRegKey SHCTX "${FP_FOLDER_VERB}"
  Pop $0
!macroend
