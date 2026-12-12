<#
.SYNOPSIS
    The sample of the Start-up and shutdown visualisation (boot.xml): boot.evtx. In Windows
    Sandbox only: sample-logs.ps1 runs it.
.DESCRIPTION
    Start-up and shutdown times are only logged by starting up and shutting down, and a sandbox
    logs none when it first starts. So this does nothing but with -AfterStartUp, which
    sample-logs.ps1 passes after each restart of the sandbox: it waits for Windows to log that
    start-up (a minute or two after the desktop shows), then saves the log, with every start-up
    and shutdown so far.
.PARAMETER Since
    Keep the events since then: when the sandbox first started (the log also holds events from
    when its image was made). By default, when it last started.
#>
param([string]$Out = 'C:\bev\out', [switch]$AfterStartUp, [string]$Since)
. (Join-Path $PSScriptRoot '..\sample-common.ps1')
if (-not $AfterStartUp) { Note 'boot: start-ups are only logged after a restart (run-sample-logs.ps1 -Restarts)'; return }
if (-not $Since) { $Since = Started-At }
$perf = 'Microsoft-Windows-Diagnostics-Performance/Operational'

$boot = (Get-CimInstance Win32_OperatingSystem).LastBootUpTime
for ($i = 0; $i -lt 48; $i++) {
    $logged = Get-WinEvent -FilterHashtable @{ LogName = $perf; Id = 100; StartTime = $boot } -ErrorAction SilentlyContinue
    if ($logged) { break }
    Start-Sleep -Seconds 10
}
Note "start-up logged: $([bool]$logged) after $($i * 10) s"

wevtutil epl $perf "$Out\boot.evtx" /ow:true "/q:*[System[TimeCreated[@SystemTime>='$Since']]]"
Note "boot.evtx: $(Count-Events "$Out\boot.evtx") events"
