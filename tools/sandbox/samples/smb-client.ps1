<#
.SYNOPSIS
    The sample of the File shares visualisation (smb-client.xml): smb-client.evtx, the SMB
    client's Connectivity and Security logs together. In Windows Sandbox only: sample-logs.ps1
    runs it.
.DESCRIPTION
    Real failures: a share on a server whose name doesn't exist (.invalid never does), and one
    on an address reserved for documentation (192.0.2.1), which nothing answers. A sandbox has
    no file servers, so the rest is written under the SMB client's own identity (Write-Event),
    as an office PC logs them: a server whose session and share dropped and came back, a
    request with no answer, a share the user may not open, a sign-in refused, and a NAS that
    only speaks SMB 1 and offers guest sign-ins.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$start = (Get-Date).AddSeconds(-2)
foreach ($share in '\\files.sample.invalid\Projects', '\\192.0.2.1\Shared') {
    $o = net use $share 2>&1; Note "net use $share : $LASTEXITCODE $(($o | Out-String).Trim() -replace '\s+', ' ')"
}

$smb = Open-Provider 'Microsoft-Windows-SMBClient'
$fs = '\fs01.sample.test'
Write-Event $smb 30805 @{ Status = 0xC000020C; SessionId = 0x1D00000041; TreeId = 0; ServerName = $fs }; Pause 300
Write-Event $smb 30807 @{ Status = 0xC000020C; SessionId = 0x1D00000041; TreeId = 5; ServerName = "$fs\Projects" }; Pause 300
Write-Event $smb 30806 @{ Status = 0; SessionId = 0x1D00000045; TreeId = 0; ServerName = $fs }; Pause 300
Write-Event $smb 30808 @{ Status = 0; SessionId = 0x1D00000045; TreeId = 9; ServerName = "$fs\Projects"; ConnectionType = 1; SigningUsed = $true }; Pause 300
Write-Event $smb 30809 @{ Smb2Command = 8; MessageId = 812; SessionId = 0x1D00000045; TreeId = 9; ServerName = $fs; Status = 0xC00000B5
    InstanceName = '\Device\LanmanRedirector'; RetryCount = 0; ElapsedTimeInMs = 60000 }; Pause 300
Write-Event $smb 31010 @{ Reason = 0; Status = 0xC0000022; ShareName = "$fs\Finance"; ObjectName = '' }; Pause 300
Write-Event $smb 31001 @{ Reason = 0; Status = 0xC000006D; SecurityStatus = 0x8009030C; LogonId = 0x3E7A1; ServerName = '\fs02.sample.test'
    PrincipalName = 'cifs/fs02.sample.test'; UserName = 'SAMPLE\avery' }; Pause 300
Write-Event $smb 30839 @{ ServerName = '\nas-old.sample.test' }; Pause 300
Write-Event $smb 31017 @{ UserName = ''; ServerName = '\nas-old.sample.test' }

Start-Sleep -Seconds 3
# A sandbox reaches its host's folders over SMB too (a server named VSMB-…): those are left out.
$events = @(Get-WinEvent -FilterHashtable @{ LogName = 'Microsoft-Windows-SMBClient/Connectivity', 'Microsoft-Windows-SMBClient/Security'; StartTime = $start } -ErrorAction SilentlyContinue |
    Where-Object { $_.ToXml() -notmatch 'VSMB-' })
Save-Events smb-client.evtx $events
Get-WinEvent -Path "$Out\smb-client.evtx" -Oldest -ErrorAction SilentlyContinue | ForEach-Object { Note "  $($_.LogName -replace 'Microsoft-Windows-SMBClient/') $($_.Id) $(($_.Message -split "`r?`n")[0])" }