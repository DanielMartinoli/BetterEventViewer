<#
.SYNOPSIS
    What the tests share. Each test script dot-sources this (or a file in lib\ that does) after
    its parameters, -Out and -Installed.
.DESCRIPTION
    A test is one script in a suite's folder (ui\, admin\) that checks one thing, in one or more
    runs, each with an app of its own. run-tests.ps1 runs them one by one, here or in Windows
    Sandbox; one can also be run by hand:
        .\tools\tests\ui\visual-dns.ps1

    - Start-App, Stop-App: the app under test (the debug build, or with -Installed the installed
      package), with a settings file of the test's own (Set-TestSettings), never the person's.
    - Element, Name, Selected, Focused, Wait-Until, Key, Shot: reading and driving it, with
      tools\ui-test\UiTest.psm1.
    - Invoke-Run: one run: what it checks, then the app ended, a picture if the run stopped on an
      error, and a check that the app logged nothing (%TEMP%\BetterEventViewer.log, only the
      lines the run added).
    - Check: one check. Complete-Test: the test's result, in <Out>\<test>.txt and the exit code.
#>
$ErrorActionPreference = 'Stop'
$Repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
Import-Module (Join-Path $Repo 'tools\ui-test\UiTest.psm1') -Force
Add-Type -AssemblyName System.Windows.Forms
$UiModule = Get-Module UiTest

# The test: the first script on the call stack that is not one of these shared files.
$TestName = [IO.Path]::GetFileNameWithoutExtension((Get-PSCallStack |
            Where-Object { $_.ScriptName -and (Split-Path $_.ScriptName) -ne $PSScriptRoot } | Select-Object -First 1).ScriptName)
if (-not $Out) { $Out = Join-Path $Repo 'target\test-out' }
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
# Pictures and other files of this test's own.
$Pictures = Join-Path $Out $TestName

# Windows Sandbox signs in as this account: tests that change the machine run only there.
$InSandbox = $env:USERNAME -eq 'WDAGUtilityAccount'

# The app under test, where it keeps its settings, and where it logs. Installed, it is the Dev
# package (in a sandbox, whichever package was installed there: it may be the Store's).
if ($Installed) {
    $package = @(Get-AppxPackage | Where-Object { $_.Name -eq 'BetterEventViewer' -or ($InSandbox -and $_.Name -like '*.BetterEventViewer') }) |
        Sort-Object { $_.Name -ne 'BetterEventViewer' } | Select-Object -First 1
    if (-not $package) { throw 'BetterEventViewer is not installed: ui\packaging\package.ps1 -Register installs the Dev package.' }
    $family = $package.PackageFamilyName
    $AppExe = Join-Path $env:LOCALAPPDATA "Microsoft\WindowsApps\$family\BetterEventViewer.exe"
    $DataFolder = Join-Path $env:LOCALAPPDATA "Packages\$family\LocalState"
    $AppLogs = @((Join-Path $env:TEMP 'BetterEventViewer.log'), (Join-Path $env:LOCALAPPDATA "Packages\$family\LocalCache\Local\Temp\BetterEventViewer.log"))
} else {
    $AppExe = Join-Path $Repo 'target\debug\BetterEventViewer.exe'
    if (-not (Test-Path $AppExe)) { throw "No debug build ($AppExe): run cargo build first." }
    $DataFolder = Join-Path $env:LOCALAPPDATA 'BetterEventViewer'
    $AppLogs = @(Join-Path $env:TEMP 'BetterEventViewer.log')
}
New-Item -ItemType Directory -Force $DataFolder | Out-Null

# The display: sizes in settings files are pixels, and the tests' are in DIPs, as the app's
# layouts are. (UiTest makes this process DPI-aware, so the DPI read here is the display's.)
$screen = [System.Drawing.Graphics]::FromHwnd([IntPtr]::Zero)
$Scale = $screen.DpiX / 96
$screen.Dispose()
$WorkArea = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea

