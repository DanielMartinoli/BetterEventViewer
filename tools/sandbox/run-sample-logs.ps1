<#
.SYNOPSIS
    Makes the sample logs the visualisations are tested with, in a fresh Windows Sandbox.
.DESCRIPTION
    Starts a sandbox with network access (the DNS lookups and the web site's certificate need
    it), runs sample-logs.ps1 (and with it more-sample-logs.ps1) there and copies the saved
    logs to target\sample-logs. Then it restarts the sandbox a few times, for the logs that
    need it (start-up times, and the Group Policy runs at start-up and sign-in), waits for the sandbox to hand those over through the
    folder it shares with this PC, and destroys the sandbox. It takes about a quarter of an
    hour, most of it restarts.

    Nothing on this PC is changed, and the samples hold nothing of this PC's: see
    sample-logs.ps1 for what is in them. To use new samples in the tests, copy them over
    core\tests\samples (-Install does).
.PARAMETER Restarts
    How many times the sandbox is restarted (default 3; 0 for none, and then no start-up or
    Group Policy log).
.PARAMETER Install
    Copy the new samples to core\tests\samples, where the tests read them.
.PARAMETER Keep
    Leave the sandbox running afterwards (sbx stop ends it).
#>
param([int]$Restarts = 3, [switch]$Install, [switch]$Keep)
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
    # The run's folder on this PC; its "out" folder is C:\sbx\out in the sandbox.
    $run = Get-ChildItem "$env:LOCALAPPDATA\sandbox-mcp\runs" -Directory | Sort-Object Name -Descending | Select-Object -First 1
    $guest = 'C:\bev'
    & $sbx push (Join-Path $PSScriptRoot 'sample-logs.ps1') "$guest\sample-logs.ps1" | Out-Null
    & $sbx push (Join-Path $PSScriptRoot 'more-sample-logs.ps1') "$guest\more-sample-logs.ps1" | Out-Null
    & $sbx exec --timeout 600 "& $guest\sample-logs.ps1 -Out $guest\out -Restarts $Restarts"
    if ($LASTEXITCODE -ne 0) { throw "sample-logs.ps1 failed in the sandbox ($LASTEXITCODE)." }
    & $sbx pull "$guest\out" sample-logs | Out-Null
    $pulled = Join-Path $run.FullName 'out\files\sample-logs'
    if (-not (Test-Path $pulled)) { throw 'The sample logs were not copied out of the sandbox.' }
    $dest = Join-Path $repo 'target\sample-logs'
    Remove-Item $dest -Recurse -Force -ErrorAction SilentlyContinue
    Copy-Item $pulled $dest -Recurse

    if ($Restarts -gt 0) {
        # The connection drops as the sandbox goes down: that is not an error.
        $ErrorActionPreference = 'Continue'
        & $sbx exec --timeout 30 'shutdown /r /t 2' 2>&1 | Out-Null
        $ErrorActionPreference = 'Stop'
        $shared = Join-Path $run.FullName 'out\restart'
        Write-Host "Restarting the sandbox $Restarts times (about 4 minutes each)..."
        $deadline = (Get-Date).AddMinutes(6 * $Restarts + 4)
        while (-not (Test-Path (Join-Path $shared 'done.txt'))) {
            if ((Get-Date) -gt $deadline) { throw "The sandbox did not hand over its logs: see $shared\log.txt." }
            Start-Sleep -Seconds 10
        }
        Copy-Item (Join-Path $shared '*.evtx') $dest
        Get-Content (Join-Path $shared 'log.txt') | Add-Content (Join-Path $dest 'log.txt')
    }
    Write-Host "Sample logs: $dest"
    if ($Install) {
        Copy-Item (Join-Path $dest '*.evtx') (Join-Path $repo 'core\tests\samples') -Force
        Write-Host 'Copied to core\tests\samples.'
    }
} finally {
    if (-not $Keep) { & $sbx stop | Out-Null }
}
