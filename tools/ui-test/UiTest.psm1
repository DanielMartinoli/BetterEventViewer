<#
    UiTest: drive and inspect a running BetterEventViewer from a script.

    Captures use PrintWindow (they work when the window is covered), actions use UI
    Automation patterns, and keys and text are posted to the app's own input window, so
    nothing moves the mouse or depends on what is on screen.

    Each function works on ONE instance: the one Start-TestApp started (its process ID is kept
    in target\ui-test.pid), or the one given with -ProcessId. Other running copies of the app
    are never touched.

        Import-Module .\tools\ui-test\UiTest.psm1
        Start-TestApp -AppArgs '/c:System'
        Get-UiTree -Depth 6
        Get-AppScreenshot -Out target\shot.png
        Stop-TestApp

    See tools\README.md for what each function is for.
#>

$script:Repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$script:PidFile = Join-Path $script:Repo 'target\ui-test.pid'

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing
if (-not ('UiTestNative' -as [type])) {
    Add-Type @"
using System; using System.Runtime.InteropServices; using System.Text;
public class UiTestNative {
    public delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr p, EnumProc f, IntPtr l);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    public struct RECT { public int L, T, R, B; }
}
"@
}
[UiTestNative]::SetProcessDPIAware() | Out-Null

$script:A = [System.Windows.Automation.AutomationElement]
$script:Scope = [System.Windows.Automation.TreeScope]
$script:Type = [System.Windows.Automation.ControlType]

function Get-TestAppProcess([int]$ProcessId) {
    if (-not $ProcessId) {
        if (-not (Test-Path $script:PidFile)) { throw 'No test instance: run Start-TestApp, or pass -ProcessId.' }
        $ProcessId = [int](Get-Content $script:PidFile)
    }
    $p = Get-Process -Id $ProcessId -ErrorAction SilentlyContinue
    if (-not $p -or $p.MainWindowHandle -eq 0) { throw "Process $ProcessId is not running BetterEventViewer with a window." }
    $p
}

function Get-TestAppRoot([int]$ProcessId) {
    $script:A::FromHandle((Get-TestAppProcess $ProcessId).MainWindowHandle)
}

function Find-UiElement([int]$ProcessId, [string]$Id) {
    $cond = New-Object System.Windows.Automation.PropertyCondition($script:A::AutomationIdProperty, $Id)
    $e = (Get-TestAppRoot $ProcessId).FindFirst($script:Scope::Descendants, $cond)
    if (-not $e) { throw "No element with AutomationId '$Id' (the x:Name in the markup)." }
    $e
}

<#
.SYNOPSIS
    Starts an instance for testing and remembers its process ID.
.PARAMETER Exe
    The executable. Default: the debug build. Pass the execution alias
    ($env:LOCALAPPDATA\Microsoft\WindowsApps\BetterEventViewer.exe) to test the installed package.
.PARAMETER AppArgs
    The app's arguments, for example '/c:System' or '/c:System /lang:qps-ploc'.
.PARAMETER Settings
    Which settings file the instance uses: settings-<Settings>.ini (default 'Test') in the app's
    data folder (the package's LocalState folder when installed, %LOCALAPPDATA%\BetterEventViewer
    for a build), never the person's own settings.ini. Delete that file to test a first run.
