<#
.SYNOPSIS
    Makes sample logs for the visualisations, inside Windows Sandbox. Run it with run-sample-logs.ps1.
.DESCRIPTION
    Never run this on a real PC: it turns logs on and writes events. Everything in the samples is
    made up or public (example.com, a made-up enrollment), so they can be shown and shared.

    - DNS client: turns the log on and looks up example names (found, not found, both address types,
      and answered from the cache).
    - CAPI2: turns the log on, then checks a web site's certificate, a signed file and a certificate
      nothing trusts.
    - Scheduled tasks: turns the history log on and runs a few tasks: one that works, one whose
      action returns an error, one that cannot start, one that takes a while.
    - Device management: a sandbox is not enrolled, so it has no syncs. This writes sync events
      under the provider's own identity, with the IDs and values its manifest declares, so Windows
      formats them with the real templates.
    - Group Policy: sets a local policy with one registry setting and applies policy a few times,
      once with a policy file that cannot be read.
    - Start-up and shutdown: with -Restarts, leaves a task behind that restarts the sandbox that
      many times and then saves that log and the Group Policy log to the folder shared with the
      host (-Shared). The restart itself is asked for by run-sample-logs.ps1.
    - Sign-ins, AppLocker, Code Integrity, Windows Update, Wi-Fi and wired sign-ins: see
      more-sample-logs.ps1, which this runs.
#>
param([string]$Out = 'C:\bev\out', [int]$Restarts = 0, [string]$Shared = 'C:\sbx\out\restart')
$ErrorActionPreference = 'Continue'
New-Item -ItemType Directory -Force $Out | Out-Null
function Note($s) { Add-Content (Join-Path $Out 'log.txt') $s; Write-Host $s }

$dns = 'Microsoft-Windows-DNS-Client/Operational'
$capi = 'Microsoft-Windows-CAPI2/Operational'
wevtutil sl $dns /e:true /q:true;  Note "DNS client log on: $LASTEXITCODE"
wevtutil sl $capi /e:true /q:true; Note "CAPI2 log on: $LASTEXITCODE"
ipconfig /flushdns | Out-Null

# DNS: found, not found, and the way apps ask (both address types in one call).
$names = 'example.com', 'example.org', 'www.example.net', 'nosuch.example.com', 'name.invalid'
foreach ($n in $names) {
    foreach ($t in 'A', 'AAAA') {
        $r = Resolve-DnsName $n -Type $t -DnsOnly -ErrorAction SilentlyContinue
        Note "lookup $n ${t}: $(@($r).Count) records"
        Start-Sleep -Milliseconds 300
    }
}
Resolve-DnsName example.com -Type A -DnsOnly -ErrorAction SilentlyContinue | Out-Null
try { Note "GetHostAddresses example.org: $(([System.Net.Dns]::GetHostAddresses('example.org')).Count)" } catch { Note "GetHostAddresses failed: $_" }
try { [System.Net.Dns]::GetHostAddresses('missing.example.org') | Out-Null } catch { Note 'GetHostAddresses missing.example.org failed, as meant' }

# DNS: answers from the cache. The sandbox's own DNS server gives every answer a time to live
# of 0, so nothing above was kept. Two ways to get a hit:
# - a name in the hosts file, which Windows keeps in the cache;
# - a public server (its answers have a real time to live), then the same name twice. Each
#   ping is its own process, as two apps asking would be.
Add-Content "$env:WINDIR\System32\drivers\etc\hosts" "`n192.0.2.10 hosts.example.net"
Start-Sleep -Seconds 2
$r = Resolve-DnsName hosts.example.net -Type A -ErrorAction SilentlyContinue
Note "lookup hosts.example.net (hosts file): $(@($r).Count) records"
$adapter = (Get-DnsClientServerAddress -AddressFamily IPv4 | Where-Object ServerAddresses | Select-Object -First 1).InterfaceIndex
Set-DnsClientServerAddress -InterfaceIndex $adapter -ServerAddresses 1.1.1.1
Clear-DnsClientCache
foreach ($i in 1, 2) {
    ping -n 1 example.org | Out-Null
    Start-Sleep -Seconds 1
    Note "ping $i of example.org: in the cache afterwards: $(@(Get-DnsClientCache -Name example.org -ErrorAction SilentlyContinue).Count) records"
}
Set-DnsClientServerAddress -InterfaceIndex $adapter -ResetServerAddresses

