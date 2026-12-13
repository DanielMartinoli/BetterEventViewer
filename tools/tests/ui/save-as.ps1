<#
.SYNOPSIS
    Save Events As: Windows' Save dialog, named for the log, writes what the list shows as
    .evtx (Windows reads it back), Event Viewer's XML, tab-separated text, CSV or JSON, and the
    status bar says how many it saved; with a search, only the events it leaves; Save Selected
    Events only the selection; Cancel writes nothing.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\events.ps1')

$events = Read-Sample 'tasks'
$total = $events.Count
$folder = Join-Path $Pictures 'saved'
Remove-Item -Recurse -Force $folder -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $folder | Out-Null
function Save-As([string]$Name, [switch]$Selected) {
    $path = Join-Path $folder $Name
    if ($Selected) { Key 0x5D; Pick 'Save Selected Events*' | Out-Null } else { Press 'SaveButton' }
    Use-FileDialog $path
    Wait-Until { (Test-Path $path) -and (Name 'StatusLeft') -like 'Saved *' } 30 | Out-Null
    $path
}
function Saved-Count([string]$Path) {
    switch ([IO.Path]::GetExtension($Path)) {
        '.evtx' { @(Get-WinEvent -Path $Path -ErrorAction SilentlyContinue).Count }
        '.xml' { @(([xml](Get-Content $Path -Raw -Encoding UTF8)).Events.Event).Count }
        '.txt' { @(Get-Content $Path -Encoding UTF8).Count - 1 }
        '.csv' { @(Import-Csv $Path -Encoding UTF8).Count }
        '.json' { (Read-Json (Get-Content $Path -Raw -Encoding UTF8)).Count }
    }
}

Invoke-Run 'every format' {
    Start-Log 'tasks'
    Press 'SaveButton'
    Check ((Find-FileDialog) -ne [IntPtr]::Zero -and (File-DialogTitle) -eq 'Save Events As' -and (File-DialogName) -eq 'tasks') "the Save button opens Windows' Save dialog, with the log's name ('$(File-DialogTitle)', '$(File-DialogName)')"
    Cancel-FileDialog
    foreach ($ext in 'evtx', 'xml', 'txt', 'csv', 'json') {
        $path = Save-As "all.$ext"
        $n = if (Test-Path $path) { Saved-Count $path } else { -1 }
        Check ($n -eq $total) "as .$ext it saves all $total events ($n read back)"
    }
    Check ((Name 'StatusLeft') -eq "Saved $total events to $(Join-Path $folder 'all.json')") "the status bar says what it saved ('$(Name 'StatusLeft')')"
    $csv = @(Import-Csv (Join-Path $folder 'all.csv') -Encoding UTF8)
    Check (($csv[0].PSObject.Properties.Name -join ',') -eq 'Level,Date and Time,Source,Event ID,Task Category,Message') "the CSV has the list's columns and the message ($($csv[0].PSObject.Properties.Name -join ', '))"
    $json = Read-Json (Get-Content (Join-Path $folder 'all.json') -Raw -Encoding UTF8)
    $records = ($json | ForEach-Object recordId | Sort-Object) -join ','
    Check ($records -eq (($events | ForEach-Object Record | Sort-Object) -join ',')) 'the JSON has every event, by its record ID'
}

Invoke-Run 'what the list shows' {
    Start-Log 'tasks'
    Search 'id:110'
    $want = @($events | Where-Object Id -eq 110).Count
    Wait-Shown $want 5 | Out-Null
    foreach ($ext in 'evtx', 'csv') {
        $path = Save-As "searched.$ext"
        Check ((Saved-Count $path) -eq $want) "with a search, .$ext saves the $want events it leaves ($(Saved-Count $path))"
    }
    $ids = @(Get-WinEvent -Path (Join-Path $folder 'searched.evtx') | ForEach-Object Id | Sort-Object -Unique)
    Check (($ids -join ',') -eq '110') "and only those ($($ids -join ', '))"

    Search ''
    Wait-Shown $total 5 | Out-Null
    Select-Row 0 | Out-Null
    foreach ($i in 1..2) { (Rows)[$i].GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).AddToSelection(); Start-Sleep -Milliseconds 300 }
    (Rows)[2].SetFocus(); Start-Sleep -Milliseconds 300
    $path = Save-As 'selected.evtx' -Selected
    Check ((Saved-Count $path) -eq 3) "Save Selected Events saves the three selected ($(Saved-Count $path))"

    $before = @(Get-ChildItem $folder).Count
    Press 'SaveButton'
    Cancel-FileDialog
    Check (@(Get-ChildItem $folder).Count -eq $before -and (Name 'StatusLeft') -like 'Saved 3 events*') "Cancel saves nothing ('$(Name 'StatusLeft')')"
}

Complete-Test
