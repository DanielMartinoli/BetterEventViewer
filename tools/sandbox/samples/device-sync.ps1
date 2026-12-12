<#
.SYNOPSIS
    The sample of the Device policy syncs visualisation (device-sync.xml): device-sync.evtx. In
    Windows Sandbox only: sample-logs.ps1 runs it.
.DESCRIPTION
    A sandbox is not enrolled, so it has no syncs. This writes sync events under the device
    management provider's own identity (Write-Event), with a made-up enrollment and server. They
    are made up: a real sync may log more, or in another order.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$sync = Open-Provider 'Microsoft-Windows-DeviceManagement-Enterprise-Diagnostics-Provider'
$log = "$($sync.Name)/Sync"
wevtutil sl $log /e:true /q:true 2>$null

# 208 starts a session and 209 ends it; 200 and 202 are a message sent and its answer.
function Start-Session([int]$n) {
    Write-Event $sync 208 @{ Message1 = '11111111-2222-3333-4444-555555555555'; Message2 = 'https://mdm.example.com/devicemanagement'
        Message3 = '1.2'; Message4 = '1.2'; UInt1 = $n }
}
# A sync that works.
Start-Session 1
Pause 400; Write-Event $sync 200
Pause 900; Write-Event $sync 202
Pause 300; Write-Event $sync 200
Pause 700; Write-Event $sync 202
Pause 200; Write-Event $sync 209 @{ HRESULT = 0 }
Start-Sleep -Seconds 3
# One that cannot reach its server (204).
Start-Session 2
Pause 2100; Write-Event $sync 204 @{ HRESULT = 0x80072EE7 }
Pause 100; Write-Event $sync 209 @{ HRESULT = 0x80072EE7 }
Start-Sleep -Seconds 2
# One that starts and never ends.
Start-Session 3

Save-Sample 'device-sync.evtx' $log
Get-WinEvent -Path "$Out\device-sync.evtx" -Oldest | ForEach-Object { Note "$($_.Id) $($_.LevelDisplayName): $($_.Message)" }
