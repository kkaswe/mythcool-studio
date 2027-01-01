#requires -Version 7.0
# Only restore data and matching optional runtimes from the pinned, local personal release.
# No URL input, user settings, downloaded code execution or network requests.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Bundle,
    [Parameter(Mandatory)][string]$Destination,
    [switch]$UseBuiltCpu,
    [switch]$UseCustomDecoder
)
$ErrorActionPreference='Stop'
$pin='931B77FBEC62862EDE792ACC40A5563995FBC665BA2C3762F11D5A9DEEEBC03F'
$cpuPin=([IO.File]::ReadAllText((Join-Path $PSScriptRoot 'cpu-helper.sha256'))).Trim()
$full=[IO.Path]::GetFullPath($Bundle)
$dest=[IO.Path]::GetFullPath($Destination)
foreach($p in $full,$dest){
    if($p -notmatch '^[a-zA-Z]:\\' -or $p.Substring(2).Contains(':') -or [IO.DriveInfo]::new([IO.Path]::GetPathRoot($p)).DriveType -eq 'Network'){
        throw 'Use local paths for the portable library.'
    }
    $node=[IO.FileInfo]::new($p)
    if($node.Exists -and $node.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)){throw 'Expected a regular file.'}
    for($d=[IO.DirectoryInfo]::new($p);$null -ne $d;$d=$d.Parent){
        if($d.Exists -and $d.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)){throw "Links are not allowed in library paths: $p"}
    }
}
if(![IO.Directory]::Exists($dest)){throw 'The release destination must already exist.'}
$inputFile=[IO.File]::Open($full,'Open','Read','Read')
$archive=$null
try{
    if((Get-FileHash -InputStream $inputFile -Algorithm SHA256).Hash -cne $pin){throw 'Offline archive SHA-256 mismatch. No library files copied.'}
    $inputFile.Position=0
    $archive=[IO.Compression.ZipArchive]::new($inputFile,[IO.Compression.ZipArchiveMode]::Read,$true)
    $prefix='MythCoolStudio/'
    $reader=[IO.StreamReader]::new($archive.GetEntry($prefix+'SHA256.txt').Open(),[Text.Encoding]::UTF8)
    $hashes=@{}
    try{
        while($null -ne ($line=$reader.ReadLine())){
            if($line -cnotmatch '^([0-9a-f]{64})  (.+)$'){throw 'Invalid offline manifest line.'}
            $key=$Matches[2]
            if($hashes.ContainsKey($key) -or $key -match '[:\\]|(^|/)\.\.?(/|$)|^/|//'){throw "Invalid asset path $key"}
            $hashes[$key]=$Matches[1]
        }
    }finally{$reader.Dispose()}
    if($archive.Entries.Count -ne $hashes.Count+1){throw 'Expected one manifest and one entry per file.'}
    if(!$UseBuiltCpu -and $hashes['cpu/MythCool-Cpu.exe'] -ne $cpuPin){throw 'CPU runtime does not match the build pin. Supply -CpuCache or use -SkipOfflineBundle.'}
    $customSame=$UseCustomDecoder -and (Get-FileHash -LiteralPath (Join-Path $dest 'bin/ffmpeg.exe')).Hash -eq $hashes['bin/ffmpeg.exe']
    $copies=[Collections.Generic.List[object]]::new()
    foreach($k in $hashes.Keys){
        $asset=$k -cmatch '^media/.+\.(?:json|html|png|jpg|gif|webp|mp4|svg|gpk)$'
        $cpu=!$UseBuiltCpu -and $k -cin 'cpu/MythCool-Cpu.exe','cpu/CPU-NOTICES.txt'
        $decoder=!$UseCustomDecoder -and $k -ceq 'bin/ffmpeg.exe'
        $notice=(!$UseCustomDecoder -or $customSame) -and $k -cin 'licenses/FFmpeg-LICENSE.txt','licenses/GPL-3.0.txt'
        if(!($asset -or $cpu -or $decoder -or $notice)){continue}
        $entry=$archive.GetEntry($prefix+$k)
        $path=[IO.Path]::GetFullPath((Join-Path $dest $k))
        if(!$entry -or !$path.StartsWith($dest.TrimEnd('\')+'\',[StringComparison]::OrdinalIgnoreCase) -or (Test-Path -LiteralPath $path)){throw "Existing or unknown file $k"}
        for($d=[IO.FileInfo]::new($path).Directory;$d.FullName.Length -gt $dest.Length;$d=$d.Parent){
            if($d.Exists -and $d.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)){throw "Unexpected target link: $d"}
        }
        $copies.Add([pscustomobject]@{file=$path;entry=$entry;digest=$hashes[$k];isAsset=$asset})
    }
    $assetCount=@($copies|Where-Object isAsset).Count
    if($assetCount -ne 225){throw "Unexpected media inventory: $assetCount"}
    foreach($p in $copies){
        [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($p.file))
        $stream=$p.entry.Open()
        try{
            $out=[IO.File]::Open($p.file,'CreateNew','Write','None')
            try{$stream.CopyTo($out)}finally{$out.Dispose()}
        }finally{$stream.Dispose()}
        if((Get-FileHash -LiteralPath $p.file).Hash -ne $p.digest){throw "Invalid extracted file $($p.file)"}
    }
    Write-Host "Offline library verified: $assetCount media files, $($copies.Count) files restored. No device settings copied."
}finally{
    if($archive){$archive.Dispose()}
    $inputFile.Dispose()
}
