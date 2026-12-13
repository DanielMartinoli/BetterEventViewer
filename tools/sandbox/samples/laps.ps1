<#
.SYNOPSIS
    The sample of the Windows LAPS visualisation (laps.xml): laps.evtx. In Windows Sandbox only:
    sample-logs.ps1 runs it.
.DESCRIPTION
    Windows LAPS only works on a PC joined to Active Directory or Microsoft Entra ID, which a
    sandbox isn't, so its events are written under its own identity (Write-Event), as a PC
    joined to Entra ID logs them: a run on schedule that changed the password and saved it, one
    where it wasn't due yet, an administrator's request that failed because Entra ID couldn't
    be reached, and a change to the password from outside LAPS, blocked.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$since = (Get-Date).ToUniversalTime().AddSeconds(-2).ToString('yyyy-MM-ddTHH:mm:ss.000Z')
$laps = Open-Provider 'Microsoft-Windows-LAPS'
$policy = @{ PolicySource = 'CSP'; BackupDirectory = 'Azure AD'; AdminAccountName = 'SampleAdmin'; PasswordAgeDays = 30; PasswordComplexity = 4
    PasswordLength = 14; PostAuthResetDelay = 24; PostAuthActions = 3; AutomaticAccountManagementEnabled = 0; AutomaticAccountManagementTarget = ''
    AutomaticAccountManagementNameOrPrefix = ''; AutomaticAccountManagementEnableAccount = 0; AutomaticAccountManagementRandomizeName = 0 }
function Run([int]$why, [scriptblock]$steps) {
    Write-Event $laps 10003; Pause 200
    Write-Event $laps $why; Pause 200
    Write-Event $laps 10022 $policy; Pause 200
    & $steps
}
# On schedule: the password was 30 days old, so a new one, saved to Entra ID.
Run 10052 {
    Write-Event $laps 10015 @{ Data1 = 0x4; Data2 = 'The password has expired.' }; Pause 200
    Write-Event $laps 10020 @{ Data1 = 'SampleAdmin'; Data2 = 0x3EA }; Pause 200
    Write-Event $laps 10029; Pause 200
    Write-Event $laps 10004
}
Pause 1500
# On schedule: nothing to do.
Run 10052 { Write-Event $laps 10016; Pause 200; Write-Event $laps 10004 }
Pause 1500
# Something tried to change the managed account's password.
Write-Event $laps 10031 @{ Data1 = 'SampleAdmin'; Data2 = 0x3EA }
Pause 1500
# An administrator asked for a new password, but Entra ID couldn't be reached.
Run 10053 {
    Write-Event $laps 10015 @{ Data1 = 0x10; Data2 = 'An administrator asked for a new password.' }; Pause 200
    Write-Event $laps 10032 @{ Data1 = 0x0; Data2 = 'None'; Data3 = 0x2EE7; Data4 = 0x80072EE7; Data5 = 'The server name or address could not be resolved' }; Pause 200
    Write-Event $laps 10028 @{ Data1 = 0x80072EE7 }; Pause 200
    Write-Event $laps 10005 @{ Data1 = 0x80072EE7 }
}

Start-Sleep -Seconds 3
$file = "$Out\laps.evtx"
wevtutil epl Microsoft-Windows-LAPS/Operational $file "/q:*[System[TimeCreated[@SystemTime>='$since']]]" /ow:true
Note "laps.evtx: $LASTEXITCODE, $(Count-Events $file) events"
