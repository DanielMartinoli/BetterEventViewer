<#
.SYNOPSIS
    Makes the sample logs of the visualisations whose events a sandbox cannot cause, inside
    Windows Sandbox. sample-logs.ps1 runs it; run-sample-logs.ps1 runs that.
.DESCRIPTION
    Never run this on a real PC: it creates accounts, changes the lockout policy and writes
    events. Everything in the samples is made up (accounts named sample.*, files and networks
    named Sample and Example), so they can be shown and shared.

    - Sign-ins and accounts (Security): real events. Creates two accounts, signs in as one, fails
      to (a wrong password, an account that does not exist), locks the other out with wrong
      passwords, and disables, enables and deletes them.
    - Wi-Fi, wired sign-ins, Windows Update, AppLocker and Code Integrity: a sandbox has no Wi-Fi
      adapter, no 802.1X switch, no updates to install and no policy that blocks anything. Their
      events are written under each provider's own identity, with the IDs, versions and values
      its manifest declares, so Windows stores and formats them as it does the real ones. Each
      sample also holds events the visualisation must leave out (what was allowed, Managed
      Installer checks, policy refreshes), for the tests to check that it does.
#>
param([string]$Out = 'C:\bev\out')
$ErrorActionPreference = 'Continue'
New-Item -ItemType Directory -Force $Out | Out-Null
function Note($s) { Add-Content (Join-Path $Out 'log.txt') $s; Write-Host $s }
function Count-Events($file) { @(Get-WinEvent -Path $file -ErrorAction SilentlyContinue).Count }
$started = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ss.000Z')

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class SampleNative {
    [StructLayout(LayoutKind.Sequential)]
    struct Descriptor { public ushort Id; public byte Version, Channel, Level, Opcode; public ushort Task; public ulong Keyword; }
    [DllImport("advapi32.dll")] static extern int EventRegister(ref Guid provider, IntPtr callback, IntPtr context, out long handle);
    [DllImport("advapi32.dll")] static extern int EventWriteTransfer(long handle, ref Descriptor d, IntPtr activity, IntPtr related, int count, IntPtr data);
    [DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern bool LogonUser(string user, string domain, string password, int type, int provider, out IntPtr token);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);

    public static long Open(Guid provider) {
        long handle;
        int e = EventRegister(ref provider, IntPtr.Zero, IntPtr.Zero, out handle);
        if (e != 0) throw new System.ComponentModel.Win32Exception(e);
        return handle;
    }

    // Writes one event: its descriptor as the manifest declares it, and each field's bytes.
    public static int Write(long handle, ushort id, byte version, byte channel, byte level, byte opcode, ushort task, ulong keyword, Guid activity, byte[][] fields) {
        Descriptor d = new Descriptor { Id = id, Version = version, Channel = channel, Level = level, Opcode = opcode, Task = task, Keyword = keyword };
        GCHandle[] pins = new GCHandle[fields.Length];
        IntPtr data = Marshal.AllocHGlobal(16 * Math.Max(fields.Length, 1));   // EVENT_DATA_DESCRIPTOR: pointer, size, reserved
        IntPtr act = IntPtr.Zero;
        try {
            for (int i = 0; i < fields.Length; i++) {
                pins[i] = GCHandle.Alloc(fields[i], GCHandleType.Pinned);
                Marshal.WriteInt64(data, 16 * i, pins[i].AddrOfPinnedObject().ToInt64());
                Marshal.WriteInt32(data, 16 * i + 8, fields[i].Length);
                Marshal.WriteInt32(data, 16 * i + 12, 0);
            }
            if (activity != Guid.Empty) { act = Marshal.AllocHGlobal(16); Marshal.Copy(activity.ToByteArray(), 0, act, 16); }
            return EventWriteTransfer(handle, ref d, act, IntPtr.Zero, fields.Length, fields.Length == 0 ? IntPtr.Zero : data);
        } finally {
            foreach (GCHandle p in pins) if (p.IsAllocated) p.Free();
            Marshal.FreeHGlobal(data);
            if (act != IntPtr.Zero) Marshal.FreeHGlobal(act);
        }
    }

    // Signs in as a local account: 0 when it worked, else the Win32 error.
    public static int SignIn(string user, string password, int type) {
        IntPtr token;
        if (LogonUser(user, ".", password, type, 0, out token)) { CloseHandle(token); return 0; }
        return Marshal.GetLastWin32Error();
    }
}
'@

