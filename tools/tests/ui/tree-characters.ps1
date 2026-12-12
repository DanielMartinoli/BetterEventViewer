<#
.SYNOPSIS
    Characters typed in the log tree arrive in the Find a log box as a keyboard sends them: a
    dead key's letter, an AltGr character and one of two UTF-16 units arrive whole, and a letter
    with Alt or Ctrl held types nothing.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\tree.ps1')

Invoke-Run 'characters as the keyboard sends them' {
    Start-Tree
    Post 0x103 0xB4   # WM_DEADCHAR: an accent key that waits for the letter
    Start-Sleep -Milliseconds 300
    Check ((InTree) -and (Box) -eq '') "a dead key types nothing yet ('$(Box)')"
    Post 0x102 0xE9   # the letter it makes
    Start-Sleep -Milliseconds 400
    # (Characters by their codes: Windows PowerShell reads this file as ANSI.)
    Check ((Box) -ceq [string][char]0xE9) "the letter it makes goes to the box ('$(Box)')"
    Key 0x1B
    With-Keys $AltGrKeys { Post 0x102 0x20AC }
    Check ((Box) -ceq [string][char]0x20AC) "an AltGr character goes to the box ('$(Box)')"
    Key 0x1B
    With-Keys $AltKeys { Post 0x106 0x78 0x20000001 }   # WM_SYSCHAR: Alt+X
    With-Keys $AltKeys { Post 0x102 0x78 0x20000001 }
    Check ((InTree) -and (Box) -eq '') "a letter with Alt held types nothing ('$(Box)')"
    With-Keys $CtrlKeys { Post 0x102 0x78 }
    Check ((InTree) -and (Box) -eq '') "a letter with Ctrl held types nothing ('$(Box)')"
    Post 0x102 0xD83D; Post 0x102 0xDE00   # one character in two UTF-16 units
    Start-Sleep -Milliseconds 500
    Check ((Box) -ceq ([char]0xD83D + [char]0xDE00)) "a character of two UTF-16 units goes to the box whole ('$(Box)')"
    Key 0x1B
    Check ((InTree) -and (FocusName) -like 'System,*') "Esc goes back to the tree ('$(FocusName)')"
}
Complete-Test
