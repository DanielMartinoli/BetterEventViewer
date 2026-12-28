<#
.SYNOPSIS
    Makes the AI insights trial's set (tools\ai-trial\set\<item>.txt): every sample page and 30 sample
    events, as text, as the app gives them to Windows' language model.

.DESCRIPTION
    The trial (docs\specs\ai-insights.md, "The trial") asks the real model about each item of
    the set, on a computer that has it, with the app's own instructions:
    BetterEventViewer.exe /ai-trial:<the set folder> (the Dev package only), which writes the answers beside it, in set-answers.

    The texts come from the engine (core\src\visual\digest.rs) through the console example
    (core\examples\visual.rs), over the synthetic sample logs in core\tests\samples, so they hold
    nothing from a real computer. Values are written as the example writes them, which is close
    to the app's way but not the same (times, sizes).

    The events are chosen by source and ID: the first of each in its sample. Ten are well known,
    ten ordinary and ten obscure, so the trial shows how the model does with each.

.EXAMPLE
    .\tools\ai-trial\make-set.ps1
#>
param(
    # The most characters a page's text may have (the app fits it to the model's own limit).
    [int]$PageChars = 6000
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 3.0
$repo = Resolve-Path (Join-Path $PSScriptRoot '..\..')
$samples = Join-Path $repo 'core\tests\samples'
$visuals = Join-Path $repo 'ui\src\visuals'

# The events: (sample, source, event ID, group).
$events = @(
    @('restarts', 'Microsoft-Windows-Kernel-Power', 41, 'well-known'),
    @('restarts', 'EventLog', 6008, 'well-known'),
    @('restarts', 'User32', 1074, 'well-known'),
    @('app-crashes', 'Application Error', 1000, 'well-known'),
    @('services', 'Service Control Manager', 7031, 'well-known'),
    @('services', 'Service Control Manager', 7045, 'well-known'),
    @('sign-ins', 'Microsoft-Windows-Security-Auditing', 4625, 'well-known'),
    @('sign-ins', 'Microsoft-Windows-Security-Auditing', 4624, 'well-known'),
    @('security-changes', 'Microsoft-Windows-Eventlog', 1102, 'well-known'),
    @('windows-update', 'Microsoft-Windows-WindowsUpdateClient', 20, 'well-known'),

    @('app-crashes', 'Application Hang', 1002, 'ordinary'),
    @('app-crashes', '.NET Runtime', 1026, 'ordinary'),
    @('disks', 'disk', 7, 'ordinary'),
    @('disks', 'Microsoft-Windows-Ntfs', 98, 'ordinary'),
    @('software-installs', 'MsiInstaller', 1033, 'ordinary'),
    @('defender', 'Microsoft-Windows-Windows Defender', 1116, 'ordinary'),
    @('tasks', 'Microsoft-Windows-TaskScheduler', 129, 'ordinary'),
    @('remote-desktop', 'Microsoft-Windows-TerminalServices-LocalSessionManager', 21, 'ordinary'),
    @('devices', 'Microsoft-Windows-Kernel-PnP', 411, 'ordinary'),
    @('wlan', 'Microsoft-Windows-WLAN-AutoConfig', 8002, 'ordinary'),

    @('app-packages', 'Microsoft-Windows-AppXDeployment-Server', 5507, 'obscure'),
    @('certificates', 'Microsoft-Windows-CAPI2', 11, 'obscure'),
    @('code-integrity', 'Microsoft-Windows-CodeIntegrity', 3089, 'obscure'),
    @('device-management', 'Microsoft-Windows-DeviceManagement-Enterprise-Diagnostics-Provider', 813, 'obscure'),
    @('entra', 'Microsoft-Windows-AAD', 1098, 'obscure'),
    @('laps', 'Microsoft-Windows-LAPS', 10022, 'obscure'),
    @('bitlocker', 'Microsoft-Windows-BitLocker-API', 845, 'obscure'),
    @('bits-transfers', 'Microsoft-Windows-Bits-Client', 16403, 'obscure'),
    @('disks', 'Microsoft-Windows-WHEA-Logger', 17, 'obscure'),
    @('smb-client', 'Microsoft-Windows-SMBClient', 30803, 'obscure')
)

# The example's text on stdout; its counts (stderr) are let through to the console.
function Get-Text([string[]]$arguments) {
    Push-Location $repo
    try {
        $out = & cargo run -q -p evtcore --example visual -- @arguments
        if ($LASTEXITCODE -ne 0) { throw "visual $($arguments -join ' ') failed" }
    } finally {
        Pop-Location
    }
    ($out -join "`n").Trim()
}

Push-Location $repo
try { & cargo build -q -p evtcore --example visual; if ($LASTEXITCODE -ne 0) { throw 'building the example failed' } } finally { Pop-Location }

$items = [System.Collections.Generic.List[object]]::new()
foreach ($definition in Get-ChildItem $visuals -Filter *.xml | Sort-Object Name) {
    $log = Join-Path $samples "$($definition.BaseName).evtx"
    if (-not (Test-Path $log)) { continue }
    Write-Host "page  $($definition.BaseName)"
    $items.Add([ordered]@{
        id     = "page-$($definition.BaseName)"
        kind   = 'page'
        group  = 'page'
        source = "ui/src/visuals/$($definition.Name) over core/tests/samples/$($definition.BaseName).evtx"
        text   = Get-Text @($definition.FullName, $log, 'digest', "$PageChars")
    })
}
foreach ($e in $events) {
    $sample, $source, $id, $group = $e
    $log = Join-Path $samples "$sample.evtx"
    $found = Get-WinEvent -Path $log | Where-Object { $_.ProviderName -eq $source -and $_.Id -eq $id } | Select-Object -Last 1
    if (-not $found) { throw "$sample.evtx has no event $id from $source" }
    Write-Host "event $sample $source $id (record $($found.RecordId))"
    $items.Add([ordered]@{
        id     = "event-$sample-$id"
        kind   = 'event'
        group  = $group
        source = "core/tests/samples/$sample.evtx, record $($found.RecordId) ($source $id)"
        text   = Get-Text @('event', $log, "$($found.RecordId)")
    })
}

# One file per item: its header lines, a blank line, then the text (what the app reads).
$dir = Join-Path $PSScriptRoot 'set'
if (Test-Path $dir) { Get-ChildItem $dir -Filter *.txt | Remove-Item }
New-Item -ItemType Directory -Force $dir | Out-Null
foreach ($item in $items) {
    $file = "kind: $($item.kind)`ngroup: $($item.group)`nsource: $($item.source)`n`n$($item.text)`n"
    [IO.File]::WriteAllText((Join-Path $dir "$($item.id).txt"), $file)
}
Write-Host "$($items.Count) items in $dir"
