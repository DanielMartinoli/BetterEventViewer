<#
.SYNOPSIS
    The upgrade test's first step, in Windows Sandbox with the earlier version installed: uses
    that version and leaves what a person would have, for after.ps1 to find once the new
    version is installed over it. upgrade-test.ps1 runs it.
.DESCRIPTION
    - Starts the app and closes it, as a first run.
    - Changes settings in its settings file (the theme, the preview pane's side, milliseconds, a
      saved log that is open), and starts and closes the app again: the earlier version must
      keep them.
    - Puts a custom view where the app and Event Viewer keep theirs.
    Prints "ok: ..." or "FAILED: ..." for each thing, and exits with the number that failed.
#>
param([string]$Version, [string]$SavedLog)
$ErrorActionPreference = 'Stop'
if ($env:USERNAME -ne 'WDAGUtilityAccount') { throw 'This changes the machine: run it in Windows Sandbox only.' }
. (Join-Path $PSScriptRoot 'common.ps1')

$package = Get-TestPackage
Check ($package.Version -eq $Version) "version $Version is installed ($($package.Version))"

Use-App
Check (Test-Path $SettingsFile) 'the first run left a settings file'

$mine = [ordered]@{ Theme = 'Dark'; PreviewRight = '0'; ShowMilliseconds = '1'; SavedLogs = $SavedLog }
$lines = @(Get-Content $SettingsFile -ErrorAction SilentlyContinue | Where-Object { ($_ -split '=')[0] -notin $mine.Keys })
# (The file writes a backslash as two.)
Set-Content $SettingsFile ($lines + @($mine.Keys | ForEach-Object { "$_=$($mine[$_].Replace('\', '\\'))" }))
Use-App
$kept = Read-Settings
foreach ($k in $mine.Keys) { Check ($kept[$k] -eq $mine[$k]) "version $Version keeps $k ($($kept[$k]))" }
Copy-Item $SettingsFile (Join-Path $State 'before.ini') -Force

New-Item -ItemType Directory -Force $Views | Out-Null
Set-Content (Join-Path $Views 'upgrade-test.xml') -Encoding UTF8 @'
<ViewerConfig><QueryConfig><QueryParams><Simple><Channel>System</Channel><RelativeTimeInfo>0</RelativeTimeInfo><BySource>False</BySource></Simple></QueryParams><QueryNode><Name>Upgrade test view</Name><Description>Errors in the System log</Description><QueryList><Query Id="0" Path="System"><Select Path="System">*[System[(Level=2)]]</Select></Query></QueryList></QueryNode></QueryConfig></ViewerConfig>
'@
Check (Test-Path (Join-Path $Views 'upgrade-test.xml')) 'a custom view is in the views folder'
exit $script:Failed
