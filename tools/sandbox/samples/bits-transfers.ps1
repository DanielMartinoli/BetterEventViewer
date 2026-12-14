<#
.SYNOPSIS
    The sample of the BITS transfers visualisation (bits-transfers.xml): bits-transfers.evtx.
    In Windows Sandbox only: sample-logs.ps1 runs it.
.DESCRIPTION
    Real BITS jobs, made up, downloading from a web server on localhost that this script runs:
    - Sample Agent Update: two files, downloaded.
    - Sample Agent Installer: a file the server doesn't have (404), given up on; then, once the
      file is there, run again and downloaded.
    - Sample Inventory: a server error (500), which BITS retries; given up on.
    - Sample Policy Sync: a server that isn't there (nothing listens on its port); given up on.
    - Sample Maps: a slow download, suspended and resumed, then downloaded.
    - Sample Notify: a job made with bitsadmin that is told to run a program when it's done.
    - Sample Service Content: a job of SYSTEM's (from a scheduled task), as a service's would be.
    Only these jobs' events are kept: Windows' own jobs (fonts, updates) leave theirs too.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$log = 'Microsoft-Windows-Bits-Client/Operational'
$first = (Get-WinEvent -LogName $log -MaxEvents 1 -ErrorAction SilentlyContinue).RecordId
if (-not $first) { $first = 0 }
New-Item -ItemType Directory -Force C:\Sample\bits, C:\Windows\Temp\bits | Out-Null
$down = 'C:\Windows\Temp\bits'

# What the server has: a readme, an agent update of two files and a map. The installer comes
# later.
[IO.File]::WriteAllText('C:\Sample\bits\readme.txt', ('Sample readme. ' * 200))
$bytes = New-Object byte[] (8MB); (New-Object Random 1).NextBytes($bytes); [IO.File]::WriteAllBytes('C:\Sample\bits\maps.bin', $bytes)
[IO.File]::WriteAllBytes('C:\Sample\bits\agent-update.bin', $bytes[0..(2MB - 1)])
[IO.File]::WriteAllText('C:\Sample\bits\catalog.cab', ('catalog ' * 5000))

# The server: what C:\Sample\bits holds, in ranges as BITS asks for them; 500 for /inventory;
# 404 for anything else; slowly under /slow/.
$server = @'
$l = New-Object Net.HttpListener; $l.Prefixes.Add('http://localhost:8124/'); $l.Start()
$end = (Get-Date).AddMinutes(15)
while ((Get-Date) -lt $end) {
    $c = $l.GetContext(); $p = $c.Request.Url.AbsolutePath.TrimStart('/')
    try {
        if ($p -eq 'inventory') { $c.Response.StatusCode = 500; $c.Response.Close(); continue }
        $slow = $p.StartsWith('slow/'); if ($slow) { $p = $p.Substring(5) }
        $f = Join-Path 'C:\Sample\bits' $p
        if (-not (Test-Path $f -PathType Leaf)) { $c.Response.StatusCode = 404; $c.Response.Close(); continue }
        $b = [IO.File]::ReadAllBytes($f); $from = 0; $to = $b.Length - 1
        if ($c.Request.Headers['Range'] -match 'bytes=(\d+)-(\d*)') {
            $from = [long]$Matches[1]; if ($Matches[2]) { $to = [Math]::Min([long]$Matches[2], $to) }
            $c.Response.StatusCode = 206; $c.Response.AddHeader('Content-Range', "bytes $from-$to/$($b.Length)")
        }
        $c.Response.AddHeader('Accept-Ranges', 'bytes'); $c.Response.ContentLength64 = $to - $from + 1
        $c.Response.AddHeader('Last-Modified', 'Tue, 01 Dec 2026 10:00:00 GMT')
        if ($c.Request.HttpMethod -ne 'HEAD') {
            for ($i = $from; $i -le $to; $i += 65536) {
                $c.Response.OutputStream.Write($b, $i, [Math]::Min(65536, $to - $i + 1)); if ($slow) { Start-Sleep -Milliseconds 150 }
            }
        }
        $c.Response.Close()
    } catch { try { $c.Response.Abort() } catch {} }
}
'@
Set-Content C:\Windows\Temp\sample-bits-server.ps1 $server
$web = Start-Process powershell.exe -ArgumentList '-NoProfile -ExecutionPolicy Bypass -File C:\Windows\Temp\sample-bits-server.ps1' -WindowStyle Hidden -PassThru
Start-Sleep -Seconds 3
$u = 'http://localhost:8124'

# Waits for a job to end its transfer, or to give up: Transferred, Error or TransientError.
function Wait-Transfer($job, [int]$seconds, [string[]]$until = @('Transferred', 'Error')) {
    $end = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $end -and $job.JobState -notin $until) { Start-Sleep -Milliseconds 500 }
    Note "$($job.DisplayName): $($job.JobState) $($job.ErrorDescription -replace '\s+', ' ')"
}
function Finish($job) { if ($job.JobState -eq 'Transferred') { Complete-BitsTransfer $job } else { Remove-BitsTransfer $job } }
$ours = [Collections.Generic.List[string]]::new()
# A sandbox's BITS service is still starting when the sample starts, and the first call can
# fail ("Server execution failed"): it is tried again.
Start-Service BITS
function Start-Job2([string]$name, [string[]]$from, [string[]]$to, [string]$priority = 'Foreground') {
    for ($try = 1; ; $try++) {
        try { $job = Start-BitsTransfer -Source $from -Destination $to -DisplayName $name -Asynchronous -Priority $priority -ErrorAction Stop; break }
        catch { if ($try -ge 5) { throw }; Note "$name : $($_.Exception.Message), trying again"; Start-Sleep -Seconds 5 }
    }
    $ours.Add($job.JobId.ToString()); $job
}

