@echo off
setlocal
set "PWSH=%ProgramFiles%\WindowsApps\Microsoft.PowerShell_7.6.6.0_x64__8wekyb3d8bbwe\pwsh.exe"
if not exist "%PWSH%" set "PWSH=%ProgramFiles%\PowerShell\7\pwsh.exe"
if not exist "%PWSH%" set "PWSH=%LocalAppData%\Microsoft\WindowsApps\Microsoft.PowerShell_8wekyb3d8bbwe\pwsh.exe"
if not exist "%PWSH%" set "PWSH=%LocalAppData%\Microsoft\WindowsApps\pwsh.exe"
if not exist "%PWSH%" (
    start "" "%~dp0MythCool-Rust.exe"
    exit /b 0
)
start "" "%PWSH%" -WindowStyle Hidden -NoLogo -NoProfile -NonInteractive -File "%~dp0Start-Studio.ps1"
