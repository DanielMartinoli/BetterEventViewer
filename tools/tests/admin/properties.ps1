<#
.SYNOPSIS
    A log's properties: the maximum size and the Keep policy, applied to the Application log.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\admin.ps1')
. (Join-Path $PSScriptRoot '..\lib\audit.ps1')

Invoke-Run 'properties' {
    Start-App '/c:Application' 'Admin'
    $name = Properties
    Shot 'properties dialog'
    Check-Surface 'the Log Properties dialog' (Dialog)
    (Find 'MaxSize').GetCurrentPattern([System.Windows.Automation.RangeValuePattern]::Pattern).SetValue(32768)
    Select-Id 'Keep'
    Shot 'properties changed'
    Close-AppDialog -Button Primary
    Start-Sleep 1
    $gl = LogConfig Application
    Check ($gl -match 'maxSize: 33554432') "the toolbar's '$name' sets the maximum size to 32 MB" $gl
    Check ($gl -match 'retention: true' -and $gl -match 'autoBackup: false') 'and the Keep policy: retention on, no automatic backup' $gl
    Shot 'properties after'
}
Complete-Test