# CAPI2: a web site's chain, a signed file, and a certificate nothing trusts.
try { $w = Invoke-WebRequest https://example.com -UseBasicParsing -TimeoutSec 30; Note "https example.com: $($w.StatusCode)" } catch { Note "https example.com failed: $_" }
Note "signature: $((Get-AuthenticodeSignature "$env:WINDIR\System32\WindowsPowerShell\v1.0\powershell.exe").Status)"
$c = New-SelfSignedCertificate -Subject 'CN=Sample Untrusted' -CertStoreLocation Cert:\CurrentUser\My -NotAfter (Get-Date).AddDays(1)
$chain = New-Object Security.Cryptography.X509Certificates.X509Chain
Note "untrusted chain builds: $($chain.Build($c)); status: $(($chain.ChainStatus | ForEach-Object Status) -join ',')"
Start-Sleep -Seconds 2

# The DNS sample keeps only the lookups made here: the sandbox's own are left out.
$mine = (($names + 'missing.example.org' + 'hosts.example.net') | ForEach-Object { "Data[@Name='QueryName']='$_'" }) -join ' or '
wevtutil epl $dns "$Out\dns.evtx" /ow:true "/q:*[EventData[$mine]]"
wevtutil epl $capi "$Out\capi2.evtx" /ow:true
Note "dns.evtx: $((Get-WinEvent -Path "$Out\dns.evtx" | Measure-Object).Count) events; capi2.evtx: $((Get-WinEvent -Path "$Out\capi2.evtx" | Measure-Object).Count) events"

# Scheduled tasks: a task that works (run twice), one whose action returns an error, one
# whose program does not exist (it cannot start), and one that takes a few seconds.
$tasks = 'Microsoft-Windows-TaskScheduler/Operational'
wevtutil sl $tasks /e:true /q:true; Note "Task Scheduler log on: $LASTEXITCODE"
# A task made with the default settings does not start on battery: it waits, queued. A sandbox
# has the battery of the PC it runs on, so the tasks here (and the one that runs after each
# restart, below) start whatever the power.
$anyPower = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
$sampleTasks = [ordered]@{
    'Backup files'  = @('cmd.exe', '/c exit 0')
    'Sync settings' = @('cmd.exe', '/c exit 3')
    'Clean up'      = @('C:\Sample\missing.exe', '')
    'Build index'   = @('cmd.exe', '/c ping -n 3 127.0.0.1 >nul')
}
foreach ($t in $sampleTasks.Keys) {
    $exe, $arguments = $sampleTasks[$t]
    $action = if ($arguments) { New-ScheduledTaskAction -Execute $exe -Argument $arguments } else { New-ScheduledTaskAction -Execute $exe }
    Register-ScheduledTask -TaskName $t -TaskPath '\Sample\' -Action $action -Settings $anyPower -Force | Out-Null
}
foreach ($t in @($sampleTasks.Keys) + 'Backup files') { Start-ScheduledTask -TaskPath '\Sample\' -TaskName $t; Start-Sleep -Seconds 2 }
Start-Sleep -Seconds 5
$mine = ($sampleTasks.Keys | ForEach-Object { "Data='\Sample\$_'" }) -join ' or '
wevtutil epl $tasks "$Out\tasks.evtx" /ow:true "/q:*[EventData[Data[@Name='TaskName'] and ($mine)]]"
Note "tasks.evtx: $((Get-WinEvent -Path "$Out\tasks.evtx" | Measure-Object).Count) events"

# Device management: sync events under the provider's own identity.
Add-Type -AssemblyName System.Core
$name = 'Microsoft-Windows-DeviceManagement-Enterprise-Diagnostics-Provider'
$log = "$name/Sync"
wevtutil sl $log /e:true /q:true 2>$null
$meta = Get-WinEvent -ListProvider $name
[xml]$decl = (wevtutil gp $name /ge:true /f:xml) -join "`n"
$declared = @{}; foreach ($e in $decl.provider.events.event) { if (-not $declared.ContainsKey([int]$e.value)) { $declared[[int]$e.value] = $e } }
$templates = @{}; foreach ($e in $meta.Events) { if (-not $templates.ContainsKey([int]$e.Id)) { $templates[[int]$e.Id] = $e.Template } }
$provider = New-Object System.Diagnostics.Eventing.EventProvider($meta.Id)

# Writes one event as the manifest declares it, with each value as its template's type.
function Write-Sample([int]$Id, [object[]]$Values = @()) {
    $e = $declared[$Id]
    $d = New-Object System.Diagnostics.Eventing.EventDescriptor($Id, [byte]$e.version, [byte]$e.channel, [byte]$e.level, [byte]$e.opcode, [int]$e.task, [Convert]::ToInt64($e.keywords, 16))
    $types = @(); if ($templates[$Id]) { $types = @(([xml]$templates[$Id]).template.data | ForEach-Object inType) }
    $typed = New-Object object[] $types.Count
    for ($i = 0; $i -lt $types.Count; $i++) {
        $v = if ($i -lt $Values.Count) { $Values[$i] } else { $null }
        $typed[$i] = switch ($types[$i]) {
            'win:UnicodeString' { [string]$v }
            'win:AnsiString' { [string]$v }
            'win:UInt32' { [uint32]([int64]$v -band 0xFFFFFFFFL) }
            'win:Boolean' { [bool]$v }
            default { [int]$v }
        }
    }
    if (-not $provider.WriteEvent([ref]$d, $typed)) { Note "event $Id not written: error $([System.Diagnostics.Eventing.EventProvider]::GetLastWriteEventError())" }
}

$enrollment = '11111111-2222-3333-4444-555555555555'
$server = 'https://mdm.example.com/devicemanagement'
# 208 starts a session and 209 ends it; 200 and 202 are a message sent and its answer.
# A sync that works.
Write-Sample 208 $enrollment, $server, '1.2', '1.2', 0, 0, 0, 0, 1, 0
Start-Sleep -Milliseconds 400; Write-Sample 200
Start-Sleep -Milliseconds 900; Write-Sample 202
Start-Sleep -Milliseconds 300; Write-Sample 200
Start-Sleep -Milliseconds 700; Write-Sample 202
Start-Sleep -Milliseconds 200; Write-Sample 209 0
Start-Sleep -Seconds 3
# One that cannot reach its server (204).
Write-Sample 208 $enrollment, $server, '1.2', '1.2', 0, 0, 0, 0, 2, 0
Start-Sleep -Milliseconds 2100; Write-Sample 204 0x80072EE7
Start-Sleep -Milliseconds 100; Write-Sample 209 0x80072EE7
Start-Sleep -Seconds 2
# One that starts and never ends.
Write-Sample 208 $enrollment, $server, '1.2', '1.2', 0, 0, 0, 0, 3, 0
Start-Sleep -Seconds 2
wevtutil epl $log "$Out\device-management-sync.evtx" /ow:true
Get-WinEvent -Path "$Out\device-management-sync.evtx" -Oldest | ForEach-Object { Note "$($_.Id) $($_.LevelDisplayName): $($_.Message)" }

# Group Policy: a local policy with one registry setting, so that applying policy has an
# extension to run, then policy applied by hand a few times: as it is, and once with a
# policy file that cannot be read (the extension fails). The restarts below add the runs
# Windows does by itself: at start-up, at sign-in.
function Set-SamplePolicy([switch]$Broken, [int]$Version) {
    $dir = "$env:WINDIR\System32\GroupPolicy"
    New-Item -ItemType Directory -Force "$dir\Machine" | Out-Null
    if ($Broken) {
        [IO.File]::WriteAllBytes("$dir\Machine\Registry.pol", [byte[]](1..64))
    } else {
        # A registry policy file: "PReg", version 1, then [key;value;type;size;data] in UTF-16.
        $u = [Text.Encoding]::Unicode
        $b = New-Object System.Collections.Generic.List[byte]
        $b.AddRange([byte[]](0x50, 0x52, 0x65, 0x67, 1, 0, 0, 0))
        $b.AddRange($u.GetBytes('[')); $b.AddRange($u.GetBytes("Software\Policies\Sample`0")); $b.AddRange($u.GetBytes(';'))
        $b.AddRange($u.GetBytes("Setting`0")); $b.AddRange($u.GetBytes(';'))
        $b.AddRange([BitConverter]::GetBytes([int]4)); $b.AddRange($u.GetBytes(';'))    # REG_DWORD
        $b.AddRange([BitConverter]::GetBytes([int]4)); $b.AddRange($u.GetBytes(';'))    # its size
        $b.AddRange([BitConverter]::GetBytes([int]$Version)); $b.AddRange($u.GetBytes(']'))
        [IO.File]::WriteAllBytes("$dir\Machine\Registry.pol", $b.ToArray())
    }
    # The registry extension and the tool that wrote the policy, and a version that has changed.
    Set-Content "$dir\gpt.ini" "[General]`r`ngPCMachineExtensionNames=[{35378EAC-683F-11D2-A89A-00C04FBBCFA2}{D02B1F72-3407-48AE-BA88-E8213C6761F1}]`r`nVersion=$Version" -Encoding ASCII
}
Set-SamplePolicy -Version 1
gpupdate /force | Out-Null; Note "gpupdate (policy set): $LASTEXITCODE"
Start-Sleep -Seconds 3
Set-SamplePolicy -Broken -Version 2
gpupdate /target:computer /force | Out-Null; Note "gpupdate (policy file broken): $LASTEXITCODE"
Start-Sleep -Seconds 3
Set-SamplePolicy -Version 3
gpupdate /target:computer /force | Out-Null; Note "gpupdate (policy mended): $LASTEXITCODE"

# The logs a sandbox cannot cause events in (and the Security log) have a script of their own.
$more = Join-Path $PSScriptRoot 'more-sample-logs.ps1'
if (Test-Path $more) { & $more -Out $Out } else { Note 'more-sample-logs.ps1 is not beside this script: its logs are left out' }

# Start-up and shutdown times are only logged by starting up and shutting down, and the test
# agent does not come back after a restart. So a task that runs at start-up waits for Windows
# to log the start-up, restarts again until there are enough of them, then saves the two logs
# to the folder the sandbox shares with the host, where run-sample-logs.ps1 waits for them.
if ($Restarts -gt 0) {
    $after = @'
param([int]$Restarts, [string]$Shared, [string]$Since)
$state = 'C:\Windows\Temp\sample-restarts.txt'
$done = if (Test-Path $state) { [int](Get-Content $state) } else { 0 }
$perf = 'Microsoft-Windows-Diagnostics-Performance/Operational'
$boot = (Get-CimInstance Win32_OperatingSystem).LastBootUpTime
New-Item -ItemType Directory -Force $Shared | Out-Null
# Windows logs a start-up (event 100) a minute or two after the desktop shows.
for ($i = 0; $i -lt 48; $i++) {
    $logged = Get-WinEvent -FilterHashtable @{ LogName = $perf; Id = 100; StartTime = $boot } -ErrorAction SilentlyContinue
    if ($logged) { break }
    Start-Sleep -Seconds 10
}
Add-Content "$Shared\log.txt" "start-up $($done + 1) of $Restarts`: logged=$([bool]$logged) after $($i * 10) s"
if ($done + 1 -lt $Restarts) {
    Set-Content $state ($done + 1)
    shutdown /r /t 5
    return
}
# Only what this sandbox logged: both logs also hold events from when its image was made.
$mine = "*[System[TimeCreated[@SystemTime>='$Since']]]"
wevtutil epl $perf "$Shared\boot.evtx" /ow:true "/q:$mine"
wevtutil epl 'Microsoft-Windows-GroupPolicy/Operational' "$Shared\group-policy.evtx" /ow:true "/q:$mine"
Set-Content "$Shared\done.txt" (Get-Date)
'@
    Set-Content 'C:\Windows\Temp\sample-after-restart.ps1' $after
    # When this sandbox started, a little early to be sure of its first events.
    $since = (Get-CimInstance Win32_OperatingSystem).LastBootUpTime.AddMinutes(-2).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ss.000Z')
    $action = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument "-NoProfile -ExecutionPolicy Bypass -File C:\Windows\Temp\sample-after-restart.ps1 -Restarts $Restarts -Shared `"$Shared`" -Since $since"
    Register-ScheduledTask -TaskName 'Sample after restart' -Action $action -Trigger (New-ScheduledTaskTrigger -AtStartup) -User 'SYSTEM' -RunLevel Highest -Settings $anyPower -Force | Out-Null
    Note "armed for $Restarts restarts; logs go to $Shared"
}
