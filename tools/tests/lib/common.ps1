<#
.SYNOPSIS
    What the tests share. Each test script dot-sources this (or a file in lib\ that does) after
    its parameters, -Out and -Installed.
.DESCRIPTION
    A test is one script in a suite's folder (ui\, admin\) that checks one thing, in one or more
    runs, each with an app of its own. run-tests.ps1 runs them one by one, here or in Windows
    Sandbox; one can also be run by hand:
        .\tools\tests\ui\visual-dns.ps1

    - Start-App, Stop-App: the app under test (the debug build, or with -Installed the installed
      package), with a settings file of the test's own (Set-TestSettings), never the person's.
    - Element, Name, Selected, Focused, Wait-Until, Key, Press, Shot: reading and driving it,
      with tools\ui-test\UiTest.psm1.
    - With-Keys, Send-HeldKey, Send-CtrlKey, Post: keys as a keyboard sends them, Ctrl or Shift
      held. Menu-Items, Pick: the open menu. Test-On, Toggle: toggles. Get-Clip, Clear-Clip.
    - Dialog, In-Dialog, Dialog-Name, Dialog-Text, Press-InDialog: the app's open dialog.
      Find-FileDialog, Use-FileDialog, Cancel-FileDialog: Windows' Open and Save dialogs.
    - Invoke-Run: one run: what it checks, then the app ended, a picture if the run stopped on an
      error, and a check that the app logged nothing (%TEMP%\BetterEventViewer.log, only the
      lines the run added).
    - Check: one check. Complete-Test: the test's result, in <Out>\<test>.txt and the exit code.
#>
$ErrorActionPreference = 'Stop'
$Repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
Import-Module (Join-Path $Repo 'tools\ui-test\UiTest.psm1') -Force
Add-Type -AssemblyName System.Windows.Forms
$UiModule = Get-Module UiTest

# The test: the first script on the call stack that is not one of these shared files.
$TestName = [IO.Path]::GetFileNameWithoutExtension((Get-PSCallStack |
            Where-Object { $_.ScriptName -and (Split-Path $_.ScriptName) -ne $PSScriptRoot } | Select-Object -First 1).ScriptName)
if (-not $Out) { $Out = Join-Path $Repo 'target\test-out' }
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
# Pictures and other files of this test's own.
$Pictures = Join-Path $Out $TestName

# Windows Sandbox signs in as this account: tests that change the machine run only there.
$InSandbox = $env:USERNAME -eq 'WDAGUtilityAccount'

# The app under test, where it keeps its settings, and where it logs. Installed, it is the Dev
# package (in a sandbox, whichever package was installed there: it may be the Store's).
if ($Installed) {
    $package = @(Get-AppxPackage | Where-Object { $_.Name -eq 'BetterEventViewer' -or ($InSandbox -and $_.Name -like '*.BetterEventViewer') }) |
        Sort-Object { $_.Name -ne 'BetterEventViewer' } | Select-Object -First 1
    if (-not $package) { throw 'BetterEventViewer is not installed: ui\packaging\package.ps1 -Register installs the Dev package.' }
    $family = $package.PackageFamilyName
    $AppExe = Join-Path $env:LOCALAPPDATA "Microsoft\WindowsApps\$family\BetterEventViewer.exe"
    $DataFolder = Join-Path $env:LOCALAPPDATA "Packages\$family\LocalState"
    $AppLogs = @((Join-Path $env:TEMP 'BetterEventViewer.log'), (Join-Path $env:LOCALAPPDATA "Packages\$family\LocalCache\Local\Temp\BetterEventViewer.log"))
} else {
    $AppExe = Join-Path $Repo 'target\debug\BetterEventViewer.exe'
    if (-not (Test-Path $AppExe)) { throw "No debug build ($AppExe): run cargo build first." }
    $DataFolder = Join-Path $env:LOCALAPPDATA 'BetterEventViewer'
    $AppLogs = @(Join-Path $env:TEMP 'BetterEventViewer.log')
}
New-Item -ItemType Directory -Force $DataFolder | Out-Null

# The display: sizes in settings files are pixels, and the tests' are in DIPs, as the app's
# layouts are. (UiTest makes this process DPI-aware, so the DPI read here is the display's.)
$screen = [System.Drawing.Graphics]::FromHwnd([IntPtr]::Zero)
$Scale = $screen.DpiX / 96
$screen.Dispose()
$WorkArea = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea

<#
    Writes settings-<Name>.ini: a window of Width x Height DIPs (no larger than the screen: a
    sandbox's is small) and any other settings, such as 'Theme=Light'.
#>
function Set-TestSettings([string]$Name, [int]$Width, [int]$Height, [string[]]$More) {
    $w = [Math]::Min([int]($Width * $Scale), $WorkArea.Width)
    $h = [Math]::Min([int]($Height * $Scale), $WorkArea.Height)
    Set-Content (Join-Path $DataFolder "settings-$Name.ini") (@("WindowSize=${w}x$h") + $More)
}

function Start-App([string]$Arguments, [string]$Settings, [int]$WaitSeconds = 4) {
    if (-not $Settings) { throw 'Start-App needs a settings file of the test''s own.' }
    $script:AppPid = Start-TestApp -Exe $AppExe -AppArgs $Arguments -Settings $Settings -WaitSeconds $WaitSeconds
    # Windows does not always put a window in front that a process in the background started
    # (as the sandbox's test runner is): the focus checks need it there.
    $window = (Get-Process -Id $script:AppPid).MainWindowHandle
    if (-not [TestInputNative]::ToFront($window)) { Write-Host "  (the app's window could not be put in front: $(Foreground-Text))" }
}
function Stop-App { try { Stop-TestApp } catch {} }

function Element([string]$Id) { & $UiModule { param($i) try { Find-UiElement 0 $i } catch { $null } } $Id }
function Name([string]$Id) { $e = Element $Id; if ($e) { $e.Current.Name } else { $null } }
function Selected($e) { try { $e.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Current.IsSelected } catch { $false } }
# The element with the keyboard focus. In Windows Sandbox there is at times no window in front at
# all, and then the system reports no focus: the app's window is put back in front first, and the
# log says so. (Not when another window is in front: a focus check is right to fail then.)
function Focused {
    if ($script:AppPid -and [TestInputNative]::GetForegroundWindow() -eq [IntPtr]::Zero) {
        $app = Get-Process -Id $script:AppPid -ErrorAction SilentlyContinue
        if ($app -and $app.MainWindowHandle -ne [IntPtr]::Zero) {
            $window = $app.MainWindowHandle
            $back = [TestInputNative]::ToFront($window)
            Write-Host "  (no window was in front: the app's window $(if ($back) { 'was put back' } else { 'could not be put back' }))"
        }
    }
    [System.Windows.Automation.AutomationElement]::FocusedElement
}
# Whether the keyboard focus is in the app. The focus is the system's: with another window in
# front (on a PC someone is using), it is that window's, and focus checks fail. (Some elements
# report no process, 0: their nearest ancestor that does says whose they are.)
function Test-FocusInApp {
    $walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
    $e = Focused
    while ($e) {
        $owner = $e.Current.ProcessId
        if ($owner -ne 0) { return $owner -eq $script:AppPid }
        $e = $walker.GetParent($e)
    }
    $false
}
# What has the keyboard focus, for a check's message.
function Focus-Text {
    $f = (Focused).Current
    if (-not (Test-FocusInApp)) { "another window has it: '$($f.Name)'; $(Foreground-Text)" } else { "it is on '$($f.Name)' ($($f.AutomationId))" }
}
function Wait-Until([scriptblock]$Done, [int]$Seconds = 15) {
    $deadline = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $deadline) { if (& $Done) { return $true }; Start-Sleep -Milliseconds 200 }
    $false
}
function Key([int]$Vk) { Send-AppKey -Vk $Vk; Start-Sleep -Milliseconds 500 }