# ---- Sign-ins and accounts: real events ----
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
Note "sample.alice signs in (at the PC): $([SampleNative]::SignIn('sample.alice', $good, 2))"
Start-Sleep -Milliseconds 600
Note "sample.alice signs in (network): $([SampleNative]::SignIn('sample.alice', $good, 3))"
Start-Sleep -Milliseconds 600
Note "sample.alice, wrong password: $([SampleNative]::SignIn('sample.alice', 'wrong', 2))"
Start-Sleep -Milliseconds 600
Note "sample.nobody, no such account: $([SampleNative]::SignIn('sample.nobody', 'wrong', 3))"
Start-Sleep -Milliseconds 600
# Wrong passwords until the account is locked out, then once more: refused for that reason.
foreach ($i in 1..5) { Note "sample.bob, wrong password ${i}: $([SampleNative]::SignIn('sample.bob', 'wrong', 3))"; Start-Sleep -Milliseconds 500 }
net user sample.bob /active:no | Out-Null
Start-Sleep -Milliseconds 500
net user sample.bob /active:yes | Out-Null
net user sample.alice 'Sample-Pw-2!' | Out-Null
Start-Sleep -Milliseconds 500
net user sample.alice /delete | Out-Null
Start-Sleep -Seconds 2
# Only what was done here: the sign-ins by account name, the changes to accounts by time.
$names = ('sample.alice', 'sample.bob', 'sample.nobody' | ForEach-Object { "Data[@Name='TargetUserName']='$_'" }) -join ' or '
$changes = (4720, 4722, 4723, 4724, 4725, 4726, 4728, 4732, 4740, 4756, 4767 | ForEach-Object { "EventID=$_" }) -join ' or '
wevtutil epl Security "$Out\sign-ins.evtx" /ow:true "/q:*[System[TimeCreated[@SystemTime>='$started']]] and (*[EventData[$names]] or *[System[$changes]])"
Note "sign-ins.evtx: $(Count-Events "$Out\sign-ins.evtx") events"

# ---- Events written under a provider's own identity ----

# A provider: its handle, and each event's descriptor and template from its manifest.
function Open-Provider([string]$Name) {
    $meta = Get-WinEvent -ListProvider $Name
    [xml]$decl = (wevtutil gp $Name /ge:true /f:xml) -join "`n"
    $p = @{ Name = $Name; Handle = [SampleNative]::Open($meta.Id); Declared = @{}; Templates = @{} }
    foreach ($e in $decl.provider.events.event) { $p.Declared["$($e.value)/$($e.version)"] = $e }
    foreach ($e in $meta.Events) { $p.Templates["$($e.Id)/$($e.Version)"] = $e.Template }
    $p
}

function Bytes-Of([string]$type, $v, [bool]$counted) {
    switch ($type) {
        'win:UnicodeString' { $s = [string]$v; if (-not $counted) { $s += "`0" }; return , [Text.Encoding]::Unicode.GetBytes($s) }
        'win:AnsiString' { $s = [string]$v; if (-not $counted) { $s += "`0" }; return , [Text.Encoding]::ASCII.GetBytes($s) }
        'win:GUID' { $g = if ($v) { [guid]$v } else { [guid]::Empty }; return , $g.ToByteArray() }
        'win:SID' {
            $sid = New-Object Security.Principal.SecurityIdentifier($(if ($v) { [string]$v } else { 'S-1-5-18' }))
            $b = New-Object byte[] $sid.BinaryLength; $sid.GetBinaryForm($b, 0); return , $b
        }
        'win:Binary' { if ($null -eq $v) { return , (New-Object byte[] 0) }; return , [byte[]]$v }
        'win:FILETIME' { $t = if ($v) { ([datetime]$v).ToFileTimeUtc() } else { 0 }; return , [BitConverter]::GetBytes([long]$t) }
        'win:Boolean' { return , [BitConverter]::GetBytes([int][bool]$v) }
        { $_ -in 'win:UInt8', 'win:Int8' } { return , [byte[]]@([byte]([int64]$v -band 0xFF)) }
        { $_ -in 'win:UInt16', 'win:Int16', 'win:HexInt16' } { return , [BitConverter]::GetBytes([uint16]([int64]$v -band 0xFFFF)) }
        { $_ -in 'win:UInt32', 'win:Int32', 'win:HexInt32' } { return , [BitConverter]::GetBytes([uint32]([int64]$v -band 0xFFFFFFFFL)) }
        default { return , [BitConverter]::GetBytes([int64]$v) }   # 64-bit numbers and pointers
    }
}

