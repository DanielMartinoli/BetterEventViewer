<#
.SYNOPSIS
    Drives the installed BetterEventViewer through its administrator-only features and checks the
    results with Windows' own tools (wevtutil, schtasks, wecutil).
.DESCRIPTION
    Runs inside Windows Sandbox, where the app runs elevated: run-admin-test.ps1 starts the sandbox,
    copies this folder and tools\ui-test in, and runs it. It changes the machine's logs, tasks and
    services, so never run it on a real PC.
.PARAMETER Only
    The checks to run (security, properties, enable, clear, task, subscriptions); all by default.
.PARAMETER Out
    Where results.txt and the screenshots go.
#>
param([string[]]$Only, [string]$Out = (Join-Path $PSScriptRoot '..\..\target\sandbox-out'))
$ErrorActionPreference = 'Stop'
Import-Module (Join-Path $PSScriptRoot '..\ui-test\UiTest.psm1') -Force
$ui = Get-Module UiTest
$out = $Out
New-Item -ItemType Directory -Force $out, (Join-Path $PSScriptRoot '..\..\target') | Out-Null
$pidFile = Join-Path $PSScriptRoot '..\..\target\ui-test.pid'
$alias = "$env:LOCALAPPDATA\Microsoft\WindowsApps\BetterEventViewer.exe"
$results = [ordered]@{}

function Find([string]$Id) { & $ui { param($i) Find-UiElement 0 $i } $Id }
function Toggle([string]$Id) { (Find $Id).GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle() }
function Pick([string]$Id) { (Find $Id).GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select() }
function RowCount {
    $list = Find 'List'
    $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::DataItem)
    $n = $list.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond).Count
    if ($n -eq 0) {
        $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::ListItem)
        $n = $list.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond).Count
    }
    $n
}
function Title { (Get-Process -Id (Get-Content $pidFile)).MainWindowTitle }
function Status { (Get-UiTree -Depth 40 -MaxItems 4000 | Out-String) }
function Shot([string]$Name) { Get-AppScreenshot -Out (Join-Path $out "$Name.png") | Out-Null }
function LogConfig([string]$Log) { (wevtutil gl $Log) -join "`n" }
function Check([string]$Name, [scriptblock]$Body) {
    if ($Only -and $Only -notcontains $Name) { return }
    try { $r = & $Body; $results[$Name] = "PASS $r" } catch { $results[$Name] = "FAIL $($_.Exception.Message) @ $($_.InvocationInfo.ScriptLineNumber)"; try { Shot "$Name-fail" } catch {} }
    finally { Stop-TestApp }
}

Get-Process BetterEventViewer -ErrorAction SilentlyContinue | Stop-Process -Force

Check 'security' {
    $expected = (Get-WinEvent -ListLog Security).RecordCount
    Start-TestApp -Exe $alias -AppArgs '/c:Security' -WaitSeconds 6 | Out-Null
    Shot 'security'
    $t = Title
    if ($t -notlike 'Administrator:*') { throw "title '$t'" }
    $rows = RowCount
    if ($rows -lt 1) { throw "no rows shown (log has $expected)" }
    "title '$t', $rows visible rows, log has $expected"
}

Check 'properties' {
    Start-TestApp -Exe $alias -AppArgs '/c:Application' -WaitSeconds 4 | Out-Null
    $name = Open-AppMenu -Menu 1 -Item 8
    Shot 'properties-dialog'
    (Find 'MaxSize').GetCurrentPattern([System.Windows.Automation.RangeValuePattern]::Pattern).SetValue(32768)
    Pick 'Keep'
    Shot 'properties-changed'
    Close-AppDialog -Button Primary
    Start-Sleep 1
    $gl = LogConfig Application
    if ($gl -notmatch 'maxSize: 33554432') { throw "menu '$name'; after Apply: $gl" }
    if ($gl -notmatch 'retention: true' -or $gl -notmatch 'autoBackup: false') { throw "policy not Keep: $gl" }
    Shot 'properties-after'
    "menu '$name'; maxSize 33554432, retention true, autoBackup false"
}

Check 'enable' {
    $log = 'Microsoft-Windows-TaskScheduler/Operational'
    $before = LogConfig $log
    if ($before -notmatch 'enabled: false') { wevtutil sl $log /e:false }
    Start-TestApp -Exe $alias -AppArgs "/c:$log" -WaitSeconds 4 | Out-Null
    Open-AppMenu -Menu 1 -Item 8 | Out-Null
    Toggle 'Enabled'
    Close-AppDialog -Button Primary
    Start-Sleep 1
    $gl = LogConfig $log
    if ($gl -notmatch 'enabled: true') { throw "not enabled: $gl" }
    "enabled $log"
}

Check 'clear' {
    1..3 | ForEach-Object { eventcreate /L APPLICATION /T INFORMATION /SO BevAdminTest /ID 101 /D "admin test $_" | Out-Null }
    $before = (Get-WinEvent -ListLog Application).RecordCount
    Start-TestApp -Exe $alias -AppArgs '/c:Application' -WaitSeconds 4 | Out-Null
    $name = Open-AppMenu -Menu 1 -Item 6
    Shot 'clear-dialog'
    Close-AppDialog -Button Secondary
    Start-Sleep 3
    $after = (Get-WinEvent -ListLog Application).RecordCount
    $cleared = Get-WinEvent -FilterHashtable @{ LogName = 'System'; Id = 104 } -MaxEvents 1 -ErrorAction SilentlyContinue
    Shot 'clear-after'
    $rows = RowCount
    if ($after -ne 0) { throw "menu '$name'; Application still has $after records (had $before)" }
    if (-not $cleared) { throw 'no event 104 in System' }
    "menu '$name'; $before -> $after records, event 104 logged, $rows rows shown"
}

