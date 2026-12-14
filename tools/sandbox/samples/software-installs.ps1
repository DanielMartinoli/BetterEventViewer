<#
.SYNOPSIS
    The sample of the Software installs visualisation (software-installs.xml):
    software-installs.evtx. In Windows Sandbox only: sample-logs.ps1 runs it.
.DESCRIPTION
    Real Windows Installer events, of three made-up products it builds here (New-Package:
    packages with no files, a product registered and nothing else). Sample Reader is installed
    and repaired; Sample Agent's install fails, as its package says it must (an error custom
    action); Sample Legacy Tool is installed and removed.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$since = (Get-Date).ToUniversalTime().AddSeconds(-2).ToString('yyyy-MM-ddTHH:mm:ss.000Z')
New-Item -ItemType Directory -Force C:\Sample | Out-Null

function Msiexec([string]$what) {
    $p = Start-Process msiexec.exe -ArgumentList "$what /qn /norestart" -Wait -PassThru
    Note "msiexec $what : $($p.ExitCode)"
    Start-Sleep -Seconds 2
}

$reader = New-Package C:\Sample\SampleReader.msi 'Sample Reader' '2.4.0' 'Sample Software'
$agent = New-Package C:\Sample\SampleAgent.msi 'Sample Agent' '7.1.2' 'Sample Systems' -Fail
$legacy = New-Package C:\Sample\SampleLegacy.msi 'Sample Legacy Tool' '1.0.3' 'Sample Software'
Msiexec '/i C:\Sample\SampleReader.msi'
Msiexec '/i C:\Sample\SampleAgent.msi'
Msiexec '/i C:\Sample\SampleLegacy.msi'
Msiexec "/fa $reader"
Msiexec "/x $legacy"

Start-Sleep -Seconds 3
$file = "$Out\software-installs.evtx"
wevtutil epl Application $file "/q:*[System[Provider[@Name='MsiInstaller'] and TimeCreated[@SystemTime>='$since']]]" /ow:true
Note "software-installs.evtx: $LASTEXITCODE, $(Count-Events $file) events"
Get-WinEvent -Path $file -Oldest -ErrorAction SilentlyContinue | ForEach-Object { Note "  $($_.Id) $(($_.Message -split "`r?`n")[0])" }
