<#
.SYNOPSIS
    The sample of the Security changes visualisation (security-changes.xml):
    security-changes.evtx. In Windows Sandbox only: sample-logs.ps1 runs it.
.DESCRIPTION
    Real Security events. It clears the Security log, turns on the auditing the rest needs (one
    audit policy change each), installs a made-up service, creates, changes, disables, enables
    and deletes a made-up scheduled task, gives a made-up account (sample.service) the right to
    sign in as a service and the backup privilege and takes the privilege away again, and turns
    off auditing of successful file access (less audited).
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

if (-not ('SampleRights' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class SampleRights {
    [StructLayout(LayoutKind.Sequential)] struct Unicode { public ushort Length, MaximumLength; public IntPtr Buffer; }
    [StructLayout(LayoutKind.Sequential)] struct Attributes { public int Length; public IntPtr RootDirectory, ObjectName; public int Attrs; public IntPtr Descriptor, Qos; }
    [DllImport("advapi32.dll")] static extern uint LsaOpenPolicy(IntPtr system, ref Attributes attributes, int access, out IntPtr policy);
    [DllImport("advapi32.dll")] static extern uint LsaAddAccountRights(IntPtr policy, byte[] sid, Unicode[] rights, int count);
    [DllImport("advapi32.dll")] static extern uint LsaRemoveAccountRights(IntPtr policy, byte[] sid, bool all, Unicode[] rights, int count);
    [DllImport("advapi32.dll")] static extern uint LsaClose(IntPtr policy);
    // Gives an account a right or privilege, or takes it away; the NTSTATUS.
    public static uint Change(byte[] sid, string right, bool add) {
        Attributes a = new Attributes(); a.Length = Marshal.SizeOf(typeof(Attributes));
        IntPtr policy;
        uint e = LsaOpenPolicy(IntPtr.Zero, ref a, 0x00000800 | 0x00000010 | 0x00000020, out policy);   // lookup, create account, create secret
        if (e != 0) return e;
        Unicode u = new Unicode { Length = (ushort)(right.Length * 2), MaximumLength = (ushort)(right.Length * 2 + 2), Buffer = Marshal.StringToHGlobalUni(right) };
        try { return add ? LsaAddAccountRights(policy, sid, new[] { u }, 1) : LsaRemoveAccountRights(policy, sid, false, new[] { u }, 1); }
        finally { Marshal.FreeHGlobal(u.Buffer); LsaClose(policy); }
    }
}
'@
}

function Step([string]$what, [scriptblock]$do) {
    try { $r = & $do 2>&1; Note "security: $what $(($r | Select-Object -First 1))" } catch { Note "security: $what : $($_.Exception.Message)" }
    Pause 500
}

$since = (Get-Date).ToUniversalTime().AddSeconds(-2).ToString('yyyy-MM-ddTHH:mm:ss.000Z')
Step 'clear the log' { wevtutil cl Security }
foreach ($sub in 'Security System Extension', 'Other Object Access Events', 'Authorization Policy Change', 'Audit Policy Change', 'File System') {
    Step "audit $sub" { auditpol /set "/subcategory:$sub" /success:enable /failure:enable }
}
Step 'install a service' { sc.exe create SampleBackupAgent binPath= 'C:\Program Files\Sample\BackupAgent.exe' DisplayName= 'Sample Backup Agent' start= auto obj= LocalSystem }
$action = New-ScheduledTaskAction -Execute 'C:\Program Files\Sample\BackupAgent.exe' -Argument '/nightly'
Step 'create a task' { Register-ScheduledTask -TaskName 'Sample nightly backup' -Action $action -Trigger (New-ScheduledTaskTrigger -Daily -At 2am) -User SYSTEM -Settings (New-AnyPowerSettings) -Force }
Step 'change it' { Set-ScheduledTask -TaskName 'Sample nightly backup' -Trigger (New-ScheduledTaskTrigger -Daily -At 3am) }
Step 'disable it' { Disable-ScheduledTask -TaskName 'Sample nightly backup' }
Step 'enable it' { Enable-ScheduledTask -TaskName 'Sample nightly backup' }
Step 'delete it' { Unregister-ScheduledTask -TaskName 'Sample nightly backup' -Confirm:$false }

$password = ConvertTo-SecureString ([guid]::NewGuid().ToString() + 'aA1!') -AsPlainText -Force
Step 'add sample.service' { New-LocalUser -Name 'sample.service' -Password $password -Description 'Made up, for a sample' }
$sid = (Get-LocalUser 'sample.service').SID
$bytes = New-Object byte[] $sid.BinaryLength; $sid.GetBinaryForm($bytes, 0)
Step 'sign in as a service' { '0x{0:X8}' -f [SampleRights]::Change($bytes, 'SeServiceLogonRight', $true) }
Step 'backup privilege' { '0x{0:X8}' -f [SampleRights]::Change($bytes, 'SeBackupPrivilege', $true) }
Step 'backup privilege removed' { '0x{0:X8}' -f [SampleRights]::Change($bytes, 'SeBackupPrivilege', $false) }
Step 'less file auditing' { auditpol /set '/subcategory:File System' /success:disable }

Start-Sleep -Seconds 3
$ids = (1102, 4697, 4698, 4699, 4700, 4701, 4702, 4704, 4705, 4713, 4717, 4718, 4719, 4739 | ForEach-Object { "EventID=$_" }) -join ' or '
$file = "$Out\security-changes.evtx"
wevtutil epl Security $file "/q:*[System[($ids) and TimeCreated[@SystemTime>='$since']]]" /ow:true
Note "security-changes.evtx: $LASTEXITCODE, $(Count-Events $file) events"
Get-WinEvent -Path $file -Oldest -ErrorAction SilentlyContinue | ForEach-Object { Note "  $($_.Id) $(($_.Message -split "`r?`n")[0])" }
