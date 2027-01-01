@echo off
setlocal
set "PWSH=%ProgramFiles%\WindowsApps\Microsoft.PowerShell_7.6.6.0_x64__8wekyb3d8bbwe\pwsh.exe"
if not exist "%PWSH%" set "PWSH=%ProgramFiles%\PowerShell\7\pwsh.exe"
if not exist "%PWSH%" set "PWSH=%LocalAppData%\Microsoft\WindowsApps\Microsoft.PowerShell_8wekyb3d8bbwe\pwsh.exe"
if not exist "%PWSH%" set "PWSH=%LocalAppData%\Microsoft\WindowsApps\pwsh.exe"
if not exist "%PWSH%" (
  echo Please install Microsoft PowerShell 7 to use this tool.
  pause
  exit /b 1
)
"%PWSH%" -NoLogo -NoProfile -File "%~dp0CheckDisplays.ps1"
set "RESULT=%ERRORLEVEL%"
pause
exit /b %RESULT%