#>
function Start-TestApp {
    param([string]$AppArgs = '/c:System', [string]$Exe = (Join-Path $script:Repo 'target\debug\BetterEventViewer.exe'), [int]$WaitSeconds = 4,
        [string]$Settings = 'Test')
    $before = @(Get-Process BetterEventViewer -ErrorAction SilentlyContinue | ForEach-Object Id)
    # The instance keeps its settings in settings-Test.ini, not in the
    # person's own (see ui/src/settings.rs).
    $previous = $env:BETTEREVENTVIEWER_SETTINGS
    $env:BETTEREVENTVIEWER_SETTINGS = $Settings
    # (With no arguments, as from Start: Start-Process takes no empty argument list.)
    $start = @{ FilePath = $Exe; PassThru = $true }
    if ($AppArgs) { $start.ArgumentList = $AppArgs }
    try { $started = Start-Process @start } finally { $env:BETTEREVENTVIEWER_SETTINGS = $previous }
    $deadline = (Get-Date).AddSeconds(20)
    do {
        Start-Sleep -Milliseconds 100
        # (Started through the package's alias, the app is a different process from the one launched.)
        $p = Get-Process BetterEventViewer -ErrorAction SilentlyContinue | Where-Object { $before -notcontains $_.Id -and $_.MainWindowHandle -ne 0 } | Select-Object -First 1
    } until ($p -or (Get-Date) -gt $deadline)
    if (-not $p) { throw "BetterEventViewer did not show a window (started $($started.Id))." }
    New-Item -ItemType Directory -Force -Path (Split-Path $script:PidFile) | Out-Null
    Set-Content $script:PidFile $p.Id
    Start-Sleep -Seconds $WaitSeconds
    $p.Id
}

<#
.SYNOPSIS
    Closes the test instance (and only that one). Settings are not saved: it is ended, not closed.
#>
function Stop-TestApp {
    param([int]$ProcessId)
    if (-not $ProcessId -and (Test-Path $script:PidFile)) { $ProcessId = [int](Get-Content $script:PidFile) }
    if ($ProcessId) { Stop-Process -Id $ProcessId -Force -ErrorAction SilentlyContinue }
    Remove-Item $script:PidFile -ErrorAction SilentlyContinue
}

<#
.SYNOPSIS
    Saves a picture of the app's window, whatever is in front of it.
.PARAMETER Flip
    Mirror the picture. PrintWindow draws a right-to-left window (/lang:qps-plocm) mirrored;
    flipping it gives what is on screen.
.PARAMETER Crop
    Keep only the middle WIDTH x HEIGHT pixels (dialogs are centred), for example 1500,1250.
