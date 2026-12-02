<#
.SYNOPSIS
    Tests the administrator features in a fresh Windows Sandbox, with sandbox-mcp's sbx.
.DESCRIPTION
    Signs a copy of the newest bundle in dist with a throwaway self-signed certificate (removed from this PC's
    store straight after export; only the sandbox trusts it), installs it in a sandbox with no
    network, runs admin-test.ps1 there, copies the results to target\sandbox-out and destroys the
    sandbox.

    The sandbox runs as an administrator with UAC off, so it tests what the app does elevated,
    not the access-denied messages or Restart as Administrator.

    Build the bundle first: ui\packaging\package.ps1 -Register (without -Register it unregisters
    a registered copy).
.PARAMETER Only
    The checks to run (security, properties, enable, clear, task, subscriptions); all by default.
.PARAMETER Bundle
    The bundle to test, such as the Store one in dist\store; by default the newest in dist.
.PARAMETER Keep
    Leave the sandbox running afterwards (sbx stop ends it).
.EXAMPLE
    .\tools\sandbox\run-admin-test.ps1 -Only clear, task
#>
param([string[]]$Only, [string]$Bundle, [switch]$Keep)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path

$sbx = Get-Command sbx -ErrorAction SilentlyContinue
$sbx = if ($sbx) { $sbx.Source } else {
    Get-ChildItem "$env:LOCALAPPDATA\sandbox-mcp\releases\*\sbx.cmd" -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1 -ExpandProperty FullName
}
if (-not $sbx) { throw 'sbx not found: install sandbox-mcp (see tools\README.md).' }

if (-not $Bundle) {
    # The newest bundle with an x64 package (the sandbox is x64): normally the arm64_x64 one.
    $Bundle = Get-ChildItem (Join-Path $repo 'dist') -Filter 'BetterEventViewer_*x64.msixbundle' -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1 -ExpandProperty FullName
    if (-not $Bundle) { throw 'No bundle in dist: run ui\packaging\package.ps1 first.' }
}
. (Join-Path $repo 'tools\build\msvc.ps1')
$hostArch = Get-HostArch
$signtool = Get-ChildItem "$env:USERPROFILE\.nuget\packages\microsoft.windows.sdk.buildtools\*\bin\*\$hostArch\signtool.exe" -ErrorAction SilentlyContinue |
    Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName
if (-not $signtool) { throw 'signtool not found: package.ps1 downloads it with the SDK build tools.' }

# Sign a copy, with a certificate whose subject is the package's publisher: CN=BetterEventViewer
# for a test build, the Store's publisher for a -Store one.
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [System.IO.Compression.ZipFile]::OpenRead($Bundle)
try {
    $reader = New-Object System.IO.StreamReader($zip.GetEntry('AppxMetadata/AppxBundleManifest.xml').Open())
    $publisher = ([xml]$reader.ReadToEnd()).Bundle.Identity.Publisher
    $reader.Dispose()
} finally { $zip.Dispose() }
$work = Join-Path $repo 'target\sandbox'
New-Item -ItemType Directory -Force $work | Out-Null
$signed = Join-Path $work (Split-Path $Bundle -Leaf)
Copy-Item $Bundle $signed -Force
$cer = Join-Path $work 'test.cer'
$pfx = Join-Path $work 'test.pfx'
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

# Install it in a fresh sandbox and leave it running for the test.
& $sbx run $signed --cert $cer --network off --wait 8 --keep
if ($LASTEXITCODE -ne 0) { throw "sbx run failed ($LASTEXITCODE): see its report." }
try {
    $guest = 'C:\bev'
    & $sbx push (Join-Path $repo 'tools\ui-test') "$guest\tools\ui-test" | Out-Null
    & $sbx push $PSScriptRoot "$guest\tools\sandbox" | Out-Null
    $only = if ($Only) { ' -Only ' + ($Only -join ',') } else { '' }
    & $sbx exec --timeout 600 "& $guest\tools\sandbox\admin-test.ps1 -Out $guest\out$only"
    & $sbx pull "$guest\out" sandbox-out | Out-Null
    $pulled = Get-ChildItem "$env:LOCALAPPDATA\sandbox-mcp\runs\*\out\files\sandbox-out" -Directory -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if ($pulled) {
        $dest = Join-Path $repo 'target\sandbox-out'
        Remove-Item $dest -Recurse -Force -ErrorAction SilentlyContinue
        Copy-Item $pulled.FullName $dest -Recurse
        Write-Host "Results and screenshots: $dest"
    }
} finally {
    if (-not $Keep) { & $sbx stop | Out-Null }
}
