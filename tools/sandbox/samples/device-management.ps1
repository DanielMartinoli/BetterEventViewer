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

    The bridge can't install MSI apps, so for them the sandbox is enrolled in local management
    (as the Embedded Mode of Windows IoT allows), which takes the same SyncML commands a
    management service sends: the EnterpriseDesktopAppManagement CSP downloads made-up packages
    (New-Package) from a server on localhost and installs them for real. One is installed for
    the device, one whose install fails, one whose download fails (the
    file isn't there), and one is installed and then uninstalled. With no service to tell, the
    CSP logs that its status reports failed. The enrollment is undone afterwards.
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

# MSI apps, installed for real by the EnterpriseDesktopAppManagement CSP. The bridge has no class
# for it, so the sandbox is enrolled in local management (mdmlocalmanagement.dll), which takes
# the SyncML a management service sends. Windows allows that only in Embedded Mode, which it
# trusts when its Flags value is the SHA-256 of the PC's SMBIOS UUID (16 bytes from the firmware
# table: System Information, at offset 8). Done in this throwaway sandbox only, and undone after.
if (-not ('SampleFirmware' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class SampleFirmware {
    [DllImport("kernel32.dll")] static extern uint GetSystemFirmwareTable(uint provider, uint id, byte[] buffer, uint size);
    public static byte[] SmbiosUuid() {
        uint rsmb = 0x52534D42; uint n = GetSystemFirmwareTable(rsmb, 0, null, 0); var b = new byte[n]; GetSystemFirmwareTable(rsmb, 0, b, n);
        int i = 8;
        while (i + 4 < b.Length) {
            int type = b[i], len = b[i + 1];
            if (type == 1) { var u = new byte[16]; Array.Copy(b, i + 8, u, 0, 16); return u; }
            int j = i + len; while (j + 1 < b.Length && !(b[j] == 0 && b[j + 1] == 0)) j++; i = j + 2;
        }
        return null;
    }
}
'@
}
$embedded = 'HKLM:\SYSTEM\CurrentControlSet\Services\EmbeddedMode\Parameters'
New-Item -Force $embedded | Out-Null
Set-ItemProperty $embedded Flags ([byte[]][Security.Cryptography.SHA256]::Create().ComputeHash([SampleFirmware]::SmbiosUuid())) -Type Binary

# The packages, served from this sandbox (the CSP downloads with BITS, which needs a network
# adapter but no more). The product codes are fixed, for the tests.
New-Item -ItemType Directory -Force C:\Sample | Out-Null
$apps = [ordered]@{
    Viewer   = @{ Code = '{6A1F3C2E-1B4D-4E7A-9C0B-1D2E3F405161}'; File = 'SampleViewer.msi'; Scope = 'Device' }
    Tools    = @{ Code = '{2B7C9D1E-3F4A-4B5C-8D6E-7F8091A2B3C4}'; File = 'SampleTools.msi'; Scope = 'Device' }
    Reporter = @{ Code = '{C3D4E5F6-0718-4293-A4B5-C6D7E8F90A1B}'; File = 'SampleReporter.msi'; Scope = 'Device' }
    Old      = @{ Code = '{D4E5F607-1829-43A4-B5C6-D7E8F90A1B2C}'; File = 'SampleOldTool.msi'; Scope = 'Device' }
}
New-Package C:\Sample\SampleViewer.msi 'Sample Viewer' '2.4.0' 'Sample Software' -Code $apps.Viewer.Code | Out-Null
New-Package C:\Sample\SampleTools.msi 'Sample Tools' '5.0.1' 'Sample Systems' -Fail -Code $apps.Tools.Code | Out-Null
New-Package C:\Sample\SampleOldTool.msi 'Sample Old Tool' '1.2.0' 'Sample Software' -Code $apps.Old.Code | Out-Null
foreach ($app in $apps.Values) {
    $file = "C:\Sample\$($app.File)"
    $app.Hash = if (Test-Path $file) { (Get-FileHash $file -Algorithm SHA256).Hash } else { '0' * 64 }   # Reporter's isn't there
}
$apps | ConvertTo-Json | Set-Content C:\Windows\Temp\sample-apps.json
$server = @'
$l = New-Object Net.HttpListener; $l.Prefixes.Add('http://localhost:8123/'); $l.Start()
$end = (Get-Date).AddMinutes(15)
while ((Get-Date) -lt $end) {
    $c = $l.GetContext(); $p = Join-Path 'C:\Sample' ($c.Request.Url.AbsolutePath.TrimStart('/'))
    if (Test-Path $p -PathType Leaf) {
        $b = [IO.File]::ReadAllBytes($p); $c.Response.ContentType = 'application/octet-stream'; $c.Response.ContentLength64 = $b.Length
        $c.Response.AddHeader('Last-Modified', [DateTime]::UtcNow.AddHours(-1).ToString('r'))
        if ($c.Request.HttpMethod -ne 'HEAD') { $c.Response.OutputStream.Write($b, 0, $b.Length) }
    } else { $c.Response.StatusCode = 404 }
    $c.Response.Close()
}
'@
Set-Content C:\Windows\Temp\sample-server.ps1 $server
$web = Start-Process powershell.exe -ArgumentList '-NoProfile -ExecutionPolicy Bypass -File C:\Windows\Temp\sample-server.ps1' -WindowStyle Hidden -PassThru

# What a management service would send, step by step. Local management wants a process in the
# multithreaded apartment (powershell -MTA). An install is over when its Status says so: 70
# installed, 60 its install failed, 30 its download failed.
$localmdm = @'
param([string]$Step)
$log = 'C:\Windows\Temp\sample-localmdm.txt'
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class SampleLocalMdm {
    [DllImport("mdmlocalmanagement.dll")] public static extern int RegisterDeviceWithLocalManagement(out bool already);
    [DllImport("mdmlocalmanagement.dll")] public static extern int UnregisterDeviceWithLocalManagement();
    [DllImport("mdmlocalmanagement.dll", CharSet = CharSet.Unicode)] public static extern int ApplyLocalManagementSyncML(string syncML, out IntPtr result);
    [DllImport("kernel32.dll")] static extern IntPtr LocalFree(IntPtr p);
    public static string Apply(string xml) {
        IntPtr r; int hr = ApplyLocalManagementSyncML("<SyncBody>" + xml + "</SyncBody>", out r);
        string s = r == IntPtr.Zero ? "" : Marshal.PtrToStringUni(r); if (r != IntPtr.Zero) LocalFree(r);
        return hr != 0 ? "hr " + hr.ToString("X8") : s;
    }
}
"@
function Say($s) { Add-Content $log "$Step $s" }
# A command's own status: the last <Status>, after the header's.
function Status($xml) { $all = [regex]::Matches($xml, '<Cmd>(\w+)</Cmd><Data>(\d+)</Data>'); if ($all.Count) { $all[$all.Count - 1].Groups[2].Value } else { $xml } }
$apps = Get-Content C:\Windows\Temp\sample-apps.json -Raw | ConvertFrom-Json
function Node($app) { "./$($app.Scope)/Vendor/MSFT/EnterpriseDesktopAppManagement/MSI/$($app.Code.Replace('{', '%7B').Replace('}', '%7D'))" }
function Install($app) {
    $job = "<MsiInstallJob id=`"$($app.Code)`"><Product Version=`"1.0`"><Download><ContentURLList><ContentURL>http://localhost:8123/$($app.File)</ContentURL></ContentURLList></Download>" +
        "<Validation><FileHash>$($app.Hash)</FileHash></Validation><Enforcement><CommandLine>/quiet</CommandLine><TimeOut>5</TimeOut><RetryCount>1</RetryCount><RetryInterval>1</RetryInterval></Enforcement></Product></MsiInstallJob>"
    $uri = "$(Node $app)/DownloadInstall"
    Say "add $(Status ([SampleLocalMdm]::Apply("<Add><CmdID>1</CmdID><Item><Target><LocURI>$uri</LocURI></Target></Item></Add>")))"
    $exec = "<Exec><CmdID>2</CmdID><Item><Target><LocURI>$uri</LocURI></Target><Meta><Format xmlns='syncml:metinf'>xml</Format><Type xmlns='syncml:metinf'>text/plain</Type></Meta><Data>$([Security.SecurityElement]::Escape($job))</Data></Item></Exec>"
    Say "exec $(Status ([SampleLocalMdm]::Apply($exec)))"
    $deadline = (Get-Date).AddMinutes(4)
    do {
        Start-Sleep -Seconds 3
        $r = [SampleLocalMdm]::Apply("<Get><CmdID>3</CmdID><Item><Target><LocURI>$(Node $app)/Status</LocURI></Target></Item></Get>")
        $status = if ($r -match '<Results>.*?<Data>(\d+)</Data>') { $Matches[1] } else { $r }
    } while ($status -notin '30', '60', '70' -and (Get-Date) -lt $deadline)
    Say "status $status"
}
try {
    $ErrorActionPreference = 'Stop'
    switch ($Step) {
        'register' { $already = $false; Say ("hr {0:X8}" -f [SampleLocalMdm]::RegisterDeviceWithLocalManagement([ref]$already)) }
        'unregister' { Say ("hr {0:X8}" -f [SampleLocalMdm]::UnregisterDeviceWithLocalManagement()) }
        'uninstall' { Say "delete $(Status ([SampleLocalMdm]::Apply("<Delete><CmdID>4</CmdID><Item><Target><LocURI>$(Node $apps.Old)</LocURI></Target></Item></Delete>")))"; Start-Sleep -Seconds 15 }
        default { Install $apps.$Step }
    }
} catch { Say "error: $($_.Exception.Message)" }
Set-Content "C:\Windows\Temp\sample-localmdm-$Step.txt" 'done'
'@
Set-Content C:\Windows\Temp\sample-localmdm.ps1 $localmdm
Get-ChildItem C:\Windows\Temp -Filter 'sample-localmdm*.txt' | ForEach-Object { $_.Delete() }
$arguments = { param($step) "-MTA -NoProfile -ExecutionPolicy Bypass -File C:\Windows\Temp\sample-localmdm.ps1 -Step $step" }
# Each step runs as SYSTEM, as a management service's commands do.
function Step($step) {
    $action = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument (& $arguments $step)
    Register-ScheduledTask -TaskName 'Sample local MDM' -Action $action -User 'SYSTEM' -RunLevel Highest -Settings (New-AnyPowerSettings) -Force | Out-Null
    Start-ScheduledTask -TaskName 'Sample local MDM'
    $deadline = (Get-Date).AddMinutes(6)
    while (-not (Test-Path "C:\Windows\Temp\sample-localmdm-$step.txt") -and (Get-Date) -lt $deadline) { Start-Sleep -Seconds 1 }
    Pause 2000
}
# Viewer is installed; Tools' install fails; Reporter's
# download fails, as the file isn't on the server; Old is installed, then uninstalled.
Step register
Step Viewer
Step Tools
Step Reporter
Step Old
Step uninstall
# The uninstall comes when the CSP's installer has finished with the install before it.
$end = (Get-Date).AddMinutes(2)
while (-not (Get-WinEvent -LogName $admin -FilterXPath "*[System[(EventID=1923 or EventID=1925) and TimeCreated[@SystemTime>='$since']]]" -MaxEvents 1 -ErrorAction SilentlyContinue) -and (Get-Date) -lt $end) { Start-Sleep -Seconds 2 }
Get-Content C:\Windows\Temp\sample-localmdm.txt -ErrorAction SilentlyContinue | ForEach-Object { Note "local MDM: $_" }

Start-Sleep -Seconds 3
wevtutil epl $admin "$Out\device-management.evtx" /ow:true "/q:*[System[TimeCreated[@SystemTime>='$since']]]"
Note "device-management.evtx: $LASTEXITCODE, $(Count-Events "$Out\device-management.evtx") events"
Get-WinEvent -Path "$Out\device-management.evtx" -Oldest | ForEach-Object { Note "$($_.Id) $($_.LevelDisplayName): $($_.Message)" }

# Undone, for the samples after this one.
Step unregister
Unregister-ScheduledTask -TaskName 'Sample local MDM' -Confirm:$false
Remove-ItemProperty $embedded Flags
Stop-Process -Id $web.Id -ErrorAction SilentlyContinue
