<#
.SYNOPSIS
    The context menu of a folder in the log tree (the Menu key): its Expand and Collapse keep
    the focus on the folder.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\tree.ps1')

Invoke-Run 'the context menu' {
    Start-Tree
    Key 0x25   # Left: the log's folder
    $menuItem = {
        $root = & $UiModule { Get-TestAppRoot 0 }
        $isItem = New-Object System.Windows.Automation.PropertyCondition ([System.Windows.Automation.AutomationElement]::ControlTypeProperty), ([System.Windows.Automation.ControlType]::MenuItem)
        @($root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $isItem)) | Select-Object -First 1
    }
    foreach ($state in 'collapsed', 'expanded') {
        Key 0x5D   # the Menu key
        $first = & $menuItem
        Check ([bool]$first) 'the Menu key opens the folder''s context menu'
        if (-not $first) { break }
        $first.SetFocus(); Start-Sleep -Milliseconds 200
        Key 0x0D
        Start-Sleep -Milliseconds 300
        Check ((InTree) -and (FocusName) -like "Windows Logs, $state") "its first item ($($first.Current.Name)) leaves the folder $state and the focus on it ('$(FocusName)')"
    }
}
Complete-Test
