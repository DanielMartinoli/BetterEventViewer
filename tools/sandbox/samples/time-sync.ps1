<#
.SYNOPSIS
    The sample of the Time sync visualisation (time-sync.xml): time-sync.evtx. In Windows Sandbox
    only: sample-logs.ps1 runs it.
.DESCRIPTION
    Real clock changes: the clock set two minutes ahead and back again, and the time zone
    changed and back. A sandbox takes its time from its host, not from Windows Time, so Windows
    Time's events are written under its own identity (Write-Event), as a PC set to use
    time.windows.com and a company time server logs them: syncing from time.windows.com, the
    company server not answering and not found, the clock too far out to correct, and set.
    Addresses are ones reserved for documentation.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$start = (Get-Date).AddSeconds(-2)
try {
    Set-Date -Adjust ([TimeSpan]::FromMinutes(2)) | Out-Null; Start-Sleep -Seconds 1
    Set-Date -Adjust ([TimeSpan]::FromMinutes(-2)) | Out-Null; Start-Sleep -Seconds 1
    $zone = (Get-TimeZone).Id
    Set-TimeZone -Id 'Tokyo Standard Time'; Start-Sleep -Seconds 1
    Set-TimeZone -Id $zone
    Note "time-sync: clock and zone changed"
} catch { Note "time-sync: clock not changed: $($_.Exception.Message)" }
Start-Sleep -Seconds 1

$time = Open-Provider 'Microsoft-Windows-Time-Service'
$windows = 'time.windows.com,0x9 (ntp.m|0x9|0.0.0.0:123->192.0.2.123:123)'
$company = 'ntp.sample.test,0x8'
Write-Event $time 35 @{ TimeSource = $windows; TimeSourceRefId = 0x7B0200C0; CurrentStratumNumber = 4 }; Pause 400
Write-Event $time 37 @{ TimeSource = $windows }; Pause 400
Write-Event $time 38 @{ TimeSource = "$company (ntp.m|0x8|0.0.0.0:123->203.0.113.10:123)" }; Pause 400
Write-Event $time 47 @{ ManualPeer = $company; ErrorMessage = 'No response has been received from the server. (0x800705B4)' }; Pause 400
Write-Event $time 134 @{ ErrorMessage = 'No such host is known. (0x80072AF9)'; RetryMinutes = 15; DomainPeer = 'ntp2.sample.test,0x8' }; Pause 400
Write-Event $time 36 @{ UnsynchronizedTimeSeconds = 86400; TimeRemainingToSetLocalClockFreeRunningSeconds = 0 }; Pause 400
Write-Event $time 34 @{ SystemTimeChangeSeconds = -61200; MaxSystemTimeChangeSeconds = 54000; TimeSource = $windows }; Pause 400
Write-Event $time 52 @{ TimeOffsetSeconds = -3 }; Pause 400
Write-Event $time 37 @{ TimeSource = $windows }

Start-Sleep -Seconds 3
# This process's events only: the clock changes it made and Windows Time's written above. (A
# sandbox's first start-up is stamped hours ahead, so a filter by time would keep its events.)
$events = @(Get-WinEvent -FilterHashtable @{ LogName = 'System'; ProviderName = 'Microsoft-Windows-Time-Service', 'Microsoft-Windows-Kernel-General'; StartTime = $start } -ErrorAction SilentlyContinue |
    Where-Object ProcessId -eq $PID)
Save-Events time-sync.evtx $events
Get-WinEvent -Path "$Out\time-sync.evtx" -Oldest -ErrorAction SilentlyContinue | ForEach-Object { Note "  $($_.ProviderName -replace 'Microsoft-Windows-') $($_.Id) $(($_.Message -split "`r?`n") -join ' | ')" }