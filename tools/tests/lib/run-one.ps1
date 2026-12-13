<#
.SYNOPSIS
    Runs one test and keeps what it printed (<Out>\<name>.log) and its result (<Out>\<name>.txt,
    whose first line is PASS or FAIL). run-tests.ps1 runs it, here or in Windows Sandbox.
.PARAMETER Suite
    ui, admin or engine.
.PARAMETER Name
    The test: a script's name in the suite's folder (visual-dns), or engine-<program> for one of
    core's test programs (engine-unit, or engine-<file> for a file in core\tests).
.PARAMETER Programs
    For engine: the folder of the test programs, as engine-<program>.exe.
.PARAMETER Live
    A file to write each line to as well, as it comes, ending with the result line. In the
    sandbox, run-tests.ps1 shows it while the test runs: sbx exec prints a command's output only
    when the command ends.
#>
param([string]$Suite, [string]$Name, [string]$Out, [switch]$Installed, [string]$Programs, [string]$Live)
$ErrorActionPreference = 'Continue'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
if (-not $Out) { $Out = Join-Path $repo 'target\test-out' }
New-Item -ItemType Directory -Force $Out | Out-Null
$log = Join-Path $Out "$Name.log"
$result = Join-Path $Out "$Name.txt"
Remove-Item $log, $result -ErrorAction SilentlyContinue
if ($Live) {
    New-Item -ItemType Directory -Force (Split-Path $Live) | Out-Null
    Remove-Item $Live -ErrorAction SilentlyContinue
}
$started = Get-Date

function Write-Live([string]$Line) { if ($Live) { Add-Content -Path $Live -Value $Line -Encoding UTF8 } }
# Prints each line as it comes and keeps it in the log.
function Write-Logged { process { $line = "$_"; Add-Content -Path $log -Value $line -Encoding UTF8; Write-Live $line; $line } }

if ($Suite -eq 'engine') {
    $exe = Join-Path $Programs "$Name.exe"
    if (-not (Test-Path $exe)) { Set-Content $result "FAIL ${Name}: no test program $exe"; exit 1 }
    # The tests read the repository's files (definitions, samples, strings) from here, and run
    # in core, as cargo runs them.
    $env:BETTEREVENTVIEWER_REPO = $repo
    Push-Location (Join-Path $repo 'core')
    try { & $exe 2>&1 | Write-Logged } finally { Pop-Location }
    $code = $LASTEXITCODE
    $text = (Get-Content $log) -join "`n"
    $passed = 0; $failed = 0
    foreach ($m in [regex]::Matches($text, 'test result: \w+\. (\d+) passed; (\d+) failed')) { $passed += [int]$m.Groups[1].Value; $failed += [int]$m.Groups[2].Value }
    $failing = @([regex]::Matches($text, '(?m)^test (\S+) \.\.\. FAILED') | ForEach-Object { "  $($_.Groups[1].Value)" })
    if ($code -eq 0 -and $passed -gt 0) { $lines = @("PASS ${Name}: $passed test$(if ($passed -ne 1) { 's' }) passed") }
    elseif ($failed -gt 0) { $lines = @("FAIL ${Name}: $failed of $($passed + $failed) tests failed") + $failing }
    else { $lines = @("FAIL ${Name}: it ended with $code and no test result") }
    Set-Content $result $lines -Encoding UTF8
} else {
    $script = Join-Path $repo "tools\tests\$Suite\$Name.ps1"
    $ps = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
    $arguments = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $script, '-Out', $Out)
    if ($Installed) { $arguments += '-Installed' }
    & $ps @arguments 2>&1 | Write-Logged
    $code = $LASTEXITCODE
    # A test that stopped before Complete-Test (an error in the script itself) wrote no result.
    if (-not (Test-Path $result)) {
        Set-Content $result (@("FAIL ${Name}: it stopped before its result (exit code $code):") + @(Get-Content $log -Tail 6 | ForEach-Object { "  $_" })) -Encoding UTF8
        if ($code -eq 0) { $code = 1 }
    }
}
$took = (Get-Date) - $started
$summary = "{0} ({1:m\:ss})" -f (Get-Content $result -TotalCount 1), $took
Write-Live $summary
$summary
exit $code
