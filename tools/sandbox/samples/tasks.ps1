<#
.SYNOPSIS
    The sample of the Scheduled tasks visualisation (tasks.xml): tasks.evtx. In Windows Sandbox
    only: sample-logs.ps1 runs it.
.DESCRIPTION
    Turns the Task Scheduler's history log on and runs four tasks made for it: one that works
    (twice), one whose action returns an error, one whose program does not exist (it cannot
    start), and one that takes a few seconds. Only those tasks are kept.
#>
param([string]$Out = 'C:\bev\out')
. (Join-Path $PSScriptRoot '..\sample-common.ps1')

$tasks = 'Microsoft-Windows-TaskScheduler/Operational'
wevtutil sl $tasks /e:true /q:true; Note "Task Scheduler log on: $LASTEXITCODE"
$sampleTasks = [ordered]@{
    'Backup files'  = @('cmd.exe', '/c exit 0')
    'Sync settings' = @('cmd.exe', '/c exit 3')
    'Clean up'      = @('C:\Sample\missing.exe', '')
    'Build index'   = @('cmd.exe', '/c ping -n 3 127.0.0.1 >nul')
}
foreach ($t in $sampleTasks.Keys) {
    $exe, $arguments = $sampleTasks[$t]
    $action = if ($arguments) { New-ScheduledTaskAction -Execute $exe -Argument $arguments } else { New-ScheduledTaskAction -Execute $exe }
    Register-ScheduledTask -TaskName $t -TaskPath '\Sample\' -Action $action -Settings (New-AnyPowerSettings) -Force | Out-Null
}
foreach ($t in @($sampleTasks.Keys) + 'Backup files') { Start-ScheduledTask -TaskPath '\Sample\' -TaskName $t; Start-Sleep -Seconds 2 }
Start-Sleep -Seconds 5

$mine = ($sampleTasks.Keys | ForEach-Object { "Data='\Sample\$_'" }) -join ' or '
wevtutil epl $tasks "$Out\tasks.evtx" /ow:true "/q:*[EventData[Data[@Name='TaskName'] and ($mine)]]"
Note "tasks.evtx: $(Count-Events "$Out\tasks.evtx") events"
