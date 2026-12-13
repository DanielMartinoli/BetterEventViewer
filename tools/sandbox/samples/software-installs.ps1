<#
.SYNOPSIS
    The sample of the Software installs visualisation (software-installs.xml):
    software-installs.evtx. In Windows Sandbox only: sample-logs.ps1 runs it.
.DESCRIPTION
    Real Windows Installer events, of three made-up products it builds here with Windows
    Installer's own COM interface (packages with no files: a product registered and nothing
    else). Sample Reader is installed and repaired; Sample Agent's install fails, as its package
    says it must (an error custom action); Sample Legacy Tool is installed and removed.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$since = (Get-Date).ToUniversalTime().AddSeconds(-2).ToString('yyyy-MM-ddTHH:mm:ss.000Z')
New-Item -ItemType Directory -Force C:\Sample | Out-Null
$installer = New-Object -ComObject WindowsInstaller.Installer
function Call($o, [string]$method, [object[]]$a = @()) { $o.GetType().InvokeMember($method, 'InvokeMethod', $null, $o, $a) }

# A package with no files, for every user of the PC; with $Fail, one whose install stops with
# an error, as a package does when the PC doesn't meet what it needs.
function New-Package([string]$path, [string]$name, [string]$version, [string]$maker, [switch]$Fail) {
    Remove-Item $path -ErrorAction SilentlyContinue
    $db = Call $installer OpenDatabase @($path, 3)
    $sql = {
        param($q)
        $v = Call $db OpenView @($q); Call $v Execute | Out-Null; Call $v Close | Out-Null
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
    $properties = [ordered]@{
        ProductCode = "{$([guid]::NewGuid().ToString().ToUpper())}"; UpgradeCode = "{$([guid]::NewGuid().ToString().ToUpper())}"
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
        & $sql "INSERT INTO ``CustomAction`` (``Action``, ``Type``, ``Target``) VALUES ('NotSupported', 19, 'Sample Agent needs a newer version of Windows.')"
        & $sql "INSERT INTO ``InstallExecuteSequence`` (``Action``, ``Condition``, ``Sequence``) VALUES ('NotSupported', 'NOT Installed', 1550)"
    }
    # Its summary: a 64-bit package for Windows Installer 2.0 and up, with its own package code.
    $si = $db.GetType().InvokeMember('SummaryInformation', 'GetProperty', $null, $db, @(20))
    $set = { param($id, $value) $si.GetType().InvokeMember('Property', 'SetProperty', $null, $si, @($id, $value)) | Out-Null }
    & $set 2 $name; & $set 3 $name; & $set 4 $maker; & $set 7 'x64;1033'
    & $set 9 "{$([guid]::NewGuid().ToString().ToUpper())}"; & $set 14 200; & $set 15 2
    Call $si Persist | Out-Null
    Call $db Commit | Out-Null
    # Until every object is let go of, Windows Installer keeps the file open, and msiexec
    # can't open it (1619).
    [Runtime.InteropServices.Marshal]::ReleaseComObject($si) | Out-Null
    [Runtime.InteropServices.Marshal]::ReleaseComObject($db) | Out-Null
    [GC]::Collect(); [GC]::WaitForPendingFinalizers()
    $properties.ProductCode
}

function Msiexec([string]$what) {
    $p = Start-Process msiexec.exe -ArgumentList "$what /qn /norestart" -Wait -PassThru
    Note "msiexec $what : $($p.ExitCode)"
    Start-Sleep -Seconds 2
}

$reader = New-Package C:\Sample\SampleReader.msi 'Sample Reader' '2.4.0' 'Sample Software'
$agent = New-Package C:\Sample\SampleAgent.msi 'Sample Agent' '7.1.2' 'Sample Systems' -Fail
$legacy = New-Package C:\Sample\SampleLegacy.msi 'Sample Legacy Tool' '1.0.3' 'Sample Software'
Msiexec '/i C:\Sample\SampleReader.msi'
Msiexec '/i C:\Sample\SampleAgent.msi'
Msiexec '/i C:\Sample\SampleLegacy.msi'
Msiexec "/fa $reader"
Msiexec "/x $legacy"

Start-Sleep -Seconds 3
$file = "$Out\software-installs.evtx"
wevtutil epl Application $file "/q:*[System[Provider[@Name='MsiInstaller'] and TimeCreated[@SystemTime>='$since']]]" /ow:true
Note "software-installs.evtx: $LASTEXITCODE, $(Count-Events $file) events"
Get-WinEvent -Path $file -Oldest -ErrorAction SilentlyContinue | ForEach-Object { Note "  $($_.Id) $(($_.Message -split "`r?`n")[0])" }
