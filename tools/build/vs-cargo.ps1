<#
.SYNOPSIS
    Runs cargo for Visual Studio's Build, Rebuild and Clean (the projects in BetterEventViewer.sln).

.DESCRIPTION
    Builds, rebuilds or cleans the given workspace packages for a Visual Studio configuration
    (Debug or Release) and platform (x64 or ARM64). Compiler errors and warnings are rewritten
    in Visual Studio's format (file(line,col): error: text), so they show up in the Error List
    and a double-click opens the line.

.EXAMPLE
    .\tools\build\vs-cargo.ps1 build -Configuration Debug -Platform x64 -Package bettereventviewer
#>
param(
    [Parameter(Mandatory)][ValidateSet('build', 'rebuild', 'clean')][string]$Action,
    [ValidateSet('Debug', 'Release')][string]$Configuration = 'Debug',
    [ValidateSet('x64', 'ARM64')][string]$Platform = 'x64',
    # Comma-separated (powershell -File can't pass a list).
    [Parameter(Mandatory)][string]$Package
)

$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$env:PATH = (Join-Path $env:USERPROFILE '.cargo\bin') + ';' + $env:PATH
# Visual Studio shows cargo's progress as it comes, without colour codes.
$env:CARGO_TERM_COLOR = 'never'
$env:CARGO_TERM_PROGRESS_WHEN = 'never'

$common = @()
if ($Configuration -eq 'Release') { $common += '--release' }
# The target is always named, so the platform picked in Visual Studio is what gets built on
# either kind of PC (Cargo.props has the matching folders).
$common += '--target', $(if ($Platform -eq 'ARM64') { 'aarch64-pc-windows-msvc' } else { 'x86_64-pc-windows-msvc' })
foreach ($p in $Package.Split(',')) { $common += '-p', $p.Trim() }

function Invoke-Cargo([string[]]$arguments) {
    # (A tool's error output is not a PowerShell error here: the exit code says how it went.)
    $ErrorActionPreference = 'Continue'
    & cargo @arguments 2>&1 | ForEach-Object {
        $line = "$_"
        # cargo's short format: path:line:col: error[E0308]: text
        if ($line -match '^(?<file>.+?):(?<line>\d+):(?<col>\d+): (?<kind>error|warning)(?<code>\[[^\]]+\])?: (?<text>.*)$') {
            $file = $Matches.file
            if (-not [IO.Path]::IsPathRooted($file)) { $file = Join-Path $root $file }
            $code = if ($Matches.code) { ' ' + $Matches.code.Trim('[', ']') } else { '' }
            "$file($($Matches.line),$($Matches.col)): $($Matches.kind)${code}: $($Matches.text)"
        } else {
            $line
        }
    }
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

Push-Location $root
try {
    if ($Action -in 'clean', 'rebuild') { Invoke-Cargo (@('clean') + $common) }
    if ($Action -in 'build', 'rebuild') { Invoke-Cargo (@('build', '--message-format=short') + $common) }
} finally {
    Pop-Location
}
