; SPDX-License-Identifier: AGPL-3.0-only
; Installer hooks. Beryl's folder on the user's PATH, so `beryl` is the real beryl.exe in any
; terminal and to any app that starts it (an MCP client running `beryl mcp`), with no shell or
; wrapper in between (D-216). A `.cmd` wrapper broke stdio: cmd.exe does not hand its pipes to a
; windowed program. PATH is read and written as an expandable value, so %VARIABLE% entries keep
; working; Beryl's folder is added once and removed on uninstall.

!macro BERYL_PATH ADD
  nsExec::Exec `powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "$$d='$INSTDIR'; $$k=[Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment'); $$p=[string]$$k.GetValue('Path','','DoNotExpandEnvironmentNames'); $$a=@($$p -split ';' | Where-Object { $$_ -and $$_.TrimEnd('\') -ne $$d.TrimEnd('\') }); if ('${ADD}' -eq '1') { $$a += $$d }; $$k.SetValue('Path', ($$a -join ';'), 'ExpandString'); [Environment]::SetEnvironmentVariable('BERYL_PATH_CHANGED', '1', 'User'); [Environment]::SetEnvironmentVariable('BERYL_PATH_CHANGED', $$null, 'User')"`
  Pop $0
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Remove the .cmd wrapper earlier versions installed (broke stdio pipes on Windows).
  Delete "$LOCALAPPDATA\Microsoft\WindowsApps\beryl.cmd"
  ; If the console-subsystem shim binary was bundled, place it as beryl.com beside beryl.exe so
  ; PowerShell and cmd.exe wait synchronously on `beryl --help`, `beryl tree`, and `beryl mcp`
  ; (PATHEXT resolves .COM before .EXE while Start Menu / CreateProcess still run beryl.exe).
  IfFileExists "$INSTDIR\beryl-cli.exe" 0 +2
    CopyFiles /SILENT "$INSTDIR\beryl-cli.exe" "$INSTDIR\beryl.com"
  !insertmacro BERYL_PATH 1
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  Delete "$LOCALAPPDATA\Microsoft\WindowsApps\beryl.cmd"
  Delete "$INSTDIR\beryl.com"
  !insertmacro BERYL_PATH 0
!macroend
