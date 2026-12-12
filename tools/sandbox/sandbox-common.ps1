<#
.SYNOPSIS
    What the scripts that use Windows Sandbox share (tools\tests\run-tests.ps1 -Sandbox,
    run-sample-logs.ps1). Dot-source it.
.DESCRIPTION
    - Get-Sbx: sandbox-mcp's sbx, which starts a sandbox and works in it (see tools\README.md).
    - New-SignedBundle: a signed copy of a bundle, for a sandbox to install.
    - Get-SbxPulled: where the last sbx pull put a folder on this PC.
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
    $repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
    . (Join-Path $repo 'tools\build\msvc.ps1')
    $hostArch = Get-HostArch
    # In the NuGet cache, where package.ps1 found (or put) the SDK build tools.
    $cache = if ($env:NUGET_PACKAGES) { $env:NUGET_PACKAGES } else { Join-Path $env:USERPROFILE '.nuget\packages' }
    $signtool = Get-ChildItem "$cache\microsoft.windows.sdk.buildtools\*\bin\*\$hostArch\signtool.exe", "$cache\nuget\microsoft.windows.sdk.buildtools\*\bin\*\$hostArch\signtool.exe" -ErrorAction SilentlyContinue |
        Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName
    if (-not $signtool) { throw 'signtool not found: package.ps1 downloads it with the SDK build tools.' }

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

# The folder the last "sbx pull <path> $Name" copied to this PC (in the run's out\files).
function Get-SbxPulled([string]$Name) {
    Get-ChildItem "$env:LOCALAPPDATA\sandbox-mcp\runs\*\out\files\$Name" -Directory -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1 -ExpandProperty FullName
}
