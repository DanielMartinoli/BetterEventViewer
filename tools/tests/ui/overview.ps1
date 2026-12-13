<#
.SYNOPSIS
    The Overview and Summary, which a first start shows: it reads the administrative logs and
    says when; it has the six tiles, three or two to a line as the width allows, the restarts,
    the app crashes and the most frequent problems; a problem's row opens its log searched for
    that event, and a restart's row opens its event in the System log.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\events.ps1')

$classes = 'Critical', 'Error', 'Warning', 'Information', 'Audit Success', 'Audit Failure'
function Texts {
    $root = & $UiModule { Get-TestAppRoot 0 }
    $isText = [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Text)
    @($root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $isText))
}
function Text-Like([string]$Like) { Texts | Where-Object { $_.Current.Name -like $Like } | Select-Object -First 1 }
# How many lines the tiles take: the number of different heights their names are at.
function Tile-Lines {
    $tops = @(Texts | Where-Object { $classes -contains $_.Current.Name } | ForEach-Object { [int]$_.Current.BoundingRectangle.Top } | Sort-Object -Unique)
    $tops.Count
}
function Open-Overview([string]$Size) {
    Start-Fresh '' @($Size)
    Check ((Wait-Until { (Name 'ViewTitle') -eq 'Overview and Summary' } 10) -and (Tree-Selected) -like 'BetterEventViewer (Local)*') "a first start shows the Overview ('$(Name 'ViewTitle')', tree: '$(Tree-Selected)')"
    Check ((Wait-Until { Text-Like 'Last refreshed *' } 90)) "it reads the administrative logs and says when ('$((Text-Like 'Last refreshed *').Current.Name)')"
}

Invoke-Run 'the Overview' {
    Open-Overview '1500x1000'
    $tiles = @($classes | Where-Object { -not (Text-Like $_) })
    Check ($tiles.Count -eq 0) "it has a tile for each type of event (missing: $($tiles -join ', '))"
    Check ((Tile-Lines) -eq 2) "three to a line, in a wide window ($(Tile-Lines) lines)"
    foreach ($section in 'Summary of administrative events (last 7 days)', 'Restarts and shutdowns (last * days)', 'App crashes (last * days)', 'Most frequent problems') {
        Check ([bool](Text-Like $section)) "it has '$section'"
    }
    Shot 'overview'

    $top = Element 'Top0'
    if (-not $top) {
        Check ([bool](Text-Like 'No critical events, errors or warnings in the last 7 days.')) 'with no problems it says so'
        return
    }
    $say = $top.Current.Name
    Check ($say -match '^(.+?), event ID (\d+), (.+?), (.+?): \d') "a problem's row says its type, event, source and log ('$say')"
    $id, $log = [int]$Matches[2], $Matches[4]
    Press 'Top0'
    # The title ends with the log's last part: a log under Applications and Services Logs is
    # shortened ('DeviceSetupManager > Admin'). The event's Log Name says which log it is.
    $last = ($log -split '/')[-1]
    Check ((Wait-Until { (Name 'ViewTitle') -like "*$last" } 10) -and (Get-UiValue -Id SearchBox) -like "id:$id source:*") "selecting it opens its log, searched for event $id ('$(Name 'ViewTitle')', '$(Get-UiValue -Id SearchBox)')"
    $ids = @(Wait-Until { (Shown) -gt 0 } 20 | Out-Null; Row-Ids | Sort-Object -Unique)
    Check ((Shown) -gt 0 -and ($ids -join ',') -eq "$id") "and the list has only that event ($((Counts).Text); IDs $($ids -join ', '))"
    Select-Row 0 | Out-Null
    Check (Wait-Until { (Field 'FLog') -eq $log } 10) "from $log ('$(Field 'FLog')')"
}

Invoke-Run 'a restart''s row' {
    Open-Overview '1500x1000'
    $row = Element 'Shutdown0'
    if (-not $row) {
        Check ([bool](Text-Like 'No restarts or shutdowns are recorded in this period.')) 'with no restarts it says so'
        return
    }
    Check ($row.Current.HelpText -eq 'Select a row to open its event in the log.') "a restart's row says what it opens ('$($row.Current.Name)')"
    Press 'Shutdown0'
    Check ((Wait-Until { (Name 'ViewTitle') -eq 'System' } 10) -and -not (Get-UiValue -Id SearchBox)) "selecting it opens the System log, not searched ('$(Name 'ViewTitle')')"
    Check (Wait-Until { (Field 'FLog') -eq 'System' -and (Field 'FSource') -and (Selected-Rows).Count -eq 1 } 30) "with its event selected ($(Field 'FSource'), event $(Field 'FEventId'))"
}

Invoke-Run 'a narrower window' {
    Open-Overview '1000x800'
    Check ((Tile-Lines) -eq 3) "the tiles are two to a line ($(Tile-Lines) lines)"
    Shot 'overview narrow'
}

Complete-Test
