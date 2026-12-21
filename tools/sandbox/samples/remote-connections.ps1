<#
.SYNOPSIS
    The sample of the Remote Desktop connections visualisation (remote-connections.xml):
    remote-connections.evtx. In Windows Sandbox only: sample-logs.ps1 runs it.
.DESCRIPTION
    Nobody connects to a sandbox from another PC, so the connections are written under the
    Remote Connection Manager's own identity (Write-Event): three made-up accounts from
    documentation addresses, one of them twice, and an address nobody knows trying the
    administrator's account three times. Only what this script writes is saved: the
    sandbox's own connection is left out.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$rcm = Open-Provider 'Microsoft-Windows-TerminalServices-RemoteConnectionManager'
function Connection([string]$account, [string]$address) {
    Write-Event $rcm 1149 @{ Param1 = $account; Param2 = 'SAMPLE'; Param3 = $address }; Pause 400
}

Connection 'avery' '192.0.2.15'
Connection 'sam.admin' '198.51.100.7'
Connection 'jordan' '192.0.2.40'
foreach ($try in 1..3) { Connection 'administrator' '203.0.113.99' }
Connection 'avery' '192.0.2.15'
Save-Sample 'remote-connections.evtx' 'Microsoft-Windows-TerminalServices-RemoteConnectionManager/Operational' 'Microsoft-Windows-TerminalServices-RemoteConnectionManager'
