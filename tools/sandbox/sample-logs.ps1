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
    - Device management: a sandbox is not enrolled, so it has no syncs. This writes sync events
      under the provider's own identity, with the IDs and values its manifest declares, so Windows
      formats them with the real templates.
#>
param([string]$Out = 'C:\bev\out')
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
