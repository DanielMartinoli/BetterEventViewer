<#
.SYNOPSIS
    An audit of every surface the tests can reach, from the accessibility tree a screen reader
    is given: the window on a log, a visualisation, its menus, and the Settings, Help, Filter
    and Event Properties dialogs.

    In English: every control has a name; nothing that takes the keyboard is nameless; nothing
    that is pressed is smaller than a pointer target; no two controls side by side have the
    same name. In the pseudo-translation (/lang:qps-ploc): every name a person reads is from
    the string table (a name left in plain English is text written in code or markup).
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\events.ps1')

$A = [System.Windows.Automation.AutomationElement]
$T = [System.Windows.Automation.ControlType]
# The least a thing that is pressed measures, each way (WCAG 2.2, 2.5.8), in pixels at 100%.
$Target = 24
# Controls: each must say what it is.
$Controls = @($T::Button, $T::Edit, $T::ComboBox, $T::CheckBox, $T::RadioButton, $T::List, $T::Tab, $T::TabItem, $T::Hyperlink, $T::MenuItem,
    $T::Slider, $T::SplitButton, $T::ListItem, $T::Tree, $T::TreeItem, $T::Window)
# Controls that are pressed: each must be big enough to hit.
$Pressed = @($T::Button, $T::CheckBox, $T::RadioButton, $T::ComboBox, $T::TabItem, $T::Hyperlink, $T::SplitButton)
# Parts of a control that Windows draws and names itself (a scroll bar's buttons, a text box's
# clear button, a window's caption buttons).
$Parts = @($T::ScrollBar, $T::Thumb, $T::TitleBar)
# Where the names are an event's own data (its source, its message), not the app's words.
$Data = @('List', 'Tree', 'Scroller', 'Body', 'Code', 'Friendly', 'XmlBox', 'FolderList')

Add-Type -Namespace '' -Name AuditNative -MemberDefinition '[DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hwnd);'

# Walks the tree under $root (three items of each list are enough: its rows are alike) and
# returns what is wrong, a line each. $Translated: the app is in the pseudo-translation.
function Audit($root, [switch]$Translated) {
    $walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
    $found = New-Object System.Collections.Generic.List[string]
    $dpi = 1.0
    try { $dpi = [Math]::Max(1.0, [AuditNative]::GetDpiForWindow((Get-Process -Id $script:AppPid).MainWindowHandle) / 96.0) } catch {}
    function Visit($e, [bool]$data, [bool]$part, [bool]$clipped) {
        $c = $e.Current
        $type = $c.ControlType
        $kind = $type.ProgrammaticName -replace 'ControlType\.', ''
        $id = $c.AutomationId
        $where = "$kind '$($c.Name)'" + $(if ($id) { " ($id)" })
        $part = $part -or $Parts -contains $type
        if (-not $c.IsOffscreen -and -not $part) {
                        # (A menu's own pop-up has no name in WinUI; a screen reader says "menu" and reads its items.)
            if (-not $c.Name -and $type -ne $T::Menu -and ($Controls -contains $type -or $c.IsKeyboardFocusable)) { $found.Add("no name: $where") }
            $r = $c.BoundingRectangle
            if ($Pressed -contains $type -and $c.IsEnabled -and -not $clipped -and -not $r.IsEmpty -and ($r.Width / $dpi -lt $Target - 0.5 -or $r.Height / $dpi -lt $Target - 0.5)) {
                $found.Add(("small target ({0:0}x{1:0}): {2}" -f ($r.Width / $dpi), ($r.Height / $dpi), $where))
            }
            # A name in plain English in the pseudo-translation: three letters together, none of
            # them accented, and no bracket.
            if ($Translated -and -not $data -and $c.Name -cmatch '[A-Za-z]{3}' -and $c.Name -notmatch '[\[\]]' -and $c.Name -notmatch '[À-ɏḀ-ỿ]') {
                $found.Add("not translated: $where")
            }
        }
        $data = $data -or ($Data -contains $id)
        $names = @{}
        $items = 0
        # A row half scrolled out of view measures only the part in view: it is not small if
        # another of its kind beside it is big enough.
        $tall = @{}
        $child = $walker.GetFirstChild($e)
        while ($child) {
            $cr = $child.Current.BoundingRectangle
            if (-not $cr.IsEmpty -and $cr.Height / $dpi -ge $Target - 0.5) { $tall["$($child.Current.ControlType.ProgrammaticName)"] = $true }
            $child = $walker.GetNextSibling($child)
        }
        $child = $walker.GetFirstChild($e)
        while ($child) {
            $cc = $child.Current
            $isItem = $cc.ControlType -eq $T::ListItem
            if ($isItem) { $items++ }
            if (-not $isItem -or $items -le 3) {
                # Two controls of one kind beside each other with one name can't be told apart.
                if (-not $part -and -not $data -and $cc.Name -and -not $cc.IsOffscreen -and $Pressed -contains $cc.ControlType) {
                    $key = "$($cc.ControlType.Id)|$($cc.Name)"
                    if ($names[$key]) { $found.Add("same name twice: $($cc.ControlType.ProgrammaticName -replace 'ControlType\.', '') '$($cc.Name)'") }
                    $names[$key] = $true
                }
                Visit $child $data $part ([bool]$tall["$($cc.ControlType.ProgrammaticName)"])
            }
            $child = $walker.GetNextSibling($child)
        }
    }
    Visit $root $false $false $false
    $found | Sort-Object -Unique
}

function Check-Surface([string]$What, $root, [switch]$Translated) {
    if (-not $root) { Check $false "$What is there to audit"; return }
    $found = @(Audit $root -Translated:$Translated)
    Check ($found.Count -eq 0) "$What`: nothing wrong in its accessibility tree" ($found -join "`n")
}

function Root { & $UiModule { Get-TestAppRoot 0 } }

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
