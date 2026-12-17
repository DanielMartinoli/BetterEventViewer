<#
.SYNOPSIS
    An audit of every surface the tests can reach, from the accessibility tree a screen reader
    is given: the window on a log, a visualisation, the Overview, its menus and context menus
    (an event's, a column header's, the tree's rows), and the dialogs. The rules are in
    lib\audit.ps1; the administrator tests audit the dialogs only they open.

    In English: every control has a name; nothing that takes the keyboard is nameless; nothing
    that is pressed is smaller than a pointer target; no two controls side by side have the
    same name. In the pseudo-translation (/lang:qps-ploc): every name a person reads is from
    the string table (a name left in plain English is text written in code or markup).
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\events.ps1')

. (Join-Path $PSScriptRoot '..\lib\audit.ps1')

# Every surface, in the language the app was started in.
function Audit-All([switch]$Translated) {
    Check-Surface 'the window on a log' (Root) -Translated:$Translated
    Select-Row 0
    Check-Surface 'the window with an event selected' (Root) -Translated:$Translated

    foreach ($button in 'MoreButton', 'SearchOptions') {
        Press $button
        $menu = Wait-Until { @(Menu-Items).Count -gt 0 } 5
        Check $menu "$button opens a menu"
        Check-Surface "the $button menu" (Root) -Translated:$Translated
        Key 0x1B
    }

    # The dialogs the More menu opens, by their place in it (the same in every language).
    if (-not $Translated) {
        Press 'MoreButton'
        Wait-Until { @(Menu-Items).Count -gt 0 } 5 | Out-Null
        $names = @(Menu-Items | ForEach-Object { $_.Current.Name })
        Key 0x1B
        $script:MenuDialogs = @(0..($names.Count - 1) | Where-Object { $names[$_] -like 'Add/Remove Columns*' -or $names[$_] -like 'Create Custom View*' -or $names[$_] -like 'Connect to*' -or $names[$_] -like 'Attach*' })
        Check ($script:MenuDialogs.Count -ge 3) "the More menu has the dialogs to audit ($($names -join ' | '))"
    }
    foreach ($i in $script:MenuDialogs) {
        Press 'MoreButton'
        Wait-Until { @(Menu-Items).Count -gt $i } 5 | Out-Null
        $item = @(Menu-Items)[$i]
        $name = $item.Current.Name
        # (One that can't be chosen for this log, a task for a saved file say, is left.)
        if (-not $item.Current.IsEnabled) { Key 0x1B; continue }
        try { $item.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke() } catch { Check $false "'$name' can be chosen" "$_"; Key 0x1B; continue }
        if (-not (Wait-Until { [bool](Dialog) } 5)) { Check $false "'$name' opens a dialog"; Key 0x1B; continue }
        Check-Surface "the dialog of '$name'" (Dialog) -Translated:$Translated
        Key 0x1B
        Wait-Until { -not (Dialog) } 5 | Out-Null
    }

    foreach ($d in @(@('SettingsButton', 'Settings'), @('HelpButton', 'Help'), @('FilterButton', 'the Filter dialog'), @('PropertiesButton', 'Event Properties'))) {
        Press $d[0]
        if (-not (Wait-Until { [bool](Dialog) } 5)) { Check $false "$($d[0]) opens $($d[1])"; continue }
        Check-Surface $d[1] (Dialog) -Translated:$Translated
        if ($d[0] -eq 'HelpButton') {
            foreach ($tab in 1, 2) {
                Select-Id "Tab$tab" 2>$null
                $t = In-Dialog "Tab$tab"; if ($t) { $t.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select(); Start-Sleep -Milliseconds 500 }
                Check-Surface "Help, tab $tab" (Dialog) -Translated:$Translated
            }
        }
        Key 0x1B
        Wait-Until { -not (Dialog) } 5 | Out-Null
    }

    # The context menus (the Menu key): an event's, a column header's, and each kind of row
    # the tree has (the Overview, a folder, a log, a saved log, a custom view when there is
    # one). A tree row is focused, not selected, so the log stays open.
    Select-Row 0 | Out-Null
    Audit-Menu 'the context menu of an event' -Translated:$Translated
    $header = Element 'H2'
    if ($header) { $header.SetFocus(); Start-Sleep -Milliseconds 300; Audit-Menu 'the context menu of a column header' -Translated:$Translated }
    $rows = @(Tree-Items)
    Check ($rows.Count -ge 4) "the tree has rows to open menus on ($($rows.Count))"
    $opened = 0
    foreach ($i in 0..([Math]::Min($rows.Count, 12) - 1)) {
        $row = @(Tree-Items)[$i]
        if (-not $row -or $row.Current.IsOffscreen) { continue }
        try { $row.SetFocus() } catch { continue }
        Start-Sleep -Milliseconds 300
        Key 0x5D
        # (A row with nothing to do has no menu.)
        if (-not (Wait-Until { @(Menu-Items).Count -gt 0 } 2)) { continue }
        $opened++
        Check-Surface "the context menu of tree row $i" (Root) -Translated:$Translated
        Key 0x1B
    }
    Check ($opened -ge 2) "tree rows open context menus ($opened of them)"
}

# The menu the Menu key opens on what has the focus.
function Audit-Menu([string]$What, [switch]$Translated) {
    Key 0x5D
    if (-not (Wait-Until { @(Menu-Items).Count -gt 0 } 5)) { Check $false "$What opens"; return }
    Check-Surface $What (Root) -Translated:$Translated
    Key 0x1B
}

Invoke-Run 'in English' {
    Start-Log 'tasks'
    Audit-All
}

Invoke-Run 'a visualisation, in English' {
    Start-Fresh "/l:`"$(Sample-File 'services')`""
    Check (Wait-Until { [bool](Element 'VTab1') } 15) 'the services sample has visualisation tabs'
    foreach ($tab in 1..6) { if (Element "VTab$tab") { Select-Id "VTab$tab"; Start-Sleep -Milliseconds 900; Check-Surface "visualisation tab $tab ('$(Name "VTab$tab")')" (Root) } }
}

Invoke-Run 'the Overview, in English' {
    Start-Fresh ''
    Check (Wait-Until { [bool](Element 'Top0') } 30) 'the Overview has its lists'
    Check-Surface 'the Overview' (Root)
}

Invoke-Run 'in the pseudo-translation' {
    Start-Fresh "/l:`"$(Sample-File 'tasks')`" /lang:qps-ploc"
    Check (Wait-Until { @(Rows).Count -gt 0 } 15) 'the sample is read'
    Audit-All -Translated
}

Invoke-Run 'a visualisation, in the pseudo-translation' {
    Start-Fresh "/l:`"$(Sample-File 'services')`" /lang:qps-ploc"
    Check (Wait-Until { [bool](Element 'VTab1') } 15) 'the services sample has visualisation tabs'
    foreach ($tab in 1..6) { if (Element "VTab$tab") { Select-Id "VTab$tab"; Start-Sleep -Milliseconds 900; Check-Surface "visualisation tab $tab" (Root) -Translated } }
}

Complete-Test
