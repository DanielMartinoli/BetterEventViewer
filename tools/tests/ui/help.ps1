<#
.SYNOPSIS
    Help: F1, the Help button and the search options' Search Syntax open it on Search and
    Shortcuts; the arrow keys move between its tabs (Command Line, About), and the page takes
    the tab's name; About has the version and whether the app runs as administrator; Licenses
    shows the license texts in its place; Esc closes it.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\events.ps1')

$version = if ((Get-Content (Join-Path $Repo 'Cargo.toml') -Raw) -match '(?m)^version\s*=\s*"([^"]+)"') { $Matches[1] }
function On-Tab { foreach ($i in 0..2) { if (Selected (In-Dialog "Tab$i")) { return $i } }; -1 }
function Page { Dialog-Name 'Scroller' }

Invoke-Run 'F1, and its tabs' {
    Start-Log 'tasks'
    Key 0x70
    Check ((Wait-Until { (Dialog).Current.Name -eq 'Help' } 5) -and (On-Tab) -eq 0 -and (Page) -eq 'Search and Shortcuts') "F1 opens Help on Search and Shortcuts (tab $(On-Tab), page '$(Page)')"
    $text = Dialog-Text
    Check ($text -like '*The search box filters the list as you type.*' -and $text -like '*Ctrl+Shift+F*' -and $text -like '*id:4624*') 'it has the search syntax and the shortcuts' $text.Substring(0, [Math]::Min(400, $text.Length))
    Shot 'help'

    (In-Dialog 'Tab0').SetFocus(); Start-Sleep -Milliseconds 300
    Key 0x27
    Check ((On-Tab) -eq 1 -and (Page) -eq 'Command Line') "Right selects Command Line, and the page takes its name ('$(Page)')"
    Check ((Dialog-Text) -like '*/c:*' -and (Dialog-Text) -like '*/l:*' -and (Dialog-Text) -like '*/?*') 'it lists the switches'
    Key 0x27
    Check ((On-Tab) -eq 2 -and (Page) -eq 'About') "Right again selects About ('$(Page)')"
    $who = if ((Name 'StatusRight') -like '*Not elevated*') { 'Running as a standard user.' } else { 'Running as administrator.' }
    Check ((Dialog-Text) -like "*Version $version*" -and (Dialog-Text) -like "*$who*") "About has the version ($version) and says '$who'"
    Key 0x25
    Check ((On-Tab) -eq 1) 'Left goes back to Command Line'
    Key 0x1B
    Check (Wait-Until { -not (Dialog) } 5) 'Esc closes it'
}

Invoke-Run 'the Help button, Search Syntax and Licenses' {
    Start-Log 'tasks'
    Press 'HelpButton'
    Check ((Wait-Until { (Dialog).Current.Name -eq 'Help' } 5) -and (On-Tab) -eq 0) 'the Help button opens it on Search and Shortcuts'
    Close-AppDialog Close
    Check (Wait-Until { -not (Dialog) } 5) 'Close closes it'

    Press 'SearchOptions'
    Pick 'Search Syntax*' | Out-Null
    Check ((Wait-Until { (Dialog).Current.Name -eq 'Help' } 5) -and (On-Tab) -eq 0) "the search options' Search Syntax opens it on Search and Shortcuts"
    (In-Dialog 'Tab2').GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select(); Start-Sleep -Milliseconds 600
    Press-InDialog 'Licenses'
    Check (Wait-Until { (Dialog).Current.Name -eq 'Licenses' } 5) "About's Licenses shows the license texts in its place ('$((Dialog).Current.Name)')"
    $text = Dialog-Text
    Check ($text -like '*MIT License*' -and $text -like '*Third-party software*') 'they are the app''s own license and the third-party notices' $text.Substring(0, [Math]::Min(300, $text.Length))
    Close-AppDialog Close
    Check (Wait-Until { -not (Dialog) } 5) 'Close closes them'
}

Complete-Test