#>
function Get-AppScreenshot {
    param([Parameter(Mandatory)][string]$Out, [int]$ProcessId, [switch]$Flip, [int[]]$Crop)
    $h = (Get-TestAppProcess $ProcessId).MainWindowHandle
    $r = New-Object UiTestNative+RECT
    [UiTestNative]::GetWindowRect($h, [ref]$r) | Out-Null
    $bmp = New-Object System.Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $dc = $g.GetHdc()
    [UiTestNative]::PrintWindow($h, $dc, 2) | Out-Null   # PW_RENDERFULLCONTENT
    $g.ReleaseHdc($dc); $g.Dispose()
    if ($Flip) { $bmp.RotateFlip([System.Drawing.RotateFlipType]::RotateNoneFlipX) }
    if ($Crop) {
        $w = [Math]::Min($Crop[0], $bmp.Width); $hh = [Math]::Min($Crop[1], $bmp.Height)
        $rect = New-Object System.Drawing.Rectangle ([int](($bmp.Width - $w) / 2)), ([int](($bmp.Height - $hh) / 2)), $w, $hh
        $cut = $bmp.Clone($rect, $bmp.PixelFormat); $bmp.Dispose(); $bmp = $cut
    }
    $full = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Out)
    $bmp.Save($full, [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
    $full
}

<#
.SYNOPSIS
    Prints the accessibility tree: what a screen reader is told. Each line is a control's
    type, name, AutomationId, help text, access key and patterns.
.PARAMETER Under
    Start at the element with this AutomationId (for example List, Tree, Menu).
.PARAMETER MaxItems
    How many list items to print per list.
#>
function Get-UiTree {
    param([int]$ProcessId, [string]$Under, [int]$Depth = 10, [int]$MaxItems = 3)
    $root = if ($Under) { Find-UiElement $ProcessId $Under } else { Get-TestAppRoot $ProcessId }
    $walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
    function Write-Node($e, $d) {
        if ($d -gt $Depth) { return }
        $c = $e.Current
        $type = $c.ControlType.ProgrammaticName -replace 'ControlType\.', ''
        $extra = @()
        if ($c.AutomationId) { $extra += "id=$($c.AutomationId)" }
        if ($c.HelpText) { $extra += "help='$($c.HelpText)'" }
        if ($c.AccessKey) { $extra += "access=$($c.AccessKey)" }
        $patterns = ($e.GetSupportedPatterns() | ForEach-Object { $_.ProgrammaticName -replace 'PatternIdentifiers\.Pattern', '' }) -join ','
        $name = $c.Name; if ($name.Length -gt 110) { $name = $name.Substring(0, 110) + '…' }
        ('  ' * $d) + "$type '$name' $($extra -join ' ') [$patterns]"
        $child = $walker.GetFirstChild($e); $n = 0
        while ($child) {
            $isItem = $child.Current.ControlType -eq $script:Type::ListItem
            if ($isItem) { $n++ }
            if (-not $isItem -or $n -le $MaxItems) { Write-Node $child ($d + 1) }
            elseif ($n -eq $MaxItems + 1) { ('  ' * ($d + 1)) + '…' }
            $child = $walker.GetNextSibling($child)
        }
    }
    Write-Node $root 0
}

<#
.SYNOPSIS
    Presses a button (or anything invokable) by its AutomationId, as a click would.
#>
function Invoke-UiElement {
    param([Parameter(Mandatory)][string]$Id, [int]$ProcessId)
    (Find-UiElement $ProcessId $Id).GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
}

<#
.SYNOPSIS
    Reads the text of a text box by its AutomationId (for example SearchBox).
#>
function Get-UiValue {
    param([Parameter(Mandatory)][string]$Id, [int]$ProcessId)
    (Find-UiElement $ProcessId $Id).GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value
}

<#
.SYNOPSIS
    Sets the text of a text box by its AutomationId (for example SearchBox), as typing would.
#>
function Set-UiValue {
    param([Parameter(Mandatory)][string]$Id, [Parameter(Mandatory)][AllowEmptyString()][string]$Value, [int]$ProcessId)
    (Find-UiElement $ProcessId $Id).GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue($Value)
}

<#
.SYNOPSIS
    Selects a list item whose name starts with the given text (a log in Tree, a tab, …).
#>
function Select-UiItem {
    param([Parameter(Mandatory)][string]$Under, [Parameter(Mandatory)][string]$NameStartsWith, [int]$ProcessId)
    $list = Find-UiElement $ProcessId $Under
    $item = $list.FindAll($script:Scope::Descendants, [System.Windows.Automation.Condition]::TrueCondition) |
        Where-Object { $_.Current.Name.StartsWith($NameStartsWith) -and $_.GetSupportedPatterns().ProgrammaticName -contains 'SelectionItemPatternIdentifiers.Pattern' } | Select-Object -First 1
    if (-not $item) { throw "No selectable item starting with '$NameStartsWith' under $Under (it may be scrolled out of view)." }
    $item.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select()
    $item.Current.Name
}

<#
.SYNOPSIS
    Presses a button that opens a menu (MoreButton on the toolbar, a subscription's More0, …)
    and chooses one of the menu's items: by the start of its name, or by position (-Item 0 is
    the first; separators are not counted), which works in every language. Returns the item's
    name.
#>
function Invoke-UiMenuItem {
    param([Parameter(Mandatory)][string]$Id,
        [Parameter(Mandatory, ParameterSetName = 'Name')][string]$NameStartsWith,
        [Parameter(Mandatory, ParameterSetName = 'Position')][int]$Item,
        [int]$ProcessId, [int]$WaitMilliseconds = 1500)
    $root = Get-TestAppRoot $ProcessId
    $isItem = New-Object System.Windows.Automation.PropertyCondition($script:A::ControlTypeProperty, $script:Type::MenuItem)
    Invoke-UiElement -Id $Id -ProcessId $ProcessId
    $found = $null
    for ($try = 0; $try -lt 20 -and -not $found; $try++) {
        Start-Sleep -Milliseconds 100
        $items = @($root.FindAll($script:Scope::Descendants, $isItem))
        if ($NameStartsWith) { $found = $items | Where-Object { $_.Current.Name.StartsWith($NameStartsWith) } | Select-Object -First 1 }
        elseif ($items.Count -gt $Item) { $found = $items[$Item] }
    }
    if (-not $found) {
        $which = if ($NameStartsWith) { "starting with '$NameStartsWith'" } else { "at position $Item" }
        throw "The menu $Id opens has no item $which."
    }
    $name = $found.Current.Name
    $found.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Milliseconds $WaitMilliseconds
    $name
}

<#
.SYNOPSIS
    Presses a ContentDialog's button: Close (the default), Primary or Secondary.
#>
function Close-AppDialog {
    param([ValidateSet('Close', 'Primary', 'Secondary')][string]$Button = 'Close', [int]$ProcessId)
    Invoke-UiElement -Id "${Button}Button" -ProcessId $ProcessId
    Start-Sleep -Milliseconds 700
}

<#
.SYNOPSIS
    Posts key presses to the app's XAML input window. Keys go to whatever has focus inside
    the app; accelerators (F5, F6, Ctrl+F…) work too,
    but combinations that check the real keyboard (Ctrl+click, Shift+Enter) cannot be simulated.
.PARAMETER Vk
    A virtual-key code: 0x0D Enter, 0x1B Esc, 0x75 F6, 0x5D the Menu key, 0x27 Right…
#>
function Send-AppKey {
    param([Parameter(Mandatory)][int]$Vk, [int]$Times = 1, [int]$ProcessId)
    $t = Get-InputWindow $ProcessId
    for ($i = 0; $i -lt $Times; $i++) {
        [UiTestNative]::PostMessage($t, 0x100, [IntPtr]$Vk, [IntPtr]1) | Out-Null            # WM_KEYDOWN
        [UiTestNative]::PostMessage($t, 0x101, [IntPtr]$Vk, [IntPtr]0xC0000001) | Out-Null   # WM_KEYUP
        Start-Sleep -Milliseconds 400
    }
}

<#
.SYNOPSIS
    Types text into whatever has focus inside the app, by posting characters to its input
    window. Move focus first, for example with F6 (Send-AppKey 0x75) to reach the search box.
#>
function Send-AppText {
    param([Parameter(Mandatory)][string]$Text, [int]$ProcessId)
    $t = Get-InputWindow $ProcessId
    foreach ($ch in $Text.ToCharArray()) {
        [UiTestNative]::PostMessage($t, 0x102, [IntPtr][int]$ch, [IntPtr]1) | Out-Null       # WM_CHAR
        Start-Sleep -Milliseconds 30
    }
    Start-Sleep -Milliseconds 400
}

# The child window XAML reads keyboard input from.
function Get-InputWindow([int]$ProcessId) {
    $h = (Get-TestAppProcess $ProcessId).MainWindowHandle
    $targets = New-Object System.Collections.Generic.List[IntPtr]
    $callback = [UiTestNative+EnumProc] {
        param($child, $l)
        $sb = New-Object System.Text.StringBuilder 256
        [UiTestNative]::GetClassName($child, $sb, 256) | Out-Null
        if ($sb.ToString() -match 'InputSite') { $targets.Add($child) }
        $true
    }
    [UiTestNative]::EnumChildWindows($h, $callback, [IntPtr]::Zero) | Out-Null
    if ($targets.Count -eq 0) { throw 'The XAML input window was not found.' }
    $targets[$targets.Count - 1]
}

Export-ModuleMember -Function Start-TestApp, Stop-TestApp, Get-AppScreenshot, Get-UiTree, Invoke-UiElement, Get-UiValue, Set-UiValue, Select-UiItem, Invoke-UiMenuItem, Close-AppDialog, Send-AppKey, Send-AppText
