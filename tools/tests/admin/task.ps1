<#
.SYNOPSIS
    Attach a Task to This Log: the task is created in Event Viewer Tasks and runs on the log's
    next event.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\admin.ps1')
. (Join-Path $PSScriptRoot '..\lib\audit.ps1')

Invoke-Run 'task' {
    New-Item -ItemType Directory -Force $Pictures | Out-Null
    $flag = Join-Path $Pictures 'task-ran.txt'
    Remove-Item $flag -ErrorAction SilentlyContinue
    Start-App '/c:Application' 'Admin'
    $name = Invoke-UiMenuItem -Id MoreButton -NameStartsWith 'Attach a Task'
    Shot 'task dialog'
    Check-Surface 'the Attach a Task dialog' (Dialog)
    $taskName = Get-UiValue -Id Name
    Set-UiValue -Id Program -Value 'C:\Windows\System32\cmd.exe'
    Set-UiValue -Id Arguments -Value "/c echo ran > $flag"
    Close-AppDialog -Button Primary
    Start-Sleep 2
    Shot 'task after'
    $q = & { $ErrorActionPreference = 'Continue'; schtasks /Query /FO LIST /V /TN "\Event Viewer Tasks\$taskName" 2>&1 } | Out-String
    Check ($LASTEXITCODE -eq 0) "the menu's '$name' creates the task '$taskName'" $q
    if ($LASTEXITCODE -ne 0) { return }
    eventcreate /L APPLICATION /T INFORMATION /SO BevAdminTest /ID 102 /D 'trigger the task' | Out-Null
    Check (Wait-Until { Test-Path $flag } 30) 'and it runs on a new event in the log' $q
}
Complete-Test
