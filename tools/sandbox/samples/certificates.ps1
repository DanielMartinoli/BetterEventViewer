<#
.SYNOPSIS
    The sample of the Certificates visualisation (certificates.xml): certificates.evtx, a CAPI2
    log. In Windows Sandbox only, with network access: sample-logs.ps1 runs it.
.DESCRIPTION
    Turns the CAPI2 log on, then checks a web site's certificate, a signed file and a certificate
    nothing trusts.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$capi = 'Microsoft-Windows-CAPI2/Operational'
wevtutil sl $capi /e:true /q:true; Note "CAPI2 log on: $LASTEXITCODE"

# A web site's chain, a signed file, and a certificate nothing trusts.
try { $w = Invoke-WebRequest https://example.com -UseBasicParsing -TimeoutSec 30; Note "https example.com: $($w.StatusCode)" } catch { Note "https example.com failed: $_" }
Note "signature: $((Get-AuthenticodeSignature "$env:WINDIR\System32\WindowsPowerShell\v1.0\powershell.exe").Status)"
$c = New-SelfSignedCertificate -Subject 'CN=Sample Untrusted' -CertStoreLocation Cert:\CurrentUser\My -NotAfter (Get-Date).AddDays(1)
$chain = New-Object Security.Cryptography.X509Certificates.X509Chain
Note "untrusted chain builds: $($chain.Build($c)); status: $(($chain.ChainStatus | ForEach-Object Status) -join ',')"
Start-Sleep -Seconds 2

wevtutil epl $capi "$Out\certificates.evtx" /ow:true
Note "certificates.evtx: $(Count-Events "$Out\certificates.evtx") events"
