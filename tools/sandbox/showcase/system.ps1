<#
.SYNOPSIS
    A month of a PC's history in the sandbox's own System and Application logs, for the
    website's and the Store's screenshots of the event list and the Overview. In Windows
    Sandbox only.
.DESCRIPTION
    A fresh sandbox's logs hold a few minutes of its own start-up, which makes a poor picture.
    This clears the System and Application logs and writes 30 days of what a PC logs: a restart
    for updates, a power loss and a blue screen; applications that crash or stop
    responding; and the warnings and errors that keep coming back (a service that stops, a name
    that isn't found, a DCOM permission). Most events are written under their sources' own
    identities (Write-Event, Write-ClassicEvent); the service events are real (the print
    spooler is ended, a service's start type is changed). All with the sandbox's clock set to
    each event's time (clock.ps1). Never run it on a real PC.

    Windows logs every change of the clock in the System log, three events each time, so the
    log ends up mostly those. The Overview does not show them. For the event list, the script
    saves the System log without them as -Out\System.evtx: open that.

    The programs and names in it are made up (Contoso, Fabrikam, Northwind, example.com).
    Nothing in it is from a real PC.

    It runs windows-update.ps1 first, so the logs hold its month of updates too. The logs stay
    in the sandbox: take the screenshots there, as docs\STORE.md says.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')
. (Join-Path $PSScriptRoot 'clock.ps1')

wevtutil cl System
wevtutil cl Application
# The month's updates first: their installations are in the System log too.
& (Join-Path $PSScriptRoot 'windows-update.ps1') -Out $Out -NoSave
Start-Clock 7

$power = Open-Provider 'Microsoft-Windows-Kernel-Power'
$wer = Open-Provider 'Microsoft-Windows-WER-SystemErrorReporting'
$dns = Open-Provider 'Microsoft-Windows-DNS-Client'
$time = Open-Provider 'Microsoft-Windows-Time-Service'
$crash = Open-Provider 'Application Error'
$hang = Open-Provider 'Application Hang'
$pc = $env:COMPUTERNAME
$user = "$pc\$env:USERNAME"
$build = [Environment]::OSVersion.Version.Build
$invariant = [Globalization.CultureInfo]::InvariantCulture

# Windows starts. (The kernel's own start and stop events can't be written from here: the
# event log service's stand for them.)
function Start-Up {
    Write-ClassicEvent 'EventLog' System 0x80001775 @() Information   # 6005: the event log service started
    Forward 20
    Write-Event $time 37 @{ TimeSource = 'time.windows.com,0x9 (ntp.m|0x9|0.0.0.0:123->203.0.113.10:123)' }
    Forward 30
}
# Someone or something asks for a restart or shutdown, and Windows shuts down cleanly. Once
# only: of the requests (User32 1074) written in one session of Windows, only the first can
# be read back, here as on a real PC, where there is only ever one.
function Shut-Down([string]$process, [string]$reason, [string]$code, [string]$type, [string]$who, [string]$comment = '') {
    Write-ClassicEvent 'User32' System 0x80000432 @("$process ($pc)", $pc, $reason, $code, $type, $comment, $who) Information
    Forward 25
    Write-ClassicEvent 'EventLog' System 0x80001776 @() Information   # 6006: the event log service stopped
}
# The start-up after the PC stopped without shutting down: a power loss, or a bug check.
function Start-AfterStop([datetime]$stopped, [int]$bugcheck = 0) {
    Start-Up
    Write-ClassicEvent 'EventLog' System 0x80001778 @($stopped.ToString('h:mm:ss tt', $invariant), $stopped.ToString('M/d/yyyy', $invariant)) Error
    Forward 2
    if ($bugcheck) {
        Write-Event $power 41 @{ BugcheckCode = $bugcheck; BugcheckParameter1 = 3; BugcheckParameter2 = 0xffffb38a1c2e4060; BugcheckParameter3 = 0xfffff80321e5f750; BugcheckParameter4 = 0xffffb38a1d7b9a20 }
        Forward 15
        Write-Event $wer 1001 @{ param1 = ('0x{0:x8} (0x0000000000000003, 0xffffb38a1c2e4060, 0xfffff80321e5f750, 0xffffb38a1d7b9a20)' -f $bugcheck)
            param2 = 'C:\Windows\MEMORY.DMP'; param3 = [guid]::NewGuid().ToString() }
    } else {
        Write-Event $power 41 @{ BugcheckCode = 0 }
    }
    Forward 20
}

# What keeps coming back.
function Dcom {
    Write-ClassicEvent 'Microsoft-Windows-DistributedCOM' System 10016 @('application-specific', 'Local', 'Activation', '{2593F8B9-4EAF-457C-B68A-50F6B8EA6B54}',
        '{15C20B67-12E7-4BB6-92BB-7AFF07997402}', 'NT AUTHORITY', 'LOCAL SERVICE', 'S-1-5-19', 'LocalHost (Using LRPC)', 'Unavailable', 'Unavailable') Warning
}
function Name-NotFound([string]$name) {
    # (The server asked, as a socket address: 192.0.2.53, port 53.)
    Write-Event $dns 1014 @{ QueryName = $name; Address = [byte[]](2, 0, 0, 53, 192, 0, 2, 53, 0, 0, 0, 0, 0, 0, 0, 0); ClientPID = (Pick 900 9000) }
}
# Real ones: the print spooler ends unexpectedly (Windows logs it, and starts it again), and
# a service's start type changes.
function Spooler-Stopped {
    Stop-Process -Name spoolsv -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 2
    Start-Service Spooler -ErrorAction SilentlyContinue
}
$script:Demand = $false
function Start-Type {
    $script:Demand = -not $script:Demand
    sc.exe config BITS start= $(if ($script:Demand) { 'demand' } else { 'delayed-auto' }) | Out-Null
}
function App-Crash([string]$app, [string]$version, [string]$path, [string]$module, [string]$modulePath, [string]$code, [string]$offset) {
    Write-Event $crash 1000 @{ AppName = $app; AppVersion = $version; AppTimeStamp = '6718a3f2'; ModuleName = $module; ModuleVersion = "10.0.$build.7462"; ModuleTimeStamp = '9d1e44c7'
        ExceptionCode = $code; FaultingOffset = $offset; ProcessId = (Pick 2000 20000); ProcessCreationTime = (Get-Date).AddMinutes(-(Pick 3 200)).ToFileTimeUtc()
        AppPath = $path; ModulePath = $modulePath; IntegratorReportId = [guid]::NewGuid().ToString() }
}
function App-Hang([string]$app, [string]$version, [string]$path) {
    Write-Event $hang 1002 @{ AppName = $app; AppVersion = $version; ProcessId = (Pick 2000 20000); StartTime = (Get-Date).AddMinutes(-(Pick 10 300)).ToFileTime()
        TerminationTime = 4294967295; ExeFileName = $path; ReportId = [guid]::NewGuid().ToString(); HangType = 'Top level window is idle' }
}
$sync = @('ContosoSync.exe', '4.12.3.0', 'C:\Program Files\Contoso\Sync\ContosoSync.exe', 'ntdll.dll', 'C:\WINDOWS\SYSTEM32\ntdll.dll', 'c0000005')
$reports = @('Fabrikam.Reports.exe', '2.8.0.114', 'C:\Program Files\Fabrikam\Reports\Fabrikam.Reports.exe', 'KERNELBASE.dll', 'C:\WINDOWS\System32\KERNELBASE.dll', 'e0434352')
$viewer = @('NorthwindViewer.exe', '7.1.0.0', 'C:\Program Files\Northwind\Viewer\NorthwindViewer.exe')
$update = @('C:\WINDOWS\system32\MoUsoCoreWorker.exe', 'Operating System: Service pack (Planned)', '0x80020010', 'restart', 'NT AUTHORITY\SYSTEM')

At 29 8 12; Start-Up
foreach ($day in 29..0) {
    # A working day: the time checked, a permission warning or two, and now and then a problem.
    At $day (Pick 8 10) (Pick 0 60)
    Write-Event $time 37 @{ TimeSource = 'time.windows.com,0x9 (ntp.m|0x9|0.0.0.0:123->203.0.113.10:123)' }
    Forward (Pick 60 900); Dcom
    if ((Pick 0 10) -lt 4) { Forward (Pick 600 3000); Dcom }
    if ($day % 3 -eq 1) { At $day (Pick 10 12) (Pick 0 60); Name-NotFound 'files.example.com' }
    if ($day % 7 -eq 4) { At $day (Pick 12 14) (Pick 0 60); Start-Type }
    switch ($day) {
        27 { At $day 13 40; Spooler-Stopped }
        25 { At $day 15 5; App-Crash @sync '000000000003a4f1' }
        21 { At $day 11 20; App-Hang @viewer }
        18 { At $day 14 10; App-Crash @sync '000000000003a4f1' }
        15 { At $day 16 50; Spooler-Stopped; Forward 70; Spooler-Stopped }
        # The power went: nothing is logged until the PC starts again.
        13 { At $day 9 31; Start-AfterStop $script:Today.AddDays(-14).AddHours(17).AddMinutes(48).AddSeconds(9) }
        11 { At $day 10 15; App-Crash @reports '000000000012a9e2' }
        9 { At $day 21 2; Shut-Down @update; Forward 140; Start-Up }
        7 { At $day 15 35; App-Crash @sync '000000000003a4f1'; At $day 16 20; Name-NotFound 'intranet.example.com' }
        # A blue screen in the afternoon, and the start-up after it.
        5 { At $day 14 26; Start-AfterStop $script:Today.AddDays(-5).AddHours(14).AddMinutes(22).AddSeconds(41) 0x9f }
        4 { At $day 11 45; Spooler-Stopped }
        2 { At $day 12 30; App-Hang @viewer }
        1 { At $day 9 50; App-Crash @reports '000000000012a9e2'; At $day 15 12; Spooler-Stopped }
    }
}
Restore-Clock
Start-Sleep -Seconds 3
# The System log without what the clock changes logged (and the log's own clearing).
$noise = "(Provider[@Name='Microsoft-Windows-Kernel-General'] and (EventID=1 or EventID=24)) or Provider[@Name='Microsoft-Windows-HAL'] or (Provider[@Name='EventLog'] and EventID=6013) or Provider[@Name='Microsoft-Windows-Eventlog']"
$now = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ss.000Z')
$queryFile = Join-Path $env:TEMP 'showcase-query.xml'
Set-Content $queryFile "<QueryList><Query Id='0'><Select Path='System'>*[System[TimeCreated[@SystemTime&lt;='$now']]]</Select><Suppress Path='System'>*[System[$noise]]</Suppress></Query></QueryList>" -Encoding UTF8
wevtutil epl $queryFile "$Out\System.evtx" /sq:true /ow:true
Note "System.evtx: $LASTEXITCODE, $(Count-Events "$Out\System.evtx") events"
foreach ($log in 'System', 'Application') {
    $events = @(Get-WinEvent -LogName $log -Oldest -ErrorAction SilentlyContinue)
    Note "showcase: $log has $($events.Count) events from $($events[0].TimeCreated)"
    $events | Group-Object ProviderName, Id | Sort-Object Count -Descending | ForEach-Object { Note "  $($_.Count) x $($_.Name): $((($_.Group[0].Message -split "`r?`n")[0] + '').Substring(0, [Math]::Min(90, (($_.Group[0].Message -split "`r?`n")[0] + '').Length)))" }
}
