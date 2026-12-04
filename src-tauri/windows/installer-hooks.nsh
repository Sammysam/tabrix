; D90: the app was called TallyCheck before it became Tabrix. A program's install folder, Start
; menu entry and "Installed apps" entry follow its name, so installing (or updating to) Tabrix
; would leave the old TallyCheck program next to it. After Tabrix is installed, this removes the
; old program with its own uninstaller, silently.
;
; The books are never touched: they live in the data folder (TallyCheckData, which Tabrix goes on
; using where it is), not in the program folder, and a silent uninstall leaves the app data alone.
; The Claude connector programs are put back in the old folder afterwards, because Claude Desktop
; and Claude Code connections set up before the rename start them from that path.

!macro NSIS_HOOK_POSTINSTALL
  ReadRegStr $R0 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\TallyCheck" "InstallLocation"
  ${If} $R0 != ""
    ; InstallLocation is written with quotes around it.
    StrCpy $R1 $R0 1
    ${If} $R1 == '"'
      StrCpy $R0 $R0 -1 1
    ${EndIf}
    ${If} $R0 != $INSTDIR
    ${AndIf} ${FileExists} "$R0\uninstall.exe"
      DetailPrint "Removing the old TallyCheck program from $R0 (your books stay where they are)"
      ExecWait '"$R0\uninstall.exe" /S _?=$R0'
      Delete "$R0\uninstall.exe"
      DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\TallyCheck"
      ; Keep existing Claude connections working.
      CreateDirectory "$R0"
      ${If} ${FileExists} "$INSTDIR\tallycheck-mcp.exe"
        CopyFiles /SILENT "$INSTDIR\tallycheck-mcp.exe" "$R0"
      ${EndIf}
      ${If} ${FileExists} "$INSTDIR\cenango-mcp.exe"
        CopyFiles /SILENT "$INSTDIR\cenango-mcp.exe" "$R0"
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend
