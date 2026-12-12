<#
.SYNOPSIS
    Drives the app through every visualisation, on the sample logs made for them
    (core\tests\samples), and reports what is wrong. Build the app first (cargo build).
.DESCRIPTION
    For each sample log it starts a test instance on the saved log, opens the visualisation's
    tab and checks: the tab is there, the tiles have numbers, the table has the rows the
    first tile counts, a row opens and closes with the arrow keys, the preview pane shows a
    row's event, Enter goes to that event in the list of events, and the app logged no error
    (%TEMP%\BetterEventViewer.log). It does this in English and in the pseudo-locale, then
    once more in the light theme and in a narrow window.

    It only ever touches the instances it starts, with settings files of its own
    (settings-Visual*.ini), never the person's.
.PARAMETER Pictures
    A folder for a picture of each run (default target\visual-test).
.PARAMETER Only
    Run just these samples, for example -Only dns,tasks.
.EXAMPLE
    .\tools\ui-test\Test-Visualisations.ps1
#>
param([string]$Pictures = 'target\visual-test', [string[]]$Only)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
Set-Location $repo
Import-Module (Join-Path $PSScriptRoot 'UiTest.psm1') -Force
$module = Get-Module UiTest
$appLog = Join-Path $env:TEMP 'BetterEventViewer.log'
New-Item -ItemType Directory -Force $Pictures | Out-Null

# The sample logs, and for each page: which of its items are its tiles and its (first) table,
# which row of the table opens (none when its rows open to nothing), whether the first tile
# counts the table's rows, and which item is a timeline or chart. A chart whose bars count rows
# over time has Counts: such a bar stands for no one event. A log whose name and tabs are too
# wide together for a narrow window's row is Crowded: one of its tabs is in the More tabs menu.
$samples = @(@(
        @{ Log = 'dns'; Tiles = 0; Bars = 1; Counts = $true; Table = 2; Open = 0; Counted = $true; Search = 'name.invalid'; Found = 1 }
        @{ Log = 'certificates'; Tiles = 0; Table = 1; Open = 0; Counted = $true }
        @{ Log = 'tasks'; Tiles = 0; Table = 1; Open = 0; Counted = $true; Search = 'id:101'; Found = 1 }
        @{ Log = 'device-sync'; Tiles = 0; Bars = 1; Table = 2; Open = 1; Counted = $true }
        @{ Log = 'group-policy'; Tiles = 0; Bars = 1; Table = 2; Open = $null; Counted = $true }
        @{ Log = 'boot'; Tiles = 0; Bars = 1; Table = 4; Open = $null; Counted = $true }
        @{ Log = 'wlan'; Tiles = 0; Bars = 1; Table = 2; Open = 0; Counted = $true; Search = 'Example Guest'; Found = 1 }
        @{ Log = 'wired'; Tiles = 0; Bars = 1; Counts = $true; Table = 2; Open = 0; Counted = $true }
        @{ Log = 'windows-update'; Tiles = 0; Bars = 1; Counts = $true; Table = 2; Open = 0; Counted = $false }
        @{ Log = 'applocker'; Tiles = 0; Bars = 1; Counts = $true; Table = 2; Open = 0; Counted = $true }
        @{ Log = 'code-integrity'; Tiles = 0; Bars = 1; Counts = $true; Table = 2; Open = 0; Counted = $true; Crowded = $true }
        @{ Log = 'sign-ins'; Tiles = 0; Bars = 2; Counts = $true; Table = 3; Open = 0; Counted = $false }
    ) | Where-Object { -not $Only -or $Only -contains $_.Log })

$script:failures = @()
$script:checks = 0
function Check([bool]$ok, [string]$what) {
    $script:checks++
    if (-not $ok) { $script:failures += "$script:run`: $what"; Write-Host "  FAILED: $what" -ForegroundColor Red }
}

function Element([string]$id) { & $module { param($i) try { Find-UiElement 0 $i } catch { $null } } $id }
function Name([string]$id) { $e = Element $id; if ($e) { $e.Current.Name } else { $null } }
function Rows([string]$list) {
    $l = Element $list
    if (-not $l) { return @() }
    @($l.FindAll([System.Windows.Automation.TreeScope]::Children, [System.Windows.Automation.Condition]::TrueCondition))
}
function Selected($e) { try { $e.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Current.IsSelected } catch { $false } }
function Wait-Until([scriptblock]$done, [int]$seconds = 15) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) { if (& $done) { return $true }; Start-Sleep -Milliseconds 200 }
    $false
}
function Key([int]$vk) { Send-AppKey -Vk $vk; Start-Sleep -Milliseconds 500 }
# Chooses tab $n (0 is Events): in the row, or in the More tabs menu when the row has no room
# for it. The menu has the tabs that are not in the row, in their order.
function Select-Tab([int]$n) {
    $tab = Element "VTab$n"
    if ($tab) { $tab.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select(); return }
    $before = @(0..$n | Where-Object { $_ -lt $n -and -not (Element "VTab$_") }).Count
    Invoke-UiMenuItem -Id TabsMore -Item $before -WaitMilliseconds 600 | Out-Null
}
# Types into the search box. A missing box is one failed check, not the end of the run.
function Search([string]$text) {
    if (-not (Element 'SearchBox')) { Check $false 'the search box is there'; return $false }
    Set-UiValue -Id SearchBox -Value $text
    $true
}

