<#
.SYNOPSIS
    The sample of the Network addresses visualisation (dhcp.xml): dhcp.evtx. In Windows Sandbox
    only: sample-logs.ps1 runs it.
.DESCRIPTION
    A sandbox's network always gives it an address, and taking it away would cut the sandbox
    off, so the events are written under the DHCP client's own identity (Write-Event), as a
    laptop logs them: on Wi-Fi, a lease not renewed, then lost, no address given and an
    automatic address used; on a docking station's Ethernet, a lease refused by the server and
    an address already in use. Then the DHCPv6 client's, in its own log: on Wi-Fi, a lease not
    renewed and then lost; on the dock, an address already set; and a router's advertisement
    changing settings, which is routine and the tab leaves out. IPv4 addresses are private
    ones, IPv6 ones are for documentation (2001:db8::/32); the adapters' hardware addresses are
    locally administered ones, which no real adapter is made with.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$dhcp = Open-Provider 'Microsoft-Windows-Dhcp-Client'
function Ip([string]$address) { [BitConverter]::ToUInt32(([Net.IPAddress]$address).GetAddressBytes(), 0) }
$wifi = [byte[]](0x02, 0x5A, 0x11, 0x22, 0x33, 0x44)
$dock = [byte[]](0x02, 0x5A, 0x55, 0x66, 0x77, 0x88)

Write-Event $dhcp 1003 @{ HWAddress = $wifi; StatusCode = 121 }; Pause 400
Write-Event $dhcp 1000 @{ Address = (Ip '192.168.1.23'); HWAddress = $wifi }; Pause 400
Write-Event $dhcp 1001 @{ HWAddress = $wifi; StatusCode = 121 }; Pause 400
Write-Event $dhcp 1007 @{ HWAddress = $wifi; Address = (Ip '169.254.12.34') }; Pause 400
Write-Event $dhcp 1002 @{ Address1 = (Ip '10.0.5.40'); HWAddress = $dock; Address2 = (Ip '10.0.0.2') }; Pause 400
Write-Event $dhcp 1005 @{ Address = (Ip '10.0.5.41'); HWAddress = $dock }; Pause 400
Write-Event $dhcp 50015 @{ InterfaceId = 14 }; Pause 400

$dhcp6 = Open-Provider 'Microsoft-Windows-DHCPv6-Client'
Write-Event $dhcp6 1003 @{ HWAddress = $wifi; StatusCode = 121 }; Pause 400
Write-Event $dhcp6 1000 @{ InterfaceGUID = '2001:db8:1::23'; HWAddress = $wifi }; Pause 400
Write-Event $dhcp6 1006 @{ InterfaceId = 9; Flag1 = 0; Flag2 = 1 }; Pause 400
Write-Event $dhcp6 51061 @{ Address = ([Net.IPAddress]'2001:db8:5::41').GetAddressBytes(); InterfaceId = 14 }

# Only what this script wrote: a sandbox's own DHCPv6 client logs its routine events too.
Save-Sample dhcp.evtx 'Microsoft-Windows-Dhcp-Client/Admin', 'Microsoft-Windows-Dhcpv6-Client/Admin'
$file = "$Out\dhcp.evtx"
Get-WinEvent -Path $file -Oldest -ErrorAction SilentlyContinue | ForEach-Object { Note "  $($_.Id) $($_.ToXml() -replace '.*<EventData>', '<EventData>')" }
