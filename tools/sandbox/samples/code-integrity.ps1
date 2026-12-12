<#
.SYNOPSIS
    The sample of the Code Integrity blocks visualisation (code-integrity.xml): code-integrity.evtx.
    In Windows Sandbox only: sample-logs.ps1 runs it.
.DESCRIPTION
    A sandbox has no policy that blocks anything: this writes Code Integrity events under the
    provider's own identity (Write-Event), for made-up files, with each block's signature
    information after it. The sample also holds what the visualisation must leave out (a policy
    refreshed, a Managed Installer check), which the tests check. They are made up: a real log
    may hold more, or in another order.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$ci = Open-Provider 'Microsoft-Windows-CodeIntegrity'
$volume = '\Device\HarddiskVolume3'
# A file's signature, as the event after its block: the same activity.
function Signature([string]$activity, [string]$publisher, [int]$of = 1, [int]$index = 0) {
    Write-Event $ci 3089 @{ TotalSignatureCount = $of; Signature = $index; Hash = [byte[]](1..32); SignatureType = 1; ValidatedSigningLevel = 4
        NotValidBefore = '2026-01-01'; NotValidAfter = '2027-01-01'; PublisherName = $publisher; IssuerName = 'Example Issuing CA' } $activity
    Pause 100
}
function Policy-Block([int]$Id, [string]$activity, [string]$file, [string]$process) {
    Write-Event $ci $Id @{ 'File Name' = "$volume$file"; 'Process Name' = "$volume$process"; 'Requested Signing Level' = 2; 'Validated Signing Level' = 1; Status = 0xC0E90002
        'SHA1 Hash' = [byte[]](1..20); 'SHA256 Hash' = [byte[]](1..32); PolicyName = 'Sample App Control Policy'; PolicyID = '{44444444-aaaa-4bbb-8ccc-000000000004}'
        PolicyHash = [byte[]](1..32); OriginalFileName = [IO.Path]::GetFileName($file); FileVersion = '1.0.0.0' } $activity
    Pause 100
}
# Blocked by policy twice (the second file has two signatures), audited once.
Policy-Block 3077 '55555555-aaaa-4bbb-8ccc-000000000001' '\Users\Sample\Downloads\tool.exe' '\Windows\explorer.exe'
Signature '55555555-aaaa-4bbb-8ccc-000000000001' 'Example Tools Ltd'
Pause 500
Policy-Block 3077 '55555555-aaaa-4bbb-8ccc-000000000002' '\Program Files\Sample\plugin.dll' '\Program Files\Sample\app.exe'
Signature '55555555-aaaa-4bbb-8ccc-000000000002' 'Example Plugins Inc' 2 0
Signature '55555555-aaaa-4bbb-8ccc-000000000002' 'Example Plugins Inc' 2 1
Pause 500
Policy-Block 3076 '55555555-aaaa-4bbb-8ccc-000000000003' '\Users\Sample\Downloads\tool.exe' '\Windows\explorer.exe'
Signature '55555555-aaaa-4bbb-8ccc-000000000003' 'Example Tools Ltd'
Pause 500
# A library that does not meet the signing level its process requires.
Write-Event $ci 3033 @{ FileNameBuffer = "$volume\Windows\System32\sampleshim.dll"; ProcessNameBuffer = "$volume\Program Files\Sample\protected.exe"; RequestedPolicy = 8; ValidatedPolicy = 1; Status = 0xC0000428 } '55555555-aaaa-4bbb-8ccc-000000000004'
Pause 100
Signature '55555555-aaaa-4bbb-8ccc-000000000004' 'Example Shims LLC'
# What the visualisation leaves out: a policy that is refreshed, and a Managed Installer check.
Write-Event $ci 3099 @{ PolicyNameBuffer = 'Sample App Control Policy'; PolicyIdBuffer = '10.0.0.0'; PolicyGUID = '44444444-aaaa-4bbb-8ccc-000000000004'; PolicyHash = [byte[]](1..32) }
Write-Event $ci 3091 @{ FileName = "$volume\Users\Sample\Downloads\tool.exe"; StatusCode = 0xC0E90002; PolicyName = 'Sample App Control Policy'; PolicyID = '{44444444-aaaa-4bbb-8ccc-000000000004}' } '' 0
Pause 1000
Save-Sample 'code-integrity.evtx' 'Microsoft-Windows-CodeIntegrity/Operational'
