<#
.SYNOPSIS
    Drives the log tree's keyboard: typing in the tree goes to the Find a log box, and the
    keys the tree keeps still work there. Build the app first (cargo build).
.DESCRIPTION
    Starts a test instance on the System log (settings-TreeTyping.ini, never the person's),
    puts the focus on a tree row and checks: typed text lands in the box with its first
    character, capitals and digits as typed, also when typed with no pause; Esc, Down and
    Enter in the box go back to the tree; Ctrl+L still goes to the box; Up, Down, Left, Right,
    Space, Enter and the numpad's +, - and * stay with the tree; and the app logged no error
    (%TEMP%\BetterEventViewer.log, only what this run added).
.EXAMPLE
    .\tools\ui-test\Test-TreeTyping.ps1
#>
param()

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
Set-Location $repo
Import-Module (Join-Path $PSScriptRoot 'UiTest.psm1') -Force
$module = Get-Module UiTest
$appLog = Join-Path $env:TEMP 'BetterEventViewer.log'

$script:failures = @()
$script:checks = 0
function Check([bool]$ok, [string]$what) {
    $script:checks++
    if ($ok) { Write-Host "  ok: $what" }
    else { $script:failures += $what; Write-Host "  FAILED: $what" -ForegroundColor Red }
}

$A = [System.Windows.Automation.AutomationElement]
function Element([string]$id) { & $module { param($i) try { Find-UiElement 0 $i } catch { $null } } $id }
function Rows { $t = Element 'Tree'; if ($t) { @($t.FindAll([System.Windows.Automation.TreeScope]::Children, [System.Windows.Automation.Condition]::TrueCondition)) } else { @() } }
function Row([string]$like) { Rows | Where-Object { $_.Current.Name -like $like } | Select-Object -First 1 }
function Box { Get-UiValue -Id TreeSearch }
function Focused { $A::FocusedElement }
# The focus is the system's: with another window in front, the checks read that window's.
function FocusName {
    $f = (Focused).Current
    $app = [int](Get-Content (Join-Path $repo 'target\ui-test.pid'))
    if ($f.ProcessId -ne $app) { "another window is in front: $($f.Name)" } else { $f.Name }
}
# Whether the focus is on a row of the tree.
function InTree {
    $walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
    $e = $walker.GetParent((Focused))
    while ($e) { if ($e.Current.AutomationId -eq 'Tree') { return $true }; $e = $walker.GetParent($e) }
    $false
}
function Selected($e) { try { $e.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Current.IsSelected } catch { $false } }
function Key([int]$vk) { Send-AppKey -Vk $vk; Start-Sleep -Milliseconds 300 }
function Wait-Until([scriptblock]$done, [int]$seconds = 15) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) { if (& $done) { return $true }; Start-Sleep -Milliseconds 200 }
    $false
}
function Focus-Row([string]$like) {
    $r = Row $like
    if (-not $r) { return $false }
    if (-not (Selected $r)) { $r.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select(); Start-Sleep -Milliseconds 500; $r = Row $like }
    $r.SetFocus(); Start-Sleep -Milliseconds 300
    $true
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
function Send-CtrlKey([int]$vk) {
    $t = & $module { Get-InputWindow 0 }
    $id = 0; $app = [TreeTypingNative]::GetWindowThreadProcessId($t, [ref]$id); $me = [TreeTypingNative]::GetCurrentThreadId()
    if (-not [TreeTypingNative]::AttachThreadInput($me, $app, $true)) { throw 'Could not share the app''s input state.' }
    try {
        $state = New-Object byte[] 256
        [TreeTypingNative]::GetKeyboardState($state) | Out-Null
        $state[0x11] = 0x80; $state[0xA2] = 0x80                      # VK_CONTROL, VK_LCONTROL
        [TreeTypingNative]::SetKeyboardState($state) | Out-Null
        [UiTestNative]::PostMessage($t, 0x100, [IntPtr]$vk, [IntPtr]1) | Out-Null
        [UiTestNative]::PostMessage($t, 0x101, [IntPtr]$vk, [IntPtr]0xC0000001) | Out-Null
        Start-Sleep -Milliseconds 500
        $state[0x11] = 0; $state[0xA2] = 0
        [TreeTypingNative]::SetKeyboardState($state) | Out-Null
    } finally { [TreeTypingNative]::AttachThreadInput($me, $app, $false) | Out-Null }
}
# Characters posted all at once, with no pause between them.
function Send-Burst([string]$text) {
    $t = & $module { Get-InputWindow 0 }
    foreach ($ch in $text.ToCharArray()) { [UiTestNative]::PostMessage($t, 0x102, [IntPtr][int]$ch, [IntPtr]1) | Out-Null }
    Start-Sleep -Milliseconds 800
}

# A settings file of the test's own, with room for the tree.
$data = Join-Path $env:LOCALAPPDATA 'BetterEventViewer'
New-Item -ItemType Directory -Force $data | Out-Null
$screen = [System.Drawing.Graphics]::FromHwnd([IntPtr]::Zero)
$scale = $screen.DpiX / 96
$screen.Dispose()
Set-Content (Join-Path $data 'settings-TreeTyping.ini') ('WindowSize={0}x{1}' -f [int](1320 * $scale), [int](900 * $scale))

$logLines = if (Test-Path $appLog) { @(Get-Content $appLog).Count } else { 0 }
try {
    try { Stop-TestApp } catch {}
    Start-TestApp -AppArgs '/c:System' -Settings 'TreeTyping' | Out-Null
    Check (Wait-Until { Row 'System,*' }) 'the tree shows the System log'

    Write-Host '== Typing in the tree'
    Check (Focus-Row 'System,*') 'a tree row takes the focus'
    Check (InTree) 'the focus is in the tree'
    $all = (Rows).Count
    Send-AppText 'sec'
    Check ((Box) -ceq 'sec') "typing 'sec' in the tree puts 'sec' in the box ('$(Box)')"
    Check ((Focused).Current.AutomationId -eq 'TreeSearch') 'and the box has the focus'
    Check ((Rows).Count -ne $all -and (Row 'Security*')) 'and the tree shows the logs that match'
    Key 0x1B   # Esc
    Check ((Box) -eq '') 'Esc in the box clears it'
    Check ((InTree) -and (FocusName) -like 'System,*') "and goes back to the selected log ('$(FocusName)')"
    Send-AppText 'K'
    Check ((Box) -ceq 'K') "a capital letter typed in the tree stays a capital ('$(Box)')"
    Send-AppText 'ernel'
    Check ((Box) -ceq 'Kernel') "and the rest goes on in the box ('$(Box)')"
    Key 0x28   # Down
    Check (InTree) 'Down in the box goes to the tree'
    Check ((Box) -ceq 'Kernel') 'and keeps the search'
    $first = FocusName
    Check (Selected (Focused)) "on the first matching log, selected ('$first')"
    Send-AppText '4'
    Check ((Box) -eq '4') "a digit typed in the tree starts a new search ('$(Box)')"
    Key 0x1B
    Check ((InTree) -and (FocusName) -eq $first) "Esc goes back to that log, though the whole tree shows again ('$(FocusName)')"
    Send-Burst 'system'
    Check ((Box) -ceq 'system') "text typed with no pause loses nothing ('$(Box)')"
    Key 0x0D   # Enter
    Check ((InTree) -and (FocusName) -like 'System,*') "Enter in the box opens the first match, in the tree ('$(FocusName)')"
    Send-AppText '-'
    Check ((Box) -eq '-') "a '-' typed (not the numpad's) goes to the box too ('$(Box)')"
    Key 0x1B

    Write-Host '== Ctrl+L'
    Send-CtrlKey 0x4C
    Check ((Focused).Current.AutomationId -eq 'TreeSearch') 'Ctrl+L goes to the box'
    Check ((Box) -eq '') 'and types nothing into it'
    Key 0x1B
    Check ((InTree) -and (FocusName) -like 'System,*') 'Esc goes back to the tree'

    Write-Host '== Keys the tree keeps'
    Key 0x26   # Up
    Check ((InTree) -and (FocusName) -like 'Setup*') "Up moves to the log above ('$(FocusName)')"
    Key 0x28
    Check ((InTree) -and (FocusName) -like 'System,*') "Down moves back ('$(FocusName)')"
    Key 0x25   # Left, on a log: its folder
    Check ((InTree) -and (FocusName) -like 'Windows Logs, expanded') "Left goes to the log's folder ('$(FocusName)')"
    Key 0x25
    Check ((FocusName) -like 'Windows Logs, collapsed') "Left again collapses it ('$(FocusName)')"
    Key 0x27   # Right
    Check ((FocusName) -like 'Windows Logs, expanded') "Right expands it ('$(FocusName)')"
    Key 0x6D   # numpad -
    Check ((InTree) -and (FocusName) -like 'Windows Logs, collapsed') "the numpad's - collapses it ('$(FocusName)')"
    Key 0x6B   # numpad +
    Check ((InTree) -and (FocusName) -like 'Windows Logs, expanded') "the numpad's + expands it ('$(FocusName)')"
    Check ((Box) -eq '') "and neither typed into the box ('$(Box)')"
    Key 0x20   # Space
    Check ((InTree) -and (Box) -eq '') 'Space stays with the tree'
    Key 0x75   # F6: moves to the next pane, and is not a character
    Check ((Box) -eq '') 'F6 types nothing into the box'
    Check (Focus-Row 'Applications and Services Logs*') 'the Applications and Services Logs folder takes the focus'
    # The tree is a virtual list: only the rows in view are in the accessibility tree, so its
    # length is read from how much of it is in view.
    $inView = { (Element 'Tree').GetCurrentPattern([System.Windows.Automation.ScrollPattern]::Pattern).Current.VerticalViewSize }
    Key 0x6D
    $folded = & $inView
    Key 0x6A   # numpad *
    $open = & $inView
    $names = @(Rows | ForEach-Object { $_.Current.Name })
    $at = [array]::IndexOf($names, ($names | Where-Object { $_ -like 'Applications and Services Logs*' } | Select-Object -First 1))
    $below = if ($at -ge 0) { @($names | Select-Object -Skip ($at + 1)) } else { @() }
    Check ($open -lt $folded / 4 -and $names[$at] -like '*, expanded') "the numpad's * expands the folder and what is in it ($([int]$folded)% of the tree in view, then $([int]$open)%)"
    Check ($below.Count -gt 0 -and -not ($below | Where-Object { $_ -like '*, collapsed' })) 'every folder in it is expanded'
    Check ((InTree) -and (Box) -eq '') "and nothing is typed into the box ('$(Box)')"
    Key 0x6D
    Check ([int](& $inView) -eq [int]$folded) "the numpad's - collapses it again ($([int](& $inView))% in view)"
    Check (Focus-Row 'System,*') 'the System log takes the focus again'
    Key 0x0D
    Check (Wait-Until { -not (InTree) -and (Focused).Current.AutomationId -ne 'TreeSearch' } 5) "Enter on a log goes to its events ('$(FocusName)')"
    Check ((Box) -eq '') 'and types nothing into the box'
} finally {
    try { Stop-TestApp } catch {}
}

$added = if (Test-Path $appLog) { @(Get-Content $appLog | Select-Object -Skip $logLines) } else { @() }
Check ($added.Count -eq 0) "the app logged nothing (it logged: $(($added | Select-Object -First 2) -join ' | '))"

Write-Host ''
if ($script:failures.Count -eq 0) {
    Write-Host "Tree typing: $script:checks checks passed." -ForegroundColor Green
    exit 0
}
Write-Host "Tree typing: $($script:failures.Count) of $script:checks checks FAILED:" -ForegroundColor Red
$script:failures | ForEach-Object { Write-Host "  $_" }
exit 1