<#
    Writes settings-<Name>.ini: a window of Width x Height DIPs (no larger than the screen: a
    sandbox's is small) and any other settings, such as 'Theme=Light'.
#>
function Set-TestSettings([string]$Name, [int]$Width, [int]$Height, [string[]]$More) {
    $w = [Math]::Min([int]($Width * $Scale), $WorkArea.Width)
    $h = [Math]::Min([int]($Height * $Scale), $WorkArea.Height)
    Set-Content (Join-Path $DataFolder "settings-$Name.ini") (@("WindowSize=${w}x$h") + $More)
}

function Start-App([string]$Arguments, [string]$Settings, [int]$WaitSeconds = 4) {
    if (-not $Settings) { throw 'Start-App needs a settings file of the test''s own.' }
    $script:AppPid = Start-TestApp -Exe $AppExe -AppArgs $Arguments -Settings $Settings -WaitSeconds $WaitSeconds
}
function Stop-App { try { Stop-TestApp } catch {} }

function Element([string]$Id) { & $UiModule { param($i) try { Find-UiElement 0 $i } catch { $null } } $Id }
function Name([string]$Id) { $e = Element $Id; if ($e) { $e.Current.Name } else { $null } }
function Selected($e) { try { $e.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Current.IsSelected } catch { $false } }
function Focused { [System.Windows.Automation.AutomationElement]::FocusedElement }
# Whether the keyboard focus is in the app. The focus is the system's: with another window in
# front (on a PC someone is using), it is that window's, and focus checks fail. (Some elements
# report no process, 0: their nearest ancestor that does says whose they are.)
function Test-FocusInApp {
    $walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
    $e = Focused
    while ($e) {
        $owner = $e.Current.ProcessId
        if ($owner -ne 0) { return $owner -eq $script:AppPid }
        $e = $walker.GetParent($e)
    }
    $false
}
# What has the keyboard focus, for a check's message.
function Focus-Text {
    $f = (Focused).Current
    if (-not (Test-FocusInApp)) { "another window has it: '$($f.Name)'" } else { "it is on '$($f.Name)' ($($f.AutomationId))" }
}
function Wait-Until([scriptblock]$Done, [int]$Seconds = 15) {
    $deadline = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $deadline) { if (& $Done) { return $true }; Start-Sleep -Milliseconds 200 }
    $false
}
function Key([int]$Vk) { Send-AppKey -Vk $Vk; Start-Sleep -Milliseconds 500 }
# A picture of the app's window, in the test's folder. -Flip for a right-to-left window.
function Shot([string]$Name, [switch]$Flip) {
    New-Item -ItemType Directory -Force $Pictures | Out-Null
    Get-AppScreenshot -Out (Join-Path $Pictures "$($Name -replace '[^\w.-]+', '-').png") -Flip:$Flip | Out-Null
}

$Checks = 0
$Failures = New-Object System.Collections.Generic.List[string]
$Run = $TestName
# One check. $Detail (a command's output, say) is shown only when it fails.
function Check([bool]$Ok, [string]$What, [string]$Detail) {
    $script:Checks++
    if ($Ok) { Write-Host "  ok: $What"; return }
    if ($Detail) { $What += ": $($Detail.Trim() -replace '\s*\n\s*', '; ')" }
    $script:Failures.Add("$($script:Run): $What")
    Write-Host "  FAILED: $What" -ForegroundColor Red
}

function Get-AppLog { foreach ($f in $AppLogs) { if (Test-Path $f) { Get-Content $f } } }

<#
    One run of the test, named for its results: runs $Body, which starts the app, then ends the
    app and checks that it logged nothing. An error that stops the run is a failed check, with a
    picture of the window as it was.
#>
function Invoke-Run([string]$Name, [scriptblock]$Body) {
    $script:Run = $Name
    Write-Host "== $Name"
    $logged = @(Get-AppLog).Count
    try { & $Body }
    catch {
        $at = $_.InvocationInfo
        $where = if ($at.ScriptName) { " (line $($at.ScriptLineNumber) of $(Split-Path $at.ScriptName -Leaf))" } else { '' }
        Check $false "the run stopped: $($_.Exception.Message)$where"
        try { Shot "$Name stopped" } catch {}
    } finally { Stop-App }
    $added = @(Get-AppLog | Select-Object -Skip $logged)
    Check ($added.Count -eq 0) "the app logged nothing (it logged: $(($added | Select-Object -First 2) -join ' | '))"
}

# The test's result: <Out>\<test>.txt, and exit code 0 if every check passed.
function Complete-Test {
    $lines = @()
    if ($script:Checks -eq 0) { $lines += "FAIL ${TestName}: no checks ran" }
    elseif ($script:Failures.Count -eq 0) { $lines += "PASS ${TestName}: $($script:Checks) checks passed" }
    else {
        $lines += "FAIL ${TestName}: $($script:Failures.Count) of $($script:Checks) checks failed"
        $lines += $script:Failures | ForEach-Object { "  $_" }
    }
    Set-Content (Join-Path $Out "$TestName.txt") $lines -Encoding UTF8
    Write-Host ''
    $lines | ForEach-Object { Write-Host $_ }
    if ($lines[0] -like 'PASS*') { exit 0 }
    exit 1
}
