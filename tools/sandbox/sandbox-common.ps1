<#
.SYNOPSIS
    What the scripts that use Windows Sandbox share (tools\tests\run-tests.ps1 -Sandbox,
    run-sample-logs.ps1). Dot-source it.
.DESCRIPTION
    - Get-Sbx: sandbox-mcp's sbx, which starts a sandbox and works in it (see tools\README.md).
    - New-SignedBundle: a signed copy of a bundle, for a sandbox to install.
    - New-SamplePackages: the MSIX packages the App packages sample installs.
    - Get-SbxPulled: where the last sbx pull put a folder on this PC.
    - Invoke-SbxWatched: sbx exec, showing what the command writes to a shared file as it comes
      ($SbxSharedFiles in the sandbox, Get-SbxSharedFiles here).
#>

function Get-Sbx {
    $sbx = Get-Command sbx -ErrorAction SilentlyContinue
    $sbx = if ($sbx) { $sbx.Source } else {
        Get-ChildItem "$env:LOCALAPPDATA\sandbox-mcp\releases\*\sbx.cmd" -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1 -ExpandProperty FullName
    }
    if (-not $sbx) { throw 'sbx not found: install sandbox-mcp (see tools\README.md).' }
    $sbx
}

<#
    Signs a copy of $Bundle in $Dir with a throwaway self-signed certificate whose subject is the
    package's publisher (CN=BetterEventViewer for a Dev build, the Store's publisher for a
    -Store one). The certificate is removed from this PC's store straight after it is exported:
    only the sandbox, given the .cer, trusts it. Returns the signed bundle and the .cer.
#>
function New-SignedBundle([string]$Bundle, [string]$Dir) {
    $signtool = Find-BuildTool 'signtool.exe'

    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [System.IO.Compression.ZipFile]::OpenRead($Bundle)
    try {
        $reader = New-Object System.IO.StreamReader($zip.GetEntry('AppxMetadata/AppxBundleManifest.xml').Open())
        $publisher = ([xml]$reader.ReadToEnd()).Bundle.Identity.Publisher
        $reader.Dispose()
    } finally { $zip.Dispose() }
    New-Item -ItemType Directory -Force $Dir | Out-Null
    $signed = Join-Path $Dir (Split-Path $Bundle -Leaf)
    Copy-Item $Bundle $signed -Force
    $cer = Join-Path $Dir 'test.cer'
    $pfx = Join-Path $Dir 'test.pfx'
    $cert = New-SelfSignedCertificate -Type Custom -Subject $publisher -KeyUsage DigitalSignature `
        -FriendlyName 'BetterEventViewer sandbox test (temporary)' -CertStoreLocation Cert:\CurrentUser\My `
        -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}') -NotAfter (Get-Date).AddDays(1)
    $password = [guid]::NewGuid().ToString('N')
    try {
        Export-PfxCertificate -Cert $cert -FilePath $pfx -Password (ConvertTo-SecureString $password -AsPlainText -Force) | Out-Null
        Export-Certificate -Cert $cert -FilePath $cer | Out-Null
    } finally {
        Remove-Item "Cert:\CurrentUser\My\$($cert.Thumbprint)" -Force
    }
    try {
        & $signtool sign /q /fd SHA256 /f $pfx /p $password $signed
        if ($LASTEXITCODE -ne 0) { throw "signtool failed ($LASTEXITCODE)" }
    } finally {
        Remove-Item $pfx -Force -ErrorAction SilentlyContinue
    }
    @{ Bundle = $signed; Cer = $cer }
}

# A tool of the SDK build tools, in the NuGet cache where package.ps1 found (or put) them.
function Find-BuildTool([string]$Name) {
    $repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
    . (Join-Path $repo 'tools\build\msvc.ps1')
    $hostArch = Get-HostArch
    $cache = if ($env:NUGET_PACKAGES) { $env:NUGET_PACKAGES } else { Join-Path $env:USERPROFILE '.nuget\packages' }
    $tool = Get-ChildItem "$cache\microsoft.windows.sdk.buildtools\*\bin\*\$hostArch\$Name", "$cache\nuget\microsoft.windows.sdk.buildtools\*\bin\*\$hostArch\$Name" -ErrorAction SilentlyContinue |
        Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName
    if (-not $tool) { throw "$Name not found: package.ps1 downloads it with the SDK build tools." }
    $tool
}

