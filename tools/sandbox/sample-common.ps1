<#
.SYNOPSIS
    What the scripts in samples\ share. Each of them dot-sources this, after its parameters: it
    needs $Out, the folder the samples go to.
.DESCRIPTION
    - Note: a line in $Out\log.txt and on the screen.
    - Count-Events: how many events a saved log holds.
    - Started-At: when this sandbox started, for a sample that keeps only the events since.
    - New-AnyPowerSettings: settings for a scheduled task that starts on battery too.
    - New-Package: a made-up Windows Installer package (MSI), to install for real.
    - Open-Provider and Write-Event: for a log a sandbox cannot cause events in. They write
      events under the provider's own identity, with the IDs, versions and values its manifest
      declares, so Windows stores and formats them as it does the real ones.
    - Write-ClassicEvent: the same for a classic source (a driver's, Windows Installer's): its
      values without names. Its events are this process's too, so Save-Sample keeps them.
    - Save-Sample: saves the events this process wrote to some logs as one sample.
    - Save-Events: saves the events given, chosen from what the logs hold, as one sample.
#>
$ErrorActionPreference = 'Continue'
New-Item -ItemType Directory -Force $Out | Out-Null
function Note($s) { Add-Content (Join-Path $Out 'log.txt') $s; Write-Host $s }
function Count-Events($file) { @(Get-WinEvent -Path $file -ErrorAction SilentlyContinue).Count }
function Pause([int]$ms) { Start-Sleep -Milliseconds $ms }

# When this sandbox started, a little early to be sure of its first events, as a time for a
# query. A log that also holds events from when the sandbox's image was made is saved from then.
function Started-At {
    (Get-CimInstance Win32_OperatingSystem).LastBootUpTime.AddMinutes(-2).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ss.000Z')
}

# A task made with the default settings does not start on battery: it waits, queued. A sandbox
# has the battery of the PC it runs on, so the tasks made here start whatever the power.
function New-AnyPowerSettings { New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries }

