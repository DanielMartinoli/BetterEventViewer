<#
.SYNOPSIS
    Builds BetterEventViewer and packs it as an MSIX bundle, for testing or for the Microsoft Store.

.DESCRIPTION
    One step from source to an installable bundle:

      1. Builds the release executable (after running the engine and app tests).
      2. Lays out each architecture's package: the app, its logos, and the Windows App SDK
         runtime it uses (WinUI 3, Foundation, InteractiveExperiences, DWriteCore). The runtime
         is part of the package, so installing the bundle needs nothing else.
      3. Writes the package manifest (with the runtime's activatable classes) and resources.pri
         (the logos, the manifest's texts, and the runtime's XAML resources).
      4. Packs each architecture with makeappx and bundles them.

    The tools and the runtime come from the NuGet cache (%USERPROFILE%\.nuget\packages, or
    NUGET_PACKAGES) when they are there, and are downloaded from nuget.org otherwise.

    Output: dist\BetterEventViewer_<version>_<architectures>.msixbundle at the repository root.
    Working files: target\msix\.

    The bundle is unsigned. Windows installs a package that contains an app only when it is
    signed with a certificate the computer trusts (the -AllowUnsigned route is only for packages
    without an app), so to install the bundle, sign it with signtool using a certificate whose
    subject is -Publisher. Until then, -Register installs the built package folder for testing,
    which Windows allows with Developer Mode on (Settings > System > For developers).

    For the Microsoft Store, -Store builds the bundle with the app's Store identity instead (from
    store-identity.json). It stays unsigned: Partner Center takes it as it is, and the Store signs
    it when it publishes it. See docs/STORE.md.

.PARAMETER Architectures
    The architectures to build and bundle. Default: x64, or x64 and arm64 with -Store. x64 is
    built with the project's GNU toolchain. arm64 is cross-compiled with llvm-mingw
    (winget install MartinStorsjo.LLVM-MinGW.UCRT) and the Rust target
    aarch64-pc-windows-gnullvm (rustup target add aarch64-pc-windows-gnullvm).

.PARAMETER Version
    The package version (four numbers). Default: the version in ui\Cargo.toml, with .0 added.

.PARAMETER Register
    After building, installs the package folder for the current user (replacing an installed
    copy), as Visual Studio does when debugging a packaged app. Needs Developer Mode.

