<#
.SYNOPSIS
    The sample of the App packages visualisation (app-packages.xml): app-packages.evtx. In
    Windows Sandbox only: sample-logs.ps1 runs it.
.DESCRIPTION
    Real deployments of made-up packages, which run-sample-logs.ps1 makes and signs with a
    throwaway certificate that the sandbox is told to trust (packages\sample.cer):
    - as a device management service does (through the MDM WMI bridge, as SYSTEM): installs
      Sample Notes 1.0, updates it to 1.1, and tries to install Sample Untrusted, whose
      signature nothing here trusts. Windows then registers Sample Notes for the user.
    - as the sandbox's user (Add-AppxPackage): adds Sample Tools, tries to add Sample Untrusted,
      and removes Sample Tools.
    Only the deployments of these packages are kept.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$log = 'Microsoft-Windows-AppXDeploymentServer/Operational'
$packages = 'C:\bev\packages'
if (-not (Test-Path "$packages\sample.cer")) { throw 'No sample packages in C:\bev\packages: run-sample-logs.ps1 makes them.' }
Import-Certificate "$packages\sample.cer" -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null
$first = (Get-WinEvent -LogName $log -MaxEvents 1).RecordId

# What the bridge is asked, as SYSTEM: only SYSTEM may use it. An install is done when the
# deployment service says so, not when the command returns.
$bridge = @'
$ns = 'root\cimv2\mdm\dmmap'
$parent = './Vendor/MSFT/EnterpriseModernAppManagement/AppInstallation'
$class = 'MDM_EnterpriseModernAppManagement_AppInstallation01_01'
$log = 'C:\Windows\Temp\sample-bridge.txt'
function Install($family, $file) {
    try {
        $i = Get-CimInstance -Namespace $ns -ClassName $class -Filter "ParentID='$parent' and InstanceID='$family'"
        if (-not $i) { $i = New-CimInstance -Namespace $ns -ClassName $class -Property @{ ParentID = $parent; InstanceID = $family } }
        $r = Invoke-CimMethod -InputObject $i -MethodName HostedInstallMethod -Arguments @{ param = "<Application PackageUri=`"C:\bev\packages\$file`" DeploymentOptions=`"0`" />" }
        Start-Sleep -Seconds 20
        $i = Get-CimInstance -Namespace $ns -ClassName $class -Filter "ParentID='$parent' and InstanceID='$family'"
        Add-Content $log "$file : returned $($r.ReturnValue), status $($i.Status), last error $($i.LastError)"
    } catch { Add-Content $log "$file : $($_.Exception.Message)" }
}
Install 'Sample.Notes_r2p0q18gqpk4a' 'Sample.Notes_1.0.0.0.msix'
Install 'Sample.Notes_r2p0q18gqpk4a' 'Sample.Notes_1.1.0.0.msix'
Install 'Sample.Untrusted_mvdx2wrcvrd40' 'Sample.Untrusted_1.0.0.0.msix'
Set-Content 'C:\Windows\Temp\sample-bridge-done.txt' 'done'
'@
$script = 'C:\Windows\Temp\sample-bridge.ps1'
Set-Content $script $bridge -Encoding UTF8
Remove-Item 'C:\Windows\Temp\sample-bridge-done.txt', 'C:\Windows\Temp\sample-bridge.txt' -ErrorAction SilentlyContinue
$action = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument "-NoProfile -ExecutionPolicy Bypass -File $script"
Register-ScheduledTask -TaskName 'Sample MDM bridge' -Action $action -User 'SYSTEM' -RunLevel Highest -Settings (New-AnyPowerSettings) -Force | Out-Null
Start-ScheduledTask -TaskName 'Sample MDM bridge'
$deadline = (Get-Date).AddMinutes(3)
while (-not (Test-Path 'C:\Windows\Temp\sample-bridge-done.txt') -and (Get-Date) -lt $deadline) { Start-Sleep -Seconds 1 }
Get-Content 'C:\Windows\Temp\sample-bridge.txt' -ErrorAction SilentlyContinue | ForEach-Object { Note "bridge: $_" }
Unregister-ScheduledTask -TaskName 'Sample MDM bridge' -Confirm:$false

# The user's own.
function Attempt($what, [scriptblock]$do) { try { & $do; Note "user: $what : ok" } catch { Note "user: $what : $($_.Exception.Message -split "`n" | Select-Object -First 1)" } }
Attempt 'add Sample Tools' { Add-AppxPackage "$packages\Sample.Tools_1.0.0.0.msix" -ErrorAction Stop }
Pause 2000
Attempt 'add Sample Untrusted' { Add-AppxPackage "$packages\Sample.Untrusted_1.0.0.0.msix" -ErrorAction Stop }
Pause 2000
Attempt 'remove Sample Tools' { Get-AppxPackage Sample.Tools | Remove-AppxPackage -ErrorAction Stop }
Start-Sleep -Seconds 10

# The deployments (activities) that name one of the packages, and nothing else.
$ours = @(Get-WinEvent -LogName $log -FilterXPath "*[System[EventRecordID>$first]]" -Oldest |
    Where-Object { $_.Properties.Value -match '\bSample\.(Notes|Tools|Untrusted)' } |
    ForEach-Object ActivityId | Where-Object { $_ } | Sort-Object -Unique)
Note "deployments: $($ours.Count)"
$activities = ($ours | ForEach-Object { "@ActivityID='{$($_.ToString().ToUpper())}'" }) -join ' or '
wevtutil epl $log "$Out\app-packages.evtx" /ow:true "/q:*[System[EventRecordID>$first and Correlation[$activities]]]"
Note "app-packages.evtx: $LASTEXITCODE, $(Count-Events "$Out\app-packages.evtx") events"
Get-WinEvent -Path "$Out\app-packages.evtx" -Oldest | Where-Object Id -in 603, 604, 400, 401, 404 |
    ForEach-Object { Note "$($_.Id) $($_.ActivityId): $(($_.Message -split "`n")[0])" }
