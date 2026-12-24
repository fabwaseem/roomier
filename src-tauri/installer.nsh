; SPDX-License-Identifier: AGPL-3.0-only
; Copyright (C) 2026 Waseem Anjum

; Leaves nothing behind: the optional daily look goes with the app. An update
; also runs the uninstaller, and then the task has to stay.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    nsExec::Exec '"$SYSDIR\schtasks.exe" /Delete /TN "Roomier free space" /F'
    Pop $0
  ${EndIf}
!macroend
