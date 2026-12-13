; SPDX-License-Identifier: AGPL-3.0-only
; Installer hooks. A `beryl` command on PATH, so an agent in any terminal finds Beryl's command
; line and MCP bridge (`beryl mcp --client <name>`) without knowing where it is installed.
; %LOCALAPPDATA%\Microsoft\WindowsApps is on every user's PATH by default.

!macro NSIS_HOOK_POSTINSTALL
  CreateDirectory "$LOCALAPPDATA\Microsoft\WindowsApps"
  FileOpen $0 "$LOCALAPPDATA\Microsoft\WindowsApps\beryl.cmd" w
  FileWrite $0 '@"$INSTDIR\beryl.exe" %*$\r$\n'
  FileClose $0
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  Delete "$LOCALAPPDATA\Microsoft\WindowsApps\beryl.cmd"
!macroend