$job = Start-Job2 'Sample Agent Update' "$u/agent-update.bin", "$u/catalog.cab" "$down\agent-update.bin", "$down\catalog.cab"
Wait-Transfer $job 120; Finish $job
$job = Start-Job2 'Sample Agent Installer' "$u/agent-7.2.msi" "$down\agent-7.2.msi"
Wait-Transfer $job 60; Finish $job
$job = Start-Job2 'Sample Inventory' "$u/inventory" "$down\inventory.xml"
Wait-Transfer $job 60 'Transferred', 'Error', 'TransientError'; Start-Sleep -Seconds 5; Finish $job
$job = Start-Job2 'Sample Policy Sync' 'http://localhost:8199/policy.xml' "$down\policy.xml"
Wait-Transfer $job 60 'Transferred', 'Error', 'TransientError'; Start-Sleep -Seconds 5; Finish $job
$job = Start-Job2 'Sample Maps' "$u/slow/maps.bin" "$down\maps.bin" 'Low'
Start-Sleep -Seconds 4; Suspend-BitsTransfer $job | Out-Null; Start-Sleep -Seconds 3; Resume-BitsTransfer $job -Asynchronous | Out-Null
Wait-Transfer $job 180; Finish $job

# The installer, now on the server, run again.
Copy-Item C:\Sample\bits\catalog.cab C:\Sample\bits\agent-7.2.msi
$job = Start-Job2 'Sample Agent Installer' "$u/agent-7.2.msi" "$down\agent-7.2.msi"
Wait-Transfer $job 60; Finish $job

# A job with a program to run when it's done: bitsadmin's own words for it.
bitsadmin /create 'Sample Notify' | Out-Null
$notify = Get-BitsTransfer -Name 'Sample Notify'; $ours.Add($notify.JobId.ToString())
bitsadmin /addfile 'Sample Notify' "$u/readme.txt" "$down\readme.txt" | Out-Null
bitsadmin /SetNotifyCmdLine 'Sample Notify' C:\Windows\System32\cmd.exe '/c exit 0' | Out-Null
bitsadmin /resume 'Sample Notify' | Out-Null
Wait-Transfer $notify 60; bitsadmin /complete 'Sample Notify' | Out-Null

# SYSTEM's job, as a service makes one.
$system = @"
`$job = Start-BitsTransfer -Source '$u/catalog.cab' -Destination '$down\service.cab' -DisplayName 'Sample Service Content' -Asynchronous
`$end = (Get-Date).AddSeconds(60); while ((Get-Date) -lt `$end -and `$job.JobState -ne 'Transferred') { Start-Sleep -Milliseconds 500 }
Complete-BitsTransfer `$job
Set-Content C:\Windows\Temp\sample-bits-system.txt `$job.JobId
"@
Set-Content C:\Windows\Temp\sample-bits-system.ps1 $system
$action = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument '-NoProfile -ExecutionPolicy Bypass -File C:\Windows\Temp\sample-bits-system.ps1'
Register-ScheduledTask -TaskName 'Sample BITS' -Action $action -User 'SYSTEM' -RunLevel Highest -Settings (New-AnyPowerSettings) -Force | Out-Null
Start-ScheduledTask -TaskName 'Sample BITS'
$end = (Get-Date).AddSeconds(90)
while (-not (Test-Path C:\Windows\Temp\sample-bits-system.txt) -and (Get-Date) -lt $end) { Start-Sleep -Seconds 1 }
$id = Get-Content C:\Windows\Temp\sample-bits-system.txt -ErrorAction SilentlyContinue
Note "SYSTEM's job: $id"; if ($id) { $ours.Add($id.Trim()) }
Unregister-ScheduledTask -TaskName 'Sample BITS' -Confirm:$false
Stop-Process -Id $web.Id -ErrorAction SilentlyContinue
Start-Sleep -Seconds 3

# These jobs' events, by their job IDs (under one of three names, per event).
$ids = $ours | ForEach-Object { "{$($_.ToLower().Trim('{}'))}" }
$events = @(Get-WinEvent -LogName $log -FilterXPath "*[System[EventRecordID>$first]]" -Oldest | Where-Object {
    $x = [xml]$_.ToXml()
    $job = @($x.Event.EventData.Data | Where-Object { $_.Name -in 'jobId', 'Id', 'JobGuid' } | ForEach-Object '#text')
    $job | Where-Object { $_ -and $_.ToLower() -in $ids }
})
Save-Events 'bits-transfers.evtx' $events
Get-WinEvent -Path "$Out\bits-transfers.evtx" -Oldest | ForEach-Object { Note "$($_.Id) $($_.LevelDisplayName): $(($_.Message -split "`n")[0])" }
