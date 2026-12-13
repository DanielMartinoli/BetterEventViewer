<#
.SYNOPSIS
    Small windows: in a narrow one the title bar has no name, the search box is a button that
    opens it while it is used (and stays open while it has text), the level chips drop their
    counts but keep them in their names, and the preview pane is below the list; in a short
    one the preview pane steps aside, and Enter still opens an event's properties.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\events.ps1')

$events = Read-Sample 'tasks'
$errors = @($events | Where-Object Level -eq 2).Count
function Width([string]$Id) { (Element $Id).Current.BoundingRectangle.Width }
function Preview-Below {
    $l = (Element 'List').Current.BoundingRectangle
    $p = Element 'Tab0'
    $p -and $p.Current.BoundingRectangle.Top -ge $l.Bottom - 4
}

Invoke-Run 'a wide window' {
    Start-Log 'tasks' -Settings '1500x1000'
    Check ((Name 'AppTitleBar') -eq 'BetterEventViewer' -and (Element 'SearchBox') -and -not (Element 'SearchToggle')) "the title bar has the app's name and the search box ('$(Name 'AppTitleBar')')"
    $script:ChipWidth = Width 'Chip2'
    Check ((Name 'Chip2') -eq "Error: $errors events") "the Error chip shows its count ('$(Name 'Chip2')')"
}

Invoke-Run 'a narrow window' {
    Start-Log 'tasks' -Settings '700x600'
    Check (-not (Name 'AppTitleBar')) "the title bar has no name ('$(Name 'AppTitleBar')')"
    Check ((Element 'SearchToggle') -and -not (Element 'SearchBox')) "the search box is a button ('$(Name 'SearchToggle')')"
    $w = Width 'Chip2'
    Check ($w -lt $script:ChipWidth -and (Name 'Chip2') -eq "Error: $errors events") "the chips drop their counts ($w wide, $($script:ChipWidth) in a wide window) but keep them in their names ('$(Name 'Chip2')')"
    Check (Preview-Below) 'the preview pane is below the list'
    Shot 'narrow window'

    Press 'SearchToggle'
    Check ((Wait-Until { [bool](Element 'SearchBox') } 5) -and -not (Element 'SearchToggle')) 'the button opens the search box'
    Check (Wait-Until { (Focused).Current.AutomationId -eq 'SearchBox' } 3) "with the focus in it ($(Focus-Text))"
    Search 'id:110'
    Check (Wait-Shown 5) "it searches as usual ($((Counts).Text))"
    Select-Row 0 | Out-Null
    Check ([bool](Element 'SearchBox')) 'it stays open while it has text, with the focus in the list'
    Search ''
    Wait-Shown $events.Count | Out-Null
    Select-Row 0 | Out-Null
    Check (Wait-Until { (Element 'SearchToggle') -and -not (Element 'SearchBox') } 5) 'empty and left, it folds back into the button'
    Send-CtrlKey 0x46
    Check (Wait-Until { [bool](Element 'SearchBox') } 5) 'Ctrl+F opens it too'
}

Invoke-Run 'a short window' {
    Start-Log 'tasks' -Settings '1000x460'
    Check (Wait-Until { -not (Element 'Tab0') } 5) 'the preview pane steps aside, so the list keeps its room'
    $seen = @(Rows | Where-Object { -not $_.Current.IsOffscreen }).Count
    Check ($seen -ge 3 -and $seen -lt (Rows).Count) "the list shows a few rows ($seen in view, of $((Rows).Count) made)"
    Select-Row 1 | Out-Null
    $record = (Read-Sample 'tasks')[1].Record
    Key 0x0D
    Check ((Wait-Until { Dialog } 5) -and (Dialog-Name 'FRecord') -eq "$record") "Enter still opens the event's properties (record $(Dialog-Name 'FRecord'))"
    Key 0x1B
    Shot 'short window'
}

Complete-Test