# A Windows Installer package made with Windows Installer's own COM interface: a package with
# no files, for every user of the PC, whose install registers a product and nothing else. With
# $Fail, one whose install stops with an error, as a package does when the PC doesn't meet what
# it needs. Returns its product code: $Code, or a new one.
function New-Package([string]$path, [string]$name, [string]$version, [string]$maker, [switch]$Fail, [string]$Code) {
    $installer = New-Object -ComObject WindowsInstaller.Installer
    $call = { param($o, [string]$method, [object[]]$a = @()) $o.GetType().InvokeMember($method, 'InvokeMethod', $null, $o, $a) }
    Remove-Item $path -ErrorAction SilentlyContinue
    $db = & $call $installer OpenDatabase @($path, 3)
    $sql = {
        param($q)
        $v = & $call $db OpenView @($q); & $call $v Execute | Out-Null; & $call $v Close | Out-Null
        [Runtime.InteropServices.Marshal]::ReleaseComObject($v) | Out-Null
    }
    & $sql 'CREATE TABLE `Property` (`Property` CHAR(72) NOT NULL, `Value` LONGCHAR NOT NULL LOCALIZABLE PRIMARY KEY `Property`)'
    & $sql 'CREATE TABLE `Directory` (`Directory` CHAR(72) NOT NULL, `Directory_Parent` CHAR(72), `DefaultDir` CHAR(255) NOT NULL LOCALIZABLE PRIMARY KEY `Directory`)'
    & $sql 'CREATE TABLE `Component` (`Component` CHAR(72) NOT NULL, `ComponentId` CHAR(38), `Directory_` CHAR(72) NOT NULL, `Attributes` SHORT NOT NULL, `Condition` CHAR(255), `KeyPath` CHAR(72) PRIMARY KEY `Component`)'
    & $sql 'CREATE TABLE `Feature` (`Feature` CHAR(38) NOT NULL, `Feature_Parent` CHAR(38), `Title` CHAR(64) LOCALIZABLE, `Description` CHAR(255) LOCALIZABLE, `Display` SHORT, `Level` SHORT NOT NULL, `Directory_` CHAR(72), `Attributes` SHORT NOT NULL PRIMARY KEY `Feature`)'
    & $sql 'CREATE TABLE `FeatureComponents` (`Feature_` CHAR(38) NOT NULL, `Component_` CHAR(72) NOT NULL PRIMARY KEY `Feature_`, `Component_`)'
    & $sql 'CREATE TABLE `InstallExecuteSequence` (`Action` CHAR(72) NOT NULL, `Condition` CHAR(255), `Sequence` SHORT PRIMARY KEY `Action`)'
    & $sql 'CREATE TABLE `CustomAction` (`Action` CHAR(72) NOT NULL, `Type` SHORT NOT NULL, `Source` CHAR(72), `Target` CHAR(255) PRIMARY KEY `Action`)'
    # The costing actions read these even when there are no files to install.
    & $sql 'CREATE TABLE `Media` (`DiskId` SHORT NOT NULL, `LastSequence` SHORT NOT NULL, `DiskPrompt` CHAR(64) LOCALIZABLE, `Cabinet` CHAR(255), `VolumeLabel` CHAR(32), `Source` CHAR(72) PRIMARY KEY `DiskId`)'
    & $sql 'CREATE TABLE `File` (`File` CHAR(72) NOT NULL, `Component_` CHAR(72) NOT NULL, `FileName` CHAR(255) NOT NULL LOCALIZABLE, `FileSize` LONG NOT NULL, `Version` CHAR(72), `Language` CHAR(20), `Attributes` SHORT, `Sequence` SHORT NOT NULL PRIMARY KEY `File`)'
    if (-not $Code) { $Code = "{$([guid]::NewGuid().ToString().ToUpper())}" }
    $properties = [ordered]@{
        ProductCode = $Code; UpgradeCode = "{$([guid]::NewGuid().ToString().ToUpper())}"
        ProductName = $name; ProductVersion = $version; Manufacturer = $maker; ProductLanguage = '1033'; ALLUSERS = '1'
    }
    foreach ($p in $properties.GetEnumerator()) { & $sql "INSERT INTO ``Property`` (``Property``, ``Value``) VALUES ('$($p.Key)', '$($p.Value)')" }
    & $sql "INSERT INTO ``Directory`` (``Directory``, ``Directory_Parent``, ``DefaultDir``) VALUES ('TARGETDIR', '', 'SourceDir')"
    & $sql "INSERT INTO ``Component`` (``Component``, ``ComponentId``, ``Directory_``, ``Attributes``) VALUES ('Main', '{$([guid]::NewGuid().ToString().ToUpper())}', 'TARGETDIR', 0)"
    & $sql "INSERT INTO ``Feature`` (``Feature``, ``Title``, ``Level``, ``Attributes``) VALUES ('Main', '$name', 1, 0)"
    & $sql "INSERT INTO ``FeatureComponents`` (``Feature_``, ``Component_``) VALUES ('Main', 'Main')"
    & $sql "INSERT INTO ``Media`` (``DiskId``, ``LastSequence``) VALUES (1, 0)"
    $sequence = [ordered]@{ CostInitialize = 800; FileCost = 900; CostFinalize = 1000; InstallValidate = 1400; InstallInitialize = 1500; ProcessComponents = 1600
        RegisterProduct = 6100; PublishFeatures = 6300; PublishProduct = 6400; InstallFinalize = 6600 }
    foreach ($s in $sequence.GetEnumerator()) { & $sql "INSERT INTO ``InstallExecuteSequence`` (``Action``, ``Sequence``) VALUES ('$($s.Key)', $($s.Value))" }
    if ($Fail) {
        & $sql "INSERT INTO ``CustomAction`` (``Action``, ``Type``, ``Target``) VALUES ('NotSupported', 19, '$name needs a newer version of Windows.')"
        & $sql "INSERT INTO ``InstallExecuteSequence`` (``Action``, ``Condition``, ``Sequence``) VALUES ('NotSupported', 'NOT Installed', 1550)"
    }
    # Its summary: a 64-bit package for Windows Installer 2.0 and up, with its own package code.
    $si = $db.GetType().InvokeMember('SummaryInformation', 'GetProperty', $null, $db, @(20))
    $set = { param($id, $value) $si.GetType().InvokeMember('Property', 'SetProperty', $null, $si, @($id, $value)) | Out-Null }
    & $set 2 $name; & $set 3 $name; & $set 4 $maker; & $set 7 'x64;1033'
    & $set 9 "{$([guid]::NewGuid().ToString().ToUpper())}"; & $set 14 200; & $set 15 2
    & $call $si Persist | Out-Null
    & $call $db Commit | Out-Null
    # Until every object is let go of, Windows Installer keeps the file open, and msiexec
    # can't open it (1619).
    [Runtime.InteropServices.Marshal]::ReleaseComObject($si) | Out-Null
    [Runtime.InteropServices.Marshal]::ReleaseComObject($db) | Out-Null
    [Runtime.InteropServices.Marshal]::ReleaseComObject($installer) | Out-Null
    [GC]::Collect(); [GC]::WaitForPendingFinalizers()
    $Code
}

