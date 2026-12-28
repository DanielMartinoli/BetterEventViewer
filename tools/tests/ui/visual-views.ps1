<#
.SYNOPSIS
    Visualisations in custom views (opened from a file with /v:, so nothing is saved): a view
    of a saved log has the log's tab and reads all of it, one that leaves out the events rows
    start with says so, and one of two logs has no tab. Also a saved log that never had those
    events: its message speaks of a filter only when there is one.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\visual.ps1')

New-Item -ItemType Directory -Force $Pictures | Out-Null
# A custom view's file, of these saved logs with this XPath; returns its path.
function New-View([string]$Name, [string[]]$Files, [string]$Select) {
    $selects = ($Files | ForEach-Object { "<Select Path=`"file://$_`">$Select</Select>" }) -join ''
    $file = Join-Path $Pictures "$Name.xml"
    Set-Content $file "<ViewerConfig><QueryConfig><QueryNode><Name>$Name</Name><QueryList><Query Id=`"0`" Path=`"file://$($Files[0])`">$selects</Query></QueryList></QueryNode></QueryConfig></ViewerConfig>"
    $file
}
function Open-View([string]$File) {
    Start-App "/v:`"$File`"" 'Visual'
    # Read: the count is beside the view's name, or on its Events tab.
    Wait-Until { (Name 'ViewInfo') -or (Element 'VTab0') } | Out-Null
}

Invoke-Run 'view of a saved log' {
    Open-View (New-View 'DNS view' (Sample-Path 'dns') '*')
    Check (Wait-Until { Element 'VTab1' }) 'a view of a saved log has its visualisation tab'
    if (Element 'VTab1') {
        Select-Tab 1
        Check (Wait-Until { (Rows 'VList2').Count -eq 7 }) "and reads all of the log, as the saved log does ($((Rows 'VList2').Count) rows)"
    }
}
Invoke-Run 'view of some events' {
    Open-View (New-View 'DNS view of two IDs' (Sample-Path 'dns') '*[System[(EventID=3008 or EventID=3020)]]')
    if (Element 'VTab1') { Select-Tab 1 }
    Check (Wait-Until { (Name 'VInfo') -match '\d' -and -not (Element 'VT0_0') }) 'a view without the events rows start with shows a message, not zeros'
    Check ((Name 'VMessage') -match 'filter') "and it says a filter may leave them out ('$(Name 'VMessage')')"
}

# A saved log of those events only, where nothing is filtered out.
$partial = Join-Path $Pictures 'dns-partial.evtx'
# Its tab, once it has a message in place of its page.
function Open-Message {
    Check (Wait-Until { Element 'VTab1' }) 'the log has its visualisation tab'
    if (Element 'VTab1') { Select-Tab 1 }
    Check (Wait-Until { Name 'VMessage' }) 'the tab shows a message'
}
Invoke-Run 'log without the events' {
    wevtutil epl (Sample-Path 'dns') $partial /lf:true /ow:true '/q:*[System[(EventID=3008 or EventID=3020)]]'
    if ($LASTEXITCODE -ne 0) { throw "wevtutil could not write $partial ($LASTEXITCODE)." }
    Start-App "/l:`"$partial`"" 'Visual'
    Open-Message
    $plain = Name 'VMessage'
    Check ($plain -and $plain -notmatch 'filter') "with no filter on, it does not mention one ('$plain')"
    # A search that finds events, though they make no row, is a filter; without it there is none.
    if (Search 'id:3008') {
        Check (Wait-Until { (Name 'VMessage') -match 'filter' } 8) "with a search it does ('$(Name 'VMessage')')"
        Search '' | Out-Null
        Check (Wait-Until { (Name 'VMessage') -eq $plain } 8) "and without it, no longer ('$(Name 'VMessage')')"
    }
}
Invoke-Run 'view of all of that log' {
    Open-View (New-View 'Partial DNS view' $partial '*')
    Open-Message
    Check ((Name 'VMessage') -and (Name 'VMessage') -notmatch 'filter') "a view of every event is no filter ('$(Name 'VMessage')')"
}
Invoke-Run 'view of two logs' {
    Open-View (New-View 'Two logs' @((Sample-Path 'dns'), (Sample-Path 'tasks')) '*')
    Start-Sleep -Seconds 2
    Check (-not (Element 'VTab1')) 'a view of two logs has no visualisation tab'
}
Complete-Test
