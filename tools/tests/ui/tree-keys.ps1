<#
.SYNOPSIS
    The keys the log tree keeps, though typing goes to the Find a log box: Up, Down, Left, Right,
    Space, Enter, F6 and the numpad's +, - and *.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\tree.ps1')

Invoke-Run 'keys the tree keeps' {
    Start-Tree
    Key 0x26   # Up
    Check ((InTree) -and (FocusName) -like 'Setup*') "Up moves to the log above ('$(FocusName)')"
    Key 0x28
    Check ((InTree) -and (FocusName) -like 'System,*') "Down moves back ('$(FocusName)')"
    Key 0x25   # Left, on a log: its folder
    Check ((InTree) -and (FocusName) -like 'Windows Logs, expanded') "Left goes to the log's folder ('$(FocusName)')"
    Key 0x25
    Check ((FocusName) -like 'Windows Logs, collapsed') "Left again collapses it ('$(FocusName)')"
    Key 0x27   # Right
    Check ((FocusName) -like 'Windows Logs, expanded') "Right expands it ('$(FocusName)')"
    Key 0x6D   # numpad -
    Check ((InTree) -and (FocusName) -like 'Windows Logs, collapsed') "the numpad's - collapses it ('$(FocusName)')"
    Key 0x6B   # numpad +
    Check ((InTree) -and (FocusName) -like 'Windows Logs, expanded') "the numpad's + expands it ('$(FocusName)')"
    Check ((Box) -eq '') "and neither typed into the box ('$(Box)')"
    Key 0x20   # Space
    Check ((InTree) -and (Box) -eq '') 'Space stays with the tree'
    Key 0x75   # F6: moves to the next pane, and is not a character
    Check ((Box) -eq '') 'F6 types nothing into the box'
    Check (Focus-Row 'Applications and Services Logs*') 'the Applications and Services Logs folder takes the focus'
    # The tree is a virtual list: only the rows in view are in the accessibility tree, so its
    # length is read from how much of it is in view.
    $inView = { (Element 'Tree').GetCurrentPattern([System.Windows.Automation.ScrollPattern]::Pattern).Current.VerticalViewSize }
    Key 0x6D
    $folded = & $inView
    Key 0x6A   # numpad *
    $open = & $inView
    $names = @(Rows | ForEach-Object { $_.Current.Name })
    $at = [array]::IndexOf($names, ($names | Where-Object { $_ -like 'Applications and Services Logs*' } | Select-Object -First 1))
    $below = if ($at -ge 0) { @($names | Select-Object -Skip ($at + 1)) } else { @() }
    Check ($open -lt $folded / 4 -and $names[$at] -like '*, expanded') "the numpad's * expands the folder and what is in it ($([int]$folded)% of the tree in view, then $([int]$open)%)"
    Check ($below.Count -gt 0 -and -not ($below | Where-Object { $_ -like '*, collapsed' })) 'every folder in it is expanded'
    Check ((InTree) -and (Box) -eq '') "and nothing is typed into the box ('$(Box)')"
    Key 0x6D
    Check ([int](& $inView) -eq [int]$folded) "the numpad's - collapses it again ($([int](& $inView))% in view)"
    Check (Focus-Row 'System,*') 'the System log takes the focus again'
    Key 0x0D
    Check (Wait-Until { -not (InTree) -and (Focused).Current.AutomationId -ne 'TreeSearch' } 5) "Enter on a log goes to its events ('$(FocusName)')"
    Check ((Box) -eq '') 'and types nothing into the box'
}
Complete-Test
