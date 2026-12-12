<#
.SYNOPSIS
    The sample of the Wired network sign-ins visualisation (wired.xml): wired.evtx. In Windows
    Sandbox only: sample-logs.ps1 runs it.
.DESCRIPTION
    A sandbox has no 802.1X switch: this writes Wired AutoConfig events under the provider's own
    identity (Write-Event), for a made-up adapter and switch. They are made up: a real log may
    hold more, or in another order.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$wired = Open-Provider 'Microsoft-Windows-Wired-AutoConfig'
$lan = @{ InterfaceGuid = '22222222-aaaa-4bbb-8ccc-000000000002'; InterfaceDescription = 'Sample Ethernet Adapter' }
$who = @{ SwitchMAC = '02-00-00-00-00-AA'; LocalMAC = '02-00-00-00-00-02'; Identity = 'sample.alice@example.com'; User = 'sample.alice'; Domain = 'EXAMPLE' }
# Plugged in, and a sign-in that works.
Write-Event $wired 15501 $lan; Pause 200
Write-Event $wired 15503 ($lan + @{ ConnectionID = 1 }); Pause 900
Write-Event $wired 15505 ($lan + $who + @{ ConnectionID = 1; ReasonText = 'The operation was successful' })
Pause 1500
# Unplugged and plugged in again; this time the switch refuses, after a restart.
Write-Event $wired 15500 $lan; Pause 800
Write-Event $wired 15501 $lan; Pause 200
Write-Event $wired 15503 ($lan + @{ ConnectionID = 2 }); Pause 600
Write-Event $wired 15504 ($lan + @{ ConnectionID = 2; RestartReason = 'Onex Auth Timeout' }); Pause 1200
Write-Event $wired 15514 ($lan + $who + @{ ConnectionID = 2; ReasonCode = 0x50005; ReasonText = 'The network authentication server rejected the credentials.'; ErrorCode = 0x80420406 }); Pause 100
Write-Event $wired 15506 ($lan + @{ ReasonCode = 'The authentication failed'; BlockingTime = 20 })
Pause 1500
# A sign-in the switch never answers.
Write-Event $wired 15503 ($lan + @{ ConnectionID = 3 }); Pause 1000
Save-Sample 'wired.evtx' 'Microsoft-Windows-Wired-AutoConfig/Operational'
