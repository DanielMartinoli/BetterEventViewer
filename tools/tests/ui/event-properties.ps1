<#
.SYNOPSIS
    Event Properties: Enter on a row, or the preview pane's button, opens the selected event in
    a dialog; Next and Previous step through the list (the list's selection follows), its tabs
    show the event, Copy copies it, and Esc closes it with the focus back on the list.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\events.ps1')

function Open-Record { [string](Dialog-Name 'FRecord') }

Invoke-Run 'Event Properties' {
    Start-Log 'tasks'
    Select-Row 1 | Out-Null
    $record = Field 'FRecord'
    Key 0x0D   # Enter
    Check ((Wait-Until { In-Dialog 'NextButton' } 5) -and (Open-Record) -eq $record) "Enter on a row opens its event (record $(Open-Record))"
    Check ((Dialog-Name 'Title') -like 'Event *, Microsoft-Windows-TaskScheduler') "the dialog's title is the event's ('$(Dialog-Name 'Title')')"
    Shot 'event properties'

    Press-InDialog 'NextButton'
    $next = Open-Record
    Check ($next -and $next -ne $record -and (Selected (Rows)[2])) "Next shows the next event, and the list selects it (record $next)"
    Press-InDialog 'PrevButton'
    Check ((Open-Record) -eq $record -and (Selected (Rows)[1])) "Previous goes back (record $(Open-Record))"

    (In-Dialog 'Tab2').GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select(); Start-Sleep -Milliseconds 600
    $xml = Dialog-Name 'Code'
    Check ($xml -match "<EventRecordID>$record</EventRecordID>") "its XML tab shows the event's XML"

    Clear-Clip
    Press-InDialog 'CopyButton'
    $clip = Get-Clip
    Check ($clip -match "(?m)^Event ID:\s+\d+" -and $clip -match "<EventRecordID>$record</EventRecordID>") "Copy copies the event as Event Viewer does, with its XML" $clip

    Key 0x1B   # Esc
    Check ((Wait-Until { -not (Dialog) } 5)) 'Esc closes it'
    Check (Wait-Until { Test-FocusInList } 3) "the focus is back on the list ($(Focus-Text))"
}

Invoke-Run 'from the preview pane' {
    Start-Log 'tasks'
    Select-Row 4 | Out-Null
    $record = Field 'FRecord'
    Press 'OpenButton'
    Check ($record -and (Wait-Until { In-Dialog 'NextButton' } 5) -and (Open-Record) -eq $record) "the preview pane's Event properties button opens the event (record $(Open-Record), the preview's $record)"
    Close-AppDialog Close
    Check (-not (Dialog)) 'Close closes it'
}

Complete-Test
