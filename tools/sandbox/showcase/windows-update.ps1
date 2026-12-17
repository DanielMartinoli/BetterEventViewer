<#
.SYNOPSIS
    A month of Windows Update history for the website's and the Store's screenshot of a
    visualisation: windows-update.evtx. In Windows Sandbox only.
.DESCRIPTION
    The samples in samples\ are made for the tests: a few events, all in one minute. This one
    is made to be looked at. It writes what a PC's Windows Update client logs over 30 days: a
    check a day, the daily security intelligence updates, the monthly updates, and a few
    failures. The events are written under the provider's own identity (Write-Event), so
    Windows stores and formats them as it does the real ones.

    Windows stamps an event with the time it is written, so the script sets the sandbox's clock
    to each event's time, oldest first, and puts the clock back at the end. Never run it on a
    real PC.

    The updates' names follow the form of Microsoft's public ones; their KB and version numbers
    are made up. Nothing in it is from a real PC.

    To make it (from the repository's folder, with no other sandbox running):

        . .\tools\sandbox\sandbox-common.ps1; $sbx = Get-Sbx
        & $sbx start --minimized
        & $sbx push tools\sandbox\sample-common.ps1 C:\bev\sample-common.ps1
        & $sbx push tools\sandbox\showcase C:\bev\showcase
        & $sbx exec --timeout 900 '& C:\bev\showcase\windows-update.ps1 -Out C:\bev\out'
        & $sbx pull C:\bev\out showcase
        & $sbx stop

    The log is then in the run's folder under %LOCALAPPDATA%\sandbox-mcp\runs
    (out\files\showcase\windows-update.evtx). It is not kept in the repository: make it again
    when the screenshot is retaken.
#>
param([string]$Out = 'C:\bev\out', [switch]$NoSave)
. (Join-Path $PSScriptRoot '..\sample-common.ps1')
. (Join-Path $PSScriptRoot 'clock.ps1')

$wu = Open-Provider 'Microsoft-Windows-WindowsUpdateClient'
$service = '7971f918-a847-4430-9279-4a52d1efe18d'
Start-Clock 11
$ids = @{}
function Update([string]$title) {
    if (-not $ids[$title]) { $ids[$title] = [guid]::NewGuid().ToString() }
    @{ updateTitle = $title; updateGuid = $ids[$title]; updateRevisionNumber = 200 }
}
function Check([int]$found) { Write-Event $wu 26 @{ updateCount = $found; serviceGuid = $service }; Forward 20 }
function Download($u) { Write-Event $wu 44 $u; Forward ((Pick 8 90)); Write-Event $wu 41 $u; Forward 5 }
# An installation: it succeeds, or fails with $Error.
function Install($u, [int64]$Error = 0, [int]$Takes = 40) {
    Write-Event $wu 43 $u; Forward $Takes
    if ($Error) { Write-Event $wu 20 ($u + @{ errorCode = $Error; serviceGuid = $service }) }
    else { Write-Event $wu 19 ($u + @{ serviceGuid = $service }) }
    Forward 10
}
function Defender([int]$build) { Update "Security Intelligence Update for Microsoft Defender Antivirus - KB2267602 (Version 1.441.$build.0) - Current Channel (Broad)" }

$cumulative = Update '2026-12 Cumulative Update for Windows 11 Version 25H2 for x64-based Systems (KB5072418)'
$preview = Update '2026-11 Cumulative Update Preview for Windows 11 Version 25H2 for x64-based Systems (KB5070773)'
$dotnet = Update '2026-12 Cumulative Update for .NET Framework 3.5 and 4.8.1 for Windows 11, version 25H2 for x64 (KB5071946)'
$removal = Update 'Windows Malicious Software Removal Tool x64 - v5.138 (KB890830)'
$platform = Update 'Update for Microsoft Defender Antivirus antimalware platform - KB4052623 (Version 4.18.26110.5) - Current Channel (Broad)'
$store = Update '9NVRNQ4JN7PD-BetterEventViewer'

$build = 112
foreach ($day in 29..0) {
    # The daily check, at a time of its own each day, and the security intelligence it finds.
    $hour = (Pick 7 19); $minute = (Pick 0 60)
    At $day $hour $minute
    switch ($day) {
        26 {   # The network was down: the check fails, and works an hour later.
            Write-Event $wu 25 @{ errorCode = 0x8024402C; serviceGuid = $service }
            At $day ($hour + 1) $minute
        }
        19 { Write-Event $wu 25 @{ errorCode = 0x80072EE2; serviceGuid = $service }; At $day ($hour + 2) $minute }
    }
    $extra = switch ($day) { 23 { 1 } 16 { 1 } 9 { 3 } 8 { 1 } 2 { 1 } default { 0 } }
    Check (1 + $extra)
    $build += (Pick 9 40)
    $u = Defender $build
    if ($day -eq 12) {
        # A download that fails, and the next day's update replaces it.
        Write-Event $wu 44 $u; Forward 30; Write-Event $wu 31 ($u + @{ errorCode = 0x80246007 }); Forward 5
    } else {
        Download $u; Install $u 0 ((Pick 15 45))
    }
    switch ($day) {
        23 { Download $preview; Install $preview 0 540 }
        16 { Download $platform; Install $platform 0 60 }
        9 {
            # Update Tuesday: the cumulative update fails once and installs the next evening.
            Download $removal; Install $removal 0 95
            Download $dotnet; Install $dotnet 0 210
            Download $cumulative; Install $cumulative 0x800F0922 780
        }
        8 { At $day 21 14; Install $cumulative 0 840 }
        2 { Download $store; Install $store 0 20 }
    }
    # Most days a second security intelligence update arrives in the evening.
    if ((Pick 0 10) -lt 6 -and $day -ne 0) {
        At $day ((Pick 20 23)) ((Pick 0 60))
        Check 1
        $build += (Pick 5 20)
        $u = Defender $build
        Download $u; Install $u 0 ((Pick 15 45))
    }
}

Restore-Clock
if ($NoSave) { return }
Save-Sample 'windows-update.evtx' 'System', 'Microsoft-Windows-WindowsUpdateClient/Operational' 'Microsoft-Windows-WindowsUpdateClient'
$events = @(Get-WinEvent -Path "$Out\windows-update.evtx" -Oldest)
Note "showcase: $($events.Count) events from $($events[0].TimeCreated) to $($events[-1].TimeCreated)"