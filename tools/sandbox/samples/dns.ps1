<#
.SYNOPSIS
    The sample of the DNS lookups visualisation (dns.xml): dns.evtx. In Windows Sandbox
    only, with network access: sample-logs.ps1 runs it.
.DESCRIPTION
    Turns the DNS client log on and looks up example names: found, not found, both address types
    in one call (as apps ask), and answered from the cache. Only those lookups are kept.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$dns = 'Microsoft-Windows-DNS-Client/Operational'
wevtutil sl $dns /e:true /q:true; Note "DNS client log on: $LASTEXITCODE"
ipconfig /flushdns | Out-Null

# Found, not found, and the way apps ask (both address types in one call).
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

# Answers from the cache. The sandbox's own DNS server gives every answer a time to live of 0,
# so nothing above was kept. Two ways to get a hit:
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
Start-Sleep -Seconds 2

# Only the lookups made here: the sandbox's own are left out.
$mine = (($names + 'missing.example.org' + 'hosts.example.net') | ForEach-Object { "Data[@Name='QueryName']='$_'" }) -join ' or '
wevtutil epl $dns "$Out\dns.evtx" /ow:true "/q:*[EventData[$mine]]"
Note "dns.evtx: $(Count-Events "$Out\dns.evtx") events"
