<#
.SYNOPSIS
    The upgrade test's second step, in Windows Sandbox once the new version is installed over
    the earlier one: what before.ps1 left is still there, and the new version uses it.
    upgrade-test.ps1 runs it (through tools\tests\lib\run-one.ps1, as a test).
.DESCRIPTION
    - One package is installed, at the new version.
    - The settings file has the settings the earlier version kept.
    - The app starts with its own settings (not a test's), shows the saved log that was open
      and the custom view, logs nothing, and leaves the settings as they were.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\..\tests\lib\events.ps1')
if (-not $InSandbox) { throw 'Run it in Windows Sandbox only.' }

$version = if ((Get-Content (Join-Path $Repo 'Cargo.toml') -Raw) -match '(?m)^version\s*=\s*"([^"]+)"') { "$($Matches[1]).0" }
$settings = Join-Path $DataFolder 'settings.ini'
function Read-Ini([string]$file) {
    $all = @{}
    foreach ($line in Get-Content $file -ErrorAction SilentlyContinue) { $k, $v = $line -split '=', 2; if ($k) { $all[$k] = "$v".Replace('\\', '\') } }
    $all
}
$before = Read-Ini 'C:\bev\upgrade\before.ini'
$mine = 'Theme', 'PreviewRight', 'ShowMilliseconds', 'SavedLogs'

$packages = @(Get-AppxPackage | Where-Object { $_.Name -eq 'BetterEventViewer' -or $_.Name -like '*.BetterEventViewer' })
Check ($packages.Count -eq 1 -and $packages[0].Version -eq $version) "one package is installed, version $version ($($packages.Version -join ', '))"
Check ($before.Count -gt 0) 'the first step left its copy of the settings'
$now = Read-Ini $settings
foreach ($k in $mine) { Check ($now[$k] -eq $before[$k] -and $now[$k]) "the update kept $k ($($now[$k]))" }

Invoke-Run 'the new version with the old settings' {
    # Its own settings.ini: an empty name is no name (see ui/src/settings.rs).
    $script:AppPid = Start-TestApp -Exe $AppExe -AppArgs '' -Settings ''
    Check ([bool](Wait-Until { [bool](Element 'Tree') } 30)) 'the app starts'
    # A folder is opened as a person opens it: selected, then Right.
    function Open-Folder([string]$like) {
        $folder = Tree-Item $like
        if (-not $folder -or $folder.Current.Name -notlike '*collapsed*') { return }
        $folder.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select(); $folder.SetFocus()
        Start-Sleep -Milliseconds 400; Key 0x27; Start-Sleep 1
    }
    $saved = Split-Path $before['SavedLogs'] -Leaf
    Open-Folder 'Saved Logs*'
    Check ([bool](Wait-Until { [bool](Tree-Item "*$saved*") } 10)) "the saved log that was open is in the tree ($saved)"
    Open-Folder 'Custom Views*'
    Check ([bool](Wait-Until { [bool](Tree-Item '*Upgrade test view*') } 10)) "the custom view is in the tree ($((Tree-Items | ForEach-Object { $_.Current.Name }) -join ' | '))"
    Shot 'after the update'
}
$after = Read-Ini $settings
foreach ($k in $mine) { Check ($after[$k] -eq $before[$k]) "the new version leaves $k as it was ($($after[$k]))" }
Complete-Test