if (-not ('SampleProvider' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class SampleProvider {
    [StructLayout(LayoutKind.Sequential)]
    struct Descriptor { public ushort Id; public byte Version, Channel, Level, Opcode; public ushort Task; public ulong Keyword; }
    [DllImport("advapi32.dll")] static extern int EventRegister(ref Guid provider, IntPtr callback, IntPtr context, out long handle);
    [DllImport("advapi32.dll")] static extern int EventWriteTransfer(long handle, ref Descriptor d, IntPtr activity, IntPtr related, int count, IntPtr data);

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
}
'@
}

# A provider: its handle, and each event's descriptor and template from its manifest.
function Open-Provider([string]$Name) {
    $meta = Get-WinEvent -ListProvider $Name
    [xml]$decl = (wevtutil gp $Name /ge:true /f:xml) -join "`n"
    $p = @{ Name = $Name; Handle = [SampleProvider]::Open($meta.Id); Declared = @{}; Templates = @{} }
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
    # An event with no fields may have no template, or one with none in it.
    if ($template) { $data = @(([xml]$template).template.data | Where-Object { $_ }) }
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
    $failed = [SampleProvider]::Write($p.Handle, $Id, $version, [byte]$e.channel, [byte]$e.level, [byte]$e.opcode, [uint16]$e.task, [Convert]::ToUInt64($e.keywords, 16), $activityId, $fields)
    if ($failed -ne 0) { Note "$($p.Name) event $Id not written: error $failed" }
}

# Writes one event as a classic source logs it (a driver, through the I/O manager): values
# without names, as its message counts them (%1, %2…). $Id is the whole ID in the source's
# message table, severity bits and all: 0xC0040007 is disk's error 7, 0x80040099 its warning
# 153. A source with a manifest as well (the Service Control Manager) gets its data names
# from it, as when Windows writes them; give its binary data ($Data) when the manifest has
# some, or the event can't be read. $Type is the level, when the source logs one other than
# its ID's bits say (Error, Warning, Information).
function Write-ClassicEvent([string]$Source, [string]$Log, [int64]$Id, [string[]]$Values, [string]$Type, [byte[]]$Data) {
    $Id = $Id -band 0xFFFFFFFFL   # (0xC0040007 is a negative Int32 to Windows PowerShell)
    $type = if ($Type) { $Type } else { switch ($Id -shr 30) { 3 { 'Error' } 2 { 'Warning' } default { 'Information' } } }
    $instance = New-Object Diagnostics.EventInstance ([int64]$Id), 0, ([Diagnostics.EventLogEntryType]$type)
    $writer = New-Object Diagnostics.EventLog $Log
    $writer.Source = $Source
    try { $writer.WriteEvent($instance, $Data, [object[]]$Values) } catch { Note "$Source event $($Id -band 0xFFFF) not written: $($_.Exception.Message)" }
}

# Saves what this process wrote to some logs as one sample, $Out\$file: its events only, and
# of one provider only if one is named.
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
# Saves exactly these events (as Get-WinEvent gives them, from any logs) as one sample, by
# their record IDs: for a sample whose logs also hold what it didn't do, which a filter by
# time or process can't leave out.
function Save-Events([string]$file, $events) {
    $selects = foreach ($log in @($events | Group-Object LogName)) {
        $ids = @($log.Group | ForEach-Object RecordId)
        for ($i = 0; $i -lt $ids.Count; $i += 15) {
            $some = ($ids[$i..([Math]::Min($i + 14, $ids.Count - 1))] | ForEach-Object { "EventRecordID=$_" }) -join ' or '
            "<Select Path='$($log.Name)'>*[System[$some]]</Select>"
        }
    }
    $queryFile = Join-Path $env:TEMP 'sample-query.xml'
    Set-Content $queryFile ("<QueryList><Query Id='0'>" + ($selects -join '') + "</Query></QueryList>") -Encoding UTF8
    wevtutil epl $queryFile "$Out\$file" /sq:true /ow:true
    Note "${file}: $LASTEXITCODE, $(Count-Events "$Out\$file") events"
}
