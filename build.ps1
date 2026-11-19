<#
.SYNOPSIS
    Builds BetterEventViewer (the whole workspace) with the toolchain it needs on PATH.

.DESCRIPTION
    The project uses the MSVC Rust toolchain (pinned in rust-toolchain.toml), which needs
    Visual Studio's C++ build tools (the linker) and the Windows SDK (rc.exe). Rust finds them
    itself; this script checks they're installed, puts cargo on PATH and runs cargo. Plain
    `cargo build` works too.

.EXAMPLE
    .\build.ps1 -Release -Run
.EXAMPLE
    .\build.ps1 -Check        # tests, clippy and formatting, as a pull request should pass
#>
param([switch]$Release, [switch]$Run, [switch]$Check)

$ErrorActionPreference = 'Stop'
$env:PATH = (Join-Path $env:USERPROFILE '.cargo\bin') + ';' + $env:PATH
. (Join-Path $PSScriptRoot 'ui\packaging\msvc.ps1')
Assert-Msvc

function Invoke-Cargo {
    & cargo @args
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

Push-Location $PSScriptRoot
try {
    if ($Check) {
        Invoke-Cargo fmt --all --check
        # ('--' is quoted: unquoted, PowerShell takes it for its own end-of-parameters mark.)
        Invoke-Cargo clippy --workspace --all-targets '--' -D warnings
        Invoke-Cargo test --workspace
        return
    }
    if ($Release) { Invoke-Cargo build --release } else { Invoke-Cargo build }
    if ($Run) {
        $dir = if ($Release) { 'release' } else { 'debug' }
        Start-Process (Join-Path $PSScriptRoot "target\$dir\BetterEventViewer.exe")
    }
} finally {
    Pop-Location
}
