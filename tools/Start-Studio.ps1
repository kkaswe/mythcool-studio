#requires -Version 7.0
# Optional Windows schedule and desktop notification area for this Studio session.
# Only the child's anonymous stdio pipes are used. No network, login task or service.
[CmdletBinding(DefaultParameterSetName='Launch')]
param(
    [Parameter(ParameterSetName='Launch')][switch]$Tray,
    [Parameter(ParameterSetName='Launch')][switch]$Cpu,
    [Parameter(ParameterSetName='Launch')][ValidateSet('large','small','all')][string]$Play,
    [Parameter(ParameterSetName='Test',Mandatory)][switch]$CheckUI,
    [Parameter(ParameterSetName='TestTray',Mandatory)][switch]$CheckTray,
    [Parameter(ParameterSetName='Online',Mandatory)][switch]$CheckSource,
    [Parameter(ParameterSetName='Status',Mandatory)][switch]$Schedule
)
$ErrorActionPreference='Stop'
$base=$PSScriptRoot
$exe=Join-Path $base 'MythCool-Rust.exe'
$manager=Join-Path $base 'ScreenSchedule.ps1'
$trayLib=Join-Path $base 'StudioTray.dll'
$expectedTray='@STUDIO_TRAY_SHA256@'
$desktop=$null
$utf8=[Text.UTF8Encoding]::new($false)
[Console]::OutputEncoding=$utf8
if(([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)){
    throw 'Start Studio as a standard user. Only the optional CPU reader needs an elevation prompt.'
}
$start=[Diagnostics.ProcessStartInfo]::new()
$start.FileName=$exe
$start.WorkingDirectory=$base
$start.UseShellExecute=$false
$start.CreateNoWindow=$true
$start.RedirectStandardInput=$true
$start.RedirectStandardOutput=$true
$start.StandardInputEncoding=$utf8
$start.StandardOutputEncoding=$utf8
$start.Environment['MYTHCOOL_SESSION_TASKS']='1'
if($PSCmdlet.ParameterSetName -in 'Launch','TestTray'){$start.Environment['MYTHCOOL_SESSION_TRAY']='1'}
if($PSCmdlet.ParameterSetName -in 'Launch','Online'){$start.Environment['MYTHCOOL_SESSION_RESOURCES']='1'}
if($Schedule){$start.ArgumentList.Add('schedule');$start.ArgumentList.Add('--json')}
elseif($CheckSource){$start.ArgumentList.Add('check-source');$start.ArgumentList.Add('--json')}
elseif($CheckUI){$start.ArgumentList.Add('--check-ui')}
elseif($CheckTray){$start.ArgumentList.Add('--check-tray');$start.ArgumentList.Add('--json')}
else{
    if($Cpu){$start.ArgumentList.Add('--cpu')}
    if($Tray){$start.ArgumentList.Add('--tray')}
    if($Play){$start.ArgumentList.Add('--play');$start.ArgumentList.Add($Play)}
}
$child=[Diagnostics.Process]::Start($start)
$trayTest=[ordered]@{registered=$false;removed=$false;duplicateBlocked=$false}
$requestHandled=$false
$allowedRevision=$null
try {
    while($null -ne ($line=$child.StandardOutput.ReadLine())) {
        if($line.StartsWith('MCSLIB1 ') -and $PSCmdlet.ParameterSetName -in 'Launch','Online'){
            try{
                $resources=Join-Path $base 'Get-StudioResources.ps1'
                if((Get-FileHash -LiteralPath $resources).Hash -cne '@STUDIO_SOURCE_SHA256@'){throw '官方资源检查工具校验未通过。'}
                if($line -ceq 'MCSLIB1 check'){
                    $allowedRevision=$null
                    $result=& $resources |ConvertFrom-Json
                    if($result.ok -and $result.new){$allowedRevision=[string]$result.revision}
                }elseif(!$CheckSource -and $allowedRevision -and $line -ceq "MCSLIB1 fetch $allowedRevision"){
                    $versionToRead=$allowedRevision
                    $allowedRevision=$null
                    $result=& $resources -Revision $versionToRead |ConvertFrom-Json
                }else{throw '请先检查并选择新版本。'}
                $response=$result|ConvertTo-Json -Compress
            }catch{$response=@{ok=$false;error=$_.Exception.Message}|ConvertTo-Json -Compress}
            $child.StandardInput.WriteLine([string]$response)
            $child.StandardInput.Flush()
            continue
        }
        if($line -ceq 'MCSTRAY1 register' -and $PSCmdlet.ParameterSetName -in 'Launch','TestTray' -and !$requestHandled){
            $requestHandled=$true
            $response='MCSTRAY1 unavailable'
            try {
                if((Get-FileHash -LiteralPath $trayLib -Algorithm SHA256).Hash -cne $expectedTray){throw 'Unexpected Studio tray component.'}
                Add-Type -Path $trayLib
                $desktop=[MythCool.StudioTray]::Start($child,$exe,$CheckTray.IsPresent)
                if(!$desktop.Registered){throw 'Notification icon not registered.'}
                if($CheckTray){
                    $trayTest.registered=$true
                    $trayTest.position=[MythCool.StudioTray]::Inspect($child.Id,$PID)
                    $second=$null
                    try {$second=[MythCool.StudioTray]::Start($child,$exe,$true)}
                    catch {$trayTest.duplicateBlocked=$_.Exception.Message -match 'already has'}
                    finally {if($second){$second.Dispose()}}
                    if(!$desktop.Open() -or !$desktop.RequestExit()){throw 'Missing tray events.'}
                }
                $response='MCSTRAY1 ready'
            } catch {
                if($desktop){$desktop.Dispose();$desktop=$null}
                if($CheckTray){$trayTest.failure=$_.Exception.Message}
                [Console]::Error.WriteLine("Studio tray unavailable. "+$_.Exception.Message)
            }
            $child.StandardInput.WriteLine($response)
            $child.StandardInput.Flush()
            continue
        }
        if(!$line.StartsWith('MCSTASK1 ')) {
            if($CheckTray){$trayTest.signal=$line|ConvertFrom-Json}
            if($CheckUI -or $Schedule -or $CheckSource){Write-Output $line}
            continue
        }
        try {
            # No path, executable, script or arbitrary command is accepted from the child.
            if($line -ceq 'MCSTASK1 read') {
                $response=& $manager
            } elseif($PSCmdlet.ParameterSetName -eq 'Launch' -and $line -cmatch '^MCSTASK1 set ((?:[01]\d|2[0-3]):[0-5]\d) ((?:[01]\d|2[0-3]):[0-5]\d) (enabled|disabled)$') {
                $off,$on,$mode=$Matches[1],$Matches[2],$Matches[3]
                $current=(& $manager|ConvertFrom-Json).schedule
                if(!$current.off.here -or !$current.on.here){throw 'Use the installed controller to edit its two daily tasks.'}
                $wired=$mode -ceq 'enabled'
                if($current.off.time -ceq $off -and $current.on.time -ceq $on -and $current.off.enabled -eq $wired -and $current.on.enabled -eq $wired -and
                    $current.off.arguments -ceq "off --scheduled $off $on" -and $current.on.arguments -ceq "on --scheduled $off $on"){
                    $response=& $manager
                }else{
                    $response=& $manager -Apply -OffAt $off -OnAt $on -State $mode
                }
            } else {throw 'Unrecognized screen task request.'}
        } catch {
            $response=[ordered]@{live=$false;error=$_.Exception.Message}|ConvertTo-Json -Depth 3 -Compress
        }
        $child.StandardInput.WriteLine([string]$response)
        $child.StandardInput.Flush()
    }
    $child.WaitForExit()
    $rc=$child.ExitCode
} finally {
    if($desktop){
        $desktop.Dispose()
        if($CheckTray){$trayTest.removed=[MythCool.StudioTray]::Inspect($child.Id,$PID).Length -eq 0}
    }
    $child.Dispose()
}
if($CheckTray){
    $trayTest.ok=!!($trayTest.registered -and $trayTest.duplicateBlocked -and $trayTest.removed -and $trayTest.signal.ok -and $trayTest.position.Length -eq 10 -and $trayTest.position[0] -ge 0 -and !$rc)
    $trayTest|ConvertTo-Json -Depth 5 -Compress
    if(!$trayTest.ok){throw "Tray self-test failed."}
}
if($rc){throw "MythCool Studio returned $rc"}
