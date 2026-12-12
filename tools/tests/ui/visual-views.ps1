<#
.SYNOPSIS
    Visualisations in custom views (opened from a file with /v:, so nothing is saved): a view
    of a saved log has the log's tab and reads all of it, one that leaves out the events rows
    start with says so, and one of two logs has no tab.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\visual.ps1')

New-Item -ItemType Directory -Force $Pictures | Out-Null
# A custom view's file, of these sample logs with this XPath; returns its path.
function New-View([string]$Name, [string[]]$Logs, [string]$Select) {
    $selects = ($Logs | ForEach-Object { "<Select Path=`"file://$(Sample-Path $_)`">$Select</Select>" }) -join ''
    $file = Join-Path $Pictures "$Name.xml"
    Set-Content $file "<ViewerConfig><QueryConfig><QueryNode><Name>$Name</Name><QueryList><Query Id=`"0`" Path=`"file://$(Sample-Path $Logs[0])`">$selects</Query></QueryList></QueryNode></QueryConfig></ViewerConfig>"
    $file
}
function Open-View([string]$File) {
    Start-App "/v:`"$File`"" 'Visual'
    # Read: the count is beside the view's name, or on its Events tab.
    Wait-Until { (Name 'ViewInfo') -or (Element 'VTab0') } | Out-Null
}

Invoke-Run 'view of a saved log' {
    Open-View (New-View 'DNS view' 'dns' '*')
    Check (Wait-Until { Element 'VTab1' }) 'a view of a saved log has its visualisation tab'
    if (Element 'VTab1') {
        Select-Tab 1
        Check (Wait-Until { (Rows 'VList2').Count -eq 7 }) "and reads all of the log, as the saved log does ($((Rows 'VList2').Count) rows)"
    }
}
Invoke-Run 'view of some events' {
    Open-View (New-View 'DNS view of two IDs' 'dns' '*[System[(EventID=3008 or EventID=3020)]]')
    if (Element 'VTab1') { Select-Tab 1 }
    Check (Wait-Until { (Name 'VInfo') -match '\d' -and -not (Element 'VT0_0') }) 'a view without the events rows start with shows a message, not zeros'
}
Invoke-Run 'view of two logs' {
    Open-View (New-View 'Two logs' @('dns', 'tasks') '*')
    Start-Sleep -Seconds 2
    Check (-not (Element 'VTab1')) 'a view of two logs has no visualisation tab'
}
Complete-Test
