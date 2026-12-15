<#
.SYNOPSIS
    The sample of the Services visualisation (services.xml): services.evtx. In Windows Sandbox
    only: sample-logs.ps1 runs it.
.DESCRIPTION
    Real Service Control Manager events, of made-up services mostly. It installs Sample Missing,
    whose program doesn't exist, and Sample Client, which needs it, and starts both (both fail);
    installs Sample Slow, which runs a program that isn't a service, and starts it (it doesn't
    answer in time); changes two start types; and ends the print spooler and the Windows
    Installer service by force, as a crash would. Then it builds a small service of its own,
    Sample Worker, and installs it three times: as Sample Worker, which stops with an error;
    as Sample Sync, which stops with an error of its own (a service-specific one); and as Sample
    Updater, which crashes and is disabled before Windows can restart it, so the restart fails.
    Last, two made-up start type changes written as a classic source writes them, one without
    its last value, which Windows can't lay out (as some builds' own are).
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$since = (Get-Date).ToUniversalTime().AddSeconds(-2).ToString('yyyy-MM-ddTHH:mm:ss.000Z')
function Run-Sc { $o = sc.exe @args 2>&1; Note "sc $($args[0]) $($args[1]): $LASTEXITCODE $(($o | Where-Object { $_ -match 'FAILED|STATE' }) -join ' ')" }

Run-Sc create SampleMissing binPath= 'C:\Sample\missing.exe' DisplayName= 'Sample Missing'
Run-Sc create SampleClient binPath= 'C:\Sample\client.exe' DisplayName= 'Sample Client' depend= SampleMissing
Run-Sc create SampleSlow binPath= 'C:\Windows\System32\cmd.exe /c ping -n 40 127.0.0.1' DisplayName= 'Sample Slow'
Run-Sc create SampleWorker binPath= 'C:\Sample\SampleWorker.exe error' DisplayName= 'Sample Worker' start= auto obj= 'NT AUTHORITY\LocalService'
Run-Sc start SampleMissing
Run-Sc start SampleClient
Run-Sc start SampleSlow                       # 30 seconds, then Windows gives up on it
Run-Sc config SampleMissing start= auto
Run-Sc config SampleSlow start= disabled

# Crashes: the spooler restarts itself after one, as its settings say; Windows Installer doesn't.
Stop-Process -Name spoolsv -Force -ErrorAction SilentlyContinue
Start-Service msiserver -ErrorAction SilentlyContinue
Start-Sleep -Seconds 2
$msi = (Get-CimInstance Win32_Service -Filter "Name='msiserver'").ProcessId
if ($msi) { Stop-Process -Id $msi -Force }
Start-Sleep -Seconds 2

New-Item -ItemType Directory -Force C:\Sample | Out-Null
# A service that, a moment after it starts, stops with an error (5, access denied), stops with
# a service-specific error (1066 and its own code, 42), or crashes, as its first argument says.
Add-Type -OutputAssembly C:\Sample\SampleWorker.exe -OutputType ConsoleApplication -ReferencedAssemblies System.ServiceProcess -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.ServiceProcess;
using System.Threading;
public class SampleWorker : ServiceBase {
    [StructLayout(LayoutKind.Sequential)]
    struct Status { public int Type, State, Accepted, Win32ExitCode, SpecificExitCode, CheckPoint, WaitHint; }
    [DllImport("advapi32.dll")] static extern bool SetServiceStatus(IntPtr handle, ref Status status);
    readonly string mode;
    SampleWorker(string mode) { this.mode = mode; ServiceName = "SampleWorker"; }
    protected override void OnStart(string[] args) {
        new Thread(() => {
            Thread.Sleep(1500);
            if (mode == "crash") Environment.FailFast("Sample Updater crashed on purpose");
            var stopped = new Status { Type = 0x10, State = 1, Win32ExitCode = mode == "specific" ? 1066 : 5, SpecificExitCode = mode == "specific" ? 42 : 0 };
            SetServiceStatus(ServiceHandle, ref stopped);
            Environment.Exit(0);
        }).Start();
    }
    public static void Main(string[] args) { Run(new SampleWorker(args.Length > 0 ? args[0] : "")); }
}
"@
Run-Sc create SampleSync binPath= 'C:\Sample\SampleWorker.exe specific' DisplayName= 'Sample Sync'
Run-Sc create SampleUpdater binPath= 'C:\Sample\SampleWorker.exe crash' DisplayName= 'Sample Updater'
Run-Sc failure SampleUpdater reset= 86400 actions= restart/5000
Run-Sc start SampleWorker
Run-Sc start SampleSync
Run-Sc start SampleUpdater
Start-Sleep -Seconds 3                        # it has crashed; Windows restarts it in 5 seconds
Run-Sc config SampleUpdater start= disabled   # so the restart fails
# Crash reporting holds a crash a few seconds: wait for Windows to try the restart.
$deadline = (Get-Date).AddSeconds(60)
while ((Get-Date) -lt $deadline -and -not (Get-WinEvent -FilterHashtable @{ LogName = 'System'; ProviderName = 'Service Control Manager'; Id = 7032; StartTime = (Get-Date).AddMinutes(-2) } -ErrorAction SilentlyContinue)) {
    Start-Sleep -Seconds 2
}
# Start type changes written as a classic source writes them, the second without its last
# value: Windows can't lay such an event's data out, and gives its bytes only. Some Windows
# builds' own start type changes come out like that.
Write-ClassicEvent 'Service Control Manager' System 0x40001B80 @('Sample Reporter', 'demand start', 'auto start', 'SampleReporter')
Write-ClassicEvent 'Service Control Manager' System 0x40001B80 @('Sample Indexer', 'auto start', 'disabled')
Start-Sleep -Seconds 3
$ids = (7000, 7001, 7009, 7011, 7022, 7023, 7024, 7031, 7032, 7034, 7040, 7045 | ForEach-Object { "EventID=$_" }) -join ' or '
$file = "$Out\services.evtx"
# Up to now: a sandbox's first start-up is stamped hours ahead, and its events with it.
$now = (Get-Date).ToUniversalTime().AddSeconds(1).ToString('yyyy-MM-ddTHH:mm:ss.000Z')
wevtutil epl System $file "/q:*[System[Provider[@Name='Service Control Manager'] and ($ids) and TimeCreated[@SystemTime>='$since' and @SystemTime<='$now']]]" /ow:true
Note "services.evtx: $LASTEXITCODE, $(Count-Events $file) events"
Get-WinEvent -Path $file -Oldest -ErrorAction SilentlyContinue | ForEach-Object { Note "  $($_.Id) $(($_.Message -split "`r?`n")[0])" }
Get-WinEvent -Path $file -Oldest -ErrorAction SilentlyContinue | Where-Object Id -eq 7040 | ForEach-Object { Note "  7040 as $(($_.ToXml() -replace '.*</System>', '').Substring(0, 60))" }
