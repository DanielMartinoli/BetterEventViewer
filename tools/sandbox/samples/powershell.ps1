<#
.SYNOPSIS
    The sample of the PowerShell visualisation (powershell.xml): powershell.evtx. In Windows
    Sandbox only: sample-logs.ps1 runs it.
.DESCRIPTION
    Real PowerShell events. It turns script block logging on, and module logging for one
    module (the policies' registry values), then starts PowerShell to run a made-up script
    file twice, a command, one that names a function malware uses (which PowerShell logs as a
    warning even without the policy), and a command that fails.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$key = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\PowerShell\ScriptBlockLogging'
New-Item $key -Force | Out-Null
Set-ItemProperty $key EnableScriptBlockLogging 1
# Module logging: each command of this module that runs is logged (4103).
$modules = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\PowerShell\ModuleLogging'
New-Item "$modules\ModuleNames" -Force | Out-Null
Set-ItemProperty $modules EnableModuleLogging 1
Set-ItemProperty "$modules\ModuleNames" Microsoft.PowerShell.Management Microsoft.PowerShell.Management
New-Item -ItemType Directory -Force C:\Sample | Out-Null
Set-Content C:\Sample\Get-Inventory.ps1 @'
# Lists what a help desk asks for first.
$os = Get-CimInstance Win32_OperatingSystem
[pscustomobject]@{ Computer = $env:COMPUTERNAME; Windows = $os.Caption; Build = $os.BuildNumber; Memory = $os.TotalVisibleMemorySize }
'@

$since = (Get-Date).ToUniversalTime().AddSeconds(-2).ToString('yyyy-MM-ddTHH:mm:ss.000Z')
function Run([string]$arguments) {
    $p = Start-Process powershell.exe -ArgumentList "-NoProfile -ExecutionPolicy Bypass $arguments" -Wait -PassThru -WindowStyle Hidden
    Note "powershell $arguments : $($p.ExitCode)"
}
Run '-File C:\Sample\Get-Inventory.ps1'
Run "-Command Get-Service -Name Spooler | Select-Object Name, Status"
# Written in two parts, so that this script itself isn't flagged too: only the command is.
$flagged = "`$name = '" + 'GetDelegateFor' + "FunctionPointer'; Write-Output `$name"
Run "-EncodedCommand $([Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($flagged)))"
Run "-Command Get-Item C:\Sample\missing.txt -ErrorAction Stop"
Run '-File C:\Sample\Get-Inventory.ps1'

Start-Sleep -Seconds 3
$file = "$Out\powershell.evtx"
$ids = (4100, 4103, 4104, 40961 | ForEach-Object { "EventID=$_" }) -join ' or '
# Only what the PowerShells started here logged, not this script and the ones it loads.
wevtutil epl Microsoft-Windows-PowerShell/Operational $file "/q:*[System[($ids) and TimeCreated[@SystemTime>='$since'] and Execution[@ProcessID!=$PID]]]" /ow:true
Note "powershell.evtx: $LASTEXITCODE, $(Count-Events $file) events"
Get-WinEvent -Path $file -Oldest -ErrorAction SilentlyContinue | ForEach-Object { Note "  $($_.Id) $($_.LevelDisplayName) $(($_.Message -split "`r?`n")[0])" }
