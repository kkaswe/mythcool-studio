#Requires -Version 5.1
param([switch]$Check)
$ErrorActionPreference='Stop'
$manager=Join-Path $PSScriptRoot 'ScreenSchedule.ps1'
function Show-PanelTimes($schedule) {
    foreach ($item in $schedule.on, $schedule.off) {
        $what=if ($item.name -eq 'MythCool-Screen-On') { '开屏' } else { '关屏' }
        $when=if ($item.enabled) { '已启用' } else { '已停用' }
        Write-Host ('  {0}   {1}   {2}   上次返回码 {3}' -f $what, $item.time, $when, $item.lastResult)
    }
    Write-Host ('  开屏程序  ' + $schedule.on.executable)
    Write-Host ('  关屏程序  ' + $schedule.off.executable)
}
try {
    $view = (& $manager | ConvertFrom-Json).schedule
    Write-Host 'MythCool Studio  ·  Windows 每日定时' -ForegroundColor Cyan
    Write-Host ''
    Show-PanelTimes $view
    Write-Host ''
    Write-Host '已核验并更新本地记录。返回控制台后可点击「重新读取」。'
    if ($Check) { return }
    Write-Host '系统按本地时间执行，需要登录，不会唤醒电脑。'
    Write-Host ''
    Write-Host '  1    修改时间并启用'
    Write-Host '  2    停用这两条计划任务'
    Write-Host '  回车  退出，不改设置'
    $item=Read-Host '选择操作'
    if ($item -notin @('1','2')) { return }
    $on=$view.on.time
    $off=$view.off.time
    if ($item -eq '1') {
        $text = (Read-Host "开屏时间 HH:mm，回车保留 $on").Trim()
        if ($text) { $on=$text }
        $text = (Read-Host "关屏时间 HH:mm，回车保留 $off").Trim()
        if ($text) { $off=$text }
        $state = 'enabled'
        Write-Host "将启用每日 $on 开屏、$off 关屏。"
    } else {
        $state = 'disabled'
        Write-Host '将停用每日开关，保留原来的时间。'
    }
    if ($off -eq $on -or $off -notmatch '^([01][0-9]|2[0-3]):[0-5][0-9]$' -or $on -notmatch '^([01][0-9]|2[0-3]):[0-5][0-9]$') {
        throw '两项必须是不同的 24 小时制时间，例如 06:00 和 23:00。'
    }
    Write-Host "任务将调用 $PSScriptRoot\MythCool-Rust.exe"
    if ((Read-Host '输入 Y 保存，其他输入取消') -ne 'Y') { return }
    $saved=(& $manager -Apply -OffAt $off -OnAt $on -State $state | ConvertFrom-Json).schedule
    Show-PanelTimes $saved
    if ($saved.backup) { Write-Host ('备份已保存到 ' + $saved.backup) }
    Write-Host '已核对 Windows 中的设置。' -ForegroundColor Green
    [void](Read-Host '回车关闭')
} catch {
    Write-Host ('操作未完成。' + $_.Exception.Message) -ForegroundColor Red
    if (!$Check) { [void](Read-Host '回车关闭') }
    exit 1
}
