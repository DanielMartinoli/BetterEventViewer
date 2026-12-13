<#
.SYNOPSIS
    Makes the sample logs of the visualisations, inside Windows Sandbox. Run it with run-sample-logs.ps1.
.DESCRIPTION
    Never run this on a real PC: the scripts it runs turn logs on, create accounts, change the
    lockout policy and write events. Everything in the samples is made up or public (example.com,
    accounts named sample.*, a made-up enrollment), so they can be shown and shared.

    Each visualisation has a script in samples\ with its name: samples\<name>.ps1 makes the
    sample of ui\src\visuals\<name>.xml, <name>.evtx in -Out. This runs them one by one, in name
    order; what they share is in sample-common.ps1.

    Some logs only get events when Windows starts up. A script for one of them has an
    -AfterStartUp switch. With -Restarts, this leaves a task behind that runs those scripts again
    with it each time the sandbox has started again, and then restarts it, -Restarts times in
    all. Each waits for its events and saves its sample to the folder shared with the host
    (-Shared). The first restart is asked for by run-sample-logs.ps1, as the test agent does not
    come back after one.
.PARAMETER Only
    The samples to make, by name (such as wlan, dns); all by default.
.PARAMETER AfterStartUp
    Run by the task left behind, after a restart.
#>
param([string]$Out = 'C:\bev\out', [string[]]$Only, [int]$Restarts = 0, [string]$Shared = 'C:\sbx\out\restart',
    [switch]$AfterStartUp, [string]$Since)
if ($AfterStartUp) { $Out = $Shared }
. (Join-Path $PSScriptRoot 'sample-common.ps1')

$scripts = @(Get-ChildItem (Join-Path $PSScriptRoot 'samples') -Filter *.ps1 | Sort-Object Name)
# The task's command line passes -Only as one argument: a,b.
$Only = @($Only | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$unknown = @($Only | Where-Object { $_ -notin $scripts.BaseName })
if ($unknown) { throw "No script in samples\ for $($unknown -join ', ')." }
if ($Only) { $scripts = @($scripts | Where-Object { $_.BaseName -in $Only }) }
$startUp = @($scripts | Where-Object { (Get-Command $_.FullName).Parameters.ContainsKey('AfterStartUp') })

function Invoke-Sample($script, [hashtable]$arguments) {
    try { & $script.FullName @arguments } catch { Note "$($script.BaseName) failed: $_" }
}

if ($AfterStartUp) {
    $state = 'C:\Windows\Temp\sample-restarts.txt'
    $done = if (Test-Path $state) { [int](Get-Content $state) } else { 0 }
    Note "== start-up $($done + 1) of $Restarts"
    foreach ($s in $startUp) { Invoke-Sample $s @{ Out = $Out; AfterStartUp = $true; Since = $Since } }
    if ($done + 1 -lt $Restarts) {
        Set-Content $state ($done + 1)
        shutdown /r /t 5 /d p:2:17 /c "Sample: a planned restart"
        return
    }
    Set-Content (Join-Path $Out 'done.txt') (Get-Date)
    return
}

foreach ($s in $scripts) {
    Note "== $($s.BaseName)"
    Invoke-Sample $s @{ Out = $Out }
}

if ($Restarts -gt 0 -and $startUp) {
    $names = $startUp.BaseName -join ','
    $arguments = "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`" -AfterStartUp -Restarts $Restarts -Shared `"$Shared`" -Since $(Started-At) -Only $names"
    $action = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument $arguments
    Register-ScheduledTask -TaskName 'Sample after restart' -Action $action -Trigger (New-ScheduledTaskTrigger -AtStartup) -User 'SYSTEM' -RunLevel Highest -Settings (New-AnyPowerSettings) -Force | Out-Null
    # For run-sample-logs.ps1: restart the sandbox.
    Set-Content (Join-Path $Out 'restarts.txt') $Restarts
    Note "armed for $Restarts restarts ($names); their logs go to $Shared"
}
