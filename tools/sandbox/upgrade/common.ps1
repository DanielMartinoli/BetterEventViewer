<#
.SYNOPSIS
    What before.ps1 shares with after.ps1: the installed package, its settings file, and the
    app used as a person uses it (its own settings, not a test's).
#>
function Get-TestPackage {
    $p = @(Get-AppxPackage | Where-Object { $_.Name -eq 'BetterEventViewer' -or $_.Name -like '*.BetterEventViewer' })
    if ($p.Count -ne 1) { throw "Expected one BetterEventViewer package, found $($p.Count)." }
    $p[0]
}
$family = (Get-TestPackage).PackageFamilyName
$UpgradeExe = Join-Path $env:LOCALAPPDATA "Microsoft\WindowsApps\$family\BetterEventViewer.exe"
$SettingsFile = Join-Path $env:LOCALAPPDATA "Packages\$family\LocalState\settings.ini"
$Views = Join-Path $env:ProgramData 'Microsoft\Event Viewer\Views'
# What the steps keep between them.
$State = 'C:\bev\upgrade'
New-Item -ItemType Directory -Force $State | Out-Null

$script:Failed = 0
function Check([bool]$Ok, [string]$What) {
    if ($Ok) { Write-Host "  ok: $What" } else { $script:Failed++; Write-Host "  FAILED: $What" }
}

function Read-Settings {
    $all = @{}
    foreach ($line in Get-Content $SettingsFile -ErrorAction SilentlyContinue) { $k, $v = $line -split '=', 2; if ($k) { $all[$k] = "$v".Replace('\\', '\') } }
    $all
}

# Starts the app with its own settings, waits for its window, and closes it as its Close button does.
function Use-App([int]$Seconds = 5) {
    $before = @(Get-Process BetterEventViewer -ErrorAction SilentlyContinue | ForEach-Object Id)
    Start-Process $UpgradeExe | Out-Null
    $deadline = (Get-Date).AddSeconds(30)
    do {
        Start-Sleep -Milliseconds 200
        $p = Get-Process BetterEventViewer -ErrorAction SilentlyContinue | Where-Object { $before -notcontains $_.Id -and $_.MainWindowHandle -ne 0 } | Select-Object -First 1
    } until ($p -or (Get-Date) -gt $deadline)
    Check ([bool]$p) 'the app shows its window'
    if (-not $p) { return }
    Start-Sleep -Seconds $Seconds
    [void]$p.CloseMainWindow()
    $closed = $p.WaitForExit(15000)
    Check $closed 'the app closes'
    if (-not $closed) { Stop-Process -Id $p.Id -Force }
}
