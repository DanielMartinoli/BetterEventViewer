<#
.SYNOPSIS
    The panes: F6 moves the focus from the list to the preview pane, the search box, the log
    tree and back to the list, Shift+F6 the other way; Ctrl+B and the title bar's pane button
    hide and show the log tree, and F6 then passes it by; the splitters move 16 DIPs with the
    arrow keys.
    The focus checks read the system's focus: run them in Windows Sandbox.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\events.ps1')

function Rect([string]$Id) { $e = Element $Id; if ($e) { $e.Current.BoundingRectangle } }
# Which pane has the focus: tree, list, search, preview, or what has it.
function Focus-Pane {
    if (-not (Test-FocusInApp)) { return "another window ($((Focused).Current.Name))" }
    $f = Focused
    if ($f.Current.AutomationId -eq 'SearchBox') { return 'search' }
    $walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
    $e = $f
    while ($e) {
        switch ($e.Current.AutomationId) { 'Tree' { return 'tree' } 'List' { return 'list' } }
        $e = $walker.GetParent($e)
    }
    # The preview pane's elements have no common parent of their own: it is what is past its
    # splitter, on the right of the list or below it.
    $r = $f.Current.BoundingRectangle
    $s = Rect 'PreviewSplitter'
    # (-and and -or bind alike in PowerShell: hence the brackets.)
    $past = if (Preview-Below) { $r.Top -ge $s.Bottom - 1 } else { $r.Left -ge $s.Right - 1 }
    if ($s -and $past) { return 'preview' }
    "'$($f.Current.Name)' ($($f.Current.AutomationId))"
}
# Whether the preview pane is below the list (a small screen) rather than on its right.
function Preview-Below { $s = Rect 'PreviewSplitter'; $s -and $s.Width -gt $s.Height }
function Step([int]$Vk, [switch]$Back) { if ($Back) { Send-HeldKey $ShiftKeys $Vk } else { Key $Vk }; Start-Sleep -Milliseconds 300; Focus-Pane }

Invoke-Run 'F6 and Shift+F6' {
    Start-Log 'tasks' -Settings '1700x1000'
    Select-Row 0 | Out-Null
    Check ((Focus-Pane) -eq 'list') "the list has the focus at first ($(Focus-Pane))"
    $order = @(1..4 | ForEach-Object { Step 0x75 })
    Check (($order -join ', ') -eq 'preview, search, tree, list') "F6 goes to the preview pane, the search box, the tree, then the list ($($order -join ', '))"
    $order = @(1..4 | ForEach-Object { Step 0x75 -Back })
    Check (($order -join ', ') -eq 'tree, search, preview, list') "Shift+F6 goes the other way ($($order -join ', '))"
}

Invoke-Run 'hiding the log tree' {
    Start-Log 'tasks' -Settings '1700x1000'
    Select-Row 0 | Out-Null
    Send-CtrlKey 0x42
    Check (Wait-Until { -not (Element 'Tree') } 5) 'Ctrl+B hides the log tree'
    $order = @(1..3 | ForEach-Object { Step 0x75 })
    Check (($order -join ', ') -eq 'preview, search, list') "F6 then passes it by ($($order -join ', '))"
    Send-CtrlKey 0x42
    Check (Wait-Until { [bool](Element 'Tree') } 5) 'Ctrl+B again shows it'
    Press 'PART_PaneToggleButton'
    Check (Wait-Until { -not (Element 'Tree') } 5) "the title bar's pane button hides it ('$(Name 'PART_PaneToggleButton')')"
    Press 'PART_PaneToggleButton'
    Check (Wait-Until { [bool](Element 'Tree') } 5) 'and shows it again'
}

Invoke-Run 'splitters' {
    Start-Log 'tasks' -Settings '1700x1000'
    $step = 16 * $Scale
    $splitter = Element 'TreeSplitter'
    Check ($splitter -and $splitter.Current.Name -eq 'Resize the log tree' -and $splitter.Current.IsKeyboardFocusable) "the tree's splitter has a name and takes the focus ('$($splitter.Current.Name)')"
    $before = (Rect 'Tree').Width
    $splitter.SetFocus(); Start-Sleep -Milliseconds 300
    Key 0x27
    $wider = (Rect 'Tree').Width
    Key 0x25; Key 0x25
    $narrower = (Rect 'Tree').Width
    Check ([Math]::Abs($wider - $before - $step) -le 2 -and [Math]::Abs($before - $narrower - $step) -le 2) "Right and Left make the tree 16 DIPs wider and narrower ($before, then $wider, then $narrower)"

    # On the list's right the splitter moves with Left and Right; below it, with Up and Down.
    $below = Preview-Below
    $edge = if ($below) { 'Top' } else { 'Left' }
    $toward, $away, $keys = if ($below) { 0x26, 0x28, 'Up and Down' } else { 0x25, 0x27, 'Left and Right' }
    $splitter = Element 'PreviewSplitter'
    $before = (Rect 'PreviewSplitter').$edge
    $splitter.SetFocus(); Start-Sleep -Milliseconds 300
    Key $toward
    $moved = (Rect 'PreviewSplitter').$edge
    Key $away
    $back = (Rect 'PreviewSplitter').$edge
    Check ([Math]::Abs($before - $moved - $step) -le 2 -and [Math]::Abs($back - $before) -le 2) "$keys move the preview pane's splitter 16 DIPs ($before, then $moved, then $back)"
}

Complete-Test
