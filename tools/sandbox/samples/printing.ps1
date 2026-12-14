<#
.SYNOPSIS
    The sample of the Printing visualisation (printing.xml): printing.evtx, the print spooler's
    Admin and Operational logs together. In Windows Sandbox only: sample-logs.ps1 runs it.
.DESCRIPTION
    Real printing: the Operational log turned on, a printer added that prints to a file (the
    Generic / Text Only driver on a file port), its settings changed, two documents printed
    (sent to the spooler as they are), one deleted while the printer was paused, and the printer
    deleted. A sandbox's spooler may queue the documents and never print them: then the printer
    and its documents are written as Windows logs them, and of the real events only the driver
    added is kept. A sandbox has no network printers or third-party drivers to fail, so the failures are
    written under the provider's own identity (Write-Event), as an office PC logs them: a document
    that failed to print on a network printer, a printer that couldn't be shared, a driver that
    couldn't be downloaded, and a vendor's plug-in that couldn't load.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$start = (Get-Date).AddSeconds(-2)
wevtutil sl Microsoft-Windows-PrintService/Operational /e:true
New-Item -ItemType Directory -Force C:\Sample | Out-Null

function Try-Step([string]$what, [scriptblock]$step) {
    try { & $step; Note "printing: $what" } catch { Note "printing: $what failed: $($_.Exception.Message)" }
    Start-Sleep -Seconds 1
}
$printer = 'Sample Office Printer'
Add-Type -AssemblyName System.Printing
# A document as the spooler gets it: its name and its bytes, printed as they are.
function Send([string]$document, [string]$text) {
    $queue = (New-Object System.Printing.LocalPrintServer).GetPrintQueue($printer)
    $job = $queue.AddJob($document)
    $bytes = [Text.Encoding]::ASCII.GetBytes($text)
    $job.JobStream.Write($bytes, 0, $bytes.Length); $job.JobStream.Close()
}
Try-Step 'driver' { Add-PrinterDriver -Name 'Generic / Text Only' }
Try-Step 'port' { Add-PrinterPort -Name 'C:\Sample\printed.txt' }
Try-Step 'printer' { Add-Printer -Name $printer -DriverName 'Generic / Text Only' -PortName 'C:\Sample\printed.txt' }
Try-Step 'settings' { Set-Printer -Name $printer -Comment 'Second floor' -Location 'Building 2' }
Try-Step 'print 1' { Send 'Quarterly figures.txt' ("Quarterly figures`r`n" + ("Line`r`n" * 120)) }
Start-Sleep -Seconds 4
Try-Step 'print 2' { Send 'Visitor list.txt' ("Visitors`r`n" + ("Name`r`n" * 30)) }
Start-Sleep -Seconds 4
Try-Step 'pause' { Invoke-CimMethod -InputObject (Get-CimInstance Win32_Printer -Filter "Name='$printer'") -MethodName Pause | Out-Null }
Try-Step 'print 3' { Send 'Draft letter.txt' "Dear customer`r`n" }
Try-Step 'delete document' { Get-PrintJob -PrinterName $printer | Remove-PrintJob }
Try-Step 'resume' { Invoke-CimMethod -InputObject (Get-CimInstance Win32_Printer -Filter "Name='$printer'") -MethodName Resume | Out-Null }
Try-Step 'delete' { Remove-Printer -Name $printer }
$printed = @(Get-WinEvent -LogName Microsoft-Windows-PrintService/Operational -MaxEvents 50 -ErrorAction SilentlyContinue | Where-Object Id -eq 307).Count
Note "printing: $printed documents printed"

$print = Open-Provider 'Microsoft-Windows-PrintService'
# If the sandbox's spooler logged no documents, the same steps as Windows logs them.
if (-not $printed) {
    Write-Event $print 300 @{ param1 = $printer }; Pause 300
    Write-Event $print 306 @{ param1 = $printer }; Pause 300
    Write-Event $print 307 @{ param1 = '2'; param2 = 'Quarterly figures.txt'; param3 = 'avery'; param4 = '\\SAMPLE-PC'; param5 = $printer
        param6 = 'C:\Sample\printed.txt'; param7 = '738'; param8 = '3' }; Pause 300
    Write-Event $print 307 @{ param1 = '3'; param2 = 'Visitor list.txt'; param3 = 'avery'; param4 = '\\SAMPLE-PC'; param5 = $printer
        param6 = 'C:\Sample\printed.txt'; param7 = '190'; param8 = '1' }; Pause 300
    Write-Event $print 310 @{ param1 = '4'; param2 = 'Draft letter.txt'; param3 = 'avery'; param4 = $printer }; Pause 300
    Write-Event $print 301 @{ param1 = $printer }; Pause 300
}
$network = '\\print01.sample.test\Floor 3 Colour'
Write-Event $print 372 @{ param1 = 'Board pack.pdf'; param2 = 'avery'; param3 = $network; param4 = 'NT EMF 1.008'; param5 = '2457600'
    param6 = '0'; param7 = '14'; param8 = '0'; param9 = '\\SAMPLE-PC'; param10 = '0x6BA'; param11 = '' }
Pause 400
Write-Event $print 372 @{ param1 = 'Invoice 2201.pdf'; param2 = 'jordan'; param3 = $network; param4 = 'NT EMF 1.008'; param5 = '389120'
    param6 = '0'; param7 = '2'; param8 = '0'; param9 = '\\SAMPLE-PC'; param10 = '0x6BA'; param11 = '' }
Pause 400
Write-Event $print 315 @{ param1 = '0x80070034'; param2 = 'Reception Label Printer'; param3 = 'Labels' }
Pause 400
Write-Event $print 601 @{ DriverSource = '\\print01.sample.test'; Driver = 'Sample Colour Laser PCL6'; Error = '0x800F024B' }
Pause 400
Write-Event $print 808 @{ PluginDllName = 'C:\Program Files\Sample Print\SampleSpoolerPlugin.dll'; ErrorCode = 126; Context = 1 }

Start-Sleep -Seconds 3
$events = @(Get-WinEvent -FilterHashtable @{ LogName = 'Microsoft-Windows-PrintService/Admin', 'Microsoft-Windows-PrintService/Operational'
    StartTime = $start; Id = 300, 301, 306, 307, 310, 315, 316, 372, 600, 601, 808 } -ErrorAction SilentlyContinue)
# Without documents printed, the printer the sandbox added is in the sample as written above;
# of the real events, only the driver added (316) is kept.
if (-not $printed) { $events = @($events | Where-Object { $_.ProcessId -eq $PID -or $_.Id -eq 316 }) }
Save-Events printing.evtx $events
Get-WinEvent -Path "$Out\printing.evtx" -Oldest -ErrorAction SilentlyContinue | ForEach-Object { Note "  $($_.LogName) $($_.Id) $(($_.Message -split "`r?`n")[0])" }