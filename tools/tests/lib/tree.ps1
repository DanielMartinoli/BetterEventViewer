<#
.SYNOPSIS
    What the log tree's keyboard tests (ui\tree-*.ps1) share: typing in the tree goes to the
    Find a log box, and the keys the tree keeps still work there.
.DESCRIPTION
    - Start-Tree: the app on the System log (settings-TreeTyping.ini), with the focus on its row.
    - Rows, Row, Box, InTree, FocusName, Focus-Row: what the tree and its box show.
    - With-Keys, Post, Send-CtrlKey, Send-Burst: keys and characters as a keyboard sends them.
    The focus checks read the system's focus, so they fail with another window in front: run
    them in Windows Sandbox (run-tests.ps1 -Sandbox), or leave this PC alone while they run.
#>
. (Join-Path $PSScriptRoot 'common.ps1')

# A settings file of the tests' own, with room for the tree.
Set-TestSettings TreeTyping 1320 900

function Rows { $t = Element 'Tree'; if ($t) { @($t.FindAll([System.Windows.Automation.TreeScope]::Children, [System.Windows.Automation.Condition]::TrueCondition)) } else { @() } }
function Row([string]$Like) { Rows | Where-Object { $_.Current.Name -like $Like } | Select-Object -First 1 }
function Box { Get-UiValue -Id TreeSearch }
# The name of what has the focus, or which other window has it.
function FocusName {
    $f = (Focused).Current
    if (-not (Test-FocusInApp)) { "another window is in front: $($f.Name)" } else { $f.Name }
}
# Whether the focus is on a row of the tree.
function InTree {
    $walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
    $e = $walker.GetParent((Focused))
    while ($e) { if ($e.Current.AutomationId -eq 'Tree') { return $true }; $e = $walker.GetParent($e) }
    $false
}
function Focus-Row([string]$Like) {
    $r = Row $Like
    if (-not $r) { return $false }
    if (-not (Selected $r)) { $r.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select(); Start-Sleep -Milliseconds 500; $r = Row $Like }
    $r.SetFocus(); Start-Sleep -Milliseconds 300
    $true
}

# The app on the System log, in a language (qps-plocm: right to left), with a tree row focused.
function Start-Tree([string]$Language) {
    $arguments = '/c:System'
    if ($Language) { $arguments += " /lang:$Language" }
    Start-App $arguments 'TreeTyping'
    Check (Wait-Until { Row 'System,*' }) 'the tree shows the System log'
    Check (Focus-Row 'System,*') "a tree row takes the focus ($(Focus-Text))"
}

# Ctrl+key: a posted key does not change the key state the app reads, so this script shares
# the app's input state for the moment (AttachThreadInput) and sets Ctrl in it.
if (-not ('TreeTypingNative' -as [type])) {
    Add-Type @"
using System; using System.Runtime.InteropServices;
public class TreeTypingNative {
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a, uint b, bool attach);
    [DllImport("user32.dll")] public static extern bool GetKeyboardState(byte[] s);
    [DllImport("user32.dll")] public static extern bool SetKeyboardState(byte[] s);
}
"@
}
# Runs $Do with these keys held, as the app reads them.
function With-Keys([int[]]$Vks, [scriptblock]$Do) {
    $t = & $UiModule { Get-InputWindow 0 }
    $id = 0; $app = [TreeTypingNative]::GetWindowThreadProcessId($t, [ref]$id); $me = [TreeTypingNative]::GetCurrentThreadId()
    if (-not [TreeTypingNative]::AttachThreadInput($me, $app, $true)) { throw 'Could not share the app''s input state.' }
    try {
        $state = New-Object byte[] 256
        [TreeTypingNative]::GetKeyboardState($state) | Out-Null
        foreach ($held in $Vks) { $state[$held] = 0x80 }
        [TreeTypingNative]::SetKeyboardState($state) | Out-Null
        & $Do
        Start-Sleep -Milliseconds 500
        foreach ($held in $Vks) { $state[$held] = 0 }
        [TreeTypingNative]::SetKeyboardState($state) | Out-Null
    } finally { [TreeTypingNative]::AttachThreadInput($me, $app, $false) | Out-Null }
}
$CtrlKeys = @(0x11, 0xA2)                # VK_CONTROL, VK_LCONTROL
$AltKeys = @(0x12, 0xA4)                 # VK_MENU, VK_LMENU
$AltGrKeys = @(0x11, 0xA2, 0x12, 0xA5)   # AltGr: Windows holds Ctrl and the right Alt
function Post([int]$Message, [int]$WParam, [int64]$LParam = 1) {
    $t = & $UiModule { Get-InputWindow 0 }
    [UiTestNative]::PostMessage($t, $Message, [IntPtr]$WParam, [IntPtr]$LParam) | Out-Null
}
function Send-CtrlKey([int]$Vk) { With-Keys $CtrlKeys { Post 0x100 $Vk; Post 0x101 $Vk 0xC0000001 } }
# Characters posted all at once, with no pause between them.
function Send-Burst([string]$Text) {
    foreach ($ch in $Text.ToCharArray()) { Post 0x102 ([int]$ch) }
    Start-Sleep -Milliseconds 800
}
