<#
.SYNOPSIS
    The sample of the Microsoft Defender visualisation (defender.xml): defender.evtx. In Windows
    Sandbox only: sample-logs.ps1 runs it.
.DESCRIPTION
    Microsoft Defender Antivirus doesn't run in a sandbox, so its events are written under its
    own identity (Write-Event), as it logs them: the test file every antivirus detects, found and
    quarantined; a made-up unwanted program, quarantined; a made-up trojan it couldn't remove;
    three scans (one finished, one stopped, one failed); updates, one of which failed; and
    real-time protection turned off by a setting, then Tamper Protection stopping a change.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$defender = Open-Provider 'Microsoft-Windows-Windows Defender'
$product = @{ 'Product Name' = 'Microsoft Defender Antivirus'; 'Product Version' = '4.18.24090.11' }
function Log([int]$id, [hashtable]$values) { Write-Event $defender $id ($product + $values); Pause 400 }
$user = @{ Domain = 'SAMPLE'; User = 'avery'; SID = 'S-1-5-21-1004336348-1177238915-682003330-1001' }

function Threat([int]$id, [string]$name, [string]$severity, [string]$category, [string]$path, [string]$action, [string]$error = '0x00000000', [string]$why = 'The operation completed successfully. ') {
    Log $id @{
        'Detection ID' = '{8B3E2F1A-6C4D-4E5F-9A0B-1C2D3E4F5061}'; 'Detection Time' = (Get-Date).ToUniversalTime().ToString('o')
        'Threat ID' = '2147519003'; 'Threat Name' = $name; 'Severity Name' = $severity; 'Category Name' = $category
        'FWLink' = 'https://go.microsoft.com/fwlink/?linkid=37020'; 'Path' = $path; 'Process Name' = 'C:\Windows\explorer.exe'
        'Detection User' = 'SAMPLE\avery'; 'Source Name' = 'Downloads and attachments'; 'Origin Name' = 'Internet'; 'Type Name' = 'Concrete'
        'Action Name' = $action; 'Error Code' = $error; 'Error Description' = $why
        'Security intelligence Version' = 'AV: 1.421.1203.0, AS: 1.421.1203.0, NIS: 1.421.1203.0'; 'Engine Version' = 'AM: 1.1.24090.11, NIS: 1.1.24090.11'
    }
}
Threat 1116 'Virus:DOS/EICAR_Test_File' 'Severe' 'Virus' 'file:_C:\Users\avery\Downloads\eicar.com.txt' 'Not Applicable'
Threat 1117 'Virus:DOS/EICAR_Test_File' 'Severe' 'Virus' 'file:_C:\Users\avery\Downloads\eicar.com.txt' 'Quarantine'
Threat 1116 'PUA:Win32/SampleBundler' 'Low' 'Potentially Unwanted Software' 'file:_C:\Users\avery\Downloads\SampleSetup.exe' 'Not Applicable'
Threat 1117 'PUA:Win32/SampleBundler' 'Low' 'Potentially Unwanted Software' 'file:_C:\Users\avery\Downloads\SampleSetup.exe' 'Quarantine'
Threat 1116 'Trojan:Win32/SampleThreat.A' 'Severe' 'Trojan' 'file:_C:\ProgramData\Sample\helper.dll' 'Not Applicable'
Threat 1119 'Trojan:Win32/SampleThreat.A' 'Severe' 'Trojan' 'file:_C:\ProgramData\Sample\helper.dll' 'Remove' '0x80508023' 'The program could not find the malware and other potentially unwanted software on this device. '

function Scan([string]$kind, [int]$end, [hashtable]$extra = @{}) {
    $scan = @{ 'Scan ID' = "{$([guid]::NewGuid().ToString().ToUpper())}"; 'Scan Type' = 'Antimalware'; 'Scan Parameters' = $kind } + $user
    Log 1000 $scan
    Log $end ($scan + $extra)
}
Scan 'Quick Scan' 1001 @{ 'Scan Time Hours' = '0'; 'Scan Time Minutes' = '4'; 'Scan Time Seconds' = '12' }
Scan 'Full Scan' 1002 @{ 'Stop Reason' = 'User' }
Scan 'Custom Scan' 1005 @{ 'Error Code' = '0x80508019'; 'Error Description' = 'The file could not be found.' }

Log 2000 (@{ 'Current security intelligence Version' = '1.421.1203.0'; 'Previous security intelligence Version' = '1.421.1180.0'; 'Security intelligence Type' = 'AntiVirus'; 'Update Type' = 'Delta'; 'Current Engine Version' = '1.1.24090.11'; 'Previous Engine Version' = '1.1.24090.11' } + $user)
Log 2002 (@{ 'Current Engine Version' = '1.1.24090.11'; 'Previous Engine Version' = '1.1.24080.9' } + $user)
Log 2001 (@{ 'Current security intelligence Version' = '1.421.1203.0'; 'Previous security intelligence Version' = '1.421.1203.0'; 'Update Source' = 'Microsoft Update Server'; 'Security intelligence Type' = 'AntiVirus'; 'Update Type' = 'Full'; 'Error Code' = '0x80072ee2'; 'Error Description' = 'The operation timed out '; 'Update State' = 'Failed'; 'Source Path' = 'Default URL' } + $user)

Log 5007 @{ 'Old Value' = 'HKLM\SOFTWARE\Microsoft\Windows Defender\Real-Time Protection\DisableRealtimeMonitoring = 0x0'; 'New Value' = 'HKLM\SOFTWARE\Microsoft\Windows Defender\Real-Time Protection\DisableRealtimeMonitoring = 0x1' }
Log 5001 @{}
Log 5013 @{ 'Changed Type' = 'blocked'; 'Value' = 'HKLM\SOFTWARE\Microsoft\Windows Defender\Exclusions\Paths\C:\ProgramData\Sample = 0x0' }

Save-Sample 'defender.evtx' @('Microsoft-Windows-Windows Defender/Operational')
