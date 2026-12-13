<#
.SYNOPSIS
    The sample of the Device management visualisation (device-management.xml):
    device-management.evtx. In Windows Sandbox only: sample-logs.ps1 runs it.
.DESCRIPTION
    A sandbox is not enrolled, but the MDM WMI bridge takes the commands a management service
    sends, so the policy events are real: as SYSTEM (a scheduled task), it sets a camera policy,
    changes it, sets it to a value the policy doesn't take (a failure, and a failed command),
    sets a time zone (text) and two Experience policies, removes one of them, and sends an app
    install command that isn't valid.

    The bridge can't install MSI apps, so their events are written under the provider's own
    identity (Write-Event), as a service's install of four made-up apps would log them: one
    installed for the device, one for the sandbox's user whose install fails, one whose download
    fails, and one uninstalled. Product codes, paths and the BITS job are made up.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$admin = 'Microsoft-Windows-DeviceManagement-Enterprise-Diagnostics-Provider/Admin'
$since = (Get-Date).ToUniversalTime().AddSeconds(-2).ToString('yyyy-MM-ddTHH:mm:ss.000Z')

# What the bridge is asked, as SYSTEM: only SYSTEM may use it.
$bridge = @'
$ns = 'root\cimv2\mdm\dmmap'
$cfg = './Vendor/MSFT/Policy/Config'
$log = 'C:\Windows\Temp\sample-bridge.txt'
function Ask($what, [scriptblock]$do) { try { & $do | Out-Null; Add-Content $log "$what : ok" } catch { Add-Content $log "$what : $($_.Exception.Message)" }; Start-Sleep -Seconds 2 }
function Area($class, $id) { Get-CimInstance -Namespace $ns -ClassName $class -Filter "ParentID='$cfg' and InstanceID='$id'" }
Ask 'camera off' { New-CimInstance -Namespace $ns -ClassName MDM_Policy_Config01_Camera02 -Property @{ ParentID = $cfg; InstanceID = 'Camera'; AllowCamera = 0 } }
Ask 'camera on' { $i = Area MDM_Policy_Config01_Camera02 Camera; $i.AllowCamera = 1; Set-CimInstance -CimInstance $i }
Ask 'camera 7' { $i = Area MDM_Policy_Config01_Camera02 Camera; $i.AllowCamera = 7; Set-CimInstance -CimInstance $i }
Ask 'time zone' { New-CimInstance -Namespace $ns -ClassName MDM_Policy_Config01_TimeLanguageSettings02 -Property @{ ParentID = $cfg; InstanceID = 'TimeLanguageSettings'; ConfigureTimeZone = 'Pacific Standard Time' } }
Ask 'experience' { New-CimInstance -Namespace $ns -ClassName MDM_Policy_Config01_Experience02 -Property @{ ParentID = $cfg; InstanceID = 'Experience'; AllowCortana = 0; AllowClipboardHistory = 0 } }
Ask 'cortana removed' { $i = Area MDM_Policy_Config01_Experience02 Experience; $i.AllowCortana = $null; Set-CimInstance -CimInstance $i }
Ask 'app install not valid' {
    $i = New-CimInstance -Namespace $ns -ClassName MDM_EnterpriseModernAppManagement_AppInstallation01_01 -Property @{
        ParentID = './Vendor/MSFT/EnterpriseModernAppManagement/AppInstallation'; InstanceID = 'Sample.NotValid_8wekyb3d8bbwe' }
    Invoke-CimMethod -InputObject $i -MethodName HostedInstallMethod -Arguments @{ param = 'not a request' }
}
Set-Content 'C:\Windows\Temp\sample-bridge-done.txt' 'done'
'@
$script = 'C:\Windows\Temp\sample-bridge.ps1'
Set-Content $script $bridge -Encoding UTF8
Remove-Item 'C:\Windows\Temp\sample-bridge-done.txt', 'C:\Windows\Temp\sample-bridge.txt' -ErrorAction SilentlyContinue
$action = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument "-NoProfile -ExecutionPolicy Bypass -File $script"
Register-ScheduledTask -TaskName 'Sample MDM bridge' -Action $action -User 'SYSTEM' -RunLevel Highest -Settings (New-AnyPowerSettings) -Force | Out-Null
Start-ScheduledTask -TaskName 'Sample MDM bridge'
$deadline = (Get-Date).AddMinutes(2)
while (-not (Test-Path 'C:\Windows\Temp\sample-bridge-done.txt') -and (Get-Date) -lt $deadline) { Start-Sleep -Seconds 1 }
Get-Content 'C:\Windows\Temp\sample-bridge.txt' -ErrorAction SilentlyContinue | ForEach-Object { Note "bridge: $_" }
Unregister-ScheduledTask -TaskName 'Sample MDM bridge' -Confirm:$false

