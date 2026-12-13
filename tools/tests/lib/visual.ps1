<#
.SYNOPSIS
    What the visualisation tests (ui\visual-*.ps1) share: Test-Sample, which drives a
    visualisation on its sample log (core\tests\samples), made for it in Windows Sandbox.
.DESCRIPTION
    A sample is a hashtable that says what is on its page:
      Log      the sample's name (core\tests\samples\<Log>.evtx, ui\src\visuals\<Log>.xml)
      Tab      which tab is its visualisation (1 when left out): a log has a tab for each
               visualisation of its channel, in name order (System has several)
      Tiles    which item of the page is its tiles
      Table    which item is its (first) table
      Open     which row of the table opens ($null when its rows open to nothing: each
               stands for an event itself)
      Counted  whether the first tile counts the table's rows
      Bars     which item is a timeline or chart, if there is one
      Counts   whether a bar counts rows over time (it then stands for no one event)
      Search   text that leaves Found rows of the table, to check the search box
      Crowded  whether the log's name and tabs are too wide together for a narrow window's
               row, so that one of its tabs is in the More tabs menu
#>
. (Join-Path $PSScriptRoot 'common.ps1')

# Settings files of the tests' own: the app's defaults, a light theme, a narrow window (the
# search box folds into a button below 800 DIPs).
Set-TestSettings Visual 1500 1000 'Theme=Dark'
Set-TestSettings VisualLight 1500 1000 'Theme=Light'
Set-TestSettings VisualNarrow 620 900 'Theme=Dark', 'TreePane=0'

function Rows([string]$List) {
    $l = Element $List
    if (-not $l) { return @() }
    @($l.FindAll([System.Windows.Automation.TreeScope]::Children, [System.Windows.Automation.Condition]::TrueCondition))
}
# Chooses tab $n (0 is Events): in the row, or in the More tabs menu when the row has no room
# for it. The menu has the tabs that are not in the row, in their order.
function Select-Tab([int]$n) {
    $tab = Element "VTab$n"
    if ($tab) { $tab.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select(); return }
    $before = @(0..$n | Where-Object { $_ -lt $n -and -not (Element "VTab$_") }).Count
    Invoke-UiMenuItem -Id TabsMore -Item $before -WaitMilliseconds 600 | Out-Null
}
# Types into the search box. A missing box is one failed check, not the end of the run.
function Search([string]$Text) {
    if (-not (Element 'SearchBox')) { Check $false 'the search box is there'; return $false }
    Set-UiValue -Id SearchBox -Value $Text
    $true
}
function Sample-Path([string]$Log) { Join-Path $Repo "core\tests\samples\$Log.evtx" }

<#
    One run on a sample: the app on the saved log, in a language (qps-ploc, the pseudo-locale;
    qps-plocm, right to left) and with a settings file (Visual, VisualLight, VisualNarrow). It
    opens the visualisation's tab and checks: the tab is there, the tiles have numbers, the
    table has the rows the first tile counts, a row opens and closes with the arrow keys, the
    preview pane shows a row's event, Enter goes to that event in the list of events, a timeline
    or chart works from the keyboard, the time range and F5 work, and the search box narrows the
    page.