Check 'task' {
    $flag = Join-Path (Resolve-Path $out) 'task-ran.txt'
    Remove-Item $flag -ErrorAction SilentlyContinue
    Start-TestApp -Exe $alias -AppArgs '/c:Application' -WaitSeconds 4 | Out-Null
    $name = Open-AppMenu -Menu 1 -Item 7
    Shot 'task-dialog'
    $taskName = Get-UiValue -Id Name
    Set-UiValue -Id Program -Value 'C:\Windows\System32\cmd.exe'
    Set-UiValue -Id Arguments -Value "/c echo ran > $flag"
    Close-AppDialog -Button Primary
    Start-Sleep 2
    Shot 'task-after'
    $q = schtasks /Query /FO LIST /V /TN "\Event Viewer Tasks\$taskName" 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0) { throw "menu '$name'; task '$taskName' not found: $q" }
    eventcreate /L APPLICATION /T INFORMATION /SO BevAdminTest /ID 102 /D 'trigger the task' | Out-Null
    $deadline = (Get-Date).AddSeconds(30)
    while (-not (Test-Path $flag) -and (Get-Date) -lt $deadline) { Start-Sleep 1 }
    if (-not (Test-Path $flag)) { throw "task '$taskName' created but did not run: $q" }
    "menu '$name'; task '$taskName' created and ran on a new event"
}

function MenuItem([string]$StartsWith) {
    $root = & $ui { Get-TestAppRoot 0 }
    $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::MenuItem)
    for ($i = 0; $i -lt 20; $i++) {
        $m = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond) | Where-Object { $_.Current.Name.StartsWith($StartsWith) } | Select-Object -First 1
        if ($m) { $m.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke(); Start-Sleep 1; return }
        Start-Sleep -Milliseconds 200
    }
    throw "no menu item '$StartsWith'"
}

Check 'subscriptions' {
    cmd /c 'wecutil ds BevTest >nul 2>nul'
    Start-TestApp -Exe $alias -AppArgs '/c:System' -WaitSeconds 4 | Out-Null
    Select-UiItem -Under Tree -NameStartsWith 'Subscriptions' | Out-Null
    Start-Sleep 2
    $notes = @()
    if ((Get-Service Wecsvc).Status -ne 'Running') {
        Invoke-UiElement -Id SetUp; Start-Sleep 2; Close-AppDialog -Button Primary; Start-Sleep 10
        $s = Get-Service Wecsvc
        if ($s.Status -ne 'Running') { throw "Wecsvc $($s.Status) after Start service" }
        $notes += "service started ($($s.StartType))"
    }
    Shot 'subs-page'
    Invoke-UiElement -Id Create; Start-Sleep 2
    Set-UiValue -Id Name -Value 'BevTest'
    Set-UiValue -Id Description -Value 'Sandbox test'
    Pick 'Source'
    Invoke-UiElement -Id SelectEvents; Start-Sleep 2
    Set-UiValue -Id Logs -Value 'Application'
    Set-UiValue -Id Ids -Value '101'
    Shot 'subs-filter'
    Close-AppDialog -Button Primary; Start-Sleep 2
    Shot 'subs-dialog'
    Close-AppDialog -Button Primary; Start-Sleep 4
    Shot 'subs-created'
    # Off a domain, the default security descriptor (Domain Computers) cannot be used, so
    # Windows saves the subscription but cannot start it: the app should say so and close the form.
    $tree = Get-UiTree -Depth 40 -MaxItems 4000 | Out-String -Width 400
    if ($tree -match 'Subscription saved but not started') {
        $notes += 'told it was saved but not started'
        Close-AppDialog; Start-Sleep 2
    }
    $open = $true; try { Find 'Sddl' | Out-Null } catch { $open = $false }
    if ($open) { throw 'the Create subscription form is still open' }
    $name = (Find 'Create').Current.Name
    if (-not $name) { throw 'the Create button has no accessible name' }
    $gs = (wecutil gs BevTest 2>&1) -join "`n"
    if ($LASTEXITCODE -ne 0) { throw "not created: $gs" }
    if ($gs -notmatch 'SubscriptionType: SourceInitiated' -or $gs -notmatch 'Enabled: true' -or $gs -notmatch 'EventID=101') { throw "settings: $gs" }
    $notes += 'created (source initiated, Application ID 101)'
    Invoke-UiElement -Id More0; MenuItem 'Disable'; Start-Sleep 2
    $gs = (wecutil gs BevTest) -join "`n"
    if ($gs -notmatch 'Enabled: false') { throw "not disabled: $gs" }
    $notes += 'disabled'
    Invoke-UiElement -Id More0; MenuItem 'Delete'; Start-Sleep 1
    Close-AppDialog -Button Primary; Start-Sleep 2
    Shot 'subs-deleted'
    if ((wecutil es) -contains 'BevTest') { throw 'not deleted' }
    $notes += 'deleted'
    $notes -join ', '
}

$results.GetEnumerator() | ForEach-Object { '{0,-14} {1}' -f $_.Key, $_.Value } | Tee-Object (Join-Path $out 'results.txt')

