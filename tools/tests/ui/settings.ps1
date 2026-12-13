<#
.SYNOPSIS
    Settings: each change applies at once. The log tree, the preview pane and the status bar
    hide and come back; the preview pane moves below the list and back beside it; the theme
    changes the window's colours; Hide empty logs takes logs with no events out of the tree;
    times get milliseconds, and UTC. The theme and the times are kept for the next start.
#>
param([string]$Out, [switch]$Installed)
. (Join-Path $PSScriptRoot '..\lib\events.ps1')
Add-Type -AssemblyName System.Drawing

$file = Sample-File 'tasks'
function Open-Settings { Press 'SettingsButton'; Wait-Until { (Dialog).Current.Name -eq 'Settings' } 5 }
function Flip([string]$Id) { Toggle (In-Dialog $Id) }
function Is-On([string]$Id) { Test-On (In-Dialog $Id) }
function Gone([string]$Id) { Wait-Until { -not (Element $Id) } 5 }
function Back([string]$Id) { Wait-Until { [bool](Element $Id) } 5 }
# Where the preview pane is (its tabs): 'right' of the list, 'below' it, or '' when it is not shown.
function Preview-Side {
    $l = (Element 'List').Current.BoundingRectangle
    $p = (Element 'Tab0')
    if (-not $p) { return '' }
    $p = $p.Current.BoundingRectangle
    if ($p.Left -ge $l.Right - 4) { 'right' } elseif ($p.Top -ge $l.Bottom - 4) { 'below' } else { "over the list ($p, $l)" }
}
# How light the window is, from 0 (black) to 1 (white): the mean of a grid of its pixels.
function Brightness {
    $f = Join-Path $Pictures 'brightness.png'
    Get-AppScreenshot -Out $f | Out-Null
    $b = [System.Drawing.Bitmap]::FromFile($f)
    try {
        $sum = 0; $n = 0
        for ($x = 0; $x -lt $b.Width; $x += 16) { for ($y = 0; $y -lt $b.Height; $y += 16) { $sum += $b.GetPixel($x, $y).GetBrightness(); $n++ } }
        [Math]::Round($sum / $n, 2)
    } finally { $b.Dispose() }
}
function First-Time { $r = (Rows)[0]; if ($r) { ($r.Current.Name -split ', ')[1] } }
New-Item -ItemType Directory -Force $Pictures | Out-Null

Invoke-Run 'panes and the status bar' {
    Start-Log 'tasks' -Settings '1700x1000'
    Check (Open-Settings) "the Settings button opens Settings ('$((Dialog).Current.Name)')"
    $on = @('TreePane', 'PreviewPane', 'StatusBar' | Where-Object { Is-On $_ })
    $off = @('HideEmpty', 'Milliseconds', 'Utc' | Where-Object { -not (Is-On $_) })
    Check ($on.Count -eq 3 -and $off.Count -eq 3) "at first the panes and the status bar are on, the rest off (on: $($on -join ', '); off: $($off -join ', '))"
    Shot 'settings'

    Flip 'TreePane'
    Check (Gone 'Tree') 'Log tree off hides the tree, with the dialog still open'
    Flip 'TreePane'
    Check (Back 'Tree') 'on again, it is back'

    Flip 'StatusBar'
    Check (Gone 'StatusRight') 'Status bar off hides it'
    Flip 'StatusBar'
    Check (Back 'StatusRight') 'on again, it is back'

    $side = Preview-Side
    Check ($side -eq 'right' -or -not (In-Dialog 'PreviewRight').Current.IsEnabled) "in a wide window the preview pane is beside the list ($side)"
    Flip 'PreviewPane'
    Check (Gone 'Tab0') 'Preview pane off hides it'
    Flip 'PreviewPane'
    Check (Back 'Tab0') 'on again, it is back'
    if ((In-Dialog 'PreviewRight').Current.IsEnabled) {
        Flip 'PreviewRight'
        Check ((Wait-Until { (Preview-Side) -eq 'below' } 5)) "Preview pane on the right off puts it below the list ($(Preview-Side))"
        Flip 'PreviewRight'
        Check ((Wait-Until { (Preview-Side) -eq 'right' } 5)) "on again, it is beside the list ($(Preview-Side))"
    }
    Close-AppDialog Close
    Check (-not (Dialog)) 'Close closes it'
}

Invoke-Run 'a window too small for the preview beside the list' {
    Start-Log 'tasks' -Settings '900x700'
    Check ((Preview-Side) -eq 'below') "in a narrow window the preview pane is below the list ($(Preview-Side))"
    Open-Settings | Out-Null
    $right = In-Dialog 'PreviewRight'
    Check (-not $right.Current.IsEnabled -and (Dialog-Text) -like '*The window is too narrow for the pane beside the list, so it is below.*') 'Preview pane on the right is greyed out, and says why' (Dialog-Text)
    Close-AppDialog Close
}

Invoke-Run 'theme and times, kept for the next start' {
    Start-Log 'tasks'
    $plain = First-Time
    Open-Settings | Out-Null
    Choose 'Theme' 'Light'
    $light = Brightness
    Choose 'Theme' 'Dark'
    $dark = Brightness
    Check ($light -gt 0.6 -and $dark -lt 0.35) "Light makes the window light, Dark makes it dark (brightness $light, then $dark)"

    Flip 'Milliseconds'
    Check (Wait-Until { (First-Time) -match ':\d\d\.\d{3}' } 5) "Show milliseconds adds them to the times ('$plain' is now '$(First-Time)')"
    Flip 'Utc'
    Check (Wait-Until { (First-Time) -like '* UTC' } 5) "Show times in UTC writes them in UTC ('$(First-Time)')"
    $utc = First-Time
    Close-AppDialog Close
    Stop-App

    # (The same settings file, not a fresh one.)
    Start-App "/l:`"$file`"" 'Events'
    Wait-Until { (Counts).Total -gt 0 } | Out-Null
    Check ((First-Time) -eq $utc) "after a restart the times are still in UTC, with milliseconds ('$(First-Time)')"
    Check ((Brightness) -lt 0.35) "and the window is still dark ($(Brightness))"
    Open-Settings | Out-Null
    $theme = (In-Dialog 'Theme').GetCurrentPattern([System.Windows.Automation.SelectionPattern]::Pattern).Current.GetSelection() | ForEach-Object { $_.Current.Name }
    Check ($theme -eq 'Dark' -and (Is-On 'Milliseconds') -and (Is-On 'Utc')) "and Settings shows them chosen (theme '$theme')"
    Choose 'Theme' 'Use system setting'
    Flip 'Milliseconds'
    Flip 'Utc'
    Check (Wait-Until { (First-Time) -eq $plain } 5) "off again, the times are as they were ('$(First-Time)')"
    Close-AppDialog Close
}

Invoke-Run 'Hide empty logs' {
    Start-Fresh '/c:System'
    Check (Wait-Until { Tree-Item 'Forwarded Events, 0 events*' }) "the tree lists Forwarded Events, which has no events ('$((Tree-Item 'Forwarded Events*').Current.Name)')"
    Open-Settings | Out-Null
    Flip 'HideEmpty'
    Check (Wait-Until { -not (Tree-Item 'Forwarded Events*') } 5) 'Hide empty logs takes it out of the tree'
    Check ((Tree-Item 'System*') -and (Tree-Item 'Application*')) 'and leaves the logs that have events'
    Flip 'HideEmpty'
    Check (Wait-Until { Tree-Item 'Forwarded Events*' } 5) 'off again, it is back'
    Close-AppDialog Close
}

Complete-Test