# MSI apps. A device-wide install's events give this SID (as the CSP's registry does).
$dm = Open-Provider 'Microsoft-Windows-DeviceManagement-Enterprise-Diagnostics-Provider'
$device = 'S-0-0-00-0000000000-0000000000-000000000-000'
$user = ([Security.Principal.WindowsIdentity]::GetCurrent()).User.Value
$apps = [ordered]@{
    Viewer   = @('{6A1F3C2E-1B4D-4E7A-9C0B-1D2E3F405161}', '{0F5E1C9A-7D3B-4A2E-8F61-2B3C4D5E6F70}', $device)
    Tools    = @('{2B7C9D1E-3F4A-4B5C-8D6E-7F8091A2B3C4}', '{9E8D7C6B-5A49-4382-A1B0-C9D8E7F6A5B4}', $user)
    Reporter = @('{C3D4E5F6-0718-4293-A4B5-C6D7E8F90A1B}', '{1A2B3C4D-5E6F-4071-8293-A4B5C6D7E8F9}', $device)
    Old      = @('{D4E5F607-1829-43A4-B5C6-D7E8F90A1B2C}', '{2B3C4D5E-6F70-4182-93A4-B5C6D7E8F90A}', $device)
}
function Job { "{$([guid]::NewGuid().ToString().ToUpper())}" }
foreach ($name in 'Viewer', 'Tools', 'Reporter') {
    $code, $upgrade, $sid = $apps[$name]
    Write-Event $dm 1901 @{ Message1 = $code; Message2 = $upgrade; Message3 = $sid }; Pause 300
}
Write-Event $dm 1904; Pause 200
# Viewer: downloaded and installed for the device, and the service told.
$code, $upgrade, $sid = $apps.Viewer; $job = Job
Write-Event $dm 1905 @{ Message1 = $code; Message2 = $sid; Message3 = $job }; Pause 1500
Write-Event $dm 1906 @{ Message1 = $code; Message2 = $sid; Message3 = $job }; Pause 200
Write-Event $dm 1920 @{ Message1 = $code; Message2 = $sid }; Pause 4000
Write-Event $dm 1922 @{ Message1 = $code; Message2 = $sid; HRESULT = 0 }; Pause 200
Write-Event $dm 1927 @{ Message1 = "./Device/Vendor/MSFT/EnterpriseDesktopAppManagement/MSI/$code/Status"; HRESULT = 0 }; Pause 500
# Tools: for the user; downloaded, then its install fails (1603, a fatal error during it).
$code, $upgrade, $sid = $apps.Tools; $job = Job
Write-Event $dm 1905 @{ Message1 = $code; Message2 = $sid; Message3 = $job }; Pause 1200
Write-Event $dm 1906 @{ Message1 = $code; Message2 = $sid; Message3 = $job }; Pause 200
Write-Event $dm 1920 @{ Message1 = $code; Message2 = $sid }; Pause 3000
Write-Event $dm 1924 @{ Message1 = "C:\Windows\Temp\MDMSoftwareInstaller\$code.log"; Message2 = "msiexec.exe /i `"C:\Windows\Temp\$code.msi`" /qn"
    Message3 = $code; Message4 = $sid; HRESULT = 0x80070643 }; Pause 200
Write-Event $dm 1927 @{ Message1 = "./User/Vendor/MSFT/EnterpriseDesktopAppManagement/MSI/$code/Status"; HRESULT = 0 }; Pause 500
# Reporter: its download fails (the server says the file isn't there).
$code, $upgrade, $sid = $apps.Reporter; $job = Job
Write-Event $dm 1905 @{ Message1 = $code; Message2 = $sid; Message3 = $job }; Pause 2000
Write-Event $dm 1907 @{ Message1 = $code; Message2 = $sid; Message3 = $job; Message4 = 'The requested URL does not exist on the server.'; HRESULT = 0x80190194 }; Pause 500
# Old: uninstalled, at the service's request.
$code, $upgrade, $sid = $apps.Old
Write-Event $dm 1921 @{ Message1 = $code; Message2 = $sid }; Pause 2500
Write-Event $dm 1923 @{ Message1 = $code; Message2 = $sid; HRESULT = 0 }; Pause 200
Write-Event $dm 1912

Start-Sleep -Seconds 3
wevtutil epl $admin "$Out\device-management.evtx" /ow:true "/q:*[System[TimeCreated[@SystemTime>='$since']]]"
Note "device-management.evtx: $LASTEXITCODE, $(Count-Events "$Out\device-management.evtx") events"
Get-WinEvent -Path "$Out\device-management.evtx" -Oldest | ForEach-Object { Note "$($_.Id) $($_.LevelDisplayName): $($_.Message)" }
