#Requires -Version 7.0
<#
Read the controller, Windows Plug and Play and the current official process log.
No power commands, device resets, configuration changes or logging.
#>
[CmdletBinding()]
param([switch]$AsJson)

$ErrorActionPreference = 'Stop'
$exe = Join-Path $PSScriptRoot 'MythCool-Rust.exe'

function Read-ScreenState {
    param($Probe, [string]$Model)
    $rows = @($Probe.panels | Where-Object { $_.model -eq $Model })
    $state = if ($null -eq $Probe) { '未取得状态' }
        elseif ($rows.Count -gt 1) { '同型号重复' }
        elseif ($rows.Count -eq 0) { '未识别' }
        elseif ($rows[0].error -or $rows[0].enabled -isnot [bool]) { '读取失败' }
        elseif ($rows[0].enabled) { '已开启' }
        else { '已关闭' }
    [pscustomobject]@{
        model = $Model
        state = $state
        readable = $state -in '已开启','已关闭'
        f005 = if ($rows.Count -eq 1 -and $rows[0].registers.F005 -match '^[0-9a-f]{2}$') { $rows[0].registers.F005 } else { $null }
    }
}

function Test-PreviousDisplayPort {
    param($Device)
    if ($Device.InstanceId -notmatch '^USB\\VID_0000&PID_[0-9A-F]{4}\\([0-9A-F&]+)$' -or [int]$Device.Problem -ne 43) { return $false }
    $oldId = 'USB\VID_345F&PID_9132\' + $Matches[1]
    try {
        $old = Get-PnpDevice -InstanceId $oldId -ErrorAction Stop
        if (!$old -or $old.Present) { return $false }
        foreach ($key in 'DEVPKEY_Device_Parent','DEVPKEY_Device_LocationInfo') {
            $previous = (Get-PnpDeviceProperty -InstanceId $oldId -KeyName $key -ErrorAction Stop).Data
            $now = (Get-PnpDeviceProperty -InstanceId $Device.InstanceId -KeyName $key -ErrorAction Stop).Data
            if (!$now -or $previous -ne $now) { return $false }
        }
        return $true
    } catch { return $false }
}

function Read-DisplayUsb {
    try {
        $usb = @(Get-PnpDevice -PresentOnly -ErrorAction Stop)
        $video = @($usb | Where-Object { $_.InstanceId -like 'USB\VID_345F&PID_9132&MI_03\*' })
        $controls = @($usb | Where-Object { $_.InstanceId -like 'HID\VID_345F&PID_9132&MI_00\*' })
        $touch = @($usb | Where-Object { $_.InstanceId -like 'HID\VID_374A&PID_A401\*' })
        $bad = @($usb | Where-Object { $_.InstanceId -like 'USB\VID_0000&PID_*\*' -and (Test-PreviousDisplayPort $_) })
        [pscustomobject]@{
            video = @($video | Where-Object { $_.Status -eq 'OK' }).Count
            control = @($controls | Where-Object { $_.Status -eq 'OK' }).Count
            touch = @($touch | Where-Object { $_.Status -eq 'OK' }).Count
            failedPort = $bad.Count -gt 0
        }
    } catch { return $null }
}

function Read-ClientDisplays {
    $official = @(Get-Process -Name 'MythCool' -ErrorAction SilentlyContinue)
    if (!$official) { return }
    $dir = Join-Path $env:LOCALAPPDATA 'MythCool\OtherLogs'
    foreach ($app in $official) {
        $file = Join-Path $dir ('MythCool.exe_MSDisplayAddon.node_' + $app.Id + '.log')
        if (!(Test-Path -LiteralPath $file -PathType Leaf)) { continue }
        try {
            $since = $app.StartTime.AddSeconds(-1)
            $seen = @{}
            foreach ($line in (Get-Content -LiteralPath $file -Tail 600)) {
                if ($line -match '^(\d{4}-\d\d-\d\d \d\d:\d\d:\d\d)\s+INFO\s+MSDisplay ReadFlash Success SN:\s+(MCVKA08|MCVKC03)') {
                    $stamp = $Matches[1]
                    $key = $Matches[2]
                    if ([datetime]::ParseExact($stamp,'yyyy-MM-dd HH:mm:ss',[cultureinfo]::InvariantCulture) -ge $since) {
                        $seen[$key] = $stamp
                    }
                }
            }
            foreach ($k in ($seen.Keys | Sort-Object)) { [pscustomobject]@{model=$k; seen=$seen[$k]} }
        } catch { continue }
    }
}

$probe = $null
try {
    if (Test-Path -LiteralPath $exe -PathType Leaf) {
        $probe = & $exe probe --json | ConvertFrom-Json
    }
} catch { $probe = $null }
$states = @(Read-ScreenState $probe 'MCVKC03'; Read-ScreenState $probe 'MCVKA08')
$usb = Read-DisplayUsb
$officialLog = @(Read-ClientDisplays)
$complete = (@($states | Where-Object { $_.readable }).Count -eq 2)
$hint = if ($null -eq $probe) {
    '未取得控制台读数。请确认本工具和 MythCool-Rust.exe 位于同一目录。'
} elseif ($complete -and $usb -and $usb.video -ge 2 -and $usb.control -ge 2) {
    '两块屏都能读取状态，Windows 的两个视频接口正常。回读无法判断实际画面。'
} elseif ($usb -and $usb.failedPort -and !$complete) {
    '曾连接屏幕的 USB 端口出现错误 43。Windows 暂时无法正常识别该端口的设备。请保存工作，正常关机后断开主机电源，再通电复查。'
} elseif ($null -eq $usb) {
    'Windows USB 信息暂不可用。请在设备管理器中核对 MS USB Display。'
} elseif ($usb.video -lt 2 -or $usb.control -lt 2) {
    'Windows 检测到的正常视频或控制接口不足两个。请先在设备管理器查看 USB 错误。触控设备和显示接口相互独立。'
} else {
    'Windows 的接口已出现，控制台尚未确认两块屏。请稍后刷新，并检查是否有重复型号或通信错误。'
}
if ($AsJson) {
    [ordered]@{ readAt=(Get-Date -Format 'yyyy-MM-dd HH:mm:ss');screens=$states;usb=$usb;official=$officialLog;hint=$hint } | ConvertTo-Json -Depth 5 -Compress
    return
}
Write-Host "`n  MythCool Studio  ·  双屏检查    $(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')" -ForegroundColor Cyan
Write-Host '  仅查询状态，不改画面、定时或驱动。'
Write-Host ''
foreach ($s in $states) {
    $label = if ($s.model -eq 'MCVKC03') { '大屏' } else { '小屏' }
    $color = if ($s.readable) { 'Green' } else { 'Yellow' }
    $detail = if ($s.f005) { '    F005 = ' + $s.f005 } else { '' }
    Write-Host "  $label  $($s.model)    $($s.state)$detail" -ForegroundColor $color
}
if ($usb) {
    Write-Host ''
    Write-Host "  Windows 正常接口    视频 $($usb.video) 个    控制 $($usb.control) 个    触控 $($usb.touch) 个"
}
foreach ($line in $officialLog) {
    Write-Host "  官方本次运行记录    $($line.model)    $($line.seen) 曾识别"
}
Write-Host ''
Write-Host "  $hint"
Write-Host ''
