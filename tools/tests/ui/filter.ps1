<#
.SYNOPSIS
    Filter Current Log: event IDs (with ranges and exclusions), levels, sources, task
    categories, a time range; Apply filters the list (the header says so, Clear filter is on),
    the dialog opens again with the filter, its XML tab shows the query, and a query edited by
    hand is used as it is. A mistake keeps the dialog open and says what is wrong; Cancel changes
    nothing; Clear empties the fields; the toolbar's Clear filter shows every event again.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\events.ps1')

$events = Read-Sample 'tasks'
$total = $events.Count
function Open-Filter { Press 'FilterButton'; Wait-Until { In-Dialog 'Ids' } 5 | Out-Null }
function Set-Field([string]$Id, [string]$Value) { (In-Dialog $Id).GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue($Value); Start-Sleep -Milliseconds 200 }
function Get-Field([string]$Id) { (In-Dialog $Id).GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value }
function Apply { Close-AppDialog Primary; Start-Sleep -Milliseconds 800 }
function Filtered { (Name 'ViewInfo') -like '*filtered*' -and (Element 'ClearFilterButton').Current.IsEnabled }

Invoke-Run 'Filter Current Log' {
    Start-Log 'tasks'
    Check (-not (Element 'ClearFilterButton').Current.IsEnabled) 'Clear filter is off at first'
    Open-Filter
    Check ((Dialog).Current.Name -eq 'Filter Current Log' -and (Get-Field 'Ids') -eq '' -and -not (Test-On (In-Dialog 'Lv2'))) 'the filter button opens the dialog, empty'
    Set-Field 'Ids' '110'
    Apply
    $want = @($events | Where-Object Id -eq 110).Count
    Check ((Wait-Shown $want 10) -and (Filtered)) "Event ID 110 leaves $want events, and the header says the log is filtered ($((Counts).Text), '$(Name 'ViewInfo')')"

    Open-Filter
    Check ((Get-Field 'Ids') -eq '110') "the dialog opens with the filter ('$(Get-Field 'Ids')')"
    Set-Field 'Ids' '100-110, -102'
    Toggle (In-Dialog 'Lv4')
    Shot 'filter dialog'
    Apply
    $want = @($events | Where-Object { $_.Id -ge 100 -and $_.Id -le 110 -and $_.Id -ne 102 -and $_.Level -in 0, 4 }).Count
    Check (Wait-Shown $want 10) "a range less one ID, information only: $want events ($((Counts).Text))"

    Open-Filter
    (In-Dialog 'TabXml').GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select(); Start-Sleep -Milliseconds 600
    Toggle (In-Dialog 'Manual')
    $xml = Get-Field 'Xml'
    Check ($xml -like '*<QueryList>*' -and $xml -match 'EventID' -and $xml -match 'Level') "the XML tab shows the query, with the IDs and the level" $xml
    Set-Field 'Xml' ($xml -replace '(?s)(<Select [^>]*>).*?(</Select>)', '$1*[System[(EventID=325)]]$2')
    Apply
    $want = @($events | Where-Object Id -eq 325).Count
    Check ((Wait-Shown $want 10) -and (Filtered)) "a query edited by hand is used: event 325, $want events ($((Counts).Text))"

    Press 'ClearFilterButton'
    Check ((Wait-Shown $total 10) -and -not (Filtered)) "the toolbar's Clear filter shows every event again ($((Counts).Text), '$(Name 'ViewInfo')')"
}

Invoke-Run 'sources, tasks and time' {
    Start-Log 'tasks'
    Open-Filter
    Set-Field 'Sources' 'Microsoft-Windows-TaskScheduler'
    Apply
    Check (Wait-Shown $total 10) "its source leaves all $total ($((Counts).Text))"
    Open-Filter
    Set-Field 'Sources' 'Not-A-Source'
    Apply
    Check (Wait-Shown 0 10) "another source leaves none ($((Counts).Text))"

    Open-Filter
    Set-Field 'Sources' ''
    # (Task categories are numbers, as the box's hint says.)
    $task = ($events | Group-Object Task | Sort-Object Count | Select-Object -First 1).Name
    $numbers = @($events | Where-Object Task -eq $task | ForEach-Object TaskNumber | Sort-Object -Unique)
    Set-Field 'Tasks' ($numbers -join ',')
    Apply
    $want = @($events | Where-Object TaskNumber -in $numbers).Count
    Check (Wait-Shown $want 10) "task categories $($numbers -join ', ') ('$task') leave $want ($((Counts).Text))"

    Open-Filter
    Set-Field 'Tasks' ''
    $logged = In-Dialog 'Logged'
    $logged.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern).Expand(); Start-Sleep -Milliseconds 500
    $items = @($logged.FindAll([System.Windows.Automation.TreeScope]::Descendants, (New-Object System.Windows.Automation.PropertyCondition ([System.Windows.Automation.AutomationElement]::ControlTypeProperty), ([System.Windows.Automation.ControlType]::ListItem))))
    $items[1].GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select(); Start-Sleep -Milliseconds 500
    Apply
    Check (Wait-Shown 0 10) "Logged: $($items[1].Current.Name) leaves none of these old events ($((Counts).Text))"

    # A custom range, from a second before the oldest events to one with none in it.
    $byTime = @($events | Sort-Object Time)
    $start = $byTime[0].Time.AddSeconds(-1); $end = $byTime[0].Time.AddSeconds(3)
    $want = @($events | Where-Object { $_.Time -ge $start -and $_.Time -le $end }).Count
    Open-Filter
    $logged = In-Dialog 'Logged'
    $logged.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern).Expand(); Start-Sleep -Milliseconds 500
    $items = @($logged.FindAll([System.Windows.Automation.TreeScope]::Descendants, (New-Object System.Windows.Automation.PropertyCondition ([System.Windows.Automation.AutomationElement]::ControlTypeProperty), ([System.Windows.Automation.ControlType]::ListItem))))
    $items[-1].GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select(); Start-Sleep -Milliseconds 500
    Check ([bool](In-Dialog 'From') -and [bool](In-Dialog 'To')) 'a custom range shows From and To'
    Set-Field 'From' $start.ToString('yyyy-MM-dd HH:mm:ss')
    Set-Field 'To' $end.ToString('yyyy-MM-dd HH:mm:ss')
    Apply
    Check (Wait-Shown $want 10) "from $($start.ToString('HH:mm:ss')) to $($end.ToString('HH:mm:ss')): $want events ($((Counts).Text))"
}

Invoke-Run 'mistakes, Cancel and Clear' {
    Start-Log 'tasks'
    Send-HeldKey ($CtrlKeys + $ShiftKeys) 0x46   # Ctrl+Shift+F
    Check ([bool](Wait-Until { In-Dialog 'Ids' } 5)) 'Ctrl+Shift+F opens the dialog'
    Set-Field 'Ids' 'abc'
    Close-AppDialog Primary
    $error = Dialog-Name 'Error'
    Check ((Dialog) -and $error) "IDs that are not numbers keep it open, and it says why ('$error')"
    Shot 'mistake'
    Set-Field 'Ids' '110'
    Close-AppDialog Close
    Check ((-not (Dialog)) -and (Shown) -eq $total -and -not (Filtered)) "Cancel changes nothing ($((Counts).Text))"

    Open-Filter
    Set-Field 'Ids' '110'; Toggle (In-Dialog 'Lv2')
    Close-AppDialog Secondary
    Check ((Dialog) -and (Get-Field 'Ids') -eq '' -and -not (Test-On (In-Dialog 'Lv2'))) 'Clear empties the fields and keeps the dialog open'
    Close-AppDialog Close
}

Complete-Test
