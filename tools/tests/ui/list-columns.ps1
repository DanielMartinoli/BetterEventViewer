<#
.SYNOPSIS
    The event list's columns: a header's context menu shows and hides them (a new one goes
    before Message, which stays last) and restores the defaults; Add/Remove Columns does the
    same in a dialog, which Cancel leaves unchanged.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\events.ps1')

$defaults = 'Level', 'Date and Time', 'Source', 'Event ID', 'Task Category'
# The headers' names, without what they say of the sort.
function Headers {
    $names = @()
    for ($i = 0; ($h = Element "H$i"); $i++) { $names += ($h.Current.Name -replace ', sorted .*$', '') }
    $names
}
function Same([string[]]$A, [string[]]$B) { ($A -join '|') -eq ($B -join '|') }
function Header-Menu {
    (Element 'H2').SetFocus(); Start-Sleep -Milliseconds 300
    Key 0x5D   # the Menu key
}
function Menu-Toggle([string]$Name) { $i = Menu-Items | Where-Object { $_.Current.Name -eq $Name } | Select-Object -First 1; $i -and (Test-On $i) }

Invoke-Run 'the header context menu' {
    Start-Log 'tasks'
    Check (Same (Headers) $defaults) "the list has the default columns ($((Headers) -join ', '))"
    Header-Menu
    Check (@(Menu-Items).Count -ge 16) "the Menu key on a header opens a menu of the columns ($(@(Menu-Items).Count) items)"
    Check ((Menu-Toggle 'Source') -and -not (Menu-Toggle 'Record ID')) 'it shows which columns are in the list'
    Pick 'Record ID' | Out-Null
    Check (Same (Headers) ($defaults + 'Record ID')) "choosing a column adds it ($((Headers) -join ', '))"
    Header-Menu
    Pick 'Message' | Out-Null
    Header-Menu
    Pick 'User' | Out-Null
    Check (Same (Headers) ($defaults + 'Record ID', 'User', 'Message')) "a new column goes before Message, which stays last ($((Headers) -join ', '))"
    Header-Menu
    Pick 'Source' | Out-Null
    Check (-not ((Headers) -contains 'Source')) "choosing a column that is in the list takes it out ($((Headers) -join ', '))"
    Header-Menu
    Pick 'Restore Default Columns' | Out-Null
    Check (Same (Headers) $defaults) "Restore Default Columns puts back the defaults ($((Headers) -join ', '))"
}

Invoke-Run 'the Add/Remove Columns dialog' {
    Start-Log 'tasks'
    Invoke-UiElement -Id MoreButton; Pick 'Add/Remove Columns*' | Out-Null
    Check ((Wait-Until { Element 'C12' } 5) -and (Test-On (Element 'C2')) -and -not (Test-On (Element 'C12'))) 'the More menu opens the dialog, with the columns in the list checked'
    Toggle (Element 'C12')   # Record ID
    Toggle (Element 'C4')    # Task Category
    Shot 'columns dialog'
    Close-AppDialog Primary
    Check (Same (Headers) ('Level', 'Date and Time', 'Source', 'Event ID', 'Record ID')) "OK applies the choice ($((Headers) -join ', '))"

    Header-Menu
    Pick 'Add/Remove Columns*' | Out-Null
    Check ([bool](Wait-Until { Element 'C12' } 5)) "the header's menu opens the dialog too"
    Press 'Defaults'
    Check ((Test-On (Element 'C4')) -and -not (Test-On (Element 'C12'))) 'Restore defaults checks the default columns'
    Close-AppDialog Close
    Check (Same (Headers) ('Level', 'Date and Time', 'Source', 'Event ID', 'Record ID')) "Cancel changes nothing ($((Headers) -join ', '))"

    Invoke-UiElement -Id MoreButton; Pick 'Add/Remove Columns*' | Out-Null
    Wait-Until { Element 'Defaults' } 5 | Out-Null
    Press 'Defaults'
    Close-AppDialog Primary
    Check (Same (Headers) $defaults) "Restore defaults then OK puts back the defaults ($((Headers) -join ', '))"
}

Complete-Test
