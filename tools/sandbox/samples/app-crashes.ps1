<#
.SYNOPSIS
    The sample of the App crashes visualisation (app-crashes.xml): app-crashes.evtx. In Windows
    Sandbox only: sample-logs.ps1 runs it.
.DESCRIPTION
    Real crashes: a made-up .NET program, SampleTool.exe (built here), that throws an exception
    nothing catches, twice; PowerShell ending itself through FailFast; and rundll32 stopping at
    a breakpoint with no debugger to catch it. A program that stops responding is only logged
    once someone closes it, so that event (for a made-up SampleViewer.exe) is written under
    the provider's own identity (Write-Event). Two messages a .NET program logs under the .NET
    Runtime's name with ID 1000, which aren't crashes, are written too.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$since = (Get-Date).ToUniversalTime().AddSeconds(-2).ToString('yyyy-MM-ddTHH:mm:ss.000Z')
# No crash dialogs: they would wait for someone to close them.
$wer = 'HKCU:\Software\Microsoft\Windows\Windows Error Reporting'
New-Item $wer -Force | Out-Null
Set-ItemProperty $wer DontShowUI 1

New-Item -ItemType Directory -Force C:\Sample | Out-Null
Add-Type -OutputAssembly C:\Sample\SampleTool.exe -OutputType ConsoleApplication -TypeDefinition @'
public static class Program {
    public static void Main() { throw new System.InvalidOperationException("The sample's settings are missing."); }
}
'@

function Crash([string]$exe, [string]$arguments) {
    $start = @{ FilePath = $exe; PassThru = $true; WindowStyle = 'Hidden' }
    if ($arguments) { $start.ArgumentList = $arguments }
    $p = Start-Process @start
    if (-not $p.WaitForExit(30000)) { $p.Kill(); Note "$exe didn't end" } else { Note "$exe $arguments : $('0x{0:X8}' -f $p.ExitCode)" }
    Start-Sleep -Seconds 3
}
Crash C:\Sample\SampleTool.exe ''
Crash C:\Sample\SampleTool.exe ''
Crash powershell.exe "-NoProfile -Command [Environment]::FailFast('The sample stopped on purpose.')"
Crash rundll32.exe 'kernel32.dll,DebugBreak'

$hang = Open-Provider 'Application Hang'
Write-Event $hang 1002 @{
    AppName = 'SampleViewer.exe'; AppVersion = '2.1.0.0'; ProcessId = 4321; StartTime = (Get-Date).AddMinutes(-5).ToFileTime()
    TerminationTime = 30; ExeFileName = 'C:\Program Files\Sample\SampleViewer.exe'; ReportId = [guid]::NewGuid().ToString(); HangType = 'Cross-thread'
}

# What a .NET program logs through .NET's event log logger: under the .NET Runtime's name,
# with ID 1000, and not a crash.
Write-ClassicEvent '.NET Runtime' Application 1000 @("Category: Sample.Worker`r`nEventId: 0`r`n`r`nThe sample worker started.") Information
Write-ClassicEvent '.NET Runtime' Application 1000 @("Category: Sample.Worker`r`nEventId: 0`r`n`r`nThe sample worker's queue is full.") Warning
Start-Sleep -Seconds 5
$providers = ("Application Error", "Application Hang", ".NET Runtime" | ForEach-Object { "@Name='$_'" }) -join ' or '
$file = "$Out\app-crashes.evtx"
wevtutil epl Application $file "/q:*[System[Provider[$providers] and TimeCreated[@SystemTime>='$since']]]" /ow:true
Note "app-crashes.evtx: $LASTEXITCODE, $(Count-Events $file) events"
Get-WinEvent -Path $file -Oldest -ErrorAction SilentlyContinue | ForEach-Object { Note "  $($_.ProviderName) $($_.Id) $(($_.Message -split "`r?`n")[0])" }
