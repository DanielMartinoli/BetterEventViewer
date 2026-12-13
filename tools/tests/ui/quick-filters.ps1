<#
.SYNOPSIS
    The quick filters from an event, in the preview pane's Filter by this event menu and the
    list's context menu: Show Only Event ID, Show Only Source, Hide Event ID (added to what is in
    the search box) and Events Around This Time; each puts its search in the search box, and the
    event stays selected.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\events.ps1')

$events = Read-Sample 'tasks'
$total = $events.Count
function Box { Get-UiValue -Id SearchBox }
function Filter-Menu([string]$Item) { Press 'FilterEventButton'; Pick $Item | Out-Null; Start-Sleep -Milliseconds 500 }

Invoke-Run 'the preview pane''s menu' {
    Start-Log 'tasks'
    $row = Select-Row 1
    $id = Row-Id $row; $record = Field 'FRecord'
    $same = @($events | Where-Object Id -eq $id).Count
    Filter-Menu "Show Only Event ID $id"
    Check ((Box) -eq "id:$id" -and (Wait-Shown $same 5)) "Show Only Event ID $id searches for it ('$(Box)': $((Counts).Text))"
    Check ((Field 'FRecord') -eq $record -and @(Selected-Rows).Count -eq 1) "the event stays selected (record $(Field 'FRecord'))"

    Search ''
    Select-Row 1 | Out-Null
    Filter-Menu 'Show Only Source*'
    Check ((Box) -eq 'source:Microsoft-Windows-TaskScheduler' -and (Wait-Shown $total 5)) "Show Only Source searches for its source ('$(Box)')"

    Search 'level:information'
    Select-Row 0 | Out-Null
    $row = (Rows)[0]; $id = Row-Id $row
    $left = @($events | Where-Object { $_.Level -in 0, 4 -and $_.Id -ne $id }).Count
    Filter-Menu "Hide Event ID $id"
    Check ((Box) -eq "level:information -id:$id" -and (Wait-Shown $left 5)) "Hide Event ID adds to the search ('$(Box)': $((Counts).Text))"
    Shot 'hide event id'
}

Invoke-Run 'events around this time' {
    Start-Log 'tasks'
    $row = Select-Row 2
    $record = Field 'FRecord'
    $time = ($events | Where-Object Record -eq ([int]$record)).Time
    $near = @($events | Where-Object { [Math]::Abs(($_.Time - $time).TotalMinutes) -le 5 }).Count
    Filter-Menu 'Events Around This Time'
    Pick 'Current Log' | Out-Null
    $box = Box
    $from = $time.AddMinutes(-5).ToString('yyyy-MM-ddTHH:mm'); $to = $time.AddMinutes(5).ToString('yyyy-MM-ddTHH:mm')
    Check ($box -like "time:$from*..$to*") "it searches for five minutes either side of the event ('$box')"
    Check ((Wait-Shown $near 5) -and (Field 'FRecord') -eq $record) "the list shows those events, with the event still selected ($((Counts).Text))"
}

Invoke-Run 'the list''s context menu' {
    Start-Log 'tasks'
    $row = Select-Row 3
    $id = Row-Id $row
    Key 0x5D   # the Menu key
    Pick "Show Only Event ID $id" | Out-Null
    Check ((Box) -eq "id:$id" -and (Wait-Shown @($events | Where-Object Id -eq $id).Count 5)) "the list's menu has the same filters ('$(Box)': $((Counts).Text))"
    Select-Row 0 | Out-Null
    Key 0x5D
    Pick 'Events Around This Time' | Out-Null
    Pick 'Windows Logs' | Out-Null
    Check ((Box) -like 'time:*..*' -and (Name 'ViewTitle') -eq 'tasks.evtx') "for a saved log, In Windows Logs searches the log itself ('$(Box)', $(Name 'ViewTitle'))"
}

Complete-Test
