<#
.SYNOPSIS
    The sample of the Disks and hardware visualisation (disks.xml): disks.evtx. In Windows
    Sandbox only: sample-logs.ps1 runs it.
.DESCRIPTION
    The volume checks Windows logged when the sandbox started are real. A sandbox's virtual
    disks don't fail, so the failures are written under the sources' own identities, as a
    failing PC logs them: a second disk with retried and failed reads, then bad blocks, then a
    warning that it will fail; a controller reset; corruption found and repaired on its volume,
    which then needs a check; and corrected and fatal hardware errors.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$since = Started-At
function Disk([int64]$id, [string[]]$values) { Write-ClassicEvent 'disk' 'System' $id $values; Pause 300 }

Disk 0x80040099 @('\Device\Harddisk1\DR1', '0x1a2b3c00', '1', '\Device\00000034')   # 153 retried
Disk 0x80040099 @('\Device\Harddisk1\DR1', '0x1a2b3c80', '1', '\Device\00000034')
Write-ClassicEvent 'storahci' 'System' 0x80040081 @('\Device\RaidPort0')               # 129 reset
Pause 300
Disk 0xC004009A @('\Device\Harddisk1\DR1', '0x1a2b3d00', '1', '\Device\00000034')   # 154 failed
Disk 0xC0040007 @('\Device\Harddisk1\DR1')                                            # 7 bad block
Disk 0xC0040007 @('\Device\Harddisk1\DR1')
Disk 0x80040034 @('\Device\Harddisk1\DR1')                                            # 52 predicted
Disk 0x8004009D @('\Device\Harddisk2\DR4', '2')                                       # 157 removed

$ntfs = Open-Provider 'Ntfs'
Write-Event $ntfs 55 @{ DriveName = 'D:'; DeviceName = '\Device\HarddiskVolume5'; CorruptionState = 2; Severity = 'Critical'; Origin = 'File System Driver'
    Verb = 'Bad FRS'; Description = 'The file reference number for the file system root directory is corrupt.'; Outcome = 'Pseudo Self-Healing' }
Pause 300
Write-Event $ntfs 130 @{ VolumeId = 'D:'; RepairDetail = 'The file reference number for the file system root directory was repaired.' }
Pause 300
$volumes = Open-Provider 'Microsoft-Windows-Ntfs'
Write-Event $volumes 98 @{ DriveName = 'D:'; DeviceName = '\Device\HarddiskVolume5'; CorruptionActionState = 1 } -Version 0
Pause 300

$whea = Open-Provider 'Microsoft-Windows-WHEA-Logger'
Write-Event $whea 17 @{ ErrorSource = 4; PortType = 4; Bus = 0; Device = 0x1c; Function = 4; VendorID = 0x8086; DeviceID = 0xa110; ClassCode = 0x60400 } -Version 0
Pause 300
Write-Event $whea 19 @{ ErrorSource = 1; ApicId = 2; MCABank = 5; ErrorType = 9 }
Pause 300
Write-Event $whea 47 @{ ErrorSource = 1; Bank = 3; Device = 1; Row = 0x4c2; Column = 0x18 }
Pause 300
Write-Event $whea 18 @{ ErrorSource = 0; ApicId = 6; MCABank = 4; ErrorType = 9 }

Start-Sleep -Seconds 3
$providers = ('disk', 'Ntfs', 'Microsoft-Windows-Ntfs', 'storahci', 'Microsoft-Windows-WHEA-Logger' | ForEach-Object { "@Name='$_'" }) -join ' or '
$file = "$Out\disks.evtx"
wevtutil epl System $file "/q:*[System[Provider[$providers] and TimeCreated[@SystemTime>='$since']]]" /ow:true
Note "disks.evtx: $LASTEXITCODE, $(Count-Events $file) events"
Get-WinEvent -Path $file -Oldest -ErrorAction SilentlyContinue | ForEach-Object { Note "  $($_.ProviderName) $($_.Id) pid=$($_.ProcessId) (this $PID) $(($_.Message -split "`r?`n")[0])" }
