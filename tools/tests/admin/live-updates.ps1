<#
.SYNOPSIS
    Live updates: an event written to the open log appears at the top of the list by itself,
    and only if the search lets it through; with Live updates paused it does not, until F5 or
    turning them on again.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\admin.ps1')

$source = 'BevLiveTest'
function Write-Event([int]$Id) { eventcreate /L APPLICATION /T INFORMATION /SO $source /ID $Id /D "live update test $Id" | Out-Null }
# Whether the list's first row is the event with this ID (the newest first).
function On-Top([int]$Id) { (Row-Id (Rows)[0]) -eq $Id }

Invoke-Run 'live updates' {
    Write-Event 900
    Start-App '/c:Application' 'Admin'
    Wait-Until { (Counts).Total -gt 0 } | Out-Null
    $total = (Counts).Total
    Check ((Name 'LiveButton') -eq 'Live updates: on') "live updates are on at first ('$(Name 'LiveButton')')"

    Write-Event 903
    Check ((Wait-Until { (Counts).Total -eq $total + 1 } 15) -and (On-Top 903)) "a new event appears at the top by itself ($((Counts).Text); first row: event $(Row-Id (Rows)[0]))"

    Search "id:903,905"
    Wait-Until { (Shown) -ge 1 } 5 | Out-Null
    $shown = Shown
    Write-Event 904
    Write-Event 905
    Check ((Wait-Until { (Shown) -eq $shown + 1 } 15) -and (On-Top 905)) "with a search, only the new events it lets through ($((Counts).Text))"
    Search ''

    Press 'LiveButton'
    Check ((Name 'LiveButton') -eq 'Live updates: paused') "the button pauses them ('$(Name 'LiveButton')')"
    $total = (Counts).Total
    Write-Event 906
    Start-Sleep 6
    Check ((Counts).Total -eq $total -and -not (On-Top 906)) "then a new event does not appear ($((Counts).Text))"
    Key 0x74
    Check ((Wait-Until { (Counts).Total -eq $total + 1 } 15) -and (On-Top 906)) "until F5 reads the log again ($((Counts).Text))"

    Write-Event 907
    Start-Sleep 3
    Press 'LiveButton'
    Check ((Name 'LiveButton') -eq 'Live updates: on' -and (Wait-Until { On-Top 907 } 15)) "turning them on again reads what was missed ($((Counts).Text))"
    Write-Event 908
    Check (Wait-Until { On-Top 908 } 15) 'and new events appear again'
}

Complete-Test