# Settings files of the test's own: the app's defaults, a light theme, a narrow window.
$data = Join-Path $env:LOCALAPPDATA 'BetterEventViewer'
New-Item -ItemType Directory -Force $data | Out-Null
# The sizes are in DIPs, as the app's layouts are (the search box folds into a button below 800):
# the setting is in pixels, so they are scaled to this PC's display. (UiTest makes this process
# DPI-aware, so the DPI read here is the display's.)
$screen = [System.Drawing.Graphics]::FromHwnd([IntPtr]::Zero)
$scale = $screen.DpiX / 96
$screen.Dispose()
function Size([int]$width, [int]$height) { '{0}x{1}' -f [int]($width * $scale), [int]($height * $scale) }
Set-Content (Join-Path $data 'settings-Visual.ini') "WindowSize=$(Size 1500 1000)`nTheme=Dark"
Set-Content (Join-Path $data 'settings-VisualLight.ini') "WindowSize=$(Size 1500 1000)`nTheme=Light"
Set-Content (Join-Path $data 'settings-VisualNarrow.ini') "WindowSize=$(Size 620 900)`nTheme=Dark`nTreePane=0"

function Test-Sample($sample, [string]$language, [string]$settings) {
    $script:run = "$($sample.Log) $language $settings".Trim() -replace '\s+', ' '
    Write-Host "== $script:run"
    try { Stop-TestApp } catch {}
    Remove-Item $appLog -ErrorAction SilentlyContinue
    $path = Join-Path $repo "core\tests\samples\$($sample.Log).evtx"
    $arguments = "/l:`"$path`""
    if ($language) { $arguments += " /lang:$language" }
    Start-TestApp -AppArgs $arguments -Settings $settings | Out-Null

    # The tab strip comes once the log is read: Events, then the visualisation (or, in a
    # narrow window, the More tabs button that has it).
    $tabs = { (Element 'VTab1') -or (Element 'TabsMore') }
    Check (Wait-Until $tabs) 'the log has a visualisation tab'
    if (-not (& $tabs)) { return }
    Check (Selected (Element 'VTab0')) 'the Events tab is selected first'
    # The tabs are in the toolbar's row, beside the log's name: the count is the Events tab's.
    Check (Wait-Until { (Name 'VTab0') -match '\d' } 5) "the Events tab's name says how many events ($(Name 'VTab0'))"
    Check (-not (Name 'ViewInfo')) "and the log's name has nothing beside it ($(Name 'ViewInfo'))"
    if ($settings -eq 'VisualNarrow') {
        # The log's name stays whole: a tab that does not fit goes into the More tabs menu.
        $menu = [bool](Element 'TabsMore')
        Check ($menu -ne [bool](Element 'VTab1')) "in a narrow window the visualisation tab is in the row or in the More tabs menu (menu: $menu)"
        if ($sample.Crowded) { Check $menu 'with the name this log has, it is in the menu' }
        Select-Tab 1
        if ($menu) { Check (Wait-Until { Selected (Element 'VTab1') } 5) 'choosing it from the menu selects it, and it is in the row' }
    }
    else { Select-Tab 1 }
    $list = "VList$($sample.Table)"
    Check (Wait-Until { (Rows $list).Count -gt 0 }) 'the table has rows'
    # The preview pane is the page's: the Events tab's event goes until one is selected here.
    Check (-not ((Name 'Title') -match '\d')) "the preview pane shows no event yet ('$(Name 'Title')')"
    $info = Name 'VInfo'
    Check ($info -match '\d') "the tab says what was read ('$info')"

    # Tiles: numbers, each named with its label. The first counts the table's rows.
    $first = Name "VT$($sample.Tiles)_0"
    Check ($first -match '\d+$') "the first tile has a number ('$first')"
    $count = if ($first -match '(\d+)$') { [int]$Matches[1] } else { -1 }
    $rows = Rows $list
    if ($sample.Counted -and $settings -ne 'VisualNarrow') { Check ($rows.Count -eq $count) "the table has the $count rows the first tile counts (it has $($rows.Count))" }
    Check (-not (Rows $list | Where-Object { -not $_.Current.Name })) 'every row has a name for screen readers'

    $open = 0x27; $close = 0x25   # the arrow that points into the rows, and the other
    if ($language -eq 'qps-plocm') { $open = 0x25; $close = 0x27 }
    if ($null -ne $sample.Open) {
        # Open a row with the keyboard, then close it.
        $at = $sample.Open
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
        Get-AppScreenshot -Out (Join-Path $Pictures "$($script:run -replace ' ', '-').png") | Out-Null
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
        Get-AppScreenshot -Out (Join-Path $Pictures "$($script:run -replace ' ', '-').png") | Out-Null
        Key 0x0D
    }
    Check (Wait-Until { Selected (Element 'VTab0') } 5) 'Enter goes to the Events tab'
    Check ((Name 'Title') -match '\d') 'with the event shown'

    if ($null -ne $sample.Bars) {
        # A timeline or chart: one tab stop, the arrow keys go from bar to bar, each bar has
        # a name, the preview pane shows its event and Enter goes to it.
        Select-Tab 1
        $item = $sample.Bars
        Check (Wait-Until { Element "VBar${item}_0" }) 'the timeline or chart has bars'
        $last = 0; while (Element "VBar${item}_$($last + 1)") { $last++ }
        $bar = Element "VBar${item}_$last"
        Check ([bool]$bar.Current.Name) 'a bar has a name for screen readers'
        Check ($bar.Current.IsKeyboardFocusable) 'the newest bar is where the Tab key stops'
        if ($last -gt 0) { Check (-not (Element "VBar${item}_0").Current.IsKeyboardFocusable) 'and the others are not tab stops' }
        $bar.SetFocus()
        Start-Sleep -Milliseconds 600
        Check ([System.Windows.Automation.AutomationElement]::FocusedElement.Current.AutomationId -eq "VBar${item}_$last") 'a bar takes the keyboard focus'
        if (-not $sample.Counts) { Check (Wait-Until { (Name 'Title') -match '\d' } 8) "the preview pane shows the bar's event" }
        if ($last -gt 0) {
            # Home and End go to the ends of the bar's own lane, which may hold only that bar.
            # The newest bar is the last of its lane, so End comes back to it.
            Key 0x24   # Home
            Check ([System.Windows.Automation.AutomationElement]::FocusedElement.Current.AutomationId -match "^VBar${item}_") 'Home stays among the bars'
            Key 0x23   # End
            Check ([System.Windows.Automation.AutomationElement]::FocusedElement.Current.AutomationId -eq "VBar${item}_$last") 'End goes back to the newest bar'
            Key $close
            Check ([System.Windows.Automation.AutomationElement]::FocusedElement.Current.AutomationId -match "^VBar${item}_") 'the arrow keys stay among the bars'
        }
        Key 0x0D
        if ($sample.Counts) { Start-Sleep -Milliseconds 600; Check (Selected (Element 'VTab1')) 'Enter on a bar that counts events stays on the tab' }
        else { Check (Wait-Until { Selected (Element 'VTab0') } 5) 'Enter on a bar goes to the Events tab' }
    }

    # Back on the visualisation, the time range can be changed without an error.
    Select-Tab 1
    Check (Wait-Until { (Rows $list).Count -gt 0 }) 'the tab shows again'
    $range = Element 'VRange'
    if ($range) {
        $range.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern).Expand()
        Start-Sleep -Milliseconds 500
        $options = @($range.FindAll([System.Windows.Automation.TreeScope]::Descendants, (New-Object System.Windows.Automation.PropertyCondition ([System.Windows.Automation.AutomationElement]::ControlTypeProperty), ([System.Windows.Automation.ControlType]::ListItem))))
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
            $options = @($range.FindAll([System.Windows.Automation.TreeScope]::Descendants, (New-Object System.Windows.Automation.PropertyCondition ([System.Windows.Automation.AutomationElement]::ControlTypeProperty), ([System.Windows.Automation.ControlType]::ListItem))))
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
    if ($settings -ne 'VisualNarrow' -and (Search 'no-such-thing-anywhere')) {
        Check (Wait-Until { (Rows $list).Count -eq 0 -and -not (Element "VT$($sample.Tiles)_0") } 8) 'a search that matches nothing leaves no page'
        Check ((Name 'VInfo') -match '\b0\b') "and the tab says nothing matches ('$(Name 'VInfo')')"
        if ($sample.Search) {
            Search $sample.Search | Out-Null
            Check (Wait-Until { (Rows $list).Count -eq $sample.Found } 8) "searching for '$($sample.Search)' leaves $($sample.Found) of the $all rows (it leaves $((Rows $list).Count))"
            $tile = Name "VT$($sample.Tiles)_0"
            Check ($tile -match "\b$($sample.Found)$") "and the first tile counts them ('$tile')"
            Key 0x0D   # Enter in the box: nothing to go to, and nothing breaks
            Check ((Selected (Element 'VTab1')) -and (Rows $list).Count -eq $sample.Found) 'Enter leaves the visualisation as it is'
        }
        Search '' | Out-Null
        Check (Wait-Until { (Rows $list).Count -eq $all } 8) "an empty search shows all $all rows again (it shows $((Rows $list).Count))"
    }

    $errors = if (Test-Path $appLog) { @(Get-Content $appLog) } else { @() }
    Check ($errors.Count -eq 0) "the app logged nothing (it logged: $(($errors | Select-Object -First 2) -join ' | '))"
    if ($language) {
        # In the pseudo-locale every text of ours is in brackets: a plain tab name or heading
        # is text that is not in a string table.
        Check ((Name 'VTab1') -match '^\[') "the tab's name is translated ('$(Name 'VTab1')')"
        Check ((Name 'VInfo') -match '^\[') "the status line is translated ('$(Name 'VInfo')')"
    }
    Select-Tab 0
    Check (Wait-Until { (& $chips) -gt 0 } 5) 'and the chips are back on the Events tab'
}

# Custom views (opened from a file with /v:, so nothing is saved): one of a saved log reads all
# of it, one that leaves out the events rows start with says so, and one of two logs has no tab.
function Test-Views {
    $dir = Join-Path $repo $Pictures
    New-Item -ItemType Directory -Force $dir | Out-Null
    $log = { param($name) Join-Path $repo "core\tests\samples\$name.evtx" }
    $view = { param($name, [string[]]$logs, [string]$select)
        $selects = ($logs | ForEach-Object { "<Select Path=`"file://$(& $log $_)`">$select</Select>" }) -join ''
        $file = Join-Path $dir "$name.xml"
        Set-Content $file "<ViewerConfig><QueryConfig><QueryNode><Name>$name</Name><QueryList><Query Id=`"0`" Path=`"file://$(& $log $logs[0])`">$selects</Query></QueryList></QueryNode></QueryConfig></ViewerConfig>"
        $file
    }
    $open = { param($file)
        try { Stop-TestApp } catch {}
        Start-TestApp -AppArgs "/v:`"$file`"" -Settings 'Visual' | Out-Null
        # Read: the count is beside the view's name, or on its Events tab.
        Wait-Until { (Name 'ViewInfo') -or (Element 'VTab0') } | Out-Null
    }

    $script:run = 'custom views'
    Write-Host "== $script:run"
    & $open (& $view 'DNS view' 'dns' '*')
    Check (Wait-Until { Element 'VTab1' }) 'a view of a saved log has its visualisation tab'
    if (Element 'VTab1') {
        Select-Tab 1
        Check (Wait-Until { (Rows 'VList2').Count -eq 7 }) "and reads all of the log, as the saved log does ($((Rows 'VList2').Count) rows)"
    }
    & $open (& $view 'DNS view of two IDs' 'dns' '*[System[(EventID=3008 or EventID=3020)]]')
    if (Element 'VTab1') { Select-Tab 1 }
    Check (Wait-Until { (Name 'VInfo') -match '\d' -and -not (Element 'VT0_0') }) 'a view without the events rows start with shows a message, not zeros'
    & $open (& $view 'Two logs' @('dns', 'tasks') '*')
    Start-Sleep -Seconds 2
    Check (-not (Element 'VTab1')) 'a view of two logs has no visualisation tab'
}

try {
    if (-not $Only) { Test-Views }
    foreach ($s in $samples) {
        Test-Sample $s '' 'Visual'
        Test-Sample $s 'qps-ploc' 'Visual'
    }
    if ($samples.Count -gt 0) {
        Test-Sample $samples[0] '' 'VisualLight'
        Test-Sample $samples[0] '' 'VisualNarrow'
        Test-Sample $samples[0] 'qps-plocm' 'Visual'
    }
    # A log whose name and tabs are too wide for a narrow window's row: the More tabs menu.
    foreach ($s in $samples | Where-Object { $_.Crowded }) { Test-Sample $s '' 'VisualNarrow' }
} finally {
    try { Stop-TestApp } catch {}
}

Write-Host ''
if ($script:failures.Count -eq 0) {
    Write-Host "Visualisations: $script:checks checks passed. Pictures: $Pictures" -ForegroundColor Green
    exit 0
}
Write-Host "Visualisations: $($script:failures.Count) of $script:checks checks FAILED:" -ForegroundColor Red
$script:failures | ForEach-Object { Write-Host "  $_" }
exit 1