# Keys held down (Ctrl, Shift, Alt): a posted key does not change the key state the app reads,
# so this script shares the app's input state for the moment (AttachThreadInput) and sets the
# keys in it.
if (-not ('TestInputNative' -as [type])) {
    Add-Type @"
using System; using System.Runtime.InteropServices;
public class TestInputNative {
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a, uint b, bool attach);
    [DllImport("user32.dll")] public static extern bool GetKeyboardState(byte[] s);
    [DllImport("user32.dll")] public static extern bool SetKeyboardState(byte[] s);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] static extern bool BringWindowToTop(IntPtr h);
    [DllImport("user32.dll")] static extern void SwitchToThisWindow(IntPtr h, bool altTab);
    [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, System.Text.StringBuilder s, int n);
    // Puts a window in front: sharing the input state of the window in front lets this script
    // hand the foreground on. In Windows Sandbox there is at times no window in front to share
    // it with, and Windows refuses; it lets SetForegroundWindow through once Alt has been
    // pressed (LockSetForegroundWindow says so; sbx does the same), so this script then taps Alt
    // and tries again, then switches to the window as Alt+Tab does. (Alt only with no window in
    // front: it would open the menu of a window that is.) A few tries, for a window that is
    // still being shown. Whether the window is in front after.
    public static bool ToFront(IntPtr window) {
        for (int i = 0; i < 10; i++) {
            IntPtr front = GetForegroundWindow();
            if (front == window) return true;
            uint pid, me = GetCurrentThreadId(), theirs = front == IntPtr.Zero ? 0 : GetWindowThreadProcessId(front, out pid);
            bool attached = theirs != 0 && theirs != me && AttachThreadInput(me, theirs, true);
            try {
                BringWindowToTop(window);
                if (!SetForegroundWindow(window)) {
                    if (front == IntPtr.Zero) {
                        keybd_event(0x12, 0, 0, UIntPtr.Zero);   // VK_MENU down
                        keybd_event(0x12, 0, 2, UIntPtr.Zero);   // and up (KEYEVENTF_KEYUP)
                    }
                    if (!SetForegroundWindow(window)) SwitchToThisWindow(window, true);
                }
            } finally { if (attached) AttachThreadInput(me, theirs, false); }
            System.Threading.Thread.Sleep(300);
        }
        return GetForegroundWindow() == window;
    }
    // The window in front: its title and class.
    public static string Front() {
        IntPtr h = GetForegroundWindow();
        if (h == IntPtr.Zero) return "no window";
        var t = new System.Text.StringBuilder(256); var c = new System.Text.StringBuilder(256);
        GetWindowText(h, t, 256); GetClassName(h, c, 256);
        return "'" + t + "' (" + c + ")";
    }
}
"@
}
function Foreground-Text { "the window in front is $([TestInputNative]::Front())" }
# Runs $Do with these keys held, as the app reads them.
function With-Keys([int[]]$Vks, [scriptblock]$Do) {
    $t = & $UiModule { Get-InputWindow 0 }
    $id = 0; $app = [TestInputNative]::GetWindowThreadProcessId($t, [ref]$id); $me = [TestInputNative]::GetCurrentThreadId()
    if (-not [TestInputNative]::AttachThreadInput($me, $app, $true)) { throw 'Could not share the app''s input state.' }
    try {
        $state = New-Object byte[] 256
        [TestInputNative]::GetKeyboardState($state) | Out-Null
        foreach ($held in $Vks) { $state[$held] = 0x80 }
        [TestInputNative]::SetKeyboardState($state) | Out-Null
        & $Do
        Start-Sleep -Milliseconds 500
        foreach ($held in $Vks) { $state[$held] = 0 }
        [TestInputNative]::SetKeyboardState($state) | Out-Null
    } finally { [TestInputNative]::AttachThreadInput($me, $app, $false) | Out-Null }
}
$CtrlKeys = @(0x11, 0xA2)                # VK_CONTROL, VK_LCONTROL
$ShiftKeys = @(0x10, 0xA0)               # VK_SHIFT, VK_LSHIFT
$AltKeys = @(0x12, 0xA4)                 # VK_MENU, VK_LMENU
$AltGrKeys = @(0x11, 0xA2, 0x12, 0xA5)   # AltGr: Windows holds Ctrl and the right Alt
# A message posted to the app's input window, as the keyboard would send it.
function Post([int]$Message, [int]$WParam, [int64]$LParam = 1) {
    $t = & $UiModule { Get-InputWindow 0 }
    [UiTestNative]::PostMessage($t, $Message, [IntPtr]$WParam, [IntPtr]$LParam) | Out-Null
}
# A key pressed with others held: Send-HeldKey $CtrlKeys 0x46 is Ctrl+F.
function Send-HeldKey([int[]]$Held, [int]$Vk) { With-Keys $Held { Post 0x100 $Vk; Post 0x101 $Vk 0xC0000001 } }
function Send-CtrlKey([int]$Vk) { Send-HeldKey $CtrlKeys $Vk }

