<#
.SYNOPSIS
    The sample of the AppLocker blocks visualisation (applocker.xml): applocker.evtx. In Windows
    Sandbox only: sample-logs.ps1 runs it.
.DESCRIPTION
    A sandbox has no policy that blocks anything: this writes AppLocker events under the
    provider's own identity (Write-Event), to its four logs, for made-up files and apps. The
    sample also holds what the visualisation must leave out (what was allowed, the policy
    applied, Managed Installer checks, publisher information), which the tests check. They are
    made up: a real log may hold more, or in another order.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$locker = Open-Provider 'Microsoft-Windows-AppLocker'
$account = 'S-1-5-21-1111111111-2222222222-3333333333-1001'
function Locker([int]$Id, [string]$rules, [string]$path, [string]$publisher = '-', [string]$rule = '-') {
    Write-Event $locker $Id @{ PolicyNameBuffer = $rules; RuleNameBuffer = $rule; RuleSddlBuffer = '-'; TargetUser = $account; TargetProcessId = 4321
        FilePathBuffer = $path; FileHash = [byte[]](1..32); Fqbn = $publisher; TargetLogonId = 0x3e7; FullFilePathBuffer = $path }
    Pause 400
}
function Package([int]$Id, [string]$package) {
    Write-Event $locker $Id @{ PolicyNameBuffer = 'APPX'; RuleNameBuffer = '-'; RuleSddlBuffer = '-'; TargetUser = $account; TargetProcessId = 4321
        PackageBuffer = $package; Fqbn = 'CN=EXAMPLE PUBLISHER\EXAMPLE.SAMPLEAPP\APPX\1.0.0.0' }
    Pause 400
}
# Blocked: a program (twice), a library, a script and a packaged app. Audited: a program and an installer.
Locker 8004 'EXE' 'C:\Users\Sample\Downloads\game.exe'
Locker 8004 'EXE' 'C:\Users\Sample\Downloads\game.exe'
Locker 8004 'DLL' 'C:\Users\Sample\AppData\Local\Temp\helper.dll'
Locker 8003 'EXE' 'C:\Tools\portable.exe' 'O=EXAMPLE CORP\SAMPLE TOOLS\PORTABLE.EXE\1.2.0.0'
Locker 8007 'SCRIPT' 'C:\Users\Sample\Desktop\install.ps1'
Locker 8006 'MSI' 'C:\Users\Sample\Downloads\setup.msi'
Package 8022 'Example.SampleApp_1.0.0.0_x64__abcdefghjkmnp'
Package 8021 'Example.OtherApp_2.0.0.0_x64__abcdefghjkmnp'
# What the visualisation leaves out: allowed, the policy applied, a Managed Installer check
# that failed (an error, but not a block) and publisher information.
Locker 8002 'EXE' 'C:\Windows\System32\notepad.exe' 'O=MICROSOFT CORPORATION\MICROSOFT WINDOWS\NOTEPAD.EXE\10.0.0.0' '(Default Rule) All files located in the Windows folder'
Locker 8005 'SCRIPT' 'C:\Windows\Sample\allowed.ps1'
Write-Event $locker 8001; Pause 200
foreach ($check in 8032, 8033) { Write-Event $locker $check @{ ImageName = 'C:\Users\Sample\Downloads\game.exe'; ParentProcess = 'explorer.exe'; StatusCode = 0xC0000022 }; Pause 200 }
Write-Event $locker 8038 @{ TotalSignatureCount = 1; PublisherName = 'Example Corp'; IssuerName = 'Example Issuing CA' }; Pause 200
Save-Sample 'applocker.evtx' 'Microsoft-Windows-AppLocker/EXE and DLL', 'Microsoft-Windows-AppLocker/MSI and Script', 'Microsoft-Windows-AppLocker/Packaged app-Execution', 'Microsoft-Windows-AppLocker/Packaged app-Deployment'
