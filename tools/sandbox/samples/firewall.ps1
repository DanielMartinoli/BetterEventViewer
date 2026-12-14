<#
.SYNOPSIS
    The sample of the Firewall visualisation (firewall.xml): firewall.evtx. In Windows Sandbox
    only: sample-logs.ps1 runs it.
.DESCRIPTION
    Real Windows Firewall changes, made with PowerShell: rules for made-up programs and a
    documentation address added, one changed to block, one turned off, one deleted; then the
    Public profile's settings changed, the firewall turned off for it and back on.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$since = (Get-Date).ToUniversalTime().AddSeconds(-2).ToString('yyyy-MM-ddTHH:mm:ss.000Z')
function Change([string]$what, [scriptblock]$do) {
    try { & $do | Out-Null; Note "firewall: $what" } catch { Note "firewall: $what : $($_.Exception.Message)" }
    Pause 500
}

Change 'add Sample Server' { New-NetFirewallRule -Name SampleServer -DisplayName 'Sample Server' -Program 'C:\Program Files\Sample\SampleServer.exe' -Direction Inbound -Protocol TCP -LocalPort 8080 -Profile Private -Action Allow }
Change 'add Sample Updater' { New-NetFirewallRule -Name SampleUpdater -DisplayName 'Sample Updater' -Program 'C:\Program Files\Sample\SampleUpdater.exe' -Direction Outbound -Action Allow }
Change 'add Block test address' { New-NetFirewallRule -Name SampleBlock -DisplayName 'Block test address' -Direction Outbound -RemoteAddress 192.0.2.1 -Action Block }
Change 'add Sample Remote Admin' { New-NetFirewallRule -Name SampleRemoteAdmin -DisplayName 'Sample Remote Admin' -Direction Inbound -Protocol TCP -LocalPort 5985 -Profile Domain, Private -Action Allow }
Change 'Sample Server blocks' { Set-NetFirewallRule -Name SampleServer -Action Block }
Change 'Sample Updater off' { Set-NetFirewallRule -Name SampleUpdater -Enabled False }
Change 'Sample Remote Admin deleted' { Remove-NetFirewallRule -Name SampleRemoteAdmin }
Change 'Public notifications off' { Set-NetFirewallProfile -Profile Public -NotifyOnListen False }
Change 'Public logs dropped packets' { Set-NetFirewallProfile -Profile Public -LogBlocked True }
Change 'Public off' { Set-NetFirewallProfile -Profile Public -Enabled False }
Change 'Public on' { Set-NetFirewallProfile -Profile Public -Enabled True }

Start-Sleep -Seconds 3
$file = "$Out\firewall.evtx"
wevtutil epl 'Microsoft-Windows-Windows Firewall With Advanced Security/Firewall' $file "/q:*[System[TimeCreated[@SystemTime>='$since']]]" /ow:true
Note "firewall.evtx: $LASTEXITCODE, $(Count-Events $file) events"
Get-WinEvent -Path $file -Oldest -ErrorAction SilentlyContinue | ForEach-Object { Note "  $($_.Id) $(($_.Message -split "`r?`n")[0])" }
