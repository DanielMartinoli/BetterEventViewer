<#
.SYNOPSIS
    Clear Log, without saving first: the Application log is emptied, and Windows logs that it
    was (System event 104).
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\admin.ps1')

Invoke-Run 'clear' {
    1..3 | ForEach-Object { eventcreate /L APPLICATION /T INFORMATION /SO BevAdminTest /ID 101 /D "admin test $_" | Out-Null }
    $before = (Get-WinEvent -ListLog Application).RecordCount
    Start-App '/c:Application' 'Admin'
    $name = Invoke-UiMenuItem -Id MoreButton -NameStartsWith 'Clear Log'
    Shot 'clear dialog'
    Close-AppDialog -Button Secondary
    Start-Sleep 3
    $after = (Get-WinEvent -ListLog Application).RecordCount
    $cleared = Get-WinEvent -FilterHashtable @{ LogName = 'System'; Id = 104 } -MaxEvents 1 -ErrorAction SilentlyContinue
    Shot 'clear after'
    Check ($after -eq 0) "the menu's '$name' clears the Application log ($before records, then $after; the list shows $(RowCount) rows)"
    Check ([bool]$cleared) 'and Windows logs that it was cleared (System event 104)'
}
Complete-Test
