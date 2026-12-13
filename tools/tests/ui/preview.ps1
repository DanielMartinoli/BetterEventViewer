<#
.SYNOPSIS
    The preview pane shows the selected event as Windows reads it (its ID, source, level, record
    and message) and follows the selection, Down included; its General, Details and XML tabs
    show the same event, are chosen with Left and Right, and the tab chosen stays for the next
    event.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\events.ps1')

$events = Read-Sample 'tasks'
$byRecord = @{}; foreach ($e in $events) { $byRecord[[int]$e.Record] = $e }
$levels = @{ 1 = 'Critical'; 2 = 'Error'; 3 = 'Warning'; 4 = 'Information'; 0 = 'Information'; 5 = 'Verbose' }
function Flat([string]$Text) { ($Text -replace '\s+', ' ').Trim() }
function Tab-Selected([int]$I) { Selected (Element "Tab$I") }
function Select-Tab([int]$I) { (Element "Tab$I").GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select(); Start-Sleep -Milliseconds 600 }
# What the pane shows, checked against the event with that record ID in the file.
function Check-Shown([string]$What) {
    $record = [int](Field 'FRecord')
    $e = $byRecord[$record]
    if (-not $e) { Check $false "$What`: the pane shows a record the file has ($record)"; return }
    Check ((Field 'FEventId') -eq "$($e.Id)" -and (Field 'FSource') -eq $e.Source -and (Field 'FLevel') -eq $levels[$e.Level]) `
        "$What`: its ID, source and level are the file's (record $record, event $(Field 'FEventId'), $(Field 'FLevel'))"
    Check ((Flat (Field 'Message')) -eq (Flat $e.Message)) "$what`: its message is the file's" "shown '$(Flat (Field 'Message'))', the file has '$(Flat $e.Message)'"
    Check ((Name 'Title') -eq "Event $($e.Id), $($e.Source)") "$What`: the title names it ('$(Name 'Title')')"
}

Invoke-Run 'the preview follows the selection' {
    Start-Log 'tasks'
    $first = (Rows)[0]
    Check ((Selected $first) -and (Field 'FEventId') -eq "$(Row-Id $first)") "at first the newest event is selected and shown (event $(Field 'FEventId'))"
    $row = Select-Row 3
    Check ((Field 'FEventId') -eq "$(Row-Id $row)") "selecting a row shows its event (event $(Field 'FEventId'))"
    Check-Shown 'the fourth row'
    $record = [int](Field 'FRecord')
    Key 0x28   # Down
    $next = (Rows)[4]
    Check ((Selected $next) -and [int](Field 'FRecord') -ne $record -and (Field 'FEventId') -eq "$(Row-Id $next)") "Down selects the next row, and the pane shows it (record $(Field 'FRecord'))"
    Check-Shown 'the fifth row'
    Shot 'general'
}

Invoke-Run 'the tabs' {
    Start-Log 'tasks'
    Select-Row 2 | Out-Null
    $record = Field 'FRecord'
    $id = Field 'FEventId'
    Check ((Tab-Selected 0) -and (Element 'General')) 'the General tab is chosen at first'
    Select-Tab 1
    $friendly = Name 'Friendly'
    Check ((Tab-Selected 1) -and $friendly -match "EventID\s+$id\b" -and $friendly -match "EventRecordID\s+$record\b") 'the Details tab shows the event''s fields' $friendly
    Select-Tab 2
    $xml = Name 'Code'
    Check ($xml -like '<Event *' -and $xml -match "<EventID>$id</EventID>" -and $xml -match "<EventRecordID>$record</EventRecordID>") "the XML tab shows the event's XML" $xml.Substring(0, [Math]::Min(200, $xml.Length))
    Shot 'xml'
    $row = Select-Row 6
    $xml = Name 'Code'
    $shown = if ($xml -match '<EventRecordID>(\d+)</EventRecordID>') { $Matches[1] } else { '' }
    Check ((Tab-Selected 2) -and $shown -and $shown -ne $record -and $xml -match "<EventID>$(Row-Id $row)</EventID>") "the XML tab stays chosen for the next event, and shows it (record $shown)"

    (Element 'Tab2').SetFocus(); Start-Sleep -Milliseconds 300
    Check ((Focused).Current.AutomationId -eq 'Tab2') "the tab takes the focus ($(Focus-Text))"
    Key 0x25   # Left
    Check (Tab-Selected 1) 'Left chooses the tab before it'
    Key 0x25
    Check (Tab-Selected 0) 'and Left again the one before that'
    Key 0x27   # Right
    Check (Tab-Selected 1) 'Right chooses the next tab'
}

Complete-Test
