<#
.SYNOPSIS
    The sample of the Restarts visualisation (restarts.xml): restarts.evtx. In Windows Sandbox
    only: sample-logs.ps1 runs it.
.DESCRIPTION
    The start-ups and shutdowns are real: sample-logs.ps1 restarts the sandbox (-Restarts), with
    shutdown.exe, and passes -AfterStartUp each time it has started again; this then saves the
    log with every start-up and shutdown so far. A sandbox can't crash for a sample, so at the
    first start-up after a restart, the events Windows logs at the start-up after a bug check
    are written under their sources' own identities (Write-Event, Write-ClassicEvent): that
    start-up becomes one after a blue screen.

    A sandbox's very first start-up is logged with its clock wrong (hours ahead, until it syncs
    the time), so events stamped later than when the log is saved are left out.
.PARAMETER Since
    Keep the events since then: when the sandbox first started (the log also holds events from
    when its image was made). By default, when it last started.
#>
param([string]$Out = 'C:\bev\out', [switch]$AfterStartUp, [string]$Since)
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$ids = (12, 13, 41, 1001, 1074, 6008 | ForEach-Object { "EventID=$_" }) -join ' or '
$providers = ('Microsoft-Windows-Kernel-General', 'Microsoft-Windows-Kernel-Power', 'User32', 'EventLog', 'Microsoft-Windows-WER-SystemErrorReporting' | ForEach-Object { "@Name='$_'" }) -join ' or '

if (-not $AfterStartUp) { Note 'restarts: start-ups are only logged after a restart (run-sample-logs.ps1 -Restarts)'; return }
$crashed = 'C:\Windows\Temp\sample-crash-written.txt'
if (-not (Test-Path $crashed)) {
    Set-Content $crashed (Get-Date)
    $stopped = (Get-CimInstance Win32_OperatingSystem).LastBootUpTime.AddMinutes(-1)
    Write-ClassicEvent 'EventLog' 'System' 0x80001778 @($stopped.ToString('h:mm:ss tt', [Globalization.CultureInfo]::InvariantCulture), $stopped.ToString('M/d/yyyy', [Globalization.CultureInfo]::InvariantCulture)) 'Error'
    Pause 300
    $power = Open-Provider 'Microsoft-Windows-Kernel-Power'
    Write-Event $power 41 @{ BugcheckCode = 159; BugcheckParameter1 = 3; BugcheckParameter2 = 0xffffb38a1c2e4060; BugcheckParameter3 = 0xfffff80321e5f750; BugcheckParameter4 = 0xffffb38a1d7b9a20 }
    Pause 300
    $wer = Open-Provider 'Microsoft-Windows-WER-SystemErrorReporting'
    Write-Event $wer 1001 @{ param1 = '0x0000009f (0x0000000000000003, 0xffffb38a1c2e4060, 0xfffff80321e5f750, 0xffffb38a1d7b9a20)'
        param2 = 'C:\Windows\MEMORY.DMP'; param3 = '5d2c8e41-7b3a-4f69-9e10-2a4b6c8d0e1f' }
}
if (-not $Since) { $Since = Started-At }
# Windows logs its start-up as it starts; wait until the service that logs the rest is up.
Start-Sleep -Seconds 20
$now = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ss.000Z')
$file = "$Out\restarts.evtx"
wevtutil epl System $file "/q:*[System[Provider[$providers] and ($ids) and TimeCreated[@SystemTime>='$Since' and @SystemTime<='$now']]]" /ow:true
Note "restarts.evtx: $LASTEXITCODE, $(Count-Events $file) events"
Get-WinEvent -Path $file -Oldest -ErrorAction SilentlyContinue | ForEach-Object { Note "  $($_.ProviderName) $($_.Id) $(($_.Message -split "`r?`n")[0])" }
