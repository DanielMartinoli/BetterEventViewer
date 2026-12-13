<#
.SYNOPSIS
    The command line, the same as Event Viewer's: /c: opens a log (whatever the case), this
    computer by name opens its own logs, /l: or a path on its own opens a saved log, /f: filters
    it or on its own opens a query, /v: opens a view or query file, /? shows the Help's Command
    Line tab, and a switch it does not know, a missing file or a missing log says what is wrong.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\events.ps1')

$events = Read-Sample 'tasks'
$file = Sample-File 'tasks'
$only325 = @($events | Where-Object Id -eq 325).Count
$only110 = @($events | Where-Object Id -eq 110).Count
New-Item -ItemType Directory -Force $Pictures | Out-Null
$query = "<QueryList><Query Id='0' Path='file://$file'><Select Path='file://$file'>*[System[(EventID=325)]]</Select></Query></QueryList>"
$viewFile = Join-Path $Pictures 'Launches.xml'
Set-Content $viewFile "<ViewerConfig><QueryConfig><QueryParams><UserQuery /></QueryParams><QueryNode><Name>Queued launches</Name>$($query -replace "'", '"')</QueryNode></QueryConfig></ViewerConfig>" -Encoding UTF8
$queryFile = Join-Path $Pictures 'Launch-query.xml'
Set-Content $queryFile $query -Encoding UTF8
function Loaded([int]$N) { Wait-Until { (Counts).Total -eq $N -or (Shown) -eq $N } 15 }

Invoke-Run '/c: a log' {
    Start-Fresh '/C:application'
    Check ((Wait-Until { (Name 'ViewTitle') -eq 'Application' }) -and (Tree-Selected) -like 'Application*') "/C:application opens the Application log ('$(Name 'ViewTitle')', tree: '$(Tree-Selected)')"
}

Invoke-Run 'this computer by name' {
    Start-Fresh "$env:COMPUTERNAME /c:System"
    Check ((Wait-Until { (Name 'ViewTitle') -eq 'System' }) -and (Tree-Selected) -like 'System*') "this computer's name and /c:System open its own System log ('$(Name 'ViewTitle')')"
    Check ((Name 'AppTitleBar') -notlike "*$env:COMPUTERNAME*") "the title does not name another computer ('$(Name 'AppTitleBar')')"
}

Invoke-Run '/l: a saved log, filtered with /f:' {
    Start-Fresh "/l:`"$file`" /f:`"*[System[(EventID=110)]]`""
    Check ((Loaded $only110) -and (Name 'ViewTitle') -eq 'tasks.evtx' -and (Tree-Selected) -like 'tasks.evtx*') "/l: opens the file under Saved Logs, and /f: filters it: $only110 events ($((Counts).Text))"
    Check ((Name 'ViewInfo') -like '*filtered*' -and (Element 'ClearFilterButton').Current.IsEnabled) 'the header says it is filtered, and Clear filter is on'
    Press 'ClearFilterButton'
    Check (Wait-Shown $events.Count 10) "Clear filter shows all of it ($((Counts).Text))"
}

Invoke-Run 'a saved log''s path on its own' {
    Start-Fresh "`"$file`""
    Check ((Loaded $events.Count) -and (Name 'ViewTitle') -eq 'tasks.evtx') "a path on its own opens the file, as Open with does ('$(Name 'ViewTitle')', $((Counts).Text))"
}

Invoke-Run '/f: a query on its own' {
    Start-Fresh "/f:`"$query`""
    Check ((Loaded $only325) -and (Name 'ViewTitle') -eq 'Query') "a QueryList on its own opens it, titled Query: $only325 events ('$(Name 'ViewTitle')', $((Counts).Text))"
}

Invoke-Run '/v: a view file' {
    Start-Fresh "/v:`"$viewFile`""
    Check ((Loaded $only325) -and (Name 'ViewTitle') -eq 'Queued launches') "a custom view file opens with its name: $only325 events ('$(Name 'ViewTitle')', $((Counts).Text))"
    Stop-App
    Start-Fresh "/v:`"$queryFile`""
    Check ((Loaded $only325) -and (Name 'ViewTitle') -eq 'Launch-query') "a query file opens, named for the file ('$(Name 'ViewTitle')', $((Counts).Text))"
}

Invoke-Run '/? and mistakes' {
    Start-Fresh '/?'
    Check ((Wait-Until { Dialog } 10) -and (Dialog).Current.Name -eq 'Help' -and (Selected (In-Dialog 'Tab1'))) "/? shows the Help on its Command Line tab ('$((Dialog).Current.Name)')"
    Shot 'command line help'
    Close-AppDialog Close
    Stop-App

    Start-Fresh '/x:1'
    Check ((Wait-Until { Dialog } 10) -and (Selected (In-Dialog 'Tab1')) -and (Dialog-Text) -like '*/x:1 is not one of the switches below.*') 'a switch it does not know shows the Command Line tab, and says which'
    Stop-App

    Start-Fresh '/c:Application /c:System /l:x.evtx'
    Check ((Wait-Until { Dialog } 10) -and (Dialog-Text) -like '*/c:, /l: and /v: cannot be used together.*') 'two of /c:, /l: and /v: say they cannot go together' (Dialog-Text)
    Stop-App

    Start-Fresh '/f:*[System[(Level=2)]]'
    Check ((Wait-Until { Dialog } 10) -and (Dialog-Text) -like '*/f: needs /c: or /l: with it*') '/f: on its own that is not a QueryList says what it needs' (Dialog-Text)
    Stop-App

    $missing = Join-Path $Pictures 'not-there.evtx'
    Start-Fresh "/l:`"$missing`""
    Check ((Wait-Until { Dialog } 10) -and (Dialog-Text) -like "*There is no file $missing.*") 'a missing file says so' (Dialog-Text)
    Stop-App

    Start-Fresh '/c:No-Such-Log/Operational'
    Check ((Wait-Until { Dialog } 10) -and (Dialog-Text) -like '*There is no log named No-Such-Log/Operational*') 'a log that is not there says so' (Dialog-Text)
}

Complete-Test
