<#
.SYNOPSIS
    Typing in the log tree goes to the Find a log box: typed text lands in the box with its
    first character, capitals and digits as typed, also when typed with no pause; Esc, Down
    and Enter in the box go back to the tree (Down wherever the caret is, and Shift+Down
    selects text); and Ctrl+L goes to the box and types nothing.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\tree.ps1')

Invoke-Run 'typing in the tree' {
    Start-Tree
    Check (InTree) "the focus is in the tree ($(Focus-Text))"
    $all = (Rows).Count
    Send-AppText 'sec'
    Check ((Box) -ceq 'sec') "typing 'sec' in the tree puts 'sec' in the box ('$(Box)')"
    Check ((Focused).Current.AutomationId -eq 'TreeSearch') "and the box has the focus ($(Focus-Text))"
    Check ((Rows).Count -ne $all -and (Row 'Security*')) 'and the tree shows the logs that match'
    Key 0x1B   # Esc
    Check ((Box) -eq '') 'Esc in the box clears it'
    Check ((InTree) -and (FocusName) -like 'System,*') "and goes back to the selected log ('$(FocusName)')"
    Send-AppText 'K'
    Check ((Box) -ceq 'K') "a capital letter typed in the tree stays a capital ('$(Box)')"
    Send-AppText 'ernel'
    Check ((Box) -ceq 'Kernel') "and the rest goes on in the box ('$(Box)')"
    Key 0x28   # Down
    Check (InTree) "Down in the box goes to the tree ($(Focus-Text))"
    Check ((Box) -ceq 'Kernel') 'and keeps the search'
    $first = FocusName
    Check (Selected (Focused)) "on the first matching log, selected ('$first')"
    Send-AppText '4'
    Check ((Box) -eq '4') "a digit typed in the tree starts a new search ('$(Box)')"
    Key 0x1B
    Check ((InTree) -and (FocusName) -eq $first) "Esc goes back to that log, though the whole tree shows again ('$(FocusName)')"
    Send-Burst 'system'
    Check ((Box) -ceq 'system') "text typed with no pause loses nothing ('$(Box)')"
    Key 0x0D   # Enter
    Check ((InTree) -and (FocusName) -like 'System,*') "Enter in the box opens the first match, in the tree ('$(FocusName)')"
    Send-AppText '-'
    Check ((Box) -eq '-') "a '-' typed (not the numpad's) goes to the box too ('$(Box)')"
    Key 0x1B
}

Invoke-Run 'Down with the caret before the end' {
    Start-Tree
    Send-AppText 'kernel'
    Key 0x24   # Home: the caret before the text, where the text box would keep Down
    With-Keys @(0x10, 0xA0) { Post 0x100 0x28; Post 0x101 0x28 0xC0000001 }   # Shift+Down
    Check ((Focused).Current.AutomationId -eq 'TreeSearch') "Shift+Down stays in the box, to select text ($(Focus-Text))"
    Key 0x24
    Key 0x28   # Down
    Check (InTree) "Down goes to the tree from anywhere in the text ($(Focus-Text))"
    Check ((Box) -ceq 'kernel') 'and keeps the search'
    Key 0x1B
}

Invoke-Run 'Ctrl+L' {
    Start-Tree
    Send-CtrlKey 0x4C
    Check ((Focused).Current.AutomationId -eq 'TreeSearch') "Ctrl+L goes to the box ($(Focus-Text))"
    Check ((Box) -eq '') 'and types nothing into it'
    Key 0x1B
    Check ((InTree) -and (FocusName) -like 'System,*') "Esc goes back to the tree ('$(FocusName)')"
}
Complete-Test
