<#
.SYNOPSIS
    Makes the sample logs the visualisations are tested with, in a fresh Windows Sandbox.
.DESCRIPTION
    Starts a sandbox with network access (the DNS lookups and the web site's certificate need
    it), runs sample-logs.ps1 there, copies the saved logs to target\sample-logs and destroys
    the sandbox. Nothing on this PC is changed, and the samples hold nothing of this PC's: see
    sample-logs.ps1 for what is in them.
.PARAMETER Keep
    Leave the sandbox running afterwards (sbx stop ends it).
#>
param([switch]$Keep)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path

$sbx = Get-Command sbx -ErrorAction SilentlyContinue
$sbx = if ($sbx) { $sbx.Source } else {
    Get-ChildItem "$env:LOCALAPPDATA\sandbox-mcp\releases\*\sbx.cmd" -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1 -ExpandProperty FullName
}
if (-not $sbx) { throw 'sbx not found: install sandbox-mcp (see tools\README.md).' }

& $sbx start --network on --minimized
if ($LASTEXITCODE -ne 0) { throw "sbx start failed ($LASTEXITCODE)." }
try {
    $guest = 'C:\bev'
    & $sbx push (Join-Path $PSScriptRoot 'sample-logs.ps1') "$guest\sample-logs.ps1" | Out-Null
    & $sbx exec --timeout 300 "& $guest\sample-logs.ps1 -Out $guest\out"
    if ($LASTEXITCODE -ne 0) { throw "sample-logs.ps1 failed in the sandbox ($LASTEXITCODE)." }
    & $sbx pull "$guest\out" sample-logs | Out-Null
    $pulled = Get-ChildItem "$env:LOCALAPPDATA\sandbox-mcp\runs\*\out\files\sample-logs" -Directory -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (-not $pulled) { throw 'The sample logs were not copied out of the sandbox.' }
    $dest = Join-Path $repo 'target\sample-logs'
    Remove-Item $dest -Recurse -Force -ErrorAction SilentlyContinue
    Copy-Item $pulled.FullName $dest -Recurse
    Write-Host "Sample logs: $dest"
} finally {
    if (-not $Keep) { & $sbx stop | Out-Null }
}
