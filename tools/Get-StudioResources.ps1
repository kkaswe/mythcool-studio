#requires -Version 7.0
# Explicit check uses HEAD only. A new revision and a second explicit action are required for GET.
# No executable from the network is launched. Only signed vendor distributions are inspected.
[CmdletBinding(DefaultParameterSetName='Check')]
param(
    [Parameter(Mandatory,ParameterSetName='Fetch')][ValidatePattern('^[0-9]{10}$')][string]$Revision,
    [Parameter(Mandatory,ParameterSetName='Audit')][string]$AuditLocalBundle
)
$ErrorActionPreference='Stop'
$ProgressPreference='SilentlyContinue'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$root=Join-Path $PSScriptRoot 'data\official'
$fixed=[uri]'https://dl-mtc.valkyrie.com.cn/MythCool_Latest.exe'
$baseline=[DateTimeOffset]::Parse('2026-11-09T01:45:35Z').ToUnixTimeSeconds()
$baselineTag='6af125bf-737fa08'
$baselineHash='C6733F52733B03F3B6113860761479C132DE0F1738F6CE81020B5495F7236C7C'
$stamp=Join-Path $root 'index.json'
$maxBytes=384MB
$temporary=$client=$response=$head=$null
$mode=$PSCmdlet.ParameterSetName
function Read-StudioVendorContent([string]$Path, [string]$Stage) {
    $signature=Get-AuthenticodeSignature -LiteralPath $Path
    if($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch '^CN=Game Plus Plus Technology Co\. Ltd\., O=Game Plus Plus Technology Co\. Ltd\.,'){throw '厂商数字签名不匹配，未导入。'}
    $dir=(Get-ItemProperty -LiteralPath 'HKLM:\Software\7-Zip' -ErrorAction Stop).Path
    if($dir -notmatch '^[A-Z]:\\Program Files(?: \(x86\))?\\7-Zip\\?$'){throw '需要安装于 Program Files 的本地 7-Zip。'}
    $seven=Join-Path $dir '7z.exe'
    if(!(Test-Path -LiteralPath $seven -PathType Leaf)){throw '此文件需要本机 7-Zip 来读取。'}
    $rows=& $seven l -slt -ba -- $Path
    if($LASTEXITCODE){throw '无法读取官方包目录。'}
    $paths=@()
    foreach($line in $rows){
        if($line -cmatch '^Path = (Apps\\bd41175b47bf495092afff37c016a8e3\\([0-9]{1,6}(?:\.[0-9]{1,6}){3})\\(webapp|dial[0-9]{1,5})\.gpk)$'){
            $paths+=@([pscustomobject]@{entry=$Matches[1];ver=$Matches[2];name=$Matches[3]})
        }
    }
    if(!$paths.Count -or $paths.Count -gt 128){throw '没有可识别的官方素材目录。'}
    $files=@()
    $total=0L
    foreach($r in $paths){
        $start=[Diagnostics.ProcessStartInfo]::new()
        $start.FileName=$seven
        $start.WorkingDirectory=$dir
        $start.CreateNoWindow=$true
        $start.UseShellExecute=$false
        $start.RedirectStandardOutput=$true
        $start.RedirectStandardInput=$true
        foreach($arg in 'e','-so','-bd','-y','--',$Path,$r.entry){$start.ArgumentList.Add($arg)}
        $process=[Diagnostics.Process]::Start($start)
        $tmpPath=Join-Path $Stage ([guid]::NewGuid().ToString('N')+'.part')
        $output=$null
        try {
            $process.StandardInput.Close()
            $output=[IO.File]::Open($tmpPath,'CreateNew','Write','None')
            $buf=[byte[]]::new(131072)
            $timer=[Diagnostics.Stopwatch]::StartNew()
            $inputStream=$process.StandardOutput.BaseStream
            while($true){
                $op=$inputStream.ReadAsync($buf,0,$buf.Length)
                if(!$op.Wait(20000)){throw '解包无响应。'}
                $n=$op.Result
                if(!$n){break}
                $total+=$n
                if($total -gt 512MB -or $output.Length+$n -gt 320MB -or $timer.Elapsed.TotalMinutes -gt 2){throw '资源解包超出限制。'}
                $output.Write($buf,0,$n)
            }
            if(!$process.WaitForExit(10000) -or $process.ExitCode -or $output.Length -lt 16){throw '提取资源失败。'}
        }finally{
            if($output){$output.Dispose()}
            if(!$process.HasExited){$process.Kill()}
            $process.Dispose()
        }
        $hash=(Get-FileHash -LiteralPath $tmpPath).Hash.ToLowerInvariant()
        $out=Join-Path $root "$hash.gpk"
        if(!(Test-Path -LiteralPath $out)){[IO.File]::Move($tmpPath,$out)}
        if((Get-FileHash -LiteralPath $out).Hash -ine $hash){throw '已有资源内容不匹配。'}
        $files+=[ordered]@{name=$r.name;version=$r.ver;sha256=$hash}
    }
    return $files
}
try {
    if($mode -eq 'Audit'){
        $source=(Resolve-Path -LiteralPath $AuditLocalBundle).Path
        if((Get-FileHash -LiteralPath $source).Hash -cne $baselineHash){throw '仅可离线验证基准安装包。'}
        $when=$baseline
        $tag=$baselineTag
    }else{
        $previous=$baseline
        $priorTag=$baselineTag
        if(Test-Path -LiteralPath $stamp -PathType Leaf){
            $local=Get-Content -LiteralPath $stamp -Raw | ConvertFrom-Json
            if([long]$local.revision -gt $previous){$previous=[long]$local.revision;$priorTag=$local.tag}
        }
        $handler=[Net.Http.HttpClientHandler]::new()
        $handler.AllowAutoRedirect=$false
        $handler.UseCookies=$false
        $handler.UseDefaultCredentials=$false
        $client=[Net.Http.HttpClient]::new($handler)
        $client.Timeout=[TimeSpan]::FromSeconds(18)
        $req=[Net.Http.HttpRequestMessage]::new([Net.Http.HttpMethod]::Head,$fixed)
        $head=$client.SendAsync($req,[Net.Http.HttpCompletionOption]::ResponseHeadersRead).GetAwaiter().GetResult()
        if([int]$head.StatusCode -ne 200 -or !$head.Content.Headers.LastModified){throw '官方未返回可核实的更新时间，继续使用离线内容。'}
        $when=$head.Content.Headers.LastModified.ToUnixTimeSeconds()
        $tag=([string]$head.Headers.ETag.Tag).Trim('"')
        $bytes=[long]$head.Content.Headers.ContentLength
        $fresh=($when -gt $previous -and $when -le [DateTimeOffset]::UtcNow.AddMinutes(15).ToUnixTimeSeconds() -and (!$tag -or $tag -notin $priorTag,$baselineTag))
        if(!$fresh -or $mode -eq 'Check'){
            [ordered]@{ok=$true;new=$fresh;revision=[string]$when;size=$bytes;downloaded=$false;date=$head.Content.Headers.LastModified.ToString('yyyy-MM-dd')}|ConvertTo-Json -Compress
            return
        }
        if([string]$when -cne $Revision -or $bytes -gt $maxBytes){throw '版本发生变化或文件过大，请重新检查。'}
    }
    [void][IO.Directory]::CreateDirectory($root)
    $temporary=Join-Path $root ('stage-'+[guid]::NewGuid().ToString('N'))
    [void][IO.Directory]::CreateDirectory($temporary)
    if($mode -eq 'Fetch'){
        $source=Join-Path $temporary 'resources.exe'
        $response=$client.GetAsync($fixed,[Net.Http.HttpCompletionOption]::ResponseHeadersRead).GetAwaiter().GetResult()
        if([int]$response.StatusCode -ne 200 -or !$response.Content.Headers.LastModified -or $response.Content.Headers.LastModified.ToUnixTimeSeconds() -ne $when -or ($tag -and ([string]$response.Headers.ETag.Tag).Trim('"') -cne $tag)){throw '下载源更新了文件，请重新检查。'}
        $body=$response.Content.ReadAsStream()
        $out=[IO.File]::Open($source,'CreateNew','Write','None')
        try{
            $timer=[Diagnostics.Stopwatch]::StartNew()
            $buf=[byte[]]::new(131072)
            while($true){
                $op=$body.ReadAsync($buf,0,$buf.Length)
                if(!$op.Wait(25000)){throw '下载超时。'}
                $n=$op.Result
                if(!$n){break}
                if($timer.Elapsed.TotalMinutes -gt 6 -or $out.Length+$n -gt $maxBytes){throw '下载超出大小或时限。'}
                $out.Write($buf,0,$n)
            }
            if($bytes -gt 0 -and $bytes -ne $out.Length){throw '下载不完整。'}
        }finally{$out.Dispose();$body.Dispose()}
    }
    $files=@(Read-StudioVendorContent $source $temporary)
    $info=[ordered]@{revision=[string]$when;tag=$tag;files=$files}
    $newIndex=Join-Path $temporary 'index.json'
    [IO.File]::WriteAllText($newIndex,($info|ConvertTo-Json -Depth 5 -Compress))
    if($mode -eq 'Audit'){if(Test-Path -LiteralPath $stamp){throw '测试目录已有索引。'}}
    [IO.File]::Move($newIndex,$stamp,$true)
    [ordered]@{ok=$true;new=$false;revision=[string]$when;downloaded=($mode -eq 'Fetch');files=$files.Count;localAudit=($mode -eq 'Audit')}|ConvertTo-Json -Compress
}catch{
    [ordered]@{ok=$false;error=$_.Exception.Message}|ConvertTo-Json -Compress
}finally{
    foreach($o in @($response,$head,$client)){if($o){$o.Dispose()}}
    if($temporary -and [IO.Path]::GetDirectoryName($temporary) -eq $root -and [IO.Path]::GetFileName($temporary) -match '^stage-[a-f0-9]{32}$'){
        foreach($entry in Get-ChildItem -LiteralPath $temporary -File -Force){
            if($entry.Name -match '^(?:[a-f0-9]{32}\.part|resources\.exe|index\.json)$'){[IO.File]::Delete($entry.FullName)}
        }
        [IO.Directory]::Delete($temporary,$false)
    }
}
