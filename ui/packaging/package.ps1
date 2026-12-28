<#
.SYNOPSIS
    Builds BetterEventViewer as an MSIX package: a Dev build to try on this PC (the default), or
    the bundle for the Microsoft Store (-Store).

.DESCRIPTION
    A Dev build is what you run after changing the app, to try it installed:

      .\package.ps1 -Register

    It builds the release executable for this PC's architecture only, lays out the package
    folder (target\msix\<architecture>\layout) and, with -Register, installs that folder for the
    current user. It runs no tests and packs nothing, so it is quick. The Dev package has its own
    identity (Name "BetterEventViewer", not the Store's) and is called "BetterEventViewer Dev" in
    Start, so it installs beside the app from the Microsoft Store.

    The Store release is built only when asked for, with -Store: the tests, both architectures,
    the Store identity (from store-identity.json) and one bundle for Partner Center in
    dist\store. See docs/STORE.md.

    What every build does:

      1. Builds the release executable.
      2. Lays out each architecture's package: the app, its logos, and the Windows App SDK
         runtime it uses (WinUI 3, Foundation, InteractiveExperiences, DWriteCore, and AI for the on-device language model). The runtime
         is part of the package, so installing it needs nothing else.
      3. Writes the package manifest (with the runtime's activatable classes) and resources.pri
         (the logos, the manifest's texts, and the runtime's XAML resources).

    -Store and -Bundle then pack each architecture with makeappx and bundle them.

    The tools and the runtime come from the NuGet cache (%USERPROFILE%\.nuget\packages, or
    NUGET_PACKAGES) when they are there, and are downloaded from nuget.org otherwise.

    A bundle is unsigned. Windows installs a package that contains an app only when it is
    signed with a certificate the computer trusts (the -AllowUnsigned route is only for packages
    without an app), so to install a Dev bundle, sign it with signtool using a certificate whose
    subject is -Publisher. -Register needs no signing: Windows installs a package folder with
    Developer Mode on (Settings > System > For developers). The Store bundle stays unsigned:
    Partner Center takes it as it is, and the Store signs it when it publishes it.

.PARAMETER Architectures
    The architectures to build. Default: this PC's own for a Dev build; x64 and arm64 for
    -Store. Both are built with the MSVC toolchain, on either kind of PC: each needs Visual
    Studio's MSVC build tools for it (x64/x86, ARM64); rust-toolchain.toml installs both Rust
    targets.

.PARAMETER Version
    The package version (four numbers). Default: the version in Cargo.toml, with .0 added.

.PARAMETER Register
    After building, installs the Dev package folder for the current user (replacing an installed
    Dev copy; the Store's app is a different package and stays), as Visual Studio does when
    debugging a packaged app. Needs Developer Mode. A build made while a Dev copy is registered
    from this folder registers the new one too, with or without -Register.

.PARAMETER Bundle
    Also packs the Dev build: dist\BetterEventViewer-Dev_<version>_<architectures>.msixbundle,
    for the sandbox tests (tools\tests\run-tests.ps1 -Sandbox) or to sign and install on another PC.

.PARAMETER Store
    Builds the bundle to upload to Partner Center: x64 and arm64, after running the tests. The
    identity (Name, Publisher, PublisherDisplayName) comes from store-identity.json, the
    version's last number must be 0 (the Store's own), and the bundle goes to dist\store.

.PARAMETER SkipTests
    With -Store: skips the tests before building. (A Dev build runs none: build.ps1 -Check does.)

.EXAMPLE
    .\package.ps1 -Register
.EXAMPLE
    .\package.ps1 -Bundle
.EXAMPLE
    .\package.ps1 -Bundle -Architectures x64, arm64
.EXAMPLE
    .\package.ps1 -Store
#>
[CmdletBinding()]
param(
    [ValidateSet('x64', 'arm64')]
    [string[]]$Architectures,
    [string]$Version,
    [string]$Name = 'BetterEventViewer',
    # The subject of the certificate a Dev bundle will be signed with.
    [string]$Publisher = 'CN=BetterEventViewer',
    [string]$PublisherDisplayName = 'Daniel Martinoli',
    [string]$OutDir,
    [switch]$SkipTests,
    [switch]$Register,
    [switch]$Bundle,
    [switch]$Store
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 3.0

# Started from a 32-bit program (MSBuild.exe, building the Package project), PowerShell is 32-bit
# too: it reads the 32-bit registry (no Developer Mode there) and an Arm PC looks like x86. Run
# again in this PC's own PowerShell, with the same parameters.
if (-not [Environment]::Is64BitProcess -and [Environment]::Is64BitOperatingSystem) {
    $line = "& '$($PSCommandPath -replace "'", "''")'"
    foreach ($k in $PSBoundParameters.Keys) {
        $v = $PSBoundParameters[$k]
        if ($v -is [System.Management.Automation.SwitchParameter]) {
            if ($v) { $line += " -$k" }
        } else {
            $values = (@($v) | ForEach-Object { "'" + ("$_" -replace "'", "''") + "'" }) -join ','
            $line += " -$k $values"
        }
    }
    $native = Join-Path $env:SystemRoot 'Sysnative\WindowsPowerShell\v1.0\powershell.exe'
    # (Not -EncodedCommand, which makes it write its errors as XML. A " in the command line
    # reaches it as \".)
    & $native -NoProfile -ExecutionPolicy Bypass -Command ($line -replace '"', '\"')
    exit $LASTEXITCODE
}
Add-Type -AssemblyName System.IO.Compression.FileSystem

# The Windows App SDK components the app uses, at the versions of Windows App SDK 2.7.2
# (the Microsoft.WindowsAppSDK package's dependencies). The AI component is for the on-device
# language model of AI insights (ui/src/ai.rs). ML, Search and Widgets are not used.
$WindowsAppSdk = [ordered]@{
    'Microsoft.WindowsAppSDK.Foundation'             = '2.7.2'
    'Microsoft.WindowsAppSDK.WinUI'                  = '2.7.2'
    'Microsoft.WindowsAppSDK.InteractiveExperiences' = '2.7.2'
    'Microsoft.WindowsAppSDK.DWrite'                 = '2.7.2'
    'Microsoft.WindowsAppSDK.AI'                     = '2.7.2'
}
# makeappx and makepri.
$BuildTools = @{ Id = 'Microsoft.Windows.SDK.BuildTools'; Version = '10.0.28000.3231' }
# Runtime files a self-contained app leaves out: the push notification proxy needs the
# Windows App SDK's Singleton package, and the deployment agent installs framework packages.
$Excluded = @('PushNotificationsLongRunningTask.ProxyStub.dll', 'DeploymentAgent.exe')
# Always named, so a build does not depend on which kind of PC runs it (rust-toolchain.toml
# installs both).
$RustTargets = @{ x64 = 'x86_64-pc-windows-msvc'; arm64 = 'aarch64-pc-windows-msvc' }

# (Windows PowerShell does not set $PSScriptRoot for parameter defaults.)
$packaging = $PSScriptRoot
$ui = Split-Path $packaging -Parent
$repo = Split-Path $ui -Parent
if (-not $OutDir) { $OutDir = Join-Path $repo 'dist' }
# Working files. The Store build has its own folder, so it leaves a registered Dev package's
# files alone.
$cache = Join-Path $repo 'target\msix'
$work = if ($Store) { Join-Path $cache 'store' } else { $cache }
$started = Get-Date
. (Join-Path $repo 'tools\build\msvc.ps1')

function Step([string]$text) { Write-Host "==> $text" -ForegroundColor Cyan }

# Runs a tool; shows its output only when it fails.
function Invoke-Tool([string]$exe, [string[]]$arguments) {
    # (A tool's error output is not a PowerShell error here: the exit code says how it went.)
    $ErrorActionPreference = 'Continue'
    $output = & $exe @arguments 2>&1 | ForEach-Object { "$_" -replace '\x00', '' }
    if ($LASTEXITCODE -ne 0) {
        $output | ForEach-Object { Write-Host $_ }
        throw "$(Split-Path $exe -Leaf) failed (exit code $LASTEXITCODE)"
    }
}

# A NuGet package's folder: from the NuGet cache, or downloaded from nuget.org into target\msix.
function Get-NuGetPackage([string]$id, [string]$version) {
    $lower = $id.ToLowerInvariant()
    $cache = if ($env:NUGET_PACKAGES) { $env:NUGET_PACKAGES } else { Join-Path $env:USERPROFILE '.nuget\packages' }
    $dir = Join-Path $cache "$lower\$version"
    if (Test-Path (Join-Path $dir '*.nuspec')) { return $dir }
    $dir = Join-Path $cache "nuget\$lower\$version"
    if (Test-Path (Join-Path $dir '*.nuspec')) { return $dir }
    $url = "https://api.nuget.org/v3-flatcontainer/$lower/$version/$lower.$version.nupkg"
    Write-Host "    downloading $id $version from nuget.org"
    $file = Join-Path $cache "nuget\$lower.$version.nupkg"
    New-Item -ItemType Directory -Force -Path (Split-Path $file) | Out-Null
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    Invoke-WebRequest -Uri $url -OutFile $file -UseBasicParsing
    [System.IO.Compression.ZipFile]::ExtractToDirectory($file, $dir)
    Remove-Item $file
    $dir
}

function Find-Tool([string]$name) {
    $hostArch = Get-HostArch
    $dir = Get-NuGetPackage $BuildTools.Id $BuildTools.Version
    $tool = Get-ChildItem (Join-Path $dir 'bin') -Recurse -Filter $name | Where-Object { $_.Directory.Name -eq $hostArch } | Select-Object -First 1
    if (-not $tool) { throw "$name not found in $dir" }
    $tool.FullName
}

# Runs a script block in the repository, where rustup reads rust-toolchain.toml.
function Invoke-InRepo([scriptblock]$block) {
    Push-Location $repo
    try { & $block } finally { Pop-Location }
}

function Invoke-Cargo([string]$dir, [string[]]$arguments) {
    Push-Location $dir
    try {
        & cargo @arguments
        if ($LASTEXITCODE -ne 0) { throw "cargo $($arguments -join ' ') failed in $dir" }
    } finally { Pop-Location }
}

# Empties a folder, creating it if needed.
function Reset-Directory([string]$path) {
    if (Test-Path $path) { Remove-Item $path -Recurse -Force }
    New-Item -ItemType Directory -Force -Path $path | Out-Null
}

# Copies a folder's files into $to, keeping subfolders, except the excluded file names.
function Copy-Payload([string]$from, [string]$to) {
    Get-ChildItem $from -Recurse -File | Where-Object { $Excluded -notcontains $_.Name } | ForEach-Object {
        $target = Join-Path $to $_.FullName.Substring($from.Length).TrimStart('\')
        New-Item -ItemType Directory -Force -Path (Split-Path $target) | Out-Null
        Copy-Item $_.FullName $target -Force
    }
}

# True when a path is a folder or in it.
function Test-Under([string]$path, [string]$folder) {
    $path -and ($path.TrimEnd('\') + '\').StartsWith($folder.TrimEnd('\') + '\', [StringComparison]::OrdinalIgnoreCase)
}

# ---------------------------------------------------------------------------------------------
# Version, what to build, tools, runtime
# ---------------------------------------------------------------------------------------------

if (-not $Version) {
    $line = Select-String -Path (Join-Path $repo 'Cargo.toml') -Pattern '^\s*version\s*=\s*"([0-9.]+)"' | Select-Object -First 1
    $Version = $line.Matches[0].Groups[1].Value
    while (($Version.Split('.')).Count -lt 4) { $Version += '.0' }
}
if ($Version -notmatch '^\d+\.\d+\.\d+\.\d+$') { throw "The version must be four numbers (got $Version)" }
if ($Store) {
    if ($Register) { throw '-Store builds the bundle for Partner Center; build without -Store to register a Dev copy.' }
    # The fourth number is the Store's: a submitted package has 0 there.
    if ($Version.Split('.')[3] -ne '0') { throw "A Store package's version ends in .0 (got $Version)" }
    if ($Version.Split('.')[0] -eq '0') { throw "A Store package's version cannot start with 0 (got $Version)" }
    $identityFile = Join-Path $packaging 'store-identity.json'
    $identity = Get-Content $identityFile -Raw -Encoding UTF8 | ConvertFrom-Json
    foreach ($k in 'Name', 'Publisher', 'PublisherDisplayName') {
        if (-not $identity.$k) { throw "store-identity.json has no ${k}: copy it from Partner Center (Product management > Product identity)." }
    }
    if ($identity.Publisher -notmatch '^CN=') { throw "store-identity.json: Publisher is the full subject from Partner Center (CN=...)." }
    $Name = $identity.Name
    $Publisher = $identity.Publisher
    $PublisherDisplayName = $identity.PublisherDisplayName
    if (-not $PSBoundParameters.ContainsKey('OutDir')) { $OutDir = Join-Path $OutDir 'store' }
    # The name the Store has reserved; both kinds of PC, in one bundle.
    $DisplayName = 'BetterEventViewer'
    if (-not $Architectures) { $Architectures = @('x64', 'arm64') }
    $Bundle = $true
} else {
    # What Start shows, so the Dev build is not taken for the Store's app beside it.
    $DisplayName = 'BetterEventViewer Dev'
    if (-not $Architectures) { $Architectures = @(Get-HostArch) }
}
# (Lower case, as the manifest needs: Visual Studio passes its platform, ARM64.)
$archList = @($Architectures | ForEach-Object { $_.ToLowerInvariant() } | Sort-Object -Unique)
$kind = if ($Store) { 'Store release' } else { 'Dev build' }
Write-Host "BetterEventViewer $Version, $kind for $($archList -join ', ')" -ForegroundColor White

# A Dev copy that is installed now. One registered from this build's folder runs from the files
# this build replaces: it is removed before they are (keeping its data: settings, custom views)
# and the new build is registered in its place, so it is never left without its files.
$replaced = @()
$inPlace = @()
if (-not $Store) {
    if ($PSVersionTable.PSEdition -eq 'Core' -and -not (Get-Command Add-AppxPackage -ErrorAction SilentlyContinue)) {
        Import-Module Appx -UseWindowsPowerShell -WarningAction SilentlyContinue
    }
    $replaced = @(Get-AppxPackage -Name $Name -ErrorAction SilentlyContinue)
    $inPlace = @($replaced | Where-Object { Test-Under $_.InstallLocation $work })
    if ($inPlace -and -not $Register) {
        Write-Host '    The Dev package is registered from this folder: the new build will be registered too.'
        $Register = $true
    }
    if (-not $Register) { $replaced = @() }
    if ($Register) {
        $devMode = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock' -ErrorAction SilentlyContinue
        if (-not $devMode -or -not ($devMode.PSObject.Properties.Name -contains 'AllowDevelopmentWithoutDevLicense') -or $devMode.AllowDevelopmentWithoutDevLicense -ne 1) {
            throw 'Registering an unsigned package folder needs Developer Mode (Settings > System > For developers).'
        }
        # The package registered: this PC's own architecture; x64 also runs on an Arm PC
        # (emulated), arm64 not on an x64 one.
        $runArch = if ((Get-HostArch) -eq 'arm64' -and $archList -contains 'arm64') { 'arm64' }
        elseif ($archList -contains 'x64') { 'x64' }
        else {
            $why = if ($inPlace) { ' (the Dev package registered from this folder would be replaced by it)' } else { '' }
            throw "This PC cannot run the arm64 package, so it cannot be registered$why. Build x64 too: -Architectures x64, arm64."
        }
        # Checked before building: removing a package ends the app, and someone may be using it.
        $running = @(Get-Process BetterEventViewer -ErrorAction SilentlyContinue)
        foreach ($p in $replaced) {
            if ($running | Where-Object { Test-Under $_.Path $p.InstallLocation }) {
                throw "BetterEventViewer is running from the installed Dev package ($($p.InstallLocation)). Close it, then build again."
            }
        }
    }
}

Step 'Tools and Windows App SDK runtime'
$makeappx = Find-Tool 'makeappx.exe'
$makepri = Find-Tool 'makepri.exe'
$components = foreach ($id in $WindowsAppSdk.Keys) {
    [pscustomobject]@{ Id = $id; Dir = (Get-NuGetPackage $id $WindowsAppSdk[$id]) }
}
Write-Host "    makeappx: $makeappx"
$components | ForEach-Object { Write-Host "    $($_.Id) $($WindowsAppSdk[$_.Id])" }

if (-not (Test-Path (Join-Path $packaging 'Assets\Square44x44Logo.scale-100.png')) -or -not (Test-Path (Join-Path $packaging 'app.ico'))) {
    Step 'Icons'
    & (Join-Path $packaging 'make-assets.ps1')
}

# ---------------------------------------------------------------------------------------------
# Build
# ---------------------------------------------------------------------------------------------

Add-CargoToPath
Assert-Msvc $archList
if ($Store -and -not $SkipTests) {
    Step 'Tests'
    Invoke-Cargo $repo @('test', '--workspace', '--quiet')
}

$exes = @{}
foreach ($arch in $archList) {
    Step "Build ($arch)"
    $target = $RustTargets[$arch]
    $installed = Invoke-InRepo { & rustup target list --installed }
    if ($installed -notcontains $target) {
        throw "Building for $arch needs the Rust target $target. Add it with: rustup target add $target"
    }
    Invoke-Cargo $repo @('build', '--release', '--target', $target)
    $exes[$arch] = Join-Path $repo "target\$target\release\BetterEventViewer.exe"
}

# ---------------------------------------------------------------------------------------------
# Package each architecture
# ---------------------------------------------------------------------------------------------

$languages = @(Get-ChildItem (Join-Path $ui 'Strings') -Directory | Where-Object { Test-Path (Join-Path $_.FullName 'Resources.resw') } |
    ForEach-Object { $_.Name } | Sort-Object { if ($_ -eq 'en-US') { 0 } else { 1 } }, { $_ })
$msixDir = Join-Path $work 'packages'
if ($Bundle) { Reset-Directory $msixDir }
$ns = 'http://schemas.microsoft.com/appx/manifest/foundation/windows10'

foreach ($p in $inPlace) {
    Write-Host "    removing the registered Dev package $($p.PackageFullName)"
    Remove-AppxPackage -Package $p.PackageFullName -PreserveApplicationData
}

foreach ($arch in $archList) {
    Step "Layout ($arch)"
    $layout = Join-Path $work "$arch\layout"
    Reset-Directory $layout

    Copy-Item $exes[$arch] $layout
    Copy-Payload (Join-Path $packaging 'Assets') (Join-Path $layout 'Assets')
    # The licenses travel with the package: the app's own, the third-party notices, and
    # Microsoft's terms and notices for the runtime files (the same text in every component).
    Copy-Item (Join-Path $repo 'LICENSE') (Join-Path $layout 'LICENSE.txt')
    Copy-Item (Join-Path $repo 'THIRD-PARTY-NOTICES.md') (Join-Path $layout 'THIRD-PARTY-NOTICES.txt')
    $winui = $components | Where-Object { $_.Id -eq 'Microsoft.WindowsAppSDK.WinUI' }
    Copy-Item (Join-Path $winui.Dir 'license.txt') (Join-Path $layout 'WindowsAppSDK-LICENSE.txt')
    Copy-Item (Join-Path $winui.Dir 'NOTICE.txt') (Join-Path $layout 'WindowsAppSDK-NOTICE.txt')
    foreach ($c in $components) {
        $native = Join-Path $c.Dir "runtimes-framework\win-$arch\native"
        if (-not (Test-Path $native)) { throw "$($c.Id) has no files for $arch" }
        Copy-Payload $native $layout
        foreach ($meta in (Join-Path $c.Dir 'metadata'), (Join-Path $c.Dir 'metadata\10.0.18362.0')) {
            if (Test-Path $meta) { Get-ChildItem $meta -Filter *.winmd -File | Copy-Item -Destination $layout -Force }
        }
    }

    Step "Manifest ($arch)"
    $text = Get-Content (Join-Path $packaging 'AppxManifest.xml') -Raw -Encoding UTF8
    $values = @{ Name = $Name; DisplayName = $DisplayName; Publisher = $Publisher; PublisherDisplayName = $PublisherDisplayName; Version = $Version; Architecture = $arch }
    foreach ($k in $values.Keys) { $text = $text.Replace("{{$k}}", [System.Security.SecurityElement]::Escape($values[$k])) }
    $manifest = New-Object System.Xml.XmlDocument
    $manifest.PreserveWhitespace = $false
    $manifest.LoadXml($text)
    $m = New-Object System.Xml.XmlNamespaceManager $manifest.NameTable
    $m.AddNamespace('m', $ns)
    $resources = $manifest.SelectSingleNode('/m:Package/m:Resources', $m)
    foreach ($lang in $languages) {
        $r = $manifest.CreateElement('Resource', $ns)
        $r.SetAttribute('Language', $lang)
        [void]$resources.AppendChild($r)
    }
    # The runtime's classes, from each component's manifest fragment. Classes in files the
    # package does not have (WebView2, the excluded proxy) are left out.
    $extensions = $manifest.CreateElement('Extensions', $ns)
    $classes = 0
    foreach ($c in $components) {
        $fragmentFile = Join-Path $c.Dir 'runtimes-framework\package.appxfragment'
        if (-not (Test-Path $fragmentFile)) { continue }
        $fragment = New-Object System.Xml.XmlDocument
        $fragment.Load($fragmentFile)
        $f = New-Object System.Xml.XmlNamespaceManager $fragment.NameTable
        $f.AddNamespace('m', $ns)
        foreach ($ext in $fragment.SelectNodes('/m:Fragment/m:Extensions/m:Extension', $f)) {
            $path = $ext.SelectSingleNode('.//m:Path', $f)
            if (-not $path -or -not (Test-Path (Join-Path $layout $path.InnerText))) { continue }
            [void]$extensions.AppendChild($manifest.ImportNode($ext, $true))
            $classes += $ext.SelectNodes('.//m:ActivatableClass', $f).Count
        }
    }
    [void]$manifest.DocumentElement.AppendChild($extensions)
    $settings = New-Object System.Xml.XmlWriterSettings
    $settings.Indent = $true
    $settings.Encoding = New-Object System.Text.UTF8Encoding $false
    $writer = [System.Xml.XmlWriter]::Create((Join-Path $layout 'AppxManifest.xml'), $settings)
    $manifest.Save($writer)
    $writer.Dispose()
    Write-Host "    $classes activatable classes, languages: $($languages -join ', ')"

    Step "Resources ($arch)"
    # Indexed from a separate folder, so only these become resources: the logos, the strings
    # (for the manifest's ms-resource: texts) and the runtime's own resource files, merged.
    $priRoot = Join-Path $work "$arch\pri"
    Reset-Directory $priRoot
    Copy-Payload (Join-Path $packaging 'Assets') (Join-Path $priRoot 'Assets')
    foreach ($lang in $languages) {
        $to = Join-Path $priRoot "Strings\$lang"
        New-Item -ItemType Directory -Force -Path $to | Out-Null
        Copy-Item (Join-Path $ui "Strings\$lang\Resources.resw") $to
    }
    Get-ChildItem $layout -Filter *.pri -File | Copy-Item -Destination $priRoot
    $config = Join-Path $work "$arch\priconfig.xml"
    Invoke-Tool $makepri @('createconfig', '/cf', $config, '/dq', $languages[0], '/pv', '10.0.0', '/o')
    # One package with every scale and language (no separate resource packages).
    $pc = New-Object System.Xml.XmlDocument
    $pc.Load($config)
    foreach ($node in @($pc.SelectNodes('/resources/packaging'))) { [void]$node.ParentNode.RemoveChild($node) }
    # Keys keep their dots (app.title and app.title.tip are separate strings, not a tree).
    foreach ($node in @($pc.SelectNodes('//indexer-config[@type="RESW" or @type="resw"]'))) { $node.SetAttribute('convertDotsToSlashes', 'false') }
    $pc.Save($config)
    Invoke-Tool $makepri @('new', '/pr', $priRoot, '/cf', $config, '/mn', (Join-Path $layout 'AppxManifest.xml'), '/of', (Join-Path $layout 'resources.pri'), '/o')

    if (-not $Bundle) { continue }
    Step "Pack ($arch)"
    $msix = Join-Path $msixDir "${Name}_${Version}_$arch.msix"
    Invoke-Tool $makeappx @('pack', '/d', $layout, '/p', $msix, '/o')
    Write-Host ("    {0} ({1:N1} MB)" -f (Split-Path $msix -Leaf), ((Get-Item $msix).Length / 1MB))
}

# ---------------------------------------------------------------------------------------------
# Bundle, register
# ---------------------------------------------------------------------------------------------

$made = Join-Path $work "$($archList[0])\layout"
$size = $null
if ($Bundle) {
    Step 'Bundle'
    New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
    # (A Dev bundle says so in its name; its packages have the Name a registered copy has.)
    $file = if ($Store) { $Name } else { "$Name-Dev" }
    $made = Join-Path $OutDir "${file}_${Version}_$($archList -join '_').msixbundle"
    Invoke-Tool $makeappx @('bundle', '/d', $msixDir, '/p', $made, '/bv', $Version, '/o')
    $size = (Get-Item $made).Length / 1MB
}

if ($Register) {
    Step 'Register'
    Get-AppxPackage -Name $Name | ForEach-Object {
        Write-Host "    removing $($_.PackageFullName)"
        # A copy registered from a build folder (this one or another) keeps its data; an
        # installed one cannot.
        if ($_.IsDevelopmentMode) {
            Remove-AppxPackage -Package $_.PackageFullName -PreserveApplicationData
        } else {
            Remove-AppxPackage -Package $_.PackageFullName
        }
    }
    Add-AppxPackage -Register (Join-Path $work "$runArch\layout\AppxManifest.xml")
    Write-Host "    registered $((Get-AppxPackage -Name $Name).PackageFullName). Start `"$DisplayName`" from Start, or run: BetterEventViewer"
}

Write-Host ''
$seconds = ((Get-Date) - $started).TotalSeconds
if ($Bundle) {
    Write-Host ("Done in {0:N0} s: {1} ({2:N1} MB)" -f $seconds, $made, $size) -ForegroundColor Green
} else {
    Write-Host ("Done in {0:N0} s: {1}" -f $seconds, $made) -ForegroundColor Green
}
if ($Store) {
    Write-Host "Upload it in Partner Center (the app's submission > Packages). The Store signs it; see docs/STORE.md."
} elseif ($Bundle) {
    Write-Host 'The Dev bundle is unsigned: sign it (signtool) to install it, or test it in a sandbox (tools\tests\run-tests.ps1 -Sandbox -NoBuild).'
} elseif (-not $Register) {
    Write-Host 'The Dev package folder is not installed: run again with -Register (needs Developer Mode).'
}
