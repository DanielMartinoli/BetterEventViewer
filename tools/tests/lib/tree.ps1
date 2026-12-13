<#
.SYNOPSIS
    What the log tree's keyboard tests (ui\tree-*.ps1) share: typing in the tree goes to the
    Find a log box, and the keys the tree keeps still work there.
.DESCRIPTION
    - Start-Tree: the app on the System log (settings-TreeTyping.ini), with the focus on its row.
    - Rows, Row, Box, InTree, FocusName, Focus-Row: what the tree and its box show.
    - Send-Burst: characters with no pause between them. (With-Keys, Post and Send-CtrlKey,
      which the tests also use, are in common.ps1.)
    The focus checks read the system's focus, so they fail with another window in front: run
    them in Windows Sandbox (run-tests.ps1 -Sandbox), or leave this PC alone while they run.
#>
. (Join-Path $PSScriptRoot 'common.ps1')

# A settings file of the tests' own, with room for the tree.
Set-TestSettings TreeTyping 1320 900

function Rows { $t = Element 'Tree'; if ($t) { @($t.FindAll([System.Windows.Automation.TreeScope]::Children, [System.Windows.Automation.Condition]::TrueCondition)) } else { @() } }
function Row([string]$Like) { Rows | Where-Object { $_.Current.Name -like $Like } | Select-Object -First 1 }
function Box { Get-UiValue -Id TreeSearch }
# The name of what has the focus, or which other window has it.
function FocusName {
    $f = (Focused).Current
    if (-not (Test-FocusInApp)) { "another window is in front: $($f.Name)" } else { $f.Name }
}
# Whether the focus is on a row of the tree.
function InTree {
    $walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
    $e = $walker.GetParent((Focused))
    while ($e) { if ($e.Current.AutomationId -eq 'Tree') { return $true }; $e = $walker.GetParent($e) }
    $false
}
function Focus-Row([string]$Like) {
    $r = Row $Like
    if (-not $r) { return $false }
    if (-not (Selected $r)) { $r.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select(); Start-Sleep -Milliseconds 500; $r = Row $Like }
    $r.SetFocus(); Start-Sleep -Milliseconds 300
    $true
}

# The app on the System log, in a language (qps-plocm: right to left), with a tree row focused.
function Start-Tree([string]$Language) {
    $arguments = '/c:System'
    if ($Language) { $arguments += " /lang:$Language" }
    Start-App $arguments 'TreeTyping'
    Check (Wait-Until { Row 'System,*' }) 'the tree shows the System log'
    Check (Focus-Row 'System,*') "a tree row takes the focus ($(Focus-Text))"
}

# Characters posted all at once, with no pause between them.
function Send-Burst([string]$Text) {
    foreach ($ch in $Text.ToCharArray()) { Post 0x102 ([int]$ch) }
    Start-Sleep -Milliseconds 800
}