.PARAMETER Store
    Builds the bundle to upload to Partner Center: the identity (Name, Publisher,
    PublisherDisplayName) comes from store-identity.json, the version's last number must be 0
    (the Store's own), and the bundle goes to dist\store.

.EXAMPLE
    .\package.ps1
.EXAMPLE
    .\package.ps1 -Register
.EXAMPLE
    .\package.ps1 -Version 0.2.0.0 -SkipTests
.EXAMPLE
    .\package.ps1 -Store
.EXAMPLE
    .\package.ps1 -Architectures x64, arm64 -SkipTests
#>
[CmdletBinding()]
param(
    [ValidateSet('x64', 'arm64')]
    [string[]]$Architectures = @('x64'),
    [string]$Version,
    [string]$Name = 'BetterEventViewer',
    # The subject of the certificate the bundle will be signed with.
    [string]$Publisher = 'CN=BetterEventViewer',
    [string]$PublisherDisplayName = 'Daniel Martinoli',
    [string]$OutDir,
    [switch]$SkipTests,
    [switch]$Register,
    [switch]$Store
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 3.0
Add-Type -AssemblyName System.IO.Compression.FileSystem

# The Windows App SDK components the app uses, at the versions of Windows App SDK 2.5.1
# (the Microsoft.WindowsAppSDK package's dependencies). AI, ML, Search and Widgets are not used.
$WindowsAppSdk = [ordered]@{
    'Microsoft.WindowsAppSDK.Foundation'             = '2.3.12'
    'Microsoft.WindowsAppSDK.WinUI'                  = '2.3.9'
    'Microsoft.WindowsAppSDK.InteractiveExperiences' = '2.1.9'
    'Microsoft.WindowsAppSDK.DWrite'                 = '2.1.0'
}
# makeappx and makepri.
$BuildTools = @{ Id = 'Microsoft.Windows.SDK.BuildTools'; Version = '10.0.26100.4654' }
# Runtime files a self-contained app leaves out: the push notification proxy needs the
# Windows App SDK's Singleton package, and the deployment agent installs framework packages.
$Excluded = @('PushNotificationsLongRunningTask.ProxyStub.dll', 'DeploymentAgent.exe')
$RustTargets = @{ x64 = $null; arm64 = 'aarch64-pc-windows-gnullvm' }

# (Windows PowerShell does not set $PSScriptRoot for parameter defaults.)
$packaging = $PSScriptRoot
$ui = Split-Path $packaging -Parent
$repo = Split-Path $ui -Parent
if (-not $OutDir) { $OutDir = Join-Path $repo 'dist' }
$work = Join-Path $repo 'target\msix'
$started = Get-Date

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

# A NuGet package's folder: from the NuGet cache, or downloaded from nuget.org into $work.
function Get-NuGetPackage([string]$id, [string]$version) {
    $lower = $id.ToLowerInvariant()
    $cache = if ($env:NUGET_PACKAGES) { $env:NUGET_PACKAGES } else { Join-Path $env:USERPROFILE '.nuget\packages' }
    $dir = Join-Path $cache "$lower\$version"
    if (Test-Path (Join-Path $dir '*.nuspec')) { return $dir }
    $dir = Join-Path $work "nuget\$lower\$version"
    if (Test-Path (Join-Path $dir '*.nuspec')) { return $dir }
    $url = "https://api.nuget.org/v3-flatcontainer/$lower/$version/$lower.$version.nupkg"
    Write-Host "    downloading $id $version from nuget.org"
    $file = Join-Path $work "nuget\$lower.$version.nupkg"
    New-Item -ItemType Directory -Force -Path (Split-Path $file) | Out-Null
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    Invoke-WebRequest -Uri $url -OutFile $file -UseBasicParsing
    [System.IO.Compression.ZipFile]::ExtractToDirectory($file, $dir)
    Remove-Item $file
    $dir
}

function Find-Tool([string]$name) {
    $hostArch = if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') { 'arm64' } else { 'x64' }
    $dir = Get-NuGetPackage $BuildTools.Id $BuildTools.Version
    $tool = Get-ChildItem (Join-Path $dir 'bin') -Recurse -Filter $name | Where-Object { $_.Directory.Name -eq $hostArch } | Select-Object -First 1
    if (-not $tool) { throw "$name not found in $dir" }
    $tool.FullName
}

# Puts the Rust toolchain and MinGW-w64 binutils on PATH, as build.ps1 does, and for arm64
# llvm-mingw too.
function Initialize-Toolchain([string[]]$archs) {
    $packages = Join-Path $env:LOCALAPPDATA 'Microsoft\WinGet\Packages'
    $cargoBin = Join-Path $env:USERPROFILE '.cargo\bin'
    $mingw = Get-ChildItem $packages -Directory -Filter 'BrechtSanders.WinLibs*' -ErrorAction SilentlyContinue |
        ForEach-Object { Join-Path $_.FullName 'mingw64\bin' } | Where-Object { Test-Path (Join-Path $_ 'dlltool.exe') } | Select-Object -First 1
    $env:PATH = ((@($cargoBin, $mingw) | Where-Object { $_ }) -join ';') + ';' + $env:PATH
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { throw 'cargo not found. Install Rust with rustup.' }
    if (-not (Get-Command dlltool -ErrorAction SilentlyContinue)) {
        throw 'MinGW-w64 binutils not found. Install them with: winget install BrechtSanders.WinLibs.POSIX.UCRT'
    }
    if ($archs -contains 'arm64') {
        # Last on PATH: llvm-mingw also has unprefixed gcc, dlltool and windres, which must not
        # replace MinGW-w64's for the x64 build. The arm64 build uses its prefixed tools.
        $llvm = Get-ChildItem $packages -Directory -Filter 'MartinStorsjo.LLVM-MinGW*' -ErrorAction SilentlyContinue |
            Get-ChildItem -Directory -Filter 'llvm-mingw-*' | ForEach-Object { Join-Path $_.FullName 'bin' } |
            Where-Object { Test-Path (Join-Path $_ 'aarch64-w64-mingw32-clang.exe') } | Select-Object -First 1
        if ($llvm) { $env:PATH += ";$llvm" }
        if (-not (Get-Command aarch64-w64-mingw32-clang -ErrorAction SilentlyContinue)) {
            throw 'llvm-mingw not found (it builds arm64). Install it with: winget install MartinStorsjo.LLVM-MinGW.UCRT'
        }
    }
}

function Invoke-Cargo([string]$dir, [string[]]$arguments) {
    Push-Location $dir
    try {
        & cargo @arguments
        if ($LASTEXITCODE -ne 0) { throw "cargo $($arguments -join ' ') failed in $dir" }
    } finally { Pop-Location }
}

# Copies a folder's files into $to, keeping subfolders, except the excluded file names.
function Copy-Payload([string]$from, [string]$to) {
    Get-ChildItem $from -Recurse -File | Where-Object { $Excluded -notcontains $_.Name } | ForEach-Object {
        $target = Join-Path $to $_.FullName.Substring($from.Length).TrimStart('\')
        New-Item -ItemType Directory -Force -Path (Split-Path $target) | Out-Null
        Copy-Item $_.FullName $target -Force
    }
}

# ---------------------------------------------------------------------------------------------
# Version, tools, runtime
# ---------------------------------------------------------------------------------------------

if (-not $Version) {
    $line = Select-String -Path (Join-Path $repo 'Cargo.toml') -Pattern '^\s*version\s*=\s*"([0-9.]+)"' | Select-Object -First 1
    $Version = $line.Matches[0].Groups[1].Value
    while (($Version.Split('.')).Count -lt 4) { $Version += '.0' }
}
if ($Version -notmatch '^\d+\.\d+\.\d+\.\d+$') { throw "The version must be four numbers (got $Version)" }
if ($Store) {
    if ($Register) { throw '-Store builds the bundle for Partner Center; build without -Store to register a test copy.' }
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
    # Native on Arm PCs too, rather than x64 under emulation.
    if (-not $PSBoundParameters.ContainsKey('Architectures')) { $Architectures = @('x64', 'arm64') }
}
$archList = ($Architectures | Sort-Object -Unique)
Write-Host "BetterEventViewer $Version for $($archList -join ', ')" -ForegroundColor White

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

Initialize-Toolchain $archList
if (-not $SkipTests) {
    Step 'Tests'
    Invoke-Cargo $repo @('test', '--workspace', '--quiet')
}

$exes = @{}
foreach ($arch in $archList) {
    Step "Build ($arch)"
    $target = $RustTargets[$arch]
    if ($target) {
        $installed = & rustup target list --installed
        if ($installed -notcontains $target) {
            throw "Building for $arch needs the Rust target $target. Add it with: rustup target add $target"
        }
        Invoke-Cargo $repo @('build', '--release', '--target', $target)
        $exes[$arch] = Join-Path $repo "target\$target\release\BetterEventViewer.exe"
    } else {
        Invoke-Cargo $repo @('build', '--release')
        $exes[$arch] = Join-Path $repo 'target\release\BetterEventViewer.exe'
    }
}

# ---------------------------------------------------------------------------------------------
# Package each architecture
# ---------------------------------------------------------------------------------------------

$languages = @(Get-ChildItem (Join-Path $ui 'Strings') -Directory | Where-Object { Test-Path (Join-Path $_.FullName 'Resources.resw') } |
    ForEach-Object { $_.Name } | Sort-Object { if ($_ -eq 'en-US') { 0 } else { 1 } }, { $_ })
$msixDir = Join-Path $work 'packages'
if (Test-Path $msixDir) { Remove-Item $msixDir -Recurse -Force }
New-Item -ItemType Directory -Force -Path $msixDir | Out-Null
$ns = 'http://schemas.microsoft.com/appx/manifest/foundation/windows10'

# A copy installed with -Register runs from the package folder this build replaces: it is
# removed first (and registered again by -Register), so it is never left without its files.
# Its data (settings, custom views) is kept for the copy registered next.
$registered = @(Get-AppxPackage -Name $Name -ErrorAction SilentlyContinue |
    Where-Object { $_.InstallLocation -and $_.InstallLocation.StartsWith($work, [StringComparison]::OrdinalIgnoreCase) })
if ($registered) {
    $running = @(Get-Process BetterEventViewer -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith($work, [StringComparison]::OrdinalIgnoreCase) })
    if ($running) { throw 'BetterEventViewer is running from the registered test package. Close it, then build again.' }
    foreach ($p in $registered) {
        Write-Host "    removing the registered test package $($p.PackageFullName)"
        Remove-AppxPackage -Package $p.PackageFullName -PreserveApplicationData
    }
    if (-not $Register) { Write-Host '    (run with -Register to install the new build)' }
}

foreach ($arch in $archList) {
    Step "Layout ($arch)"
    $layout = Join-Path $work "$arch\layout"
    if (Test-Path $layout) { Remove-Item $layout -Recurse -Force }
    New-Item -ItemType Directory -Force -Path $layout | Out-Null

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
    $values = @{ Name = $Name; Publisher = $Publisher; PublisherDisplayName = $PublisherDisplayName; Version = $Version; Architecture = $arch }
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
    if (Test-Path $priRoot) { Remove-Item $priRoot -Recurse -Force }
    New-Item -ItemType Directory -Force -Path $priRoot | Out-Null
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

    Step "Pack ($arch)"
    $msix = Join-Path $msixDir "${Name}_${Version}_$arch.msix"
    Invoke-Tool $makeappx @('pack', '/d', $layout, '/p', $msix, '/o')
    Write-Host ("    {0} ({1:N1} MB)" -f (Split-Path $msix -Leaf), ((Get-Item $msix).Length / 1MB))
}

# ---------------------------------------------------------------------------------------------
# Bundle
# ---------------------------------------------------------------------------------------------

Step 'Bundle'
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$bundle = Join-Path $OutDir "${Name}_${Version}_$($archList -join '_').msixbundle"
Invoke-Tool $makeappx @('bundle', '/d', $msixDir, '/p', $bundle, '/bv', $Version, '/o')
$size = (Get-Item $bundle).Length / 1MB

if ($Register) {
    Step 'Register'
    $devMode = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock' -ErrorAction SilentlyContinue
    if (-not $devMode -or -not ($devMode.PSObject.Properties.Name -contains 'AllowDevelopmentWithoutDevLicense') -or $devMode.AllowDevelopmentWithoutDevLicense -ne 1) {
        throw 'Registering an unsigned package folder needs Developer Mode (Settings > System > For developers).'
    }
    if ($PSVersionTable.PSEdition -eq 'Core' -and -not (Get-Command Add-AppxPackage -ErrorAction SilentlyContinue)) {
        Import-Module Appx -UseWindowsPowerShell -WarningAction SilentlyContinue
    }
    Get-AppxPackage -Name $Name | ForEach-Object {
        Write-Host "    removing $($_.PackageFullName)"
        # A copy registered from a build folder keeps its data; an installed one cannot.
        if ($_.InstallLocation -and $_.InstallLocation.StartsWith($work, [StringComparison]::OrdinalIgnoreCase)) {
            Remove-AppxPackage -Package $_.PackageFullName -PreserveApplicationData
        } else {
            Remove-AppxPackage -Package $_.PackageFullName
        }
    }
    # This PC's own architecture; x64 also runs on an Arm PC (emulated), arm64 not on an x64 one.
    $hostArch = if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64' -and $archList -contains 'arm64') { 'arm64' }
    elseif ($archList -contains 'x64') { 'x64' }
    else { throw 'This PC cannot run the arm64 package: build x64 too to register it.' }
    Add-AppxPackage -Register (Join-Path $work "$hostArch\layout\AppxManifest.xml")
    Write-Host "    registered $((Get-AppxPackage -Name $Name).PackageFullName). Start it from Start, or run: BetterEventViewer"
}

Write-Host ''
Write-Host ("Done in {0:N0} s: {1} ({2:N1} MB)" -f ((Get-Date) - $started).TotalSeconds, $bundle, $size) -ForegroundColor Green
if ($Store) {
    Write-Host "Upload it in Partner Center (the app's submission > Packages). The Store signs it; see docs/STORE.md."
} else {
    Write-Host 'The bundle is unsigned: sign it (signtool) to install it, or try the build with -Register (needs Developer Mode).'
}