# The items of the menu that is open (a context menu, a button's menu, a sub menu).
function Menu-Items {
    $root = & $UiModule { Get-TestAppRoot 0 }
    $isItem = New-Object System.Windows.Automation.PropertyCondition ([System.Windows.Automation.AutomationElement]::ControlTypeProperty), ([System.Windows.Automation.ControlType]::MenuItem)
    @($root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $isItem))
}
# Chooses the open menu's item whose name is like $Like (wildcards): presses it, opens it if it
# is a sub menu, or toggles it. Returns its name; throws if the menu has none.
function Pick([string]$Like) {
    if (-not (Wait-Until { $script:PickedItem = Menu-Items | Where-Object { $_.Current.Name -like $Like } | Select-Object -First 1; [bool]$script:PickedItem } 5)) {
        throw "The open menu has no item like '$Like' (it has: $((Menu-Items | ForEach-Object { $_.Current.Name }) -join ', '))."
    }
    $item = $script:PickedItem
    $name = $item.Current.Name
    $patterns = $item.GetSupportedPatterns().ProgrammaticName
    if ($patterns -contains 'ExpandCollapsePatternIdentifiers.Pattern') { $item.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern).Expand() }
    elseif ($patterns -contains 'TogglePatternIdentifiers.Pattern') { $item.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle() }
    else { $item.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke() }
    Start-Sleep -Milliseconds 800
    $name
}
# Chooses an item of a combo box (in the app or its open dialog) by its name, as a click would.
function Choose([string]$Id, [string]$Item) {
    $box = In-Dialog $Id
    if (-not $box) { $box = Element $Id }
    $box.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern).Expand(); Start-Sleep -Milliseconds 600
    $isItem = [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::ListItem)
    $root = & $UiModule { Get-TestAppRoot 0 }
    $e = @($root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $isItem)) | Where-Object { $_.Current.Name -eq $Item } | Select-Object -First 1
    if (-not $e) { throw "$Id has no item '$Item'." }
    $e.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select(); Start-Sleep -Milliseconds 800
}
# Selects a radio button, tab or list item by its x:Name.
function Select-Id([string]$Id) { (Element $Id).GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select(); Start-Sleep -Milliseconds 400 }
# Whether a toggle (a chip, a check box, a switch, a menu's toggle item) is on; turning it over.
function Test-On($e) { try { $e.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Current.ToggleState -eq 'On' } catch { $false } }
function Toggle($e) { $e.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle(); Start-Sleep -Milliseconds 600 }
function Press([string]$Id) { Invoke-UiElement -Id $Id; Start-Sleep -Milliseconds 600 }

# The dialog that is open (a ContentDialog: its content is in ContentScrollViewer), and an
# element in it by its x:Name. (Element finds the dialog's elements first too, as the dialog
# comes first in the window's tree, but the preview pane has some of the same names.)
function Dialog {
    $content = Element 'ContentScrollViewer'
    if ($content) { [System.Windows.Automation.TreeWalker]::ControlViewWalker.GetParent($content) }
}
function In-Dialog([string]$Id) {
    $d = Dialog
    if ($d) { $d.FindFirst([System.Windows.Automation.TreeScope]::Descendants, (New-Object System.Windows.Automation.PropertyCondition ([System.Windows.Automation.AutomationElement]::AutomationIdProperty), $Id)) }
}
function Dialog-Name([string]$Id) { $e = In-Dialog $Id; if ($e) { $e.Current.Name } }
# Everything the open dialog says: its title and the names of what is in it, one a line.
function Dialog-Text {
    $d = Dialog
    if (-not $d) { return '' }
    (@($d.Current.Name) + @($d.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition) |
            ForEach-Object { $_.Current.Name } | Where-Object { $_ })) -join "`n"
}
function Press-InDialog([string]$Id) { (In-Dialog $Id).GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke(); Start-Sleep -Milliseconds 600 }

# JSON text as objects, a list as a list (Windows PowerShell's ConvertFrom-Json passes a whole
# list down the pipeline as one object); none for text that is not JSON.
function Read-Json([string]$Text) {
    try { $value = ConvertFrom-Json $Text } catch { return , @() }
    , @($value | ForEach-Object { $_ })
}

