<#
.SYNOPSIS
    Makes the sample logs the visualisations are tested with, in a fresh Windows Sandbox.
.DESCRIPTION
    Starts a sandbox with network access (the DNS lookups and the web site's certificate need
    it), runs sample-logs.ps1 there, which runs each visualisation's script in samples\, and
    copies the saved logs to target\sample-logs. Then, for the logs that only get events when
    Windows starts up (start-up times, and the Group Policy runs at start-up and sign-in), it
    restarts the sandbox a few times and waits for the sandbox to hand those over through the
    folder it shares with this PC. Last, it destroys the sandbox. It takes about a quarter of an
    hour, most of it restarts.

    Nothing on this PC is changed, and the samples hold nothing of this PC's: see the scripts in
    samples\ for what is in them. To use new samples in the tests, copy them over
    core\tests\samples (-Install does).
.PARAMETER Only
    The samples to make, by name (such as wlan, dns: the names of the scripts in samples\); all
    by default. The sandbox is restarted only if one of them needs it.
.PARAMETER Restarts
    How many times the sandbox is restarted (default 3; 0 for none, and then no start-up or
    Group Policy log).
.PARAMETER Install
    Copy the new samples to core\tests\samples, where the tests read them.
.PARAMETER Keep
    Leave the sandbox running afterwards (sbx stop ends it).
.EXAMPLE
    .\tools\sandbox\run-sample-logs.ps1 -Only wlan, wired
#>
param([string[]]$Only, [int]$Restarts = 3, [switch]$Install, [switch]$Keep)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path

. (Join-Path $PSScriptRoot 'sandbox-common.ps1')
$sbx = Get-Sbx
$names = @(Get-ChildItem (Join-Path $PSScriptRoot 'samples') -Filter *.ps1 | ForEach-Object BaseName)
# powershell -File passes -Only as one argument: a,b.
$Only = @($Only | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$unknown = @($Only | Where-Object { $_ -notin $names })
if ($unknown) { throw "No script in tools\sandbox\samples for $($unknown -join ', '). There are: $($names -join ', ')." }

& $sbx start --network on --minimized
if ($LASTEXITCODE -ne 0) { throw "sbx start failed ($LASTEXITCODE)." }
try {
    # The run's folder on this PC; its "out" folder is C:\sbx\out in the sandbox.
    $run = Get-ChildItem "$env:LOCALAPPDATA\sandbox-mcp\runs" -Directory | Sort-Object Name -Descending | Select-Object -First 1
    $guest = 'C:\bev'
    foreach ($item in 'sample-logs.ps1', 'sample-common.ps1', 'samples') {
        & $sbx push (Join-Path $PSScriptRoot $item) "$guest\$item" | Out-Null
    }
    # The App packages sample installs packages made here (with the SDK build tools).
    if (-not $Only -or 'app-packages' -in $Only) {
        $packages = Join-Path $repo 'target\sample-packages'
        Remove-Item $packages -Recurse -Force -ErrorAction SilentlyContinue
        New-SamplePackages $packages | Out-Null
        & $sbx push $packages "$guest\packages" | Out-Null
    }
    $chosen = if ($Only) { " -Only $($Only -join ',')" } else { '' }
    & $sbx exec --timeout 900 "& $guest\sample-logs.ps1 -Out $guest\out -Restarts $Restarts$chosen"
    if ($LASTEXITCODE -ne 0) { throw "sample-logs.ps1 failed in the sandbox ($LASTEXITCODE)." }
    & $sbx pull "$guest\out" sample-logs | Out-Null
    $pulled = Join-Path $run.FullName 'out\files\sample-logs'
    if (-not (Test-Path $pulled)) { throw 'The sample logs were not copied out of the sandbox.' }
    $dest = Join-Path $repo 'target\sample-logs'
    Remove-Item $dest -Recurse -Force -ErrorAction SilentlyContinue
    Copy-Item $pulled $dest -Recurse

    # sample-logs.ps1 leaves restarts.txt when a sample it made needs them.
    $armed = Join-Path $dest 'restarts.txt'
    if (Test-Path $armed) {
        Remove-Item $armed
        # The connection drops as the sandbox goes down: that is not an error.
        $ErrorActionPreference = 'Continue'
        & $sbx exec --timeout 30 'shutdown /r /t 2 /d p:4:2' 2>&1 | Out-Null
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
