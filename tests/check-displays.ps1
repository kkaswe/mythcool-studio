#Requires -Version 7.0
# Run under PowerShell 7. Fake objects only. This suite never accesses USB.
$ErrorActionPreference='Stop'
$program = Join-Path $PSScriptRoot '..\tools\CheckDisplays.ps1'
if (Test-Path -LiteralPath (Join-Path $PSScriptRoot '..\tools\MythCool-Rust.exe')) { throw 'Tests require an isolated source tree.' }
& {
    $missing = [pscustomobject]@{InstanceId='USB\VID_0000&PID_0005\9&AAAA&0&1'; Problem=43}
    $parentMismatch=$false
    $locationMismatch=$false
    $oldPresent=$false
    function Get-PnpDevice {
        [CmdletBinding()]
        param([string]$InstanceId,[switch]$PresentOnly)
        if ($PresentOnly) {return $missing}
        if ($InstanceId -ne 'USB\VID_345F&PID_9132\9&AAAA&0&1') { throw 'No matching display' }
        [pscustomobject]@{Present=$oldPresent}
    }
    function Get-PnpDeviceProperty {
        [CmdletBinding()]
        param([string]$InstanceId,[string]$KeyName)
        if ($InstanceId -eq $missing.InstanceId -and (($parentMismatch -and $KeyName -eq 'DEVPKEY_Device_Parent') -or ($locationMismatch -and $KeyName -eq 'DEVPKEY_Device_LocationInfo'))) {
            return [pscustomobject]@{Data='other value'}
        }
        [pscustomobject]@{Data=$KeyName}
    }
    function Get-Process { [CmdletBinding()]param($Name) return }
    $result = . $program -AsJson | ConvertFrom-Json
    if (!$result.usb.failedPort -or $result.screens.Count -ne 2 -or $result.screens[0].state -ne '未取得状态') {throw 'Missing EXE or matching USB error not handled'}
    if ($result|ConvertTo-Json -Depth 8|Select-String 'AAAA|VID_|PID_') {throw 'Device identifiers leaked'}
    $parentMismatch=$true
    if (Test-PreviousDisplayPort $missing) {throw 'Unrelated parent misidentified'}
    $parentMismatch=$false
    $locationMismatch=$true
    if (Test-PreviousDisplayPort $missing) {throw 'Unrelated location misidentified'}
    $locationMismatch=$false
    $oldPresent=$true
    if (Test-PreviousDisplayPort $missing) {throw 'Online device misidentified'}
    $oldPresent=$false
    $missing.Problem=28
    if (Test-PreviousDisplayPort $missing) {throw 'Wrong problem code'}
    $missing.Problem=43
    $missing.InstanceId='USB\VID_0000&PID_0005\9&BBBB&0&1'
    if (Test-PreviousDisplayPort $missing) {throw 'Wrong device'}
    $s=[pscustomobject]@{model='MCVKA08';enabled=$false;registers=@{F005='00'}}
    $l=[pscustomobject]@{model='MCVKC03';enabled=$true;registers=@{F005='30'}}
    $probe=@{panels=@($s,$l)}
    if ((Read-ScreenState $probe 'MCVKA08').state -ne '已关闭') {throw 'Off screen not detected'}
    if ((Read-ScreenState $probe 'MCVKC03').state -ne '已开启') {throw 'On screen not detected'}
    $probe.panels=@($l,$l)
    if ((Read-ScreenState $probe 'MCVKA08').state -ne '未识别') {throw 'Missing screen not detected'}
    if ((Read-ScreenState $probe 'MCVKC03').state -ne '同型号重复') {throw 'Duplicates not detected'}
    $probe.panels=@(@{model='MCVKC03';enabled=$true;error='read failed'})
    if ((Read-ScreenState $probe 'MCVKC03').readable) {throw 'Mistook error for current state'}
    $probe.panels=@(@{model='MCVKA08';enabled=$null})
    if ((Read-ScreenState $probe 'MCVKA08').readable) {throw 'Mistook null for off'}
    '13 diagnostic tests passed. No hardware accesses.'
}