# Windows' Open and Save dialogs, which the app opens in its own process. UI Automation reaches
# their file name box and buttons only as panes, so they are driven with window messages: a
# whole path typed into the file name box, then a click on Open or Save. Save into a folder of
# the test's own, with names not there yet: a dialog that asks whether to replace a file is
# never answered, so the test stops there.
if (-not ('TestFileDialogNative' -as [type])) {
    Add-Type @"
using System; using System.Runtime.InteropServices; using System.Text;
public class TestFileDialogNative {
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr p, EnumProc f, IntPtr l);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr h);
    [DllImport("user32.dll")] static extern IntPtr GetParent(IntPtr h);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, StringBuilder l);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    static string Class(IntPtr h) { var s = new StringBuilder(256); GetClassName(h, s, 256); return s.ToString(); }
    public static string Title(IntPtr h) { var s = new StringBuilder(256); GetWindowText(h, s, 256); return s.ToString(); }
    // The process's visible dialog (#32770), or zero.
    public static IntPtr Find(uint pid) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p);
            if (p == pid && IsWindowVisible(h) && Class(h) == "#32770") { found = h; return false; } return true; }, IntPtr.Zero);
        return found;
    }
    // The file name box: the Edit with ID 1001 (Save), or in the combo box with ID 1148 (Open).
    public static IntPtr NameBox(IntPtr dialog) {
        IntPtr found = IntPtr.Zero;
        EnumChildWindows(dialog, (h, l) => {
            if (Class(h) == "Edit" && IsWindowVisible(h) && (GetDlgCtrlID(h) == 1001 || GetDlgCtrlID(h) == 1148 || GetDlgCtrlID(GetParent(h)) == 1148
                || GetDlgCtrlID(GetParent(GetParent(h))) == 1148)) { found = h; return false; }
            return true; }, IntPtr.Zero);
        return found;
    }
    public static string GetText(IntPtr h) { var s = new StringBuilder(1024); SendMessage(h, 0x000D, (IntPtr)1024, s); return s.ToString(); }
    // Types over the box's text, a character at a time (EM_SETSEL, WM_CHAR): the dialog does not
    // see text set with WM_SETTEXT, and saves under the name it had.
    public static void Type(IntPtr h, string text) {
        SendMessage(h, 0x00B1, IntPtr.Zero, (IntPtr)(-1));
        foreach (char c in text) PostMessage(h, 0x0102, (IntPtr)c, (IntPtr)1);
    }
    // Clicks one of the dialog's own buttons: IDOK (Save, Open) or IDCANCEL (BM_CLICK).
    public static bool Click(IntPtr dialog, int id) {
        IntPtr found = IntPtr.Zero;
        EnumChildWindows(dialog, (h, l) => { if (Class(h) == "Button" && GetDlgCtrlID(h) == id && GetParent(h) == dialog) { found = h; return false; } return true; }, IntPtr.Zero);
        return found != IntPtr.Zero && PostMessage(found, 0x00F5, IntPtr.Zero, IntPtr.Zero);
    }
}
"@
}
# The open Open or Save dialog's window (zero when there is none), once it has opened.
function Find-FileDialog([int]$Seconds = 10) {
    Wait-Until { $script:FileDialog = [TestFileDialogNative]::Find($script:AppPid); $script:FileDialog -ne [IntPtr]::Zero } $Seconds | Out-Null
    $script:FileDialog
}
# What the dialog is called, and the name in its file name box.
function File-DialogTitle { [TestFileDialogNative]::Title((Find-FileDialog 2)) }
function File-DialogName { $d = Find-FileDialog 2; if ($d -ne [IntPtr]::Zero) { [TestFileDialogNative]::GetText([TestFileDialogNative]::NameBox($d)) } }
# Types a path into the open dialog's file name box and presses OK.
function Use-FileDialog([string]$Path) {
    $d = Find-FileDialog
    if ($d -eq [IntPtr]::Zero) { throw 'No Open or Save dialog opened.' }
    $box = [TestFileDialogNative]::NameBox($d)
    if ($box -eq [IntPtr]::Zero) { throw "The dialog '$([TestFileDialogNative]::Title($d))' has no file name box." }
    [TestFileDialogNative]::Type($box, $Path)
    if (-not (Wait-Until { [TestFileDialogNative]::GetText($box) -eq $Path } 5)) { throw "The file name box says '$([TestFileDialogNative]::GetText($box))', not '$Path'." }
    [TestFileDialogNative]::Click($d, 1) | Out-Null
    if (-not (Wait-Until { [TestFileDialogNative]::Find($script:AppPid) -eq [IntPtr]::Zero } 10)) {
        throw "Windows' dialog is still open: '$([TestFileDialogNative]::Title([TestFileDialogNative]::Find($script:AppPid)))'."
    }
    Start-Sleep -Milliseconds 500
}
function Cancel-FileDialog {
    $d = Find-FileDialog
    if ($d -ne [IntPtr]::Zero) { [TestFileDialogNative]::Click($d, 2) | Out-Null }
    Wait-Until { [TestFileDialogNative]::Find($script:AppPid) -eq [IntPtr]::Zero } 10 | Out-Null
    Start-Sleep -Milliseconds 500
}

