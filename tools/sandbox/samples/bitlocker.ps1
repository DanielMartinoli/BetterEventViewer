<#
.SYNOPSIS
    The sample of the BitLocker visualisation (bitlocker.xml): bitlocker.evtx. In Windows Sandbox
    only: sample-logs.ps1 runs it.
.DESCRIPTION
    A sandbox can't use BitLocker, so its events are written under its own identity
    (Write-Event), as a laptop joined to Microsoft Entra ID logs them: the system drive
    encrypted, its recovery key saved to Entra ID, then suspended for an update and resumed; a
    data drive whose recovery key couldn't be saved; automatic encryption that failed at first
    because the recovery environment wasn't set up; and the recovery password rotated.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$since = (Get-Date).ToUniversalTime().AddSeconds(-2).ToString('yyyy-MM-ddTHH:mm:ss.000Z')
$bde = Open-Provider 'Microsoft-Windows-BitLocker-API'
$c = @{ IdentificationGUID = '7c0e5a3e-2b1d-4f6a-9e8c-1d2f3a4b5c6d'; VolumeName = '\\?\Volume{3f1c9a2e-0000-0000-0000-100000000000}'; VolumeMountPoint = 'C:' }
$d = @{ IdentificationGUID = '9a8b7c6d-5e4f-4a3b-8c2d-1e0f9a8b7c6d'; VolumeName = '\\?\Volume{5d2e8b4f-0000-0000-0000-200000000000}'; VolumeMountPoint = 'D:' }
function On($volume, [hashtable]$more = @{}) { $v = $volume.Clone(); foreach ($k in $more.Keys) { $v[$k] = $more[$k] }; $v }
$recovery = '1a2b3c4d-0000-4000-8000-00000000c001'
$by = 'ProcessId: 4120, ProcessName: C:\Windows\System32\svchost.exe'

Write-Event $bde 854 @{ ErrorCode = 0x803100C7 }; Pause 300
Write-Event $bde 775 (On $c @{ ProtectorGUID = '1a2b3c4d-0000-4000-8000-00000000c000'; ProtectorType = 0x1 }); Pause 300
Write-Event $bde 775 (On $c @{ ProtectorGUID = $recovery; ProtectorType = 0x8 }); Pause 300
Write-Event $bde 768 (On $c @{ AlgorithmType = 6 }); Pause 300
Write-Event $bde 796 $c; Pause 300
Write-Event $bde 845 @{ VolumeMountPoint = 'C:'; ProtectorGUID = $recovery; TraceGUID = '0b1c2d3e-4f50-4617-8293-a4b5c6d7e8f9'; ProcessDetail = $by }; Pause 300
Write-Event $bde 775 (On $d @{ ProtectorGUID = '1a2b3c4d-0000-4000-8000-00000000d001'; ProtectorType = 0x8 }); Pause 300
Write-Event $bde 768 (On $d @{ AlgorithmType = 6 }); Pause 300
Write-Event $bde 846 @{ VolumeMountPoint = 'D:'; TraceGUID = '1c2d3e4f-5061-4728-93a4-b5c6d7e8f901'; ErrorCode = 0x80072EE7; ProcessDetail = $by }; Pause 300
Write-Event $bde 773 $c; Pause 300
Write-Event $bde 774 $c; Pause 300
Write-Event $bde 855; Pause 300
Write-Event $bde 857 @{ ProcessDetail = $by }

Start-Sleep -Seconds 3
$file = "$Out\bitlocker.evtx"
wevtutil epl 'Microsoft-Windows-BitLocker/BitLocker Management' $file "/q:*[System[TimeCreated[@SystemTime>='$since']]]" /ow:true
Note "bitlocker.evtx: $LASTEXITCODE, $(Count-Events $file) events"
Get-WinEvent -Path $file -Oldest -ErrorAction SilentlyContinue | ForEach-Object { Note "  $($_.Id) $(($_.Message -split "`r?`n")[0])" }