# Writes one event: the newest version of it the manifest declares, each value by its field's
# name and as its template's type. A field not named is empty or 0; a field that counts the
# next one (FileNameLength, "Hash Size") gets that count.
function Write-Event($p, [int]$Id, [hashtable]$Values = @{}, [string]$Activity = '', [int]$Version = -1) {
    $version = if ($Version -ge 0) { $Version } else { ($p.Declared.Keys | Where-Object { $_ -like "$Id/*" } | ForEach-Object { [int]($_ -split '/')[1] } | Measure-Object -Maximum).Maximum }
    $e = $p.Declared["$Id/$version"]
    if (-not $e) { Note "$($p.Name) declares no event $Id"; return }
    $data = @(); $template = $p.Templates["$Id/$version"]
    if ($template) { $data = @(([xml]$template).template.data) }
    $unknown = @($Values.Keys | Where-Object { $_ -notin @($data | ForEach-Object name) })
    if ($unknown) { Note "$($p.Name) event ${Id}: no field $($unknown -join ', ')" }
    $fields = New-Object 'byte[][]' $data.Count
    for ($i = $data.Count - 1; $i -ge 0; $i--) {
        $d = $data[$i]
        $counted = [bool]$d.length
        $v = $Values[$d.name]
        # A count of the field after it: characters of a string, bytes of binary.
        if ($null -eq $v -and $i + 1 -lt $data.Count -and $d.name -match '(Length|Size)$' -and $d.inType -match 'UInt') {
            $next = $data[$i + 1]
            if ($next.inType -match 'String') { $v = ([string]$Values[$next.name]).Length }
            elseif ($next.inType -eq 'win:Binary') { $v = $fields[$i + 1].Length }
        }
        $fields[$i] = Bytes-Of $d.inType $v $counted
    }
    $activityId = if ($Activity) { [guid]$Activity } else { [guid]::Empty }
    $failed = [SampleNative]::Write($p.Handle, $Id, $version, [byte]$e.channel, [byte]$e.level, [byte]$e.opcode, [uint16]$e.task, [Convert]::ToUInt64($e.keywords, 16), $activityId, $fields)
    if ($failed -ne 0) { Note "$($p.Name) event $Id not written: error $failed" }
}
function Pause([int]$ms) { Start-Sleep -Milliseconds $ms }

# Saves what this script wrote to some logs as one sample: the events of this process only.
function Save-Sample([string]$file, [string[]]$logs, [string]$provider = '') {
    Start-Sleep -Seconds 3   # Windows stores events a moment after they are written
    $select = "*[System[Execution[@ProcessID=$PID]]]"
    if ($provider) { $select = "*[System[Provider[@Name='$provider'] and Execution[@ProcessID=$PID]]]" }
    $query = "<QueryList><Query Id='0'>" + (($logs | ForEach-Object { "<Select Path='$_'>$select</Select>" }) -join '') + "</Query></QueryList>"
    $queryFile = Join-Path $env:TEMP 'sample-query.xml'
    Set-Content $queryFile $query -Encoding UTF8
    wevtutil epl $queryFile "$Out\$file" /sq:true /ow:true
    Note "${file}: $LASTEXITCODE, $(Count-Events "$Out\$file") events"
}

# ---- Wi-Fi ----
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