# The clipboard (Windows PowerShell runs scripts single-threaded, as the clipboard needs). It
# may be open in another program for a moment: try again.
function Use-Clip([scriptblock]$Do) {
    for ($try = 1; ; $try++) {
        try { return & $Do } catch { if ($try -ge 20) { throw }; Start-Sleep -Milliseconds 150 }
    }
}
function Clear-Clip { Use-Clip { [System.Windows.Forms.Clipboard]::Clear() } }
# The clipboard's text once something has put text there (copying in the background takes a moment).
function Get-Clip([int]$Seconds = 5) {
    Wait-Until { $script:ClipText = Use-Clip { [System.Windows.Forms.Clipboard]::GetText() }; [bool]$script:ClipText } $Seconds | Out-Null
    "$script:ClipText"
}
# A picture of the app's window, in the test's folder. -Flip for a right-to-left window.
function Shot([string]$Name, [switch]$Flip) {
    New-Item -ItemType Directory -Force $Pictures | Out-Null
    Get-AppScreenshot -Out (Join-Path $Pictures "$($Name -replace '[^\w.-]+', '-').png") -Flip:$Flip | Out-Null
}

$Checks = 0
$Failures = New-Object System.Collections.Generic.List[string]
$Run = $TestName
# One check. $Detail (a command's output, say) is shown only when it fails.
function Check([bool]$Ok, [string]$What, [string]$Detail) {
    $script:Checks++
    if ($Ok) { Write-Host "  ok: $What"; return }
    if ($Detail) { $What += ": $($Detail.Trim() -replace '\s*\n\s*', '; ')" }
    $script:Failures.Add("$($script:Run): $What")
    Write-Host "  FAILED: $What" -ForegroundColor Red
}

function Get-AppLog { foreach ($f in $AppLogs) { if (Test-Path $f) { Get-Content $f } } }

<#
    One run of the test, named for its results: runs $Body, which starts the app, then ends the
    app and checks that it logged nothing. An error that stops the run is a failed check, with a
    picture of the window as it was.
#>
function Invoke-Run([string]$Name, [scriptblock]$Body) {
    $script:Run = $Name
    Write-Host "== $Name"
    $logged = @(Get-AppLog).Count
    try { & $Body }
    catch {
        $at = $_.InvocationInfo
        $where = if ($at.ScriptName) { " (line $($at.ScriptLineNumber) of $(Split-Path $at.ScriptName -Leaf))" } else { '' }
        Check $false "the run stopped: $($_.Exception.Message)$where"
        try { Shot "$Name stopped" } catch {}
    } finally { Stop-App }
    $added = @(Get-AppLog | Select-Object -Skip $logged)
    Check ($added.Count -eq 0) "the app logged nothing (it logged: $(($added | Select-Object -First 2) -join ' | '))"
}

# The test's result: <Out>\<test>.txt, and exit code 0 if every check passed.
function Complete-Test {
    $lines = @()
    if ($script:Checks -eq 0) { $lines += "FAIL ${TestName}: no checks ran" }
    elseif ($script:Failures.Count -eq 0) { $lines += "PASS ${TestName}: $($script:Checks) checks passed" }
    else {
        $lines += "FAIL ${TestName}: $($script:Failures.Count) of $($script:Checks) checks failed"
        $lines += $script:Failures | ForEach-Object { "  $_" }
    }
    Set-Content (Join-Path $Out "$TestName.txt") $lines -Encoding UTF8
    Write-Host ''
    $lines | ForEach-Object { Write-Host $_ }
    if ($lines[0] -like 'PASS*') { exit 0 }
    exit 1
}
