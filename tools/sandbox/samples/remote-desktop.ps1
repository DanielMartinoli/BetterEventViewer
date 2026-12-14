<#
.SYNOPSIS
    The sample of the Remote Desktop visualisation (remote-desktop.xml): remote-desktop.evtx. In
    Windows Sandbox only: sample-logs.ps1 runs it.
.DESCRIPTION
    The sandbox's own session is real (Windows Sandbox shows its desktop through Remote
    Desktop). Other people's sessions can't be made in a sandbox, so three are written under the
    provider's own identity (Write-Event), from documentation addresses: one disconnected,
    reconnected and signed out; one an administrator disconnects from another session; and one
    left disconnected when it was idle too long.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$since = Started-At
$lsm = Open-Provider 'Microsoft-Windows-TerminalServices-LocalSessionManager'
function Step([int]$id, [hashtable]$values) { Write-Event $lsm $id $values; Pause 400 }

Step 21 @{ User = 'SAMPLE\avery'; SessionID = 3; Address = '192.0.2.15' }
Step 22 @{ User = 'SAMPLE\avery'; SessionID = 3; Address = '192.0.2.15' }
Step 21 @{ User = 'SAMPLE\sam.admin'; SessionID = 4; Address = '198.51.100.7' }
Step 22 @{ User = 'SAMPLE\sam.admin'; SessionID = 4; Address = '198.51.100.7' }
Step 24 @{ User = 'SAMPLE\avery'; SessionID = 3; Address = '192.0.2.15' }
Step 40 @{ Session = 3; Reason = 11 }
Step 25 @{ User = 'SAMPLE\avery'; SessionID = 3; Address = '192.0.2.15' }
Step 21 @{ User = 'SAMPLE\jordan'; SessionID = 5; Address = '192.0.2.40' }
Step 22 @{ User = 'SAMPLE\jordan'; SessionID = 5; Address = '192.0.2.40' }
Step 39 @{ TargetSession = 5; Source = 4 }
Step 40 @{ Session = 5; Reason = 1 }
Step 23 @{ User = 'SAMPLE\jordan'; SessionID = 5 }
Step 23 @{ User = 'SAMPLE\avery'; SessionID = 3 }
Step 40 @{ Session = 3; Reason = 12 }
Step 24 @{ User = 'SAMPLE\sam.admin'; SessionID = 4; Address = '198.51.100.7' }
Step 40 @{ Session = 4; Reason = 3 }

Start-Sleep -Seconds 3
$file = "$Out\remote-desktop.evtx"
wevtutil epl Microsoft-Windows-TerminalServices-LocalSessionManager/Operational $file "/q:*[System[TimeCreated[@SystemTime>='$since']]]" /ow:true
Note "remote-desktop.evtx: $LASTEXITCODE, $(Count-Events $file) events"
Get-WinEvent -Path $file -Oldest -ErrorAction SilentlyContinue | ForEach-Object { Note "  $($_.Id) $(($_.Message -split "`r?`n")[0..2] -join ' ')" }
