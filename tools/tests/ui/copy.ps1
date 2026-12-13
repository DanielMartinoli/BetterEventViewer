<#
.SYNOPSIS
    Copying events: Ctrl+C and the preview pane's Copy give Event Viewer's text (the fields, the
    message, the event's XML); the list's context menu copies the XML, JSON or the message
    alone; with several rows selected, each is copied. (The clipboard: in Windows Sandbox, or on
    a PC that is not locked.)
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\events.ps1')

function Flat([string]$Text) { ($Text -replace '\s+', ' ').Trim() }
function Copy-As([string]$Item) {
    Clear-Clip
    Key 0x5D   # the Menu key, with a row focused
    Pick 'Copy' | Out-Null
    Pick $Item | Out-Null
    Get-Clip
}
function Count([string]$Text, [string]$Pattern) { [regex]::Matches($Text, $Pattern).Count }

Invoke-Run 'copying an event' {
    Start-Log 'tasks'
    Select-Row 1 | Out-Null
    $record = Field 'FRecord'; $id = Field 'FEventId'; $message = Field 'Message'
    Clear-Clip
    Send-CtrlKey 0x43   # Ctrl+C
    $text = Get-Clip
    Check ($text -match '(?m)^Log Name:\s+Microsoft-Windows-TaskScheduler/Operational\r?$' -and $text -match "(?m)^Event ID:\s+$id\r?$" -and $text -match '(?m)^Description:\r?$') `
        "Ctrl+C copies the event's fields as Event Viewer does" $text
    Check ($text -match '(?m)^Event Xml:\r?$' -and $text -match "<EventRecordID>$record</EventRecordID>") 'and its XML after them'
    Check ((Flat $text) -like "*$(Flat $message)*") 'and its message'
    Check (Wait-Until { (Name 'StatusLeft') -eq 'Copied 1 event' } 5) "the status bar says so ('$(Name 'StatusLeft')')"

    Clear-Clip
    Press 'CopyButton'
    $text = Get-Clip
    Check ($text -match "(?m)^Event ID:\s+$id\r?$" -and $text -match "<EventRecordID>$record</EventRecordID>") "the preview pane's Copy copies the same" $text

    Select-Row 1 | Out-Null
    $text = Copy-As 'Details as XML'
    Check ($text -like '<Event *' -and $text -match "<EventRecordID>$record</EventRecordID>" -and $text -notmatch '(?m)^Event ID:') "Copy, Details as XML copies the XML alone" $text
    Select-Row 1 | Out-Null
    $text = Copy-As 'As JSON'
    $json = try { $text | ConvertFrom-Json } catch { $null }
    Check ($json -and "$($json.recordId)" -eq $record -and "$($json.eventId)" -eq $id -and $json.source -eq 'Microsoft-Windows-TaskScheduler' -and (Flat $json.message) -eq (Flat $message)) "Copy, As JSON copies the event as JSON" $text
    Select-Row 1 | Out-Null
    $text = Copy-As 'Message Only'
    Check ((Flat $text) -eq (Flat $message)) 'Copy, Message Only copies the message' $text
}

Invoke-Run 'copying several events' {
    Start-Log 'tasks'
    Select-Row 0 | Out-Null
    foreach ($i in 1..2) { (Rows)[$i].GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).AddToSelection(); Start-Sleep -Milliseconds 300 }
    Check ((Selected-Rows).Count -eq 3) "three rows are selected ($((Selected-Rows).Count))"
    (Rows)[2].SetFocus(); Start-Sleep -Milliseconds 300
    Clear-Clip
    Send-CtrlKey 0x43
    $text = Get-Clip
    Check ((Count $text '(?m)^Event ID:') -eq 3 -and (Count $text '<EventRecordID>') -eq 3) "Ctrl+C copies each of them ($(Count $text '(?m)^Event ID:') events)" $text.Substring(0, [Math]::Min(300, $text.Length))
    Check (Wait-Until { (Name 'StatusLeft') -eq 'Copied 3 events' } 5) "the status bar says how many ('$(Name 'StatusLeft')')"
    $text = Copy-As 'As JSON'
    $json = Read-Json $text
    $ids = ((Rows)[0..2] | ForEach-Object { Row-Id $_ }) -join ','
    Check ($json.Count -eq 3 -and (($json | ForEach-Object eventId) -join ',') -eq $ids) "As JSON copies a list of them, in the list's order ($ids)" $text
}

Complete-Test