<#
    Makes the MSIX packages the App packages sample installs (samples\app-packages.ps1) in
    $Dir: Sample.Notes 1.0 and 1.1 and Sample.Tools 1.0, signed with a throwaway certificate
    (CN=BevSample) whose .cer the sandbox is given, and Sample.Untrusted, signed with one it
    isn't (CN=BevUntrusted), so that installing it fails. Each certificate is removed from this
    PC's store straight after it is exported. A package holds only its manifest and a logo:
    there is nothing in it to run.
#>
function New-SamplePackages([string]$Dir) {
    $makeappx = Find-BuildTool 'makeappx.exe'
    $signtool = Find-BuildTool 'signtool.exe'
    New-Item -ItemType Directory -Force $Dir | Out-Null
    Add-Type -AssemblyName System.Drawing
    $signers = @{}
    foreach ($subject in 'CN=BevSample', 'CN=BevUntrusted') {
        $cert = New-SelfSignedCertificate -Type Custom -Subject $subject -KeyUsage DigitalSignature `
            -FriendlyName 'BetterEventViewer sample package (temporary)' -CertStoreLocation Cert:\CurrentUser\My `
            -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}') -NotAfter (Get-Date).AddDays(1)
        $password = [guid]::NewGuid().ToString('N')
        $pfx = Join-Path $Dir "$($subject.Substring(3)).pfx"
        try {
            Export-PfxCertificate -Cert $cert -FilePath $pfx -Password (ConvertTo-SecureString $password -AsPlainText -Force) | Out-Null
            if ($subject -eq 'CN=BevSample') { Export-Certificate -Cert $cert -FilePath (Join-Path $Dir 'sample.cer') | Out-Null }
        } finally {
            Remove-Item "Cert:\CurrentUser\My\$($cert.Thumbprint)" -Force
        }
        $signers[$subject] = @{ Pfx = $pfx; Password = $password }
    }
    $packages = @(
        @{ Name = 'Sample.Notes'; Version = '1.0.0.0'; Display = 'Sample Notes'; Publisher = 'CN=BevSample' }
        @{ Name = 'Sample.Notes'; Version = '1.1.0.0'; Display = 'Sample Notes'; Publisher = 'CN=BevSample' }
        @{ Name = 'Sample.Tools'; Version = '1.0.0.0'; Display = 'Sample Tools'; Publisher = 'CN=BevSample' }
        @{ Name = 'Sample.Untrusted'; Version = '1.0.0.0'; Display = 'Sample Untrusted'; Publisher = 'CN=BevUntrusted' }
    )
    try {
        foreach ($p in $packages) {
            $layout = Join-Path $Dir "layout-$($p.Name)-$($p.Version)"
            New-Item -ItemType Directory -Force (Join-Path $layout 'Assets') | Out-Null
            $bmp = New-Object System.Drawing.Bitmap 50, 50
            $g = [System.Drawing.Graphics]::FromImage($bmp); $g.Clear([System.Drawing.Color]::SteelBlue); $g.Dispose()
            $bmp.Save((Join-Path $layout 'Assets\logo.png'), [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
            Set-Content (Join-Path $layout 'AppxManifest.xml') -Encoding UTF8 @"
<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10">
  <Identity Name="$($p.Name)" Publisher="$($p.Publisher)" Version="$($p.Version)" ProcessorArchitecture="neutral" />
  <Properties><DisplayName>$($p.Display)</DisplayName><PublisherDisplayName>Sample Publisher</PublisherDisplayName><Logo>Assets\logo.png</Logo></Properties>
  <Dependencies><TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.17763.0" MaxVersionTested="10.0.26100.0" /></Dependencies>
  <Resources><Resource Language="en-us" /></Resources>
</Package>
"@
            $msix = Join-Path $Dir "$($p.Name)_$($p.Version).msix"
            & $makeappx pack /o /d $layout /p $msix | Out-Null
            if ($LASTEXITCODE -ne 0) { throw "makeappx failed for $msix ($LASTEXITCODE)" }
            $s = $signers[$p.Publisher]
            & $signtool sign /q /fd SHA256 /f $s.Pfx /p $s.Password $msix | Out-Null
            if ($LASTEXITCODE -ne 0) { throw "signtool failed for $msix ($LASTEXITCODE)" }
            Remove-Item $layout -Recurse -Force
        }
    } finally {
        foreach ($s in $signers.Values) { Remove-Item $s.Pfx -Force -ErrorAction SilentlyContinue }
    }
    Get-ChildItem $Dir -File | ForEach-Object FullName
}

# The folder the last "sbx pull <path> $Name" copied to this PC (in the run's out\files).
function Get-SbxPulled([string]$Name) {
    Get-ChildItem "$env:LOCALAPPDATA\sandbox-mcp\runs\*\out\files\$Name" -Directory -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1 -ExpandProperty FullName
}

# In the sandbox, the folder sbx pull copies into. It is the run's out\files folder on this PC,
# shared with the sandbox: what a command writes there shows here at once.
$SbxSharedFiles = 'C:\sbx\out\files'

# This PC's side of $SbxSharedFiles, for the sandbox that is running ($null if sbx status does
# not say).
function Get-SbxSharedFiles([string]$Sbx) {
    $status = $null
    try { $status = (& $Sbx status --json) -join "`n" | ConvertFrom-Json } catch { }
    if ($status -and $status.outDir) { Join-Path $status.outDir 'files' } else { $null }
}

<#
    Runs $Command in the sandbox (sbx exec) and hands each line it writes to $Watch, a file on
    this PC's side of $SbxSharedFiles, to $OnLine as it comes: sbx exec prints a command's output
    only when the command ends. Then whatever else sbx printed (its own errors, such as a
    timeout), or everything it printed if $Watch never got a line. Returns the command's exit
    code. $Command goes to sbx in double quotes, so it cannot have any of its own.
#>
function Invoke-SbxWatched([string]$Sbx, [string]$Command, [string]$Watch, [int]$TimeoutSeconds = 1800, [scriptblock]$OnLine = { param($Line) Write-Host $Line }) {
    if ($Command.Contains('"')) { throw "A command for Invoke-SbxWatched cannot have double quotes: $Command" }
    $psi = New-Object System.Diagnostics.ProcessStartInfo $Sbx, "exec --timeout $TimeoutSeconds `"$Command`""
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = [Text.Encoding]::UTF8   # (sbx is a Node program)
    $psi.StandardErrorEncoding = [Text.Encoding]::UTF8
    $p = [System.Diagnostics.Process]::Start($psi)
    $stdout = $p.StandardOutput.ReadToEndAsync()
    $stderr = $p.StandardError.ReadToEndAsync()
    $tail = @{ Path = $Watch; Pos = 0L; Rest = (New-Object byte[] 0); Shown = 0 }
    while (-not $p.WaitForExit(250)) { Read-SbxNewLines $tail $OnLine }
    $p.WaitForExit()
    Read-SbxNewLines $tail $OnLine
    # The command's own lines are what $Watch had: skip as many.
    $more = @($stdout.Result -split "`r?`n" | Select-Object -Skip $tail.Shown) + @($stderr.Result -split "`r?`n")
    foreach ($line in $more) { if ($line.Trim()) { & $OnLine $line } }
    $p.ExitCode
}

# The lines added to $Tail.Path since the last call, each to $OnLine; a line still being written
# waits for its end.
function Read-SbxNewLines([hashtable]$Tail, [scriptblock]$OnLine) {
    if (-not $Tail.Path -or -not (Test-Path -LiteralPath $Tail.Path)) { return }
    try {
        $fs = [IO.File]::Open($Tail.Path, 'Open', 'Read', 'ReadWrite, Delete')
        try {
            $n = [int]($fs.Length - $Tail.Pos)
            if ($n -le 0) { return }
            $fs.Position = $Tail.Pos
            $bytes = New-Object byte[] $n
            $n = $fs.Read($bytes, 0, $n)
        } finally { $fs.Dispose() }
    } catch { return }   # (the sandbox has it open: next time)
    if ($n -le 0) { return }
    $Tail.Pos += $n
    $data = New-Object byte[] ($Tail.Rest.Length + $n)
    [Array]::Copy($Tail.Rest, 0, $data, 0, $Tail.Rest.Length)
    [Array]::Copy($bytes, 0, $data, $Tail.Rest.Length, $n)
    $end = [Array]::LastIndexOf($data, [byte]10)
    if ($end -lt 0) { $Tail.Rest = $data; return }
    $Tail.Rest = New-Object byte[] ($data.Length - $end - 1)
    [Array]::Copy($data, $end + 1, $Tail.Rest, 0, $Tail.Rest.Length)
    $text = [Text.Encoding]::UTF8.GetString($data, 0, $end).TrimStart([char]0xFEFF)
    foreach ($line in $text -split "`n") { & $OnLine $line.TrimEnd([char]13); $Tail.Shown++ }
}
