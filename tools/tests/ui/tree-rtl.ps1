<#
.SYNOPSIS
    The log tree's keyboard right to left (qps-plocm): typing still goes to the Find a log box,
    and Left and Right swap: Left, the arrow that points into the tree, opens a folder; Right
    goes up and closes.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\tree.ps1')

Invoke-Run 'right to left' {
    Start-Tree qps-plocm
    Send-AppText 'sec'
    Check ((Box) -ceq 'sec' -and (Focused).Current.AutomationId -eq 'TreeSearch') "typing in the tree goes to the box ('$(Box)')"
    Key 0x1B
    Check ((InTree) -and (FocusName) -like 'System,*') "Esc goes back to the selected log ('$(FocusName)')"
    Key 0x27   # Right: the log's folder
    $expanded = FocusName
    Check ((InTree) -and $expanded -notlike 'System,*') "Right goes to the log's folder ('$expanded')"
    Key 0x27
    $collapsed = FocusName
    Check ((InTree) -and $collapsed -ne $expanded) "Right again collapses it, and it keeps the focus ('$collapsed')"
    Key 0x25   # Left
    Check ((InTree) -and (FocusName) -eq $expanded) "Left expands it ('$(FocusName)')"
    Shot 'right to left' -Flip
}
Complete-Test
