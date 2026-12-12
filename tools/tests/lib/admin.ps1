<#
.SYNOPSIS
    What the administrator tests (admin\*.ps1) share. They drive the installed app through what
    only an administrator can do and check the results with Windows' own tools (wevtutil,
    schtasks, wecutil).
.DESCRIPTION
    They change the machine's logs, tasks and services, so they run only in Windows Sandbox
    (run-tests.ps1 -Sandbox), where the app runs elevated: the sandbox's account is an
    administrator with UAC off. So they test what the app does elevated, not the access-denied
    messages or Restart as Administrator.
#>
if ($env:USERNAME -ne 'WDAGUtilityAccount') {
    throw 'The administrator tests change this machine''s logs, tasks and services: run them in Windows Sandbox (tools\tests\run-tests.ps1 -Sandbox -Suite admin).'
}
$Installed = $true
. (Join-Path $PSScriptRoot 'common.ps1')
Set-TestSettings Admin 1500 1000

function Find([string]$Id) { & $UiModule { param($i) Find-UiElement 0 $i } $Id }
function Toggle([string]$Id) { (Find $Id).GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle() }
function Pick([string]$Id) { (Find $Id).GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select() }
# How many events the list shows.
function RowCount {
    $list = Find 'List'
    foreach ($type in [System.Windows.Automation.ControlType]::DataItem, [System.Windows.Automation.ControlType]::ListItem) {
        $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, $type)
        $n = $list.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond).Count
        if ($n -gt 0) { return $n }
    }
    0
}
# Opens the open log's properties with the toolbar's button; returns the button's name.
function Properties {
    $name = (Find 'PropertiesButton').Current.Name
    Invoke-UiElement -Id PropertiesButton; Start-Sleep -Milliseconds 1500
    $name
}
function Title { (Get-Process -Id $script:AppPid).MainWindowTitle }
function LogConfig([string]$Log) { (wevtutil gl $Log) -join "`n" }