# ---- Wired 802.1X ----
$wired = Open-Provider 'Microsoft-Windows-Wired-AutoConfig'
$lan = @{ InterfaceGuid = '22222222-aaaa-4bbb-8ccc-000000000002'; InterfaceDescription = 'Sample Ethernet Adapter' }
$who = @{ SwitchMAC = '02-00-00-00-00-AA'; LocalMAC = '02-00-00-00-00-02'; Identity = 'sample.alice@example.com'; User = 'sample.alice'; Domain = 'EXAMPLE' }
# Plugged in, and a sign-in that works.
Write-Event $wired 15501 $lan; Pause 200
Write-Event $wired 15503 ($lan + @{ ConnectionID = 1 }); Pause 900
Write-Event $wired 15505 ($lan + $who + @{ ConnectionID = 1; ReasonText = 'The operation was successful' })
Pause 1500
# Unplugged and plugged in again; this time the switch refuses, after a restart.
Write-Event $wired 15500 $lan; Pause 800
Write-Event $wired 15501 $lan; Pause 200
Write-Event $wired 15503 ($lan + @{ ConnectionID = 2 }); Pause 600
Write-Event $wired 15504 ($lan + @{ ConnectionID = 2; RestartReason = 'Onex Auth Timeout' }); Pause 1200
Write-Event $wired 15514 ($lan + $who + @{ ConnectionID = 2; ReasonCode = 0x50005; ReasonText = 'The network authentication server rejected the credentials.'; ErrorCode = 0x80420406 }); Pause 100
Write-Event $wired 15506 ($lan + @{ ReasonCode = 'The authentication failed'; BlockingTime = 20 })
Pause 1500
# A sign-in the switch never answers.
Write-Event $wired 15503 ($lan + @{ ConnectionID = 3 }); Pause 1000
Save-Sample 'wired.evtx' 'Microsoft-Windows-Wired-AutoConfig/Operational'

# ---- Windows Update: installations in System, checks and downloads in its own log ----
$wu = Open-Provider 'Microsoft-Windows-WindowsUpdateClient'
$service = '7971f918-a847-4430-9279-4a52d1efe18d'
$updates = [ordered]@{
    'Sample Security Update (KB5000001)' = '33333333-aaaa-4bbb-8ccc-000000000001'
    'Sample Driver Update (KB5000002)'   = '33333333-aaaa-4bbb-8ccc-000000000002'
    'Sample Feature Update (KB5000003)'  = '33333333-aaaa-4bbb-8ccc-000000000003'
}
function Update([string]$title) { @{ updateTitle = $title; updateGuid = $updates[$title]; updateRevisionNumber = 1 } }
Write-Event $wu 26 @{ updateCount = 3; serviceGuid = $service }; Pause 300
# One that installs.
$u = Update 'Sample Security Update (KB5000001)'
Write-Event $wu 44 $u; Pause 600; Write-Event $wu 41 $u; Pause 200
Write-Event $wu 43 $u; Pause 1400; Write-Event $wu 19 ($u + @{ serviceGuid = $service }); Pause 500
# One that fails to install, twice.
$u = Update 'Sample Driver Update (KB5000002)'
Write-Event $wu 44 $u; Pause 400; Write-Event $wu 41 $u; Pause 200
foreach ($try in 1, 2) {
    Write-Event $wu 43 $u; Pause 900
    Write-Event $wu 20 ($u + @{ errorCode = 0x80070643; serviceGuid = $service }); Pause 600
}
# One whose download fails, a check that fails, and an installation that is still going on.
$u = Update 'Sample Feature Update (KB5000003)'
Write-Event $wu 44 $u; Pause 500; Write-Event $wu 31 ($u + @{ errorCode = 0x80246007 }); Pause 400
Write-Event $wu 25 @{ errorCode = 0x8024402C; serviceGuid = $service }; Pause 400
Write-Event $wu 44 $u; Pause 500; Write-Event $wu 41 $u; Pause 200
Write-Event $wu 43 $u; Pause 1000
Save-Sample 'windows-update.evtx' 'System', 'Microsoft-Windows-WindowsUpdateClient/Operational' 'Microsoft-Windows-WindowsUpdateClient'

# ---- AppLocker ----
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

# ---- Code Integrity ----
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
