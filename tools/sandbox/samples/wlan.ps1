<#
.SYNOPSIS
    The sample of the Wi-Fi connections visualisation (wlan.xml): wlan.evtx. In Windows Sandbox
    only: sample-logs.ps1 runs it.
.DESCRIPTION
    A sandbox has no Wi-Fi adapter: this writes WLAN AutoConfig events under the provider's own
    identity (Write-Event), for a made-up adapter and networks named Example. They are made up:
    a real log may hold more, or in another order.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$wlan = Open-Provider 'Microsoft-Windows-WLAN-AutoConfig'
$wifi = @{ Guid = '11111111-aaaa-4bbb-8ccc-000000000001'; Name = 'Sample Wi-Fi Adapter'; Mac = '02:00:00:00:00:01' }
$auto = 'Automatic connection with a profile'
# What the service says (8000 to 8003) and what the adapter says (11000 and up) about one network.
function Wlan-Service([int]$Id, [string]$Ssid, [int]$Connection, [hashtable]$More = @{}) {
    Write-Event $wlan $Id (@{ InterfaceGuid = $wifi.Guid; InterfaceDescription = $wifi.Name; ConnectionMode = $auto; ProfileName = $Ssid; SSID = $Ssid; BSSType = 'Infrastructure'; ConnectionId = $Connection } + $More)
}
function Wlan-Adapter([int]$Id, [string]$Ssid, [int]$Connection, [hashtable]$More = @{}) {
    Write-Event $wlan $Id (@{ Adapter = $wifi.Name; DeviceGuid = $wifi.Guid; LocalMac = $wifi.Mac; SSID = $Ssid; BSSType = 'Infrastructure'; ConnectionId = $Connection } + $More)
}
# A network that connects, and is left a while later.
Wlan-Service 8000 'Example Cafe' 1; Pause 100
Wlan-Adapter 11000 'Example Cafe' 1 @{ Auth = 'WPA2-Personal'; Cipher = 'AES-CCMP' }; Pause 700
Wlan-Adapter 11001 'Example Cafe' 1; Pause 50
Wlan-Adapter 11010 'Example Cafe' 1 @{ Auth = 'WPA2-Personal'; AuthVal = 7; Cipher = 'AES-CCMP'; CipherVal = 4 }; Pause 400
Wlan-Adapter 11005 'Example Cafe' 1; Pause 50
Wlan-Service 8001 'Example Cafe' 1 @{ PHYType = '802.11ax'; AuthenticationAlgorithm = 'WPA2-Personal'; CipherAlgorithm = 'AES-CCMP' }
Pause 3000
Wlan-Service 8003 'Example Cafe' 1 @{ Reason = 'The network is disconnected by the user.'; ReasonCode = 0 }
Pause 800
# A network that is out of range: association fails.
Wlan-Service 8000 'Example Guest' 2; Pause 100
Wlan-Adapter 11000 'Example Guest' 2 @{ Auth = 'Open'; Cipher = 'None' }; Pause 1500
Wlan-Adapter 11002 'Example Guest' 2 @{ FailureReason = 'The specific network is not available.'; ReasonCode = 229396; RSSI = 255 }; Pause 50
Wlan-Service 8002 'Example Guest' 2 @{ FailureReason = 'The specific network is not available.'; ReasonCode = 229396; RSSI = 255 }
Pause 800
# A network that signs in with 802.1X: refused once, then accepted; still connected at the end.
Wlan-Service 8000 'Example Office' 3; Pause 100
Wlan-Adapter 11000 'Example Office' 3 @{ Auth = 'WPA2-Enterprise'; Cipher = 'AES-CCMP'; OnexEnabled = 1 }; Pause 500
Wlan-Adapter 11001 'Example Office' 3; Pause 50
Wlan-Adapter 11010 'Example Office' 3 @{ Auth = 'WPA2-Enterprise'; AuthVal = 6; Cipher = 'AES-CCMP'; CipherVal = 4; OnexEnabled = 1 }; Pause 100
Wlan-Adapter 12011 'Example Office' 3 @{ EapType = 25 }; Pause 900
Wlan-Adapter 12013 'Example Office' 3 @{ Identity = 'sample.alice@example.com'; User = 'sample.alice'; Domain = 'EXAMPLE'; ReasonText = 'The network authentication server rejected the credentials.'; ReasonCode = 0x50005; ErrorCode = 0x80420406 }; Pause 50
Wlan-Adapter 11006 'Example Office' 3 @{ ReasonText = 'The 802.1X authentication failed.'; ReasonCode = 0x48005; ErrorCode = 0x80420406 }; Pause 50
Wlan-Service 8002 'Example Office' 3 @{ FailureReason = 'The specific network is not available because 802.1X authentication failed.'; ReasonCode = 294917 }
Pause 800
Wlan-Service 8000 'Example Office' 4; Pause 100
Wlan-Adapter 11000 'Example Office' 4 @{ Auth = 'WPA2-Enterprise'; Cipher = 'AES-CCMP'; OnexEnabled = 1 }; Pause 500
Wlan-Adapter 11001 'Example Office' 4; Pause 50
Wlan-Adapter 11010 'Example Office' 4 @{ Auth = 'WPA2-Enterprise'; AuthVal = 6; Cipher = 'AES-CCMP'; CipherVal = 4; OnexEnabled = 1 }; Pause 100
Wlan-Adapter 12011 'Example Office' 4 @{ EapType = 25 }; Pause 700
Wlan-Adapter 12012 'Example Office' 4 @{ Identity = 'sample.alice@example.com'; User = 'sample.alice'; Domain = 'EXAMPLE' }; Pause 50
Wlan-Adapter 11005 'Example Office' 4; Pause 50
Wlan-Service 8001 'Example Office' 4 @{ PHYType = '802.11ac'; AuthenticationAlgorithm = 'WPA2-Enterprise'; CipherAlgorithm = 'AES-CCMP'; OnexEnabled = 1 }
Pause 1500
Save-Sample 'wlan.evtx' 'Microsoft-Windows-WLAN-AutoConfig/Operational'
