<#
.SYNOPSIS
    Runs the tests in tools\tests one by one, here or in a fresh Windows Sandbox (-Sandbox).
.DESCRIPTION
    The suites:
      ui      The app driven through UI Automation (ui\): each visualisation on its sample log,
              custom views, the log tree's keyboard. One script per test.
      admin   What only an administrator can do (admin\): log properties, clearing, tasks,
              subscriptions. They change the machine's logs, tasks and services, so they run
              only in the sandbox.
      engine  core's test programs (cargo test -p evtcore, one per file in core\tests, and
              engine-unit for the library's own), run on a fresh machine's logs.

    Here (the default suite is ui), the tests drive the debug build (cargo build first), or with
    -Installed the installed Dev package (ui\packaging\package.ps1 -Register). They open windows
    on this PC's desktop, and the checks that read the keyboard focus fail when another window
    is in front.

    With -Sandbox (the default suites are all three) nothing runs on this PC's desktop: this
    builds the Dev bundle (package.ps1 -Bundle; with a Dev copy registered from the build
    folder, that updates it too) and the engine's test programs, signs a copy of the bundle with
    a throwaway certificate, starts a sandbox with no network, installs the bundle there,
    copies in the repository's files and the test programs, runs each test, copies the results
    back and destroys the sandbox. The sandbox's account is an administrator with UAC off, so
    the app runs elevated: the access-denied messages and Restart as Administrator are not
    tested there. It takes a minute to start, and about as long as here to run.

    While the tests run, this PC's screen stays on: while it is off (Modern Standby), no window
    is in front, here or in the sandbox, and the focus checks fail. If it goes off all the same
    (the lid closed, say), the end of the run says when.

    Each test's lines are printed as they come, under a line with its place in the run, the time
    so far and how many tests failed so far; a failed check is red. (In the sandbox they come
    through a file it shares with this PC: sbx exec prints a command's output only when it ends.)

    Each test writes <Out>\<name>.txt (its result), <Out>\<name>.log (what it printed) and its
    pictures in <Out>\<name>\; <Out>\results.txt lists them all.
.PARAMETER Suite
    ui, admin, engine: the suites to run.
.PARAMETER Only
    Just these tests, by name; wildcards work (-Only visual-dns, tree-*, engine-reading).
.PARAMETER Sandbox
    Run in Windows Sandbox, with sandbox-mcp's sbx (see tools\README.md).
.PARAMETER Installed
    Here: drive the installed Dev package, not the debug build. (In the sandbox, the tests always
    drive the package installed there.)
.PARAMETER Bundle
    With -Sandbox: the bundle to install, such as the Store one in dist\store, instead of
    building the Dev bundle.
.PARAMETER NoBuild
    With -Sandbox: build nothing; install the newest bundle in dist and use the engine's test
    programs from the last run.
.PARAMETER Keep
    With -Sandbox: leave the sandbox running afterwards (sbx stop ends it).
.PARAMETER Out
    Where the results go (default target\test-out, emptied first).
.EXAMPLE
    .\tools\tests\run-tests.ps1 -Only visual-dns
.EXAMPLE
    .\tools\tests\run-tests.ps1 -Sandbox
.EXAMPLE
    .\tools\tests\run-tests.ps1 -Sandbox -Suite admin -Only clear, task
#>
param([string[]]$Suite, [string[]]$Only, [switch]$Sandbox, [switch]$Installed, [string]$Bundle, [switch]$NoBuild, [switch]$Keep, [string]$Out)
$ErrorActionPreference = 'Stop'
$clock = [System.Diagnostics.Stopwatch]::StartNew()
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$ps = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
$runOne = Join-Path $PSScriptRoot 'lib\run-one.ps1'

# powershell -File passes a list as one argument: a,b.
$Suite = @($Suite | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$Only = @($Only | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
if (-not $Suite) { $Suite = if ($Sandbox) { @('ui', 'admin', 'engine') } else { @('ui') } }
$unknown = @($Suite | Where-Object { $_ -notin 'ui', 'admin', 'engine' })
if ($unknown) { throw "No suite $($unknown -join ', '): there are ui, admin and engine." }
if ($Suite -contains 'admin' -and -not $Sandbox -and $env:USERNAME -ne 'WDAGUtilityAccount') {
    throw 'The admin tests change this machine''s logs, tasks and services: run them in the sandbox (-Sandbox).'
}

# The tests, in suite order.
$tests = foreach ($s in $Suite) {
    if ($s -eq 'engine') {
        @('unit') + @(Get-ChildItem (Join-Path $repo 'core\tests') -Filter *.rs | ForEach-Object BaseName) |
            ForEach-Object { [pscustomobject]@{ Suite = 'engine'; Name = "engine-$_" } }
    } else {
        Get-ChildItem (Join-Path $PSScriptRoot $s) -Filter *.ps1 | Sort-Object Name |
            ForEach-Object { [pscustomobject]@{ Suite = $s; Name = $_.BaseName } }
    }
}
if ($Only) {
    $none = @($Only | Where-Object { $o = $_; -not ($tests | Where-Object { $_.Name -like $o }) })
    if ($none) { throw "No test in $($Suite -join ', ') is called $($none -join ', '). There are: $($tests.Name -join ', ')." }
    $tests = @($tests | Where-Object { $n = $_.Name; $Only | Where-Object { $n -like $_ } })
}
$tests = @($tests)

if (-not $Out) { $Out = Join-Path $repo 'target\test-out' }
Remove-Item $Out -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path

# The engine's test programs, as engine-<name>.exe: built here (where cargo puts them depends on
# the build), for this PC's architecture, which is the sandbox's too.
$programs = Join-Path $repo 'target\test-programs'
if (($tests | Where-Object Suite -eq 'engine') -and -not ($Sandbox -and $NoBuild)) {
    . (Join-Path $repo 'tools\build\msvc.ps1')
    Add-CargoToPath
    Write-Host 'Building the engine''s test programs...'
    $ErrorActionPreference = 'Continue'
    $built = @(cargo test --no-run -p evtcore --message-format=json 2>$null)
    $ErrorActionPreference = 'Stop'
    if ($LASTEXITCODE -ne 0) { throw "cargo test --no-run failed ($LASTEXITCODE): run it to see why." }
    Remove-Item $programs -Recurse -Force -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force $programs | Out-Null
    foreach ($line in $built | Where-Object { $_ -like '{"reason":"compiler-artifact"*' }) {
        $a = $line | ConvertFrom-Json
        if (-not $a.profile.test -or -not $a.executable) { continue }
        $name = if ($a.target.name -eq 'evtcore') { 'unit' } else { $a.target.name }   # the library's own tests: unit
        Copy-Item $a.executable (Join-Path $programs "engine-$name.exe")
    }
}

$results = [ordered]@{}
# Before each test: its place in the run, the time so far and the failures so far (by exit code).
function Write-TestHeader($Test) {
    $failed = @($results.Values | Where-Object { $_ -ne 0 }).Count
    $so = '{0:h\:mm\:ss} so far' -f $clock.Elapsed
    if ($failed) { $so += ", $failed failed" }
    Write-Host "`n=== [$($results.Count + 1)/$($tests.Count)] $($Test.Name)  ($so)" -ForegroundColor Cyan
}
# A line a test printed: a failed check (or test program) red, the result green or red.
function Write-TestLine([string]$Line) {
    if ($Line -match '^\s*FAILED|\.\.\. FAILED$|^FAIL ') { Write-Host $Line -ForegroundColor Red }
    elseif ($Line -match '^PASS ') { Write-Host $Line -ForegroundColor Green }
    else { Write-Host $Line }
}

# While this PC's screen is off (Modern Standby), no window is in front, here or in the sandbox's
# session, and the checks that read the keyboard focus fail. So the screen stays on while the
# tests run, as for a video, and goes back to normal after.
if (-not ('BevTests.Power' -as [type])) {
    Add-Type -Namespace BevTests -Name Power -MemberDefinition @'
[DllImport("kernel32.dll")] static extern uint SetThreadExecutionState(uint flags);
public static void On() { SetThreadExecutionState(0x80000000 | 0x1 | 0x2); }   // ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
public static void Off() { SetThreadExecutionState(0x80000000); }   // ES_CONTINUOUS alone: as before
'@
}
$started = $null
function Start-ScreenOn { $script:started = Get-Date; [BevTests.Power]::On() }
function Stop-ScreenOn { [BevTests.Power]::Off() }
# When the screen went off all the same (the lid closed, say): Modern Standby's start, in the
# System log.
function Get-ScreenOffs {
    if (-not $started) { return @() }
    try {
        @(Get-WinEvent -FilterHashtable @{ LogName = 'System'; ProviderName = 'Microsoft-Windows-Kernel-Power'; Id = 506; StartTime = $started } -ErrorAction Stop |
            Sort-Object TimeCreated | ForEach-Object { $_.TimeCreated.ToString('HH:mm:ss') })
    } catch { @() }   # none
}

if (-not $Sandbox) {
    Start-ScreenOn
    try {
        foreach ($t in $tests) {
            Write-TestHeader $t
            & $runOne -Suite $t.Suite -Name $t.Name -Out $Out -Installed:$Installed -Programs $programs | ForEach-Object { Write-TestLine $_ }
            $results[$t.Name] = $LASTEXITCODE
        }
    } finally { Stop-ScreenOn }
} else {
    . (Join-Path $repo 'tools\sandbox\sandbox-common.ps1')
    $sbx = Get-Sbx
    if (-not $Bundle) {
        if (-not $NoBuild) {
            Write-Host 'Building the Dev bundle...'
            & $ps -NoProfile -ExecutionPolicy Bypass -File (Join-Path $repo 'ui\packaging\package.ps1') -Bundle
            if ($LASTEXITCODE -ne 0) { throw "package.ps1 -Bundle failed ($LASTEXITCODE)." }
        }
        # The newest bundle: a Dev build is for this PC's architecture, which is the sandbox's too.
        $Bundle = Get-ChildItem (Join-Path $repo 'dist') -Filter 'BetterEventViewer*.msixbundle' -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1 -ExpandProperty FullName
        if (-not $Bundle) { throw 'No bundle in dist: run ui\packaging\package.ps1 -Bundle, or leave out -NoBuild.' }
    }

    # What the sandbox gets, in C:\bev\repo: the repository's files (tracked, and new ones not yet
    # committed), the test programs, and the signed bundle with its certificate.
    $stage = Join-Path $repo 'target\sandbox\bev'
    Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue
    Push-Location $repo
    try { $files = @(git ls-files --cached --others --exclude-standard) } finally { Pop-Location }
    foreach ($f in $files) {
        $from = Join-Path $repo $f
        if (-not (Test-Path $from -PathType Leaf)) { continue }   # deleted, not yet committed
        $to = Join-Path $stage $f
        New-Item -ItemType Directory -Force (Split-Path $to) | Out-Null
        Copy-Item $from $to
    }
    if ($tests | Where-Object Suite -eq 'engine') {
        New-Item -ItemType Directory -Force (Join-Path $stage 'target') | Out-Null
        Copy-Item $programs (Join-Path $stage 'target\test-programs') -Recurse
    }
    $signed = New-SignedBundle $Bundle (Join-Path $stage 'install')

    # (sbx push can't copy a folder to one directly under C:\.)
    $guest = 'C:\bev\repo'
    $guestOut = 'C:\bev\out'
    & $sbx start --network off --minimized
    if ($LASTEXITCODE -ne 0) { throw "sbx start failed ($LASTEXITCODE)." }
    Start-ScreenOn
    try {
        & $sbx push $stage $guest | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "sbx push failed ($LASTEXITCODE)." }
        $bundleName = Split-Path $signed.Bundle -Leaf
        & $sbx exec --timeout 300 "Import-Certificate -FilePath $guest\install\test.cer -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null; Add-AppxPackage -Path $guest\install\$bundleName; (Get-AppxPackage | Where-Object Name -like '*BetterEventViewer').PackageFullName"
        if ($LASTEXITCODE -ne 0) { throw "The bundle did not install in the sandbox ($LASTEXITCODE)." }
        # Each test also writes its lines to a file the sandbox shares with this PC, to show them as
        # they come.
        $shared = Get-SbxSharedFiles $sbx
        foreach ($t in $tests) {
            Write-TestHeader $t
            $live = "live\$($t.Name).log"
            $command = "& $guest\tools\tests\lib\run-one.ps1 -Suite $($t.Suite) -Name $($t.Name) -Out $guestOut -Installed -Programs $guest\target\test-programs -Live $SbxSharedFiles\$live"
            $watch = if ($shared) { Join-Path $shared $live } else { $null }
            $results[$t.Name] = Invoke-SbxWatched -Sbx $sbx -Command $command -Watch $watch -TimeoutSeconds 1800 -OnLine { param($Line) Write-TestLine $Line }
        }
        & $sbx pull $guestOut test-out | Out-Null
        $pulled = Get-SbxPulled test-out
        if (-not $pulled) { throw 'The results were not copied out of the sandbox.' }
        Copy-Item (Join-Path $pulled '*') $Out -Recurse -Force
    } finally {
        Stop-ScreenOn
        if (-not $Keep) { & $sbx stop | Out-Null }
    }
}

# The summary: each test's result, with what failed.
$summary = foreach ($t in $tests) {
    $file = Join-Path $Out "$($t.Name).txt"
    if (Test-Path $file) { Get-Content $file } else { "FAIL $($t.Name): no result (exit code $($results[$t.Name]))" }
}
Set-Content (Join-Path $Out 'results.txt') $summary -Encoding UTF8
$failed = @($summary | Where-Object { $_ -like 'FAIL *' })
Write-Host ''
$summary | ForEach-Object { if ($_ -like 'FAIL *') { Write-Host $_ -ForegroundColor Red } else { Write-Host $_ } }
Write-Host ''
$offs = Get-ScreenOffs
if ($offs) { Write-Host "This PC's screen went off during the tests (at $($offs -join ', ')): the checks that read the keyboard focus fail while it is off." -ForegroundColor Yellow }
if ($failed.Count -eq 0) { Write-Host "All $($tests.Count) tests passed. Results: $Out" -ForegroundColor Green; exit 0 }
Write-Host "$($failed.Count) of $($tests.Count) tests failed. Results: $Out" -ForegroundColor Red
exit 1
