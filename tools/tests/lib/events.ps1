<#
.SYNOPSIS
    What the tests of the event list share (ui\list-*.ps1, preview, search and the others): a
    sample log (core\tests\samples) opened as a saved log, so that what the app shows can be
    checked against what Windows reads from the same file.
.DESCRIPTION
    - Start-Log: the app on a sample (settings-Events.ini), once its events are read. Start-Fresh:
      the app with any arguments, on the same fresh settings.
    - Read-Sample: the sample's events as Windows reads them (Get-WinEvent), newest first.
    - Counts: how many events the list shows, and of how many. Rows, Row-Ids, Select-Row: the
      list's rows (those in view and just beyond), their event IDs, choosing one.
    - Field: a field of the preview pane (FSource, FEventId, FRecord, ...). Search: the search box.
    - Tree-Items, Tree-Item, Tree-Selected, Select-TreeItem: the log tree's rows.
    The focus checks read the system's focus, so they fail with another window in front: run
    them in Windows Sandbox (run-tests.ps1 -Sandbox), or leave this PC alone while they run.
#>
. (Join-Path $PSScriptRoot 'common.ps1')

$Samples = Join-Path $Repo 'core\tests\samples'

function Sample-File([string]$Name) { Join-Path $Samples "$Name.evtx" }

# The sample's events as Windows reads them: newest first, as the list shows them at first.
function Read-Sample([string]$Name = 'tasks') {
    @(Get-WinEvent -Path (Sample-File $Name) -ErrorAction Stop | ForEach-Object {
            [pscustomobject]@{ Id = $_.Id; Level = [int]$_.Level; Source = $_.ProviderName; Record = $_.RecordId; Time = $_.TimeCreated
                Message = $_.Message; Task = $_.TaskDisplayName; TaskNumber = [int]$_.Task; Log = $_.LogName }
        })
}

# "40 events" or "5 of 40 events": on the Events tab when the log has visualisations, beside the
# title when it has none.
function Counts {
    $text = Name 'VTab0'
    if (-not $text) { $text = Name 'ViewInfo' }
    $n = @([regex]::Matches("$text", '\d[\d,.]*') | ForEach-Object { [int]($_.Value -replace '[,.]', '') })
    if ($n.Count -ge 2) { [pscustomobject]@{ Shown = $n[0]; Total = $n[1]; Text = $text } }
    elseif ($n.Count -eq 1) { [pscustomobject]@{ Shown = $n[0]; Total = $n[0]; Text = $text } }
    else { [pscustomobject]@{ Shown = -1; Total = -1; Text = $text } }
}
function Shown { (Counts).Shown }
function Wait-Shown([int]$N, [int]$Seconds = 10) { Wait-Until { (Shown) -eq $N } $Seconds }

# The app with these arguments and settings of its own, as on a first run (settings-Events.ini).
function Start-Fresh([string]$Arguments, [string[]]$Settings = @()) {
    $size = @($Settings | Where-Object { $_ -match '^\d+x\d+$' })
    $w, $h = if ($size) { $size[0] -split 'x' } else { 1500, 1000 }
    Set-TestSettings Events $w $h @($Settings | Where-Object { $_ -notmatch '^\d+x\d+$' })
    Start-App $Arguments 'Events'
}
# The log tree's rows (those in view and just beyond), the first like a name, the one selected.
function Tree-Items { $t = Element 'Tree'; if ($t) { @($t.FindAll([System.Windows.Automation.TreeScope]::Children, [System.Windows.Automation.Condition]::TrueCondition)) } else { @() } }
function Tree-Item([string]$Like) { Tree-Items | Where-Object { $_.Current.Name -like $Like } | Select-Object -First 1 }
function Tree-Selected { Tree-Items | Where-Object { Selected $_ } | ForEach-Object { $_.Current.Name } | Select-Object -First 1 }
# Selects a tree row and gives it the focus (for the Menu key); false when there is none.
function Select-TreeItem([string]$Like) {
    $r = Tree-Item $Like
    if (-not $r) { return $false }
    $r.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select(); Start-Sleep -Milliseconds 600
    $r = Tree-Item $Like
    if ($r) { $r.SetFocus(); Start-Sleep -Milliseconds 300 }
    [bool]$r
}

# The app on a sample log, once it has read it, with settings of its own: those the app saves as
# it runs (the tab chosen, the columns) are not left from the run before. $More: other arguments
# (/lang:qps-ploc). $Settings: other settings ('Theme=Light'), or a window size ('1000x700').
function Start-Log([string]$Sample = 'tasks', [string]$More = '', [string[]]$Settings = @()) {
    Start-Fresh "/l:`"$(Sample-File $Sample)`" $More".Trim() $Settings
    $expected = @(Read-Sample $Sample).Count
    Check (Wait-Until { (Counts).Total -eq $expected }) "the $Sample sample is read: $expected events ('$((Counts).Text)')"
}

# The list's rows that are realised (in view, and a few beyond), in order.
function Rows {
    $list = Element 'List'
    if (-not $list) { return @() }
    $isItem = New-Object System.Windows.Automation.PropertyCondition ([System.Windows.Automation.AutomationElement]::ControlTypeProperty), ([System.Windows.Automation.ControlType]::ListItem)
    @($list.FindAll([System.Windows.Automation.TreeScope]::Children, $isItem))
}
# A row's event ID, from its name: "Information, <time>, <source>, event ID 102, ...".
function Row-Id($Row) { if ($Row.Current.Name -match 'event ID (\d+)') { [int]$Matches[1] } else { -1 } }
function Row-Ids { Rows | ForEach-Object { Row-Id $_ } }
function Row-Level($Row) { ($Row.Current.Name -split ',')[0] }
# Selects row $Index (of those realised) and gives it the focus.
function Select-Row([int]$Index) {
    $row = (Rows)[$Index]
    $row.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select()
    Start-Sleep -Milliseconds 400
    $row = (Rows)[$Index]
    $row.SetFocus(); Start-Sleep -Milliseconds 400
    $row
}
function Selected-Rows { @(Rows | Where-Object { Selected $_ }) }
# Whether the focus is on a row of the list.
function Test-FocusInList {
    if (-not (Test-FocusInApp)) { return $false }
    $walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
    $e = $walker.GetParent((Focused))
    while ($e) { if ($e.Current.AutomationId -eq 'List') { return $true }; $e = $walker.GetParent($e) }
    $false
}

# A field of the preview pane, by its x:Name: FEventId, FSource, FLevel, FRecord, Message, ...
function Field([string]$Id) { Name $Id }

# Types into the search box (as typing would) and waits for the list to follow.
function Search([string]$Text) { Set-UiValue -Id SearchBox -Value $Text; Start-Sleep -Milliseconds 900 }
