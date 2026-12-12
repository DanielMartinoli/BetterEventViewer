<#
.SYNOPSIS
    The sample of the Sign-ins and accounts visualisation (sign-ins.xml): sign-ins.evtx, from
    the Security log. In Windows Sandbox only: sample-logs.ps1 runs it.
.DESCRIPTION
    Real events. Creates two accounts (named sample.*), signs in as one, fails to (a wrong
    password, an account that does not exist), locks the other out with wrong passwords, and
    disables, enables and deletes them. Only those accounts' sign-ins and the account changes
    made meanwhile are kept. It changes the lockout policy to do it.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')
$started = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ss.000Z')

if (-not ('SampleSignIn' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class SampleSignIn {
    [DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern bool LogonUser(string user, string domain, string password, int type, int provider, out IntPtr token);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);

    // Signs in as a local account: 0 when it worked, else the Win32 error.
    public static int As(string user, string password, int type) {
        IntPtr token;
        if (LogonUser(user, ".", password, type, 0, out token)) { CloseHandle(token); return 0; }
        return Marshal.GetLastWin32Error();
    }
}
'@
}

auditpol /set /subcategory:"Logon" /success:enable /failure:enable | Out-Null
auditpol /set /subcategory:"Account Lockout" /success:enable /failure:enable | Out-Null
auditpol /set /subcategory:"User Account Management" /success:enable /failure:enable | Out-Null
auditpol /set /subcategory:"Security Group Management" /success:enable /failure:enable | Out-Null
net accounts /lockoutthreshold:3 /lockoutduration:30 /lockoutwindow:30 | Out-Null
$good = 'Sample-Pw-1!'
net user sample.alice $good /add | Out-Null; Note "sample.alice created: $LASTEXITCODE"
net user sample.bob $good /add | Out-Null;   Note "sample.bob created: $LASTEXITCODE"
net localgroup "Remote Desktop Users" sample.alice /add | Out-Null
Start-Sleep -Seconds 1
# 2 is a sign-in at the PC, 3 one over the network.
Note "sample.alice signs in (at the PC): $([SampleSignIn]::As('sample.alice', $good, 2))"
Pause 600
Note "sample.alice signs in (network): $([SampleSignIn]::As('sample.alice', $good, 3))"
Pause 600
Note "sample.alice, wrong password: $([SampleSignIn]::As('sample.alice', 'wrong', 2))"
Pause 600
Note "sample.nobody, no such account: $([SampleSignIn]::As('sample.nobody', 'wrong', 3))"
Pause 600
# Wrong passwords until the account is locked out, then once more: refused for that reason.
foreach ($i in 1..5) { Note "sample.bob, wrong password ${i}: $([SampleSignIn]::As('sample.bob', 'wrong', 3))"; Pause 500 }
net user sample.bob /active:no | Out-Null
Pause 500
net user sample.bob /active:yes | Out-Null
net user sample.alice 'Sample-Pw-2!' | Out-Null
Pause 500
net user sample.alice /delete | Out-Null
Start-Sleep -Seconds 2

# Only what was done here: the sign-ins by account name, the changes to accounts by time.
$names = ('sample.alice', 'sample.bob', 'sample.nobody' | ForEach-Object { "Data[@Name='TargetUserName']='$_'" }) -join ' or '
$changes = (4720, 4722, 4723, 4724, 4725, 4726, 4728, 4732, 4740, 4756, 4767 | ForEach-Object { "EventID=$_" }) -join ' or '
wevtutil epl Security "$Out\sign-ins.evtx" /ow:true "/q:*[System[TimeCreated[@SystemTime>='$started']]] and (*[EventData[$names]] or *[System[$changes]])"
Note "sign-ins.evtx: $(Count-Events "$Out\sign-ins.evtx") events"
