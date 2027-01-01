#Requires -Version 5.1
# This utility updates only the two existing Myth.Cool tasks.
[CmdletBinding(DefaultParameterSetName = 'Read')]
param(
    [Parameter(ParameterSetName = 'Read')][switch]$ReadCim,
    [Parameter(Mandatory, ParameterSetName = 'Apply')][switch]$Apply,
    [Parameter(ParameterSetName = 'Apply')][ValidatePattern('^(?:[01][0-9]|2[0-3]):[0-5][0-9]$')][string]$OffAt = '23:00',
    [Parameter(ParameterSetName = 'Apply')][ValidatePattern('^(?:[01][0-9]|2[0-3]):[0-5][0-9]$')][string]$OnAt = '06:00',
    [Parameter(ParameterSetName = 'Apply')][ValidateSet('enabled','disabled')][string]$State = 'enabled',
    [Parameter(Mandatory, ParameterSetName = 'Restore')][ValidatePattern('^[0-9]{13,16}$')][string]$Restore
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$base = $PSScriptRoot
$exe = Join-Path $base 'MythCool-Rust.exe'
$data = Join-Path $base 'data'
$backups = Join-Path $data 'task-backups'
$names = @('MythCool-Screen-Off','MythCool-Screen-On')
$actions = @('off','on')
$times = @($OffAt, $OnAt)
$saveFolder = $null
$utf8 = [System.Text.UTF8Encoding]::new($false)
[Console]::OutputEncoding = $utf8
$useCim = $false
$mutex = [System.Threading.Mutex]::new($false, 'Local\MythCoolStudio1-schedule')
$owns = $false

function Test-ScreenDefinition($definition, [int]$index) {
    $name = $names[$index]
    if ($definition.Actions.Count -ne 1 -or $definition.Triggers.Count -ne 1 -or
        $definition.Principal.LogonType -ne 3 -or $definition.Principal.RunLevel -ne 0 -or
        $definition.Settings.WakeToRun -or $definition.Settings.StartWhenAvailable -ne ($index -eq 1)) {
        throw "Unsupported account, action, trigger or wake policy on $name. Left unchanged."
    }
    $trigger = $definition.Triggers.Item(1)
    $action = $definition.Actions.Item(1)
    if ($trigger.Type -ne 2 -or $trigger.DaysInterval -ne 1 -or !$trigger.Enabled -or
        $trigger.Repetition.Interval -or $trigger.EndBoundary -or $trigger.RandomDelay -or
        $trigger.StartBoundary -notmatch '^[0-9]{4}-[0-9]{2}-[0-9]{2}T(?:[01][0-9]|2[0-3]):[0-5][0-9]:00(\+08:00)?$' -or
        $action.Type -ne 0 -or
        [IO.Path]::GetFileName($action.Path.Trim('"')) -notin @('mythcool-screen.exe','MythCool-Rust.exe') -or
        $action.Arguments -notmatch ('^' + $actions[$index] + '(?: --scheduled (?:[01][0-9]|2[0-3]):[0-5][0-9] (?:[01][0-9]|2[0-3]):[0-5][0-9])?$')) {
        throw "Unsupported action or start time on $name. Left unchanged."
    }
}
function Get-ExistingScreenTask([int]$index) {
    $items=@(Get-ScheduledTask -TaskPath '\' -TaskName $names[$index] -ErrorAction Stop)
    if($items.Count -ne 1){throw 'Could not uniquely identify the daily task.'}
    $item=$items[0]
    if($item.TaskName -ne $names[$index] -or $item.TaskPath -ne '\' -or
       $item.Actions.Count -ne 1 -or $item.Triggers.Count -ne 1 -or
       [int]$item.Principal.LogonType -ne 3 -or [int]$item.Principal.RunLevel -ne 0 -or
       $item.Settings.WakeToRun -or $item.Settings.StartWhenAvailable -ne ($index -eq 1)){
        throw 'Unexpected schedule definition or owner policy.'
    }
    $act=$item.Actions[0]
    $tr=$item.Triggers[0]
    if($act.CimClass.CimClassName -ne 'MSFT_TaskExecAction' -or
       $tr.CimClass.CimClassName -ne 'MSFT_TaskDailyTrigger' -or
       !$tr.Enabled -or $tr.DaysInterval -ne 1 -or $tr.EndBoundary -or
       ($tr.Repetition -and $tr.Repetition.Interval) -or $tr.RandomDelay -or
       $tr.StartBoundary -notmatch '^\d{4}-\d{2}-\d{2}T(?:[01]\d|2[0-3]):[0-5]\d:00(\+08:00)?$' -or
       [IO.Path]::GetFileName($act.Execute.Trim('"')) -notin 'MythCool-Rust.exe','mythcool-screen.exe' -or
       $act.Arguments -notmatch ('^'+$actions[$index]+'(?: --scheduled (?:[01]\d|2[0-3]):[0-5]\d (?:[01]\d|2[0-3]):[0-5]\d)?$')){
        throw 'Unexpected trigger or screen command.'
    }
    $item
}
function Get-ScreenTaskInfo([int]$index) {
    if ($useCim) {
        $item=Get-ExistingScreenTask $index
        $status=Get-ScheduledTaskInfo -TaskName $names[$index] -TaskPath '\' -ErrorAction Stop
        $exec=$item.Actions[0]
        return [ordered]@{
            name=$item.TaskName
            time=$item.Triggers[0].StartBoundary.Substring(11,5)
            enabled=[bool]$item.Settings.Enabled
            executable=$exec.Execute
            arguments=$exec.Arguments
            here=$exec.Execute.Trim('"') -eq $exe
            lastResult=[BitConverter]::ToInt32([BitConverter]::GetBytes([uint32]$status.LastTaskResult),0)
            catchUp=[bool]$item.Settings.StartWhenAvailable
            wake=[bool]$item.Settings.WakeToRun
        }
    }
    $task = $folder.GetTask($names[$index])
    $definition = $task.Definition
    Test-ScreenDefinition $definition $index
    $action = $definition.Actions.Item(1)
    [ordered]@{
        name = $names[$index]
        time = $definition.Triggers.Item(1).StartBoundary.Substring(11,5)
        enabled = [bool]$task.Enabled
        executable = $action.Path
        arguments = $action.Arguments
        here = $action.Path.Trim('"') -eq $exe
        lastResult = [int]$task.LastTaskResult
        catchUp = [bool]$definition.Settings.StartWhenAvailable
        wake = [bool]$definition.Settings.WakeToRun
    }
}
function Save-ScreenSnapshot {
    $value = [ordered]@{
        provider = if($useCim){'ScheduledTasks'}else{'COM'}
        at = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
        live = $false
        schedule = [ordered]@{off = Get-ScreenTaskInfo 0; on = Get-ScreenTaskInfo 1; backup = $saveFolder}
    }
    $json = ConvertTo-Json -InputObject $value -Depth 5
    [void][IO.Directory]::CreateDirectory($data)
    $dest = Join-Path $data 'schedule.snapshot.json'
    $tmp = $dest + '.' + [Guid]::NewGuid().ToString('N') + '.tmp'
    [IO.File]::WriteAllText($tmp, $json, $utf8)
    if (Test-Path -LiteralPath $dest -PathType Leaf) { [IO.File]::Replace($tmp, $dest, [System.Management.Automation.Language.NullString]::Value) }
    else { [IO.File]::Move($tmp, $dest) }
    $value.live = $true
    ConvertTo-Json -InputObject $value -Depth 5 -Compress
}
function Set-ExistingScreenTimes {
    # Set-ScheduledTask updates an existing object. Never register or create here.
    if (!(Test-Path -LiteralPath $exe -PathType Leaf)) {throw 'Controller not found.'}
    $changes=@()
    $original=@()
    $changed=@()
    $xml=@()
    foreach ($i in 0,1) {
        $old=Get-ExistingScreenTask $i
        if([int]$old.State -gt 3){throw 'Wait for the current task to finish.'}
        $original+=$old
        $xml+=Export-ScheduledTask -TaskName $names[$i] -TaskPath '\' -ErrorAction Stop
        $new=Get-ExistingScreenTask $i
        $tr=$new.Triggers[0]
        $act=$new.Actions[0]
        $argsLine="$($actions[$i]) --scheduled $OffAt $OnAt"
        if($tr.StartBoundary.Substring(11,5) -ne $times[$i] -or $act.Execute.Trim('"') -ne $exe -or
           $act.Arguments -ne $argsLine -or $new.Settings.Enabled -ne ($State -eq 'enabled')){$changes+=$i}
        $tr.StartBoundary=$tr.StartBoundary.Substring(0,11)+$times[$i]+$tr.StartBoundary.Substring(16)
        $act.Execute=$exe
        $act.Arguments=$argsLine
        $act.WorkingDirectory=$base
        $new.Triggers=@($tr)
        $new.Actions=@($act)
        $settings=$new.Settings
        $settings.Enabled=($State -eq 'enabled')
        $new.Settings=$settings
        $changed+=$new
    }
    if(!$changes.Count){Save-ScreenSnapshot;return}
    $saveFolder=Join-Path $backups ([DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds().ToString())
    if(Test-Path -LiteralPath $saveFolder){throw 'Backup already exists.'}
    [void][IO.Directory]::CreateDirectory($saveFolder)
    foreach($i in 0,1){
        $dest=Join-Path $saveFolder ($names[$i]+'.xml')
        [IO.File]::WriteAllText($dest,$xml[$i],[Text.Encoding]::Unicode)
        if([IO.File]::ReadAllText($dest) -cne $xml[$i]){throw 'Backup verification failed.'}
    }
    $done=@()
    try {
        foreach($i in $changes){
            if((Export-ScheduledTask -TaskName $names[$i] -TaskPath '\') -cne $xml[$i]){throw 'Task changed externally.'}
            $null=Set-ScheduledTask -InputObject $changed[$i] -ErrorAction Stop
            $done+=$i
        }
        foreach($i in 0,1){
            $read=Get-ExistingScreenTask $i
            if($read.Triggers[0].StartBoundary -ne $changed[$i].Triggers[0].StartBoundary -or
               $read.Settings.Enabled -ne $changed[$i].Settings.Enabled -or
               $read.Actions[0].Execute -ne $exe -or $read.Actions[0].Arguments -ne $changed[$i].Actions[0].Arguments -or
               $read.Principal.UserId -ne $original[$i].Principal.UserId -or
               $read.Settings.RestartCount -ne $original[$i].Settings.RestartCount -or
               $read.Settings.RestartInterval -ne $original[$i].Settings.RestartInterval){throw 'Task verification failed.'}
        }
        Save-ScreenSnapshot
    } catch {
        $reason=$_.Exception.Message
        $failed=@()
        [array]::Reverse($done)
        foreach($i in $done){
            try {$null=Set-ScheduledTask -InputObject $original[$i] -ErrorAction Stop}
            catch {$failed+=$names[$i]}
        }
        throw "$reason Backup $saveFolder. Rollback failures: $($failed.Count)."
    }
}
try {
    try { $owns = $mutex.WaitOne(15000) } catch [System.Threading.AbandonedMutexException] { $owns = $true }
    if (!$owns) { throw 'Another schedule operation is running.' }
    if ($Apply -and $OffAt -eq $OnAt) { throw 'OffAt and OnAt must differ.' }
    if($ReadCim){$useCim=$true;Save-ScreenSnapshot;return}
    try{
        $service = New-Object -ComObject Schedule.Service
        $service.Connect()
        $folder = $service.GetFolder('\')
    }catch{
        if($Restore){throw}
        $useCim=$true
        if($Apply){Set-ExistingScreenTimes}else{Save-ScreenSnapshot}
        return
    }
    if (!$Apply -and !$Restore) { Save-ScreenSnapshot; return }
    if ($Apply -and !(Test-Path -LiteralPath $exe -PathType Leaf)) { throw 'Place this utility next to MythCool-Rust.exe first.' }
    $original = @()
    $definitions = @()
    $changes = @()
    foreach ($i in 0,1) {
        $task = $folder.GetTask($names[$i])
        if ($task.State -gt 3) { throw 'One of the two tasks is currently running. Try again after completion.' }
        $old = $task.Definition
        Test-ScreenDefinition $old $i
        $original += $task.Xml
        $new = $task.Definition
        if ($Apply) {
            $trigger = $new.Triggers.Item(1)
            $action = $new.Actions.Item(1)
            $trigger.StartBoundary = $trigger.StartBoundary.Substring(0,11) + $times[$i] + $trigger.StartBoundary.Substring(16)
            $action.Path = $exe
            $action.Arguments = "$($actions[$i]) --scheduled $OffAt $OnAt"
            $action.WorkingDirectory = $base
            $new.Settings.Enabled = ($State -eq 'enabled')
            $new.RegistrationInfo.Description = "MythCool Studio / $($actions[$i]) / $($times[$i]) / connected panels"
        } else {
            $file = Join-Path (Join-Path $backups $Restore) ($names[$i] + '.xml')
            $new = $service.NewTask(0)
            $new.XmlText = [IO.File]::ReadAllText($file)
            Test-ScreenDefinition $new $i
            if ($new.Principal.UserId -ne $old.Principal.UserId -or
                !(Test-Path -LiteralPath $new.Actions.Item(1).Path.Trim('"') -PathType Leaf)) {
                throw 'Backup account or executable mismatch.'
            }
        }
        $definitions += $new
        if ($old.XmlText -ne $new.XmlText) { $changes += $i }
    }
    if ($changes.Count -eq 0) { Save-ScreenSnapshot; return }
    $saveFolder = Join-Path $backups ([DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds().ToString())
    if (Test-Path -LiteralPath $saveFolder) { throw 'Backup location already exists.' }
    [void][IO.Directory]::CreateDirectory($saveFolder)
    foreach ($i in 0,1) {
        $target = Join-Path $saveFolder ($names[$i] + '.xml')
        [IO.File]::WriteAllText($target, $original[$i], [Text.Encoding]::Unicode)
        if ([IO.File]::ReadAllText($target) -cne $original[$i]) { throw 'Backup validation failed.' }
    }
    $done = @()
    try {
        foreach ($i in $changes) {
            if ($folder.GetTask($names[$i]).Xml -cne $original[$i]) { throw 'Task changed externally. Refresh before saving.' }
            # TASK_UPDATE (4) never creates a missing task. TASK_LOGON_INTERACTIVE_TOKEN (3) does not store credentials.
            [void]$folder.RegisterTaskDefinition($names[$i], $definitions[$i], 4, $null, $null, 3, $null)
            $done += $i
        }
        foreach ($i in 0,1) {
            $actual = $folder.GetTask($names[$i]).Definition
            $desired = $definitions[$i]
            Test-ScreenDefinition $actual $i
            if ($actual.Actions.Item(1).Path -ne $desired.Actions.Item(1).Path -or
                $actual.Actions.Item(1).Arguments -ne $desired.Actions.Item(1).Arguments -or
                $actual.Actions.Item(1).WorkingDirectory -ne $desired.Actions.Item(1).WorkingDirectory -or
                $actual.Triggers.Item(1).StartBoundary -ne $desired.Triggers.Item(1).StartBoundary -or
                $actual.Settings.Enabled -ne $desired.Settings.Enabled -or
                $actual.Settings.RestartCount -ne $desired.Settings.RestartCount -or
                $actual.Settings.RestartInterval -ne $desired.Settings.RestartInterval -or
                $actual.Principal.UserId -ne $desired.Principal.UserId) { throw "Task verification failed for $($names[$i])." }
        }
        Save-ScreenSnapshot
    } catch {
        $failure = $_.Exception.Message
        $unrestored = @()
        [array]::Reverse($done)
        foreach ($i in $done) {
            try { [void]$folder.RegisterTask($names[$i], $original[$i], 4, $null, $null, 3, $null) }
            catch { $unrestored += $names[$i] }
        }
        throw "$failure Backup $saveFolder. Rollback failures: $($unrestored.Count)."
    }
} finally {
    if ($owns) { $mutex.ReleaseMutex() }
    $mutex.Dispose()
}
