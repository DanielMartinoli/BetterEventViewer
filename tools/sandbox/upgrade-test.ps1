<#
.SYNOPSIS
    Tests updating the app: installs an earlier version's bundle in Windows Sandbox, uses it,
    installs the new bundle over it, and checks that the settings, the open saved log and a
    custom view are still there and that the new version works with them.
.DESCRIPTION
    The Store updates the app by installing the new package over the old one. This does the
    same with the two bundles, each signed with a throwaway certificate of the package's
    publisher (New-SignedBundle), in one sandbox:

      1. Installs -From and runs upgrade\before.ps1: a first run, changed settings, a saved log
         open, a custom view.
      2. Installs -To over it and runs upgrade\after.ps1, then a few of the UI tests on the
         updated app (-Smoke).

    Both bundles must have the same identity (both -Store bundles, or both Dev ones): Windows
    updates a package only with one of the same name and publisher.

      .\tools\sandbox\upgrade-test.ps1 -From dist\store\<1.0.0 bundle> -To dist\store\<1.1.0 bundle>

    Results: target\test-out\upgrade. It exits with 0 when everything passed.
.PARAMETER From
    The earlier version's bundle.
.PARAMETER To
    The new version's bundle: built from this checkout, whose tests run on it.
.PARAMETER Smoke
    The UI tests to run on the updated app. (The sandbox's screen is the size of this PC's: on
    a screen in portrait the window is too narrow for the tests that use the search box.)
.PARAMETER Keep
    Leaves the sandbox running afterwards, to look at.
#>
param([Parameter(Mandatory)][string]$From, [Parameter(Mandatory)][string]$To, [string[]]$Smoke = @('settings', 'tree-keys', 'filter'), [switch]$Keep)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
. (Join-Path $PSScriptRoot 'sandbox-common.ps1')
$sbx = Get-Sbx
$From = (Resolve-Path $From).Path
$To = (Resolve-Path $To).Path
function Version-Of([string]$bundle) { if ((Split-Path $bundle -Leaf) -match '_(\d+\.\d+\.\d+\.\d+)_') { $Matches[1] } else { throw "No version in the name of $bundle." } }
$fromVersion = Version-Of $From
$toVersion = Version-Of $To
if ([version]$toVersion -le [version]$fromVersion) { throw "-To ($toVersion) must be newer than -From ($fromVersion)." }

$out = Join-Path $repo 'target\test-out\upgrade'
Remove-Item $out -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $out | Out-Null

# What the sandbox gets, in C:\bev\repo: the repository's files and the two signed bundles.
$stage = Join-Path $repo 'target\sandbox\bev'
Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue
Push-Location $repo
try { $files = @(git ls-files --cached --others --exclude-standard) } finally { Pop-Location }
foreach ($f in $files) {
    $source = Join-Path $repo $f
    if (-not (Test-Path $source -PathType Leaf)) { continue }
    $target = Join-Path $stage $f
    New-Item -ItemType Directory -Force (Split-Path $target) | Out-Null
    Copy-Item $source $target
}
$old = New-SignedBundle $From (Join-Path $stage 'install\from')
$new = New-SignedBundle $To (Join-Path $stage 'install\to')

$guest = 'C:\bev\repo'
$guestOut = 'C:\bev\out'
$failed = @()
function Install([string]$dir, [string]$bundle) {
    $name = Split-Path $bundle -Leaf
    & $sbx exec --timeout 300 "Import-Certificate -FilePath $guest\install\$dir\test.cer -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null; Add-AppxPackage -Path $guest\install\$dir\$name; (Get-AppxPackage | Where-Object Name -like '*BetterEventViewer').PackageFullName"
    if ($LASTEXITCODE -ne 0) { throw "$name did not install in the sandbox ($LASTEXITCODE)." }
}

& $sbx start --network off --minimized
if ($LASTEXITCODE -ne 0) { throw "sbx start failed ($LASTEXITCODE)." }
try {
    & $sbx push $stage $guest | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "sbx push failed ($LASTEXITCODE)." }

    Write-Host "== Version $fromVersion"
    Install 'from' $old.Bundle
    $lines = @(& $sbx exec --timeout 300 "& $guest\tools\sandbox\upgrade\before.ps1 -Version $fromVersion -SavedLog $guest\core\tests\samples\services.evtx")
    $lines | ForEach-Object { Write-Host $_ }
    Set-Content (Join-Path $out 'before.log') $lines
    if ($LASTEXITCODE -ne 0) { $failed += "before: $(@($lines | Where-Object { $_ -match 'FAILED' }).Count) failed (exit code $LASTEXITCODE)" }

    Write-Host "== Version $toVersion over it"
    Install 'to' $new.Bundle
    # after.ps1 is a test, in a folder of its own: run-one.ps1 runs a suite's script by name.
    & $sbx exec --timeout 60 "New-Item -ItemType Directory -Force $guest\tools\tests\upgrade | Out-Null; Set-Content $guest\tools\tests\upgrade\after.ps1 'param([string]`$Out, [switch]`$Installed); & $guest\tools\sandbox\upgrade\after.ps1 -Out `$Out -Installed:`$Installed; exit `$LASTEXITCODE'" | Out-Null
    $tests = @([pscustomobject]@{ Suite = 'upgrade'; Name = 'after' }) + @($Smoke | ForEach-Object { [pscustomobject]@{ Suite = 'ui'; Name = $_ } })
    foreach ($t in $tests) {
        Write-Host "== $($t.Name)"
        & $sbx exec --timeout 1800 "& $guest\tools\tests\lib\run-one.ps1 -Suite $($t.Suite) -Name $($t.Name) -Out $guestOut -Installed" | Where-Object { $_ -match '^\s+FAILED|^(PASS|FAIL) ' } | ForEach-Object { Write-Host $_ }
    }
    & $sbx pull $guestOut test-out | Out-Null
    $pulled = Get-SbxPulled test-out
    if (-not $pulled) { throw 'The results were not copied out of the sandbox.' }
    Copy-Item (Join-Path $pulled '*') $out -Recurse -Force
    foreach ($t in $tests) {
        $file = Join-Path $out "$($t.Name).txt"
        $first = if (Test-Path $file) { @(Get-Content $file)[0] } else { "FAIL $($t.Name): no result" }
        if ($first -notlike 'PASS*') { $failed += $first }
    }
} finally {
    if (-not $Keep) { & $sbx stop | Out-Null }
}

Write-Host ''
if ($failed) { $failed | ForEach-Object { Write-Host $_ -ForegroundColor Red }; Write-Host "The update from $fromVersion to $toVersion failed. Results: $out" -ForegroundColor Red; exit 1 }
Write-Host "The update from $fromVersion to $toVersion passed. Results: $out" -ForegroundColor Green
exit 0
