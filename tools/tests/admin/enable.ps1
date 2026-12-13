<#
.SYNOPSIS
    Turning a disabled log on from its properties (the Task Scheduler's Operational log).
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\admin.ps1')

Invoke-Run 'enable' {
    $log = 'Microsoft-Windows-TaskScheduler/Operational'
    if ((LogConfig $log) -notmatch 'enabled: false') { wevtutil sl $log /e:false }
    Start-App "/c:$log" 'Admin'
    Properties | Out-Null
    Toggle (Find 'Enabled')
    Close-AppDialog -Button Primary
    Start-Sleep 1
    $gl = LogConfig $log
    Check ($gl -match 'enabled: true') "the log's properties turn $log on" $gl
}
Complete-Test