#>
function Test-Sample($Sample, [string]$Language = '', [string]$Settings = 'Visual') {
    $name = "$($Sample.Log) $Language $Settings".Trim() -replace '\s+', ' '
    Invoke-Run $name {
        $path = Sample-Path $Sample.Log
        $tab = if ($Sample.Tab) { $Sample.Tab } else { 1 }
        $arguments = "/l:`"$path`""
        if ($Language) { $arguments += " /lang:$Language" }
        Start-App $arguments $Settings
        $rtl = $Language -eq 'qps-plocm'

        # The tab strip comes once the log is read: Events, then the visualisation (or, in a
        # narrow window, the More tabs button that has it).
        $tabs = { (Element 'VTab1') -or (Element 'TabsMore') }
        Check (Wait-Until $tabs) 'the log has a visualisation tab'
        if (-not (& $tabs)) { return }
        Check (Selected (Element 'VTab0')) 'the Events tab is selected first'
        # The tabs are in the toolbar's row, beside the log's name: the count is the Events tab's.
        Check (Wait-Until { (Name 'VTab0') -match '\d' } 5) "the Events tab's name says how many events ($(Name 'VTab0'))"
        Check (-not (Name 'ViewInfo')) "and the log's name has nothing beside it ($(Name 'ViewInfo'))"
        if ($Settings -eq 'VisualNarrow') {
            # The log's name stays whole: a tab that does not fit goes into the More tabs menu.
            $menu = [bool](Element 'TabsMore')
            Check ($menu -ne [bool](Element "VTab$tab")) "in a narrow window the visualisation tab is in the row or in the More tabs menu (menu: $menu)"
            if ($Sample.Crowded) { Check $menu 'with the name this log has, it is in the menu' }
            Select-Tab $tab
            if ($menu) { Check (Wait-Until { Selected (Element "VTab$tab") } 5) 'choosing it from the menu selects it, and it is in the row' }
        }
        else { Select-Tab $tab }
        $list = "VList$($Sample.Table)"
        Check (Wait-Until { (Rows $list).Count -gt 0 }) 'the table has rows'
        # The preview pane is the page's: the Events tab's event goes until one is selected here.
        Check (-not ((Name 'Title') -match '\d')) "the preview pane shows no event yet ('$(Name 'Title')')"
        $info = Name 'VInfo'
        Check ($info -match '\d') "the tab says what was read ('$info')"

        # Tiles: numbers, each named with its label. The first counts the table's rows.
        $first = Name "VT$($Sample.Tiles)_0"
        Check ($first -match '\d+$') "the first tile has a number ('$first')"
        $count = if ($first -match '(\d+)$') { [int]$Matches[1] } else { -1 }
        $rows = Rows $list
        if ($Sample.Counted -and $Settings -ne 'VisualNarrow') { Check ($rows.Count -eq $count) "the table has the $count rows the first tile counts (it has $($rows.Count))" }
        Check (-not (Rows $list | Where-Object { -not $_.Current.Name })) 'every row has a name for screen readers'

        $open = 0x27; $close = 0x25   # the arrow that points into the rows, and the other
        if ($rtl) { $open = 0x25; $close = 0x27 }
        if ($null -ne $Sample.Open) {
            # Open a row with the keyboard, then close it.
            $at = $Sample.Open
            $rows[$at].GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select()
            $rows[$at].SetFocus()
            Start-Sleep -Milliseconds 400
            $closed = (Rows $list).Count
            Key $open
            $opened = Rows $list
            Check ($opened.Count -gt $closed) "the arrow key opens the row ($closed rows, then $($opened.Count))"
            Check (Selected $opened[$at]) 'the opened row is still selected'
            Key 0x28   # Down: its first detail row
            Check (Selected (Rows $list)[$at + 1]) 'Down selects the first row under it'
            Check (Wait-Until { (Name 'Title') -match '\d' } 8) "the preview pane shows the row's event ('$(Name 'Title')')"
            Shot $name -Flip:$rtl
            Key $close   # back to the row it is under
            Check (Selected (Rows $list)[$at]) 'the other arrow key goes to the row above'
            Key $close   # close it
            Check ((Rows $list).Count -eq $closed) 'and then closes the row'
            # Enter on a row that stands for an event goes to it in the list of events.
            Key $open; Key 0x28; Key 0x0D
        } else {
            # The table's rows open to nothing: each stands for an event itself.
            $rows[0].GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select()
            $rows[0].SetFocus()
            Start-Sleep -Milliseconds 400
            Check (Wait-Until { (Name 'Title') -match '\d' } 8) "the preview pane shows the row's event ('$(Name 'Title')')"
            Shot $name -Flip:$rtl
            Key 0x0D
        }
        Check (Wait-Until { Selected (Element 'VTab0') } 5) 'Enter goes to the Events tab'
        Check ((Name 'Title') -match '\d') 'with the event shown'

        if ($null -ne $Sample.Bars) {
            # A timeline or chart: one tab stop, the arrow keys go from bar to bar, each bar has
            # a name, the preview pane shows its event and Enter goes to it.
            Select-Tab $tab
            $item = $Sample.Bars
            Check (Wait-Until { Element "VBar${item}_0" }) 'the timeline or chart has bars'
            $last = 0; while (Element "VBar${item}_$($last + 1)") { $last++ }
            $bar = Element "VBar${item}_$last"
            Check ([bool]$bar.Current.Name) 'a bar has a name for screen readers'
            Check ($bar.Current.IsKeyboardFocusable) 'the newest bar is where the Tab key stops'
            if ($last -gt 0) { Check (-not (Element "VBar${item}_0").Current.IsKeyboardFocusable) 'and the others are not tab stops' }
            $bar.SetFocus()
            Start-Sleep -Milliseconds 600
            Check ((Focused).Current.AutomationId -eq "VBar${item}_$last") "a bar takes the keyboard focus ($(Focus-Text))"
            if (-not $Sample.Counts) { Check (Wait-Until { (Name 'Title') -match '\d' } 8) "the preview pane shows the bar's event" }
            if ($last -gt 0) {
                # Home and End go to the ends of the bar's own lane, which may hold only that bar.
                # The newest bar is the last of its lane, so End comes back to it.
                Key 0x24   # Home
                Check ((Focused).Current.AutomationId -match "^VBar${item}_") "Home stays among the bars ($(Focus-Text))"
                Key 0x23   # End
                Check ((Focused).Current.AutomationId -eq "VBar${item}_$last") "End goes back to the newest bar ($(Focus-Text))"
                Key $close
                Check ((Focused).Current.AutomationId -match "^VBar${item}_") "the arrow keys stay among the bars ($(Focus-Text))"
            }
            Key 0x0D
            if ($Sample.Counts) { Start-Sleep -Milliseconds 600; Check (Selected (Element "VTab$tab")) 'Enter on a bar that counts events stays on the tab' }
            else { Check (Wait-Until { Selected (Element 'VTab0') } 5) 'Enter on a bar goes to the Events tab' }
        }

        # Back on the visualisation, the time range can be changed without an error.
        Select-Tab $tab
        Check (Wait-Until { (Rows $list).Count -gt 0 }) 'the tab shows again'
        $range = Element 'VRange'
        $isOption = New-Object System.Windows.Automation.PropertyCondition ([System.Windows.Automation.AutomationElement]::ControlTypeProperty), ([System.Windows.Automation.ControlType]::ListItem)
        if ($range) {
            $range.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern).Expand()
            Start-Sleep -Milliseconds 500
            $options = @($range.FindAll([System.Windows.Automation.TreeScope]::Descendants, $isOption))
            Check ($options.Count -eq 5) "the time range has five choices (it has $($options.Count))"
            if ($options.Count -gt 0) {
                # The first is the last hour: a sample log has nothing that new, unless it was
                # made within the hour.
                $options[0].GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select()
                try { $range.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern).Collapse() } catch {}
                $newest = (Get-WinEvent -Path $path -MaxEvents 1).TimeCreated
                if ($newest -lt (Get-Date).AddMinutes(-65)) { Check (Wait-Until { (Rows $list).Count -eq 0 } 8) 'a range with no events shows no rows' }
                else { Start-Sleep -Seconds 2 }
                $range.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern).Expand()
                Start-Sleep -Milliseconds 500
                $options = @($range.FindAll([System.Windows.Automation.TreeScope]::Descendants, $isOption))
                $options[$options.Count - 1].GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select()
                try { $range.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern).Collapse() } catch {}
                Check (Wait-Until { (Rows $list).Count -gt 0 } 8) 'and everything shows them again'
            }
        } else { Check $false 'the time range box is there' }

        # F5 reads the log again and the tab with it.
        Key 0x74
        Check (Wait-Until { (Rows $list).Count -gt 0 } 10) 'F5 reads the tab again'

        # The level chips are the event list's: a visualisation's rows are not events of one level.
        $chips = { @(1..5 | Where-Object { Element "Chip$_" }).Count }
        Check ((& $chips) -eq 0) 'the level chips are hidden on a visualisation'
        # The search box narrows the visualisation: its rows, and the tiles that count them.
        $all = (Rows $list).Count
        if ($Settings -ne 'VisualNarrow' -and (Search 'no-such-thing-anywhere')) {
            Check (Wait-Until { (Rows $list).Count -eq 0 -and -not (Element "VT$($Sample.Tiles)_0") } 8) 'a search that matches nothing leaves no page'
            Check ((Name 'VInfo') -match '\b0\b') "and the tab says nothing matches ('$(Name 'VInfo')')"
            if ($Sample.Search) {
                Search $Sample.Search | Out-Null
                Check (Wait-Until { (Rows $list).Count -eq $Sample.Found } 8) "searching for '$($Sample.Search)' leaves $($Sample.Found) of the $all rows (it leaves $((Rows $list).Count))"
                $tile = Name "VT$($Sample.Tiles)_0"
                Check ($tile -match "\b$($Sample.Found)$") "and the first tile counts them ('$tile')"
                Key 0x0D   # Enter in the box: nothing to go to, and nothing breaks
                Check ((Selected (Element "VTab$tab")) -and (Rows $list).Count -eq $Sample.Found) 'Enter leaves the visualisation as it is'
            }
            Search '' | Out-Null
            Check (Wait-Until { (Rows $list).Count -eq $all } 8) "an empty search shows all $all rows again (it shows $((Rows $list).Count))"
        }

        if ($Language) {
            # In the pseudo-locale every text of ours is in brackets: a plain tab name or heading
            # is text that is not in a string table.
            Check ((Name "VTab$tab") -match '^\[') "the tab's name is translated ('$(Name "VTab$tab")')"
            Check ((Name 'VInfo') -match '^\[') "the status line is translated ('$(Name 'VInfo')')"
        }
        Select-Tab 0
        Check (Wait-Until { (& $chips) -gt 0 } 5) 'and the chips are back on the Events tab'
    }
}
