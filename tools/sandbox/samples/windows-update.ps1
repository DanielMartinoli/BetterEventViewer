<#
.SYNOPSIS
    The sample of the Windows Update visualisation (windows-update.xml): windows-update.evtx.
    In Windows Sandbox only: sample-logs.ps1 runs it.
.DESCRIPTION
    A sandbox has no updates to install: this writes Windows Update client events under the
    provider's own identity (Write-Event), for made-up updates. Installations go to the System
    log, checks and downloads to the client's own, so the sample holds both, as a view of those
    logs would. They are made up: a real log may hold more, or in another order.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$wu = Open-Provider 'Microsoft-Windows-WindowsUpdateClient'
$service = '7971f918-a847-4430-9279-4a52d1efe18d'
$updates = [ordered]@{
    'Sample Security Update (KB5000001)' = '33333333-aaaa-4bbb-8ccc-000000000001'
    'Sample Driver Update (KB5000002)'   = '33333333-aaaa-4bbb-8ccc-000000000002'
    'Sample Feature Update (KB5000003)'  = '33333333-aaaa-4bbb-8ccc-000000000003'
}
function Update([string]$title) { @{ updateTitle = $title; updateGuid = $updates[$title]; updateRevisionNumber = 1 } }
Write-Event $wu 26 @{ updateCount = 3; serviceGuid = $service }; Pause 300
# One that installs.
$u = Update 'Sample Security Update (KB5000001)'
Write-Event $wu 44 $u; Pause 600; Write-Event $wu 41 $u; Pause 200
Write-Event $wu 43 $u; Pause 1400; Write-Event $wu 19 ($u + @{ serviceGuid = $service }); Pause 500
# One that fails to install, twice.
$u = Update 'Sample Driver Update (KB5000002)'
Write-Event $wu 44 $u; Pause 400; Write-Event $wu 41 $u; Pause 200
foreach ($try in 1, 2) {
    Write-Event $wu 43 $u; Pause 900
    Write-Event $wu 20 ($u + @{ errorCode = 0x80070643; serviceGuid = $service }); Pause 600
}
# One whose download fails, a check that fails, and an installation that is still going on.
$u = Update 'Sample Feature Update (KB5000003)'
Write-Event $wu 44 $u; Pause 500; Write-Event $wu 31 ($u + @{ errorCode = 0x80246007 }); Pause 400
Write-Event $wu 25 @{ errorCode = 0x8024402C; serviceGuid = $service }; Pause 400
Write-Event $wu 44 $u; Pause 500; Write-Event $wu 41 $u; Pause 200
Write-Event $wu 43 $u; Pause 1000
Save-Sample 'windows-update.evtx' 'System', 'Microsoft-Windows-WindowsUpdateClient/Operational' 'Microsoft-Windows-WindowsUpdateClient'
