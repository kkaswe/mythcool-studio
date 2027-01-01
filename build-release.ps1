#Requires -Version 7.0
[CmdletBinding()]
param(
    [string]$Ffmpeg,
    [string]$CpuCache,
    [string]$CpuCompiler = "$env:SystemRoot\Microsoft.NET\Framework64\v4.0.30319\csc.exe",
    [string]$Destination = (Join-Path $PSScriptRoot 'release'),
    [string]$OfflineBundle,
    [switch]$SkipOfflineBundle,
    [switch]$Offline
)
$ErrorActionPreference = 'Stop'
if($SkipOfflineBundle -and $OfflineBundle){throw 'Choose -OfflineBundle or -SkipOfflineBundle, not both.'}
if(!$SkipOfflineBundle){
    if($OfflineBundle){
        $OfflineBundle=$ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OfflineBundle)
    }else{
        foreach($folder in $PSScriptRoot,(Split-Path -Parent $PSScriptRoot)){
            if($folder -notmatch '^[A-Za-z]:\\' -or [IO.DriveInfo]::new([IO.Path]::GetPathRoot($folder)).DriveType -eq 'Network'){continue}
            $candidate=Join-Path $folder 'MythCool-Studio-本机整合包.zip'
            if([IO.File]::Exists($candidate)){$OfflineBundle=$candidate;break}
        }
    }
    if(!$OfflineBundle){Write-Warning 'No local portable archive found. Building without media. See README.md for -OfflineBundle.'}
}
$arguments = @('--locked','--release')
if ($Offline) { $arguments += '--offline' }
Push-Location -LiteralPath $PSScriptRoot
try {
    if (!(Get-Command cargo -ErrorAction SilentlyContinue)) {throw 'Install stable Rust for x86_64-pc-windows-msvc.'}
    if (Test-Path -LiteralPath $Destination) {throw 'Use a new, empty output path. No previous release is overwritten.'}
    if ($Ffmpeg) {
        $Ffmpeg=(Resolve-Path -LiteralPath $Ffmpeg).Path
        if (!(Test-Path -LiteralPath $Ffmpeg -PathType Leaf)) {throw 'FFmpeg file not found.'}
    }
    if($CpuCache) {
        $sensorOut=Join-Path ([IO.Path]::GetFullPath($CpuCache)) 'studio-cpu'
        & (Join-Path $PSScriptRoot 'tools\Build-CpuTemperature.ps1') -Cache $CpuCache -Destination $sensorOut -Compiler $CpuCompiler -Fetch:(!$Offline)
        $sensor=Join-Path $sensorOut 'MythCool-Cpu.exe'
        & $sensor --check
        if($LASTEXITCODE -ne 0){throw 'Sensor assembly verification failed'}
        $pin=Join-Path $PSScriptRoot 'tools\cpu-helper.sha256'
        $digest=(Get-FileHash -LiteralPath $sensor).Hash
        if($digest -ne (Get-Content -LiteralPath $pin -Raw).Trim()){
            [IO.File]::WriteAllText($pin,$digest)
        }
    }
    & cargo test --workspace @arguments
    if ($LASTEXITCODE -ne 0) {throw 'Unit tests failed.'}
    & cargo build --bin MythCool-Rust @arguments
    if ($LASTEXITCODE -ne 0) {throw 'Release compilation failed.'}
    $target=if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $PSScriptRoot 'target' }
    $binary=Join-Path $target 'release\MythCool-Rust.exe'
    if (!(Test-Path -LiteralPath $binary -PathType Leaf)) {throw 'Executable not found in the normal Windows MSVC target directory.'}
    [void](New-Item -ItemType Directory -Path $Destination)
    foreach ($n in 'licenses','media','bin'){[void](New-Item -ItemType Directory -Path (Join-Path $Destination $n))}
    Copy-Item -LiteralPath $binary -Destination $Destination
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'LICENSE') -Destination (Join-Path $Destination 'licenses')
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'README.md') -Destination $Destination
    Get-ChildItem -LiteralPath (Join-Path $PSScriptRoot 'tools') -File | Where-Object Name -in 'CheckDisplays.ps1','检查双屏.cmd','ScreenSchedule.ps1','ScheduleMenu.ps1','设置定时.cmd','Start-Studio.ps1','启动双屏.cmd' | ForEach-Object {
        Copy-Item -LiteralPath $_.FullName -Destination $Destination
    }
    $trayLib=Join-Path $Destination 'StudioTray.dll'
    & $CpuCompiler /nologo /target:library /platform:x64 /codepage:65001 /optimize+ /warnaserror+ "/out:$trayLib" (Join-Path $PSScriptRoot 'tools\StudioTray.cs')
    if($LASTEXITCODE){throw 'Desktop tray build failed.'}
    $launcher=Join-Path $Destination 'Start-Studio.ps1'
    $script=[IO.File]::ReadAllText($launcher)
    if(!$script.Contains('@STUDIO_TRAY_SHA256@')){throw 'Tray validation missing.'}
    $resourceFile=Join-Path $Destination 'Get-StudioResources.ps1'
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'tools\Get-StudioResources.ps1') -Destination $resourceFile
    $script=$script.Replace('@STUDIO_TRAY_SHA256@',(Get-FileHash -LiteralPath $trayLib).Hash)
    [IO.File]::WriteAllText($launcher,$script.Replace('@STUDIO_SOURCE_SHA256@',(Get-FileHash -LiteralPath $resourceFile).Hash))
    if($CpuCache){
        $cpuDir=Join-Path $Destination 'cpu'
        [void][IO.Directory]::CreateDirectory($cpuDir)
        foreach($name in 'MythCool-Cpu.exe','CPU-NOTICES.txt'){Copy-Item -LiteralPath (Join-Path $sensorOut $name) -Destination $cpuDir}
    }
    if ($Ffmpeg) { Copy-Item -LiteralPath $Ffmpeg -Destination (Join-Path $Destination 'bin\ffmpeg.exe') }
    if($OfflineBundle){
        $outputPath=(Get-Item -LiteralPath $Destination).FullName
        & (Join-Path $PSScriptRoot 'tools\Restore-OfflineLibrary.ps1') -Bundle $OfflineBundle -Destination $outputPath -UseBuiltCpu:([bool]$CpuCache) -UseCustomDecoder:([bool]$Ffmpeg)
    }elseif(!$Ffmpeg){Write-Warning 'Provide bin\ffmpeg.exe to enable media and preset import.'}
    Write-Host "Build complete. See $Destination"
} finally {
    Pop-Location
}
