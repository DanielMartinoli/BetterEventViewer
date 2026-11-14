<#
.SYNOPSIS
    Builds BetterEventViewer (the whole workspace) with the toolchain it needs on PATH.

.DESCRIPTION
    The project uses the GNU Rust toolchain (pinned in rust-toolchain.toml) and MinGW-w64
    binutils (dlltool, as, windres). This script finds a WinLibs install from winget, puts it
    and cargo on PATH for the build, and runs cargo. Any other way of getting those tools on
    PATH works too: then plain `cargo build` is enough.

.EXAMPLE
    .\build.ps1 -Release -Run
.EXAMPLE
    .\build.ps1 -Check        # tests, clippy and formatting, as a pull request should pass
#>
param([switch]$Release, [switch]$Run, [switch]$Check)

$ErrorActionPreference = 'Stop'
$cargoBin = Join-Path $env:USERPROFILE '.cargo\bin'
$mingw = Get-ChildItem (Join-Path $env:LOCALAPPDATA 'Microsoft\WinGet\Packages') -Directory -Filter 'BrechtSanders.WinLibs*' -ErrorAction SilentlyContinue |
    ForEach-Object { Join-Path $_.FullName 'mingw64\bin' } | Where-Object { Test-Path (Join-Path $_ 'dlltool.exe') } | Select-Object -First 1
if (-not (Get-Command dlltool -ErrorAction SilentlyContinue) -and -not $mingw) {
    throw 'MinGW-w64 binutils not found. Install with: winget install BrechtSanders.WinLibs.POSIX.UCRT'
}
$env:PATH = ((@($cargoBin, $mingw) | Where-Object { $_ }) -join ';') + ';' + $env:PATH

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
