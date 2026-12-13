<#
.SYNOPSIS
    Find Next in the search box: Enter selects the first result, then each next one, Shift+Enter
    goes back, F3 and Shift+F3 do the same anywhere, both wrap around, and the focus stays in the
    box; Down goes to the list, wherever the caret is (Shift+Down selects text). The search options: Match Case and Match Whole Word narrow the
    list and the options button says they are on; recent searches are offered again, and can be
    cleared.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\events.ps1')

$events = Read-Sample 'tasks'
$found = @($events | Where-Object Id -eq 110).Count
# The row selected, of those in the list (-1: none).
function Selected-Index { $rows = @(Rows); for ($i = 0; $i -lt $rows.Count; $i++) { if (Selected $rows[$i]) { return $i } }; -1 }
function Status { Name 'StatusLeft' }
function In-Box { (Focused).Current.AutomationId -eq 'SearchBox' }
function Open-Options { Invoke-UiElement -Id SearchOptions; Start-Sleep -Milliseconds 700 }

Invoke-Run 'Find Next' {
    Start-Log 'tasks'
    (Element 'SearchBox').SetFocus(); Start-Sleep -Milliseconds 300
    Search 'id:110'
    Check (Wait-Shown $found 5) "the search leaves $found events"
    Key 0x0D   # Enter
    Check ((Selected-Index) -eq 0 -and (Status) -eq "Result 1 of $found") "Enter selects the first result ('$(Status)')"
    Check ((Field 'FEventId') -eq '110') 'the preview pane shows it'
    Key 0x0D
    Check ((Selected-Index) -eq 1 -and (Status) -eq "Result 2 of $found") "Enter again selects the next ('$(Status)')"
    Check (In-Box) "the focus stays in the search box ($(Focus-Text))"
    Send-HeldKey $ShiftKeys 0x0D
    Check ((Selected-Index) -eq 0 -and (Status) -eq "Result 1 of $found") "Shift+Enter goes back ('$(Status)')"
    Send-HeldKey $ShiftKeys 0x0D
    Check ((Selected-Index) -eq ($found - 1) -and (Status) -like "Result $found of $found*start*last") "before the first, it goes on from the last ('$(Status)')"
    Key 0x72   # F3
    Check ((Selected-Index) -eq 0 -and (Status) -like "Result 1 of $found*end*first") "F3 after the last goes on from the first ('$(Status)')"
    Send-HeldKey $ShiftKeys 0x72
    Check ((Selected-Index) -eq ($found - 1)) "Shift+F3 goes back ('$(Status)')"
    # With the caret at the start of the text, where the text box would keep Down for itself.
    Key 0x24   # Home
    Send-HeldKey $ShiftKeys 0x28
    Check (In-Box) "Shift+Down stays in the box, to select text ($(Focus-Text))"
    Key 0x24
    Key 0x28   # Down
    Check (Wait-Until { Test-FocusInList } 3) "Down goes to the list from anywhere in the text ($(Focus-Text))"
    Key 0x72
    Check ((Selected-Index) -eq 0) "F3 works from the list too ('$(Status)')"

    (Element 'SearchBox').SetFocus(); Start-Sleep -Milliseconds 300
    Search 'nothing.matches.this'
    Key 0x0D
    Check ((Status) -like 'No events match *nothing.matches.this*') "Enter with nothing found says so ('$(Status)')"
}

Invoke-Run 'the search options' {
    Start-Log 'tasks'
    $any = @($events | Where-Object { $_.Message -like '*build index*' }).Count
    $case = @($events | Where-Object { $_.Message -clike '*build index*' }).Count
    Search 'build index'
    Check (Wait-Shown $any 5) "'build index' finds $any events, whatever their case"
    Open-Options
    Check (-not (Test-On (Menu-Items | Where-Object { $_.Current.Name -eq 'Match Case' }))) 'the options menu has Match Case, off'
    Pick 'Match Case' | Out-Null
    Check (Wait-Shown $case 5) "Match Case leaves those in that case: $case ('$((Counts).Text)')"
    Check ((Name 'SearchOptions') -like '*Match Case is on*') "the options button says so ('$(Name 'SearchOptions')')"
    Open-Options; Pick 'Match Case' | Out-Null
    Check ((Wait-Shown $any 5) -and (Name 'SearchOptions') -eq 'Search options') 'turning it off finds them all again'

    $part = @($events | Where-Object { $_.Message -like '*Buil*' -or $_.Task -like '*Buil*' }).Count
    Search 'Buil'
    Check (Wait-Shown $part 5) "'Buil' finds $part events, inside words"
    Open-Options; Pick 'Match Whole Word' | Out-Null
    Check ((Wait-Shown 0 5) -and (Name 'SearchOptions') -like '*Whole Word is on*') "Match Whole Word finds it only as a word: none ('$((Counts).Text)')"
    Search 'Build'
    Check ((Shown) -gt 0) "'Build' is a word: $(Shown) events"
    Open-Options; Pick 'Match Whole Word' | Out-Null
}

Invoke-Run 'recent searches' {
    Start-Log 'tasks'
    Open-Options
    $none = Menu-Items | Where-Object { $_.Current.Name -eq 'No recent searches' }
    Check ($none -and -not $none.Current.IsEnabled) 'at first there are no recent searches'
    Key 0x1B
    (Element 'SearchBox').SetFocus(); Start-Sleep -Milliseconds 300
    Search 'id:110'; Key 0x0D
    Search 'level:error'; Key 0x0D
    Search ''
    Open-Options
    $names = @(Menu-Items | ForEach-Object { $_.Current.Name })
    $first = [array]::IndexOf($names, 'level:error'); $second = [array]::IndexOf($names, 'id:110')
    Check ($first -ge 0 -and $second -gt $first) "the menu offers the searches, the most recent first ($($names -join ', '))"
    Pick 'id:110' | Out-Null
    Check ((Get-UiValue -Id SearchBox) -eq 'id:110' -and (Wait-Shown $found 5)) "choosing one searches for it again ('$((Counts).Text)')"
    Open-Options
    Pick 'Clear Recent Searches' | Out-Null
    Open-Options
    Check ([bool](Menu-Items | Where-Object { $_.Current.Name -eq 'No recent searches' })) 'Clear Recent Searches empties the list'
    Key 0x1B
}

Complete-Test
