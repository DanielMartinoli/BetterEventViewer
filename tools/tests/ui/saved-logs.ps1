<#
.SYNOPSIS
    Saved logs: Open Saved Log (Ctrl+O, or the Saved Logs row's menu) shows Windows' Open
    dialog and adds the file under Saved Logs, once however often it is opened; the list is
    there again after a restart; Remove from List takes it off (the file stays); an .evt file
    and a file that is not there say why they cannot be opened.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\events.ps1')

$tasks = Sample-File 'tasks'
$dns = Sample-File 'dns'
$tasksCount = @(Read-Sample 'tasks').Count
$dnsCount = @(Read-Sample 'dns').Count
New-Item -ItemType Directory -Force $Pictures | Out-Null
function Saved-Items { @(Tree-Items | ForEach-Object { $_.Current.Name } | Where-Object { $_ -like '*.evtx*' }) }
function Open-Saved([string]$Path) { Send-CtrlKey 0x4F; Use-FileDialog $Path; Start-Sleep -Milliseconds 800 }

Invoke-Run 'Open Saved Log' {
    Start-Fresh '/c:System'
    Wait-Until { (Name 'ViewTitle') -eq 'System' } | Out-Null
    Check (-not (Saved-Items)) "no saved logs at first ($((Saved-Items) -join ', '))"
    Send-CtrlKey 0x4F
    Check ((Find-FileDialog) -ne [IntPtr]::Zero -and (File-DialogTitle) -eq 'Open Saved Log') "Ctrl+O shows Windows' Open dialog ('$(File-DialogTitle)')"
    Use-FileDialog $tasks
    Check ((Wait-Until { (Counts).Total -eq $tasksCount }) -and (Name 'ViewTitle') -eq 'tasks.evtx') "it opens the file: $tasksCount events ('$(Name 'ViewTitle')', $((Counts).Text))"
    Check ((Tree-Item 'Saved Logs*') -and (Tree-Selected) -like 'tasks.evtx*') "it is under Saved Logs, selected ('$(Tree-Selected)')"

    Check (Select-TreeItem 'Saved Logs*') 'the Saved Logs row takes the focus'
    Key 0x5D
    Pick 'Open Saved Log*' | Out-Null
    Use-FileDialog $dns
    Check ((Wait-Until { (Counts).Total -eq $dnsCount }) -and (Name 'ViewTitle') -eq 'dns.evtx') "the Saved Logs row's menu opens another: $dnsCount events ('$(Name 'ViewTitle')')"
    Open-Saved $tasks
    Check ((Wait-Until { (Name 'ViewTitle') -eq 'tasks.evtx' }) -and (Saved-Items).Count -eq 2) "opening one again shows it, without a second row ($((Saved-Items) -join ', '))"
    Shot 'saved logs'
}

Invoke-Run 'after a restart, and Remove from List' {
    # (The settings of the run before: the app writes them as they change.)
    Start-App '' 'Events'
    Check ((Wait-Until { (Saved-Items).Count -eq 2 }) -and (Saved-Items) -like 'tasks.evtx*' -and (Saved-Items) -like 'dns.evtx*') "after a restart both are still under Saved Logs ($((Saved-Items) -join ', '))"
    Check (Select-TreeItem 'dns.evtx*') 'a saved log''s row takes the focus'
    Check (Wait-Until { (Counts).Total -eq $dnsCount }) "selecting it opens it ($((Counts).Text))"
    Key 0x5D
    $items = @(Menu-Items | ForEach-Object { $_.Current.Name })
    Check ($items -contains 'Remove from List' -and $items -like 'Save All Events As*') "its menu has Remove from List ($($items -join ' | '))"
    Pick 'Remove from List' | Out-Null
    Check ((Wait-Until { (Saved-Items).Count -eq 1 }) -and (Saved-Items) -like 'tasks.evtx*') "Remove from List takes it off ($((Saved-Items) -join ', '))"
    Check (Test-Path $dns) 'and leaves the file where it is'
    Stop-App
    Start-App '' 'Events'
    # (Ended rather than closed, the app kept no rows expanded, and the row shown last is gone.)
    if (Wait-Until { (Tree-Item 'Saved Logs, collapsed') } 5) { Select-TreeItem 'Saved Logs*' | Out-Null; Key 0x27 }
    Check ((Wait-Until { (Saved-Items).Count -eq 1 }) -and (Saved-Items) -like 'tasks.evtx*') "and it stays off after a restart ($((Saved-Items) -join ', '); '$((Tree-Item 'Saved Logs*').Current.Name)')"
}

Invoke-Run 'files it cannot open' {
    Start-Fresh '/c:System'
    $old = Join-Path $Pictures 'old.evt'
    Set-Content $old 'not a log'
    Open-Saved $old
    Check ((Wait-Until { Dialog } 10) -and (Dialog-Text) -like '*Cannot open old.evt*' -and (Dialog-Text) -like '*Windows no longer reads logs in that format.*') 'an .evt file says why it cannot be opened' (Dialog-Text)
    Close-AppDialog Close
    Check (-not (Saved-Items)) "and is not added ($((Saved-Items) -join ', '))"

    $missing = Join-Path $Pictures 'not-there.evtx'
    Send-CtrlKey 0x4F
    $d = Find-FileDialog
    [TestFileDialogNative]::Type([TestFileDialogNative]::NameBox($d), $missing)
    Start-Sleep -Milliseconds 500
    [TestFileDialogNative]::Click($d, 1) | Out-Null
    Start-Sleep 2
    Check ((Find-FileDialog 2) -ne [IntPtr]::Zero -and -not (Saved-Items)) "Windows' dialog does not take a file that is not there ($((Saved-Items) -join ', '))"
    Stop-App
}

Complete-Test
