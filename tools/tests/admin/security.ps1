<#
.SYNOPSIS
    The Security log, which only an administrator can read: the app, elevated, says so in its
    title and shows the log's events.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\admin.ps1')

Invoke-Run 'security' {
    $expected = (Get-WinEvent -ListLog Security).RecordCount
    Start-App '/c:Security' 'Admin' -WaitSeconds 6
    Shot 'security'
    $t = Title
    Check ($t -like 'Administrator:*') "the title says the app is elevated ('$t')"
    $rows = RowCount
    Check ($rows -ge 1) "the list shows the Security log's events ($rows rows; the log has $expected)"
}
Complete-Test
