<#
.SYNOPSIS
    The sample of the Devices visualisation (devices.xml): devices.evtx. In Windows Sandbox only:
    sample-logs.ps1 runs it.
.DESCRIPTION
    A real Plug and Play event: one of the sandbox's own virtual devices removed. Windows then
    configures other devices again, the host's processor by name among them, so only the removed
    device's events are kept. A sandbox has no real hardware to fail, so the rest is written
    under the provider's own identity (Write-Event), as a PC with a failing USB device logs it:
    a made-up USB device installed, then stopped for reporting problems (code 43); an unknown
    device with no driver (code 28); and a made-up camera that needs more installing.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$start = (Get-Date).AddSeconds(-2)
$device = 'ROOT\COMPOSITEBUS\0000'
$o = pnputil /remove-device $device 2>&1; Note "remove $device : $LASTEXITCODE $(($o | Select-Object -Last 1))"
Start-Sleep -Seconds 3

$pnp = Open-Provider 'Microsoft-Windows-Kernel-PnP'
$usb = 'USB\VID_1234&PID_5678\SAMPLE0001'
$usbClass = '{36fc9e60-c465-11cf-8056-444553540000}'
Write-Event $pnp 400 @{ DeviceInstanceId = $usb; DriverName = 'oem42.inf'; ClassGuid = $usbClass; DriverDate = '03/14/2026'; DriverVersion = '2.3.1.0'
    DriverProvider = 'Sample Devices'; DriverInbox = $false; DriverSection = 'SampleUsb_Install'; DriverRank = '0xFF0000'; MatchingDeviceId = 'USB\VID_1234&PID_5678'
    OutrankedDrivers = ''; DeviceUpdated = $false; Status = 0; ParentDeviceInstanceId = 'USB\ROOT_HUB30\4&1a2b3c4d&0&0' }
Pause 400
Write-Event $pnp 411 @{ DeviceInstanceId = $usb; DriverName = 'oem42.inf'; ClassGuid = $usbClass; ServiceName = 'SampleUsb'; LowerFilters = ''; UpperFilters = ''; Problem = 0x2B; Status = 0xC0000001 }
Pause 400
Write-Event $pnp 411 @{ DeviceInstanceId = 'ACPI\SMP0001\1'; DriverName = ''; ClassGuid = '{4d36e97e-e325-11ce-bfc1-08002be10318}'; ServiceName = ''; LowerFilters = ''; UpperFilters = ''; Problem = 0x1C; Status = 0xC0000490 }
Pause 400
Write-Event $pnp 430 @{ DeviceInstanceId = 'USB\VID_ABCD&PID_0101&MI_00\7&3f2e1d0c&0&0000' }
Pause 400
Write-Event $pnp 411 @{ DeviceInstanceId = $usb; DriverName = 'oem42.inf'; ClassGuid = $usbClass; ServiceName = 'SampleUsb'; LowerFilters = ''; UpperFilters = ''; Problem = 0x2B; Status = 0xC0000001 }

Start-Sleep -Seconds 3
# Removing the device makes Windows configure others again, the processor among them: of the
# real events, only those about the removed device are kept.
$events = @(Get-WinEvent -FilterHashtable @{ LogName = 'Microsoft-Windows-Kernel-PnP/Configuration'; StartTime = $start; Id = 400, 411, 420, 430, 441 } -ErrorAction SilentlyContinue |
    Where-Object { $_.ProcessId -eq $PID -or (([xml]$_.ToXml()).Event.EventData.Data | Where-Object Name -eq 'DeviceInstanceId').'#text' -eq $device })
Save-Events devices.evtx $events
$file = "$Out\devices.evtx"
# The host's own hardware must not be in a sample.
$named = @(Get-WinEvent -Path $file -ErrorAction SilentlyContinue | Where-Object { $_.Message -match 'GenuineIntel|AuthenticAMD|Qualcomm' })
if ($named) { Remove-Item $file; Note "devices.evtx removed: $($named.Count) events name the host's hardware" }
Get-WinEvent -Path $file -Oldest -ErrorAction SilentlyContinue | ForEach-Object { Note "  $($_.Id) $(($_.Message -split "`r?`n")[0])" }