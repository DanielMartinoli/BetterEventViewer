<#
.SYNOPSIS
    The event list sorts by a column: a header sorts by its column (numbers and times largest
    first, text from A), again the other way, and its name says how; Enter on a header sorts
    too, and Ctrl+Right and Ctrl+Left change its column's width.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\events.ps1')

$events = Read-Sample 'tasks'
$newest = ($events | Sort-Object Time, Record -Descending | Select-Object -First 1).Record
$oldest = ($events | Sort-Object Time, Record | Select-Object -First 1).Record
$ids = $events | ForEach-Object Id | Sort-Object
function Ordered([int[]]$List, [switch]$Descending) {
    for ($i = 1; $i -lt $List.Count; $i++) {
        if ($Descending -and $List[$i] -gt $List[$i - 1]) { return $false }
        if (-not $Descending -and $List[$i] -lt $List[$i - 1]) { return $false }
    }
    $List.Count -gt 1
}
# The record of the list's first row. (Sorted again, the list keeps the selected event in view:
# the first of the rows made need not be the first row. Home goes to it.)
function First-Record { Select-Row 0 | Out-Null; Key 0x24; [int](Field 'FRecord') }

Invoke-Run 'sorting by a column' {
    Start-Log 'tasks'
    Check ((Name 'H1') -like 'Date and Time*descending*') "at first the list is sorted by time, newest first ('$(Name 'H1')')"
    Check ((First-Record) -eq $newest) "the first row is the newest event (record $newest)"

    Press 'H3'
    Check ((Name 'H3') -like 'Event ID*descending*') "the Event ID header sorts by ID, largest first ('$(Name 'H3')')"
    Check ((Name 'H1') -eq 'Date and Time') "the Date and Time header no longer says it is sorted ('$(Name 'H1')')"
    $shown = @(Row-Ids)
    Check ((Ordered $shown -Descending) -and $shown[0] -eq $ids[-1]) "the rows go from the largest ID down ($($shown[0..5] -join ', ') ...)"
    Press 'H3'
    Check ((Name 'H3') -like 'Event ID*ascending*') "again, it sorts the other way ('$(Name 'H3')')"
    $shown = @(Row-Ids)
    Check ((Ordered $shown) -and $shown[0] -eq $ids[0]) "the rows go from the smallest ID up ($($shown[0..5] -join ', ') ...)"

    Press 'H2'
    Check ((Name 'H2') -like 'Source*ascending*') "a text column sorts from A first ('$(Name 'H2')')"

    Press 'H1'
    Check ((Name 'H1') -like 'Date and Time*descending*') "the Date and Time header sorts newest first ('$(Name 'H1')')"
    Check ((First-Record) -eq $newest) "the first row is the newest event again"
    Press 'H1'
    Check ((Name 'H1') -like 'Date and Time*ascending*') "and again, oldest first ('$(Name 'H1')')"
    Check ((First-Record) -eq $oldest) "the first row is the oldest event (record $oldest)"
    Shot 'oldest first'
}

Invoke-Run 'the headers from the keyboard' {
    Start-Log 'tasks'
    $header = Element 'H3'
    $header.SetFocus(); Start-Sleep -Milliseconds 400
    Check ((Focused).Current.AutomationId -eq 'H3') "a header takes the focus ($(Focus-Text))"
    Key 0x0D
    Check ((Name 'H3') -like 'Event ID*descending*') "Enter on it sorts by its column ('$(Name 'H3')')"

    $header = Element 'H2'
    $header.SetFocus(); Start-Sleep -Milliseconds 400
    $before = $header.Current.BoundingRectangle.Width
    Send-CtrlKey 0x27   # Ctrl+Right
    $wider = (Element 'H2').Current.BoundingRectangle.Width
    Check ([Math]::Abs($wider - $before - 16 * $Scale) -le 2) "Ctrl+Right widens the column by 16 ($before to $wider pixels)"
    Send-CtrlKey 0x25   # Ctrl+Left
    Send-CtrlKey 0x25
    $narrower = (Element 'H2').Current.BoundingRectangle.Width
    Check ([Math]::Abs($before - $narrower - 16 * $Scale) -le 2) "Ctrl+Left narrows it ($wider to $narrower pixels)"
    Key 0x27            # Right alone moves on, and changes nothing
    Check ([Math]::Abs((Element 'H2').Current.BoundingRectangle.Width - $narrower) -le 1) 'Right without Ctrl leaves the width alone'
}

Complete-Test
