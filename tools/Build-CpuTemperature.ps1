#requires -Version 7
param(
    [Parameter(Mandatory)] [string] $Cache,
    [Parameter(Mandatory)] [string] $Destination,
    [string] $Compiler = "$env:SystemRoot\Microsoft.NET\Framework64\v4.0.30319\csc.exe",
    [switch] $Fetch
)
$ErrorActionPreference='Stop'
$cacheRoot=[IO.Path]::GetFullPath($Cache)
$out=[IO.Path]::GetFullPath($Destination)
$lock=Get-Content -LiteralPath (Join-Path $PSScriptRoot 'cpu-packages.json') -Raw | ConvertFrom-Json
$lib=Join-Path $cacheRoot 'verified-net472'
foreach ($dir in $lib,$out) {[void][IO.Directory]::CreateDirectory($dir)}
$includes=@()
$notices=@("Myth.Cool Studio CPU temperature helper, Windows x64. Unmodified library binaries.",
    "This helper uses the official LibreHardwareMonitor CPU interface only.",
    "The linked repositories make the corresponding MPL-2.0 source code available.",
    "MPL-2.0 terms: https://www.mozilla.org/MPL/2.0/", "")
foreach($pkg in $lock) {
    $file=Join-Path $cacheRoot $pkg.package
    if(!(Test-Path -LiteralPath $file -PathType Leaf) -and $Fetch){
        if ($pkg.package -notmatch '^([a-z.]+)\.(\d+\.\d+\.\d+(?:-[a-z0-9]+)?)\.nupkg$') { throw 'Invalid package name' }
        $url="https://api.nuget.org/v3-flatcontainer/$($Matches[1])/$($Matches[2])/$($pkg.package)"
        Invoke-WebRequest -Uri $url -OutFile "$file.part" -MaximumRedirection 0 -TimeoutSec 240
        if ((Get-FileHash -LiteralPath "$file.part").Hash -ne $pkg.sha256) {throw "Download mismatch: $file"}
        [IO.File]::Move("$file.part",$file)
    }
    if((Get-FileHash -LiteralPath $file).Hash -ne $pkg.sha256) {throw "Package mismatch: $file"}
    $zip=[IO.Compression.ZipFile]::OpenRead($file)
    try {
        $entry=$zip.GetEntry($pkg.entry)
        $path=Join-Path $lib $entry.Name
        [IO.Compression.ZipFileExtensions]::ExtractToFile($entry,$path,$true)
        $includes += "/resource:$path,$($entry.Name)"
        $notices+=@($pkg.package, $pkg.copyright, $pkg.license, $pkg.source, ("SHA256 "+$pkg.sha256), "")
        if ($pkg.package -like 'hidsharp.*' -or $pkg.package -like 'system.security.accesscontrol.*') {
            $notice=$zip.Entries | Where-Object FullName -eq 'LICENSE.txt' | Select-Object -First 1
            $reader=[IO.StreamReader]::new($notice.Open())
            try { $notices+=$reader.ReadToEnd() } finally {$reader.Dispose()}
        }
    } finally { $zip.Dispose() }
}
[IO.File]::WriteAllLines((Join-Path $out 'CPU-NOTICES.txt'), [string[]] $notices)
$exe=Join-Path $out 'MythCool-Cpu.exe'
$source=Join-Path $PSScriptRoot 'CpuTemperature.cs'
$options=@('/nologo','/target:exe','/platform:x64','/optimize+','/warn:4',"/out:$exe",
    "/reference:$lib\LibreHardwareMonitorLib.dll","/reference:$lib\BlackSharp.Driver.dll",
    "/reference:$lib\BlackSharp.Core.dll","/reference:$lib\BlackSharp.Hardware.Abstractions.dll")
if($Compiler -like '*Roslyn*') {$options+=@('/deterministic+',"/pathmap:$PSScriptRoot=cpu")}
& $Compiler @options @includes $source
if($LASTEXITCODE){throw 'CPU helper build failed'}
(Get-FileHash -LiteralPath $exe).Hash
