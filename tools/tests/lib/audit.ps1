<#
.SYNOPSIS
    The accessibility audit the tests share: what is wrong in the tree a screen reader is
    given, under a window, a menu or a dialog. ui\accessibility.ps1 audits every surface it
    can reach; the administrator tests audit the dialogs only they open.
.DESCRIPTION
    Every control has a name; nothing that takes the keyboard is nameless; nothing that is
    pressed is smaller than a pointer target; no two controls side by side have the same
    name. In the pseudo-translation (-Translated): every name a person reads is from the
    string table. Load it after common.ps1 (or events.ps1, which loads that).
#>
$A = [System.Windows.Automation.AutomationElement]
$T = [System.Windows.Automation.ControlType]
# The least a thing that is pressed measures, each way (WCAG 2.2, 2.5.8), in pixels at 100%.
$Target = 24
# Controls: each must say what it is.
$Controls = @($T::Button, $T::Edit, $T::ComboBox, $T::CheckBox, $T::RadioButton, $T::List, $T::Tab, $T::TabItem, $T::Hyperlink, $T::MenuItem,
    $T::Slider, $T::SplitButton, $T::ListItem, $T::Tree, $T::TreeItem, $T::Window)
# Controls that are pressed: each must be big enough to hit.
$Pressed = @($T::Button, $T::CheckBox, $T::RadioButton, $T::ComboBox, $T::TabItem, $T::Hyperlink, $T::SplitButton)
# Parts of a control that Windows draws and names itself (a scroll bar's buttons, a text box's
# clear button, a window's caption buttons).
$Parts = @($T::ScrollBar, $T::Thumb, $T::TitleBar)
# Where the names are an event's own data (its source, its message), not the app's words.
$Data = @('List', 'Tree', 'Scroller', 'Body', 'Code', 'Friendly', 'XmlBox', 'FolderList')

Add-Type -Namespace '' -Name AuditNative -MemberDefinition '[DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hwnd);'

# Walks the tree under $root (three items of each list are enough: its rows are alike) and
# returns what is wrong, a line each. $Translated: the app is in the pseudo-translation.
function Audit($root, [switch]$Translated) {
    $walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
    $found = New-Object System.Collections.Generic.List[string]
    $dpi = 1.0
    try { $dpi = [Math]::Max(1.0, [AuditNative]::GetDpiForWindow((Get-Process -Id $script:AppPid).MainWindowHandle) / 96.0) } catch {}
    function Visit($e, [bool]$data, [bool]$part, [bool]$clipped) {
        $c = $e.Current
        $type = $c.ControlType
        $kind = $type.ProgrammaticName -replace 'ControlType\.', ''
        $id = $c.AutomationId
        $where = "$kind '$($c.Name)'" + $(if ($id) { " ($id)" })
        # (A number box's spin buttons are WinUI's own, 17 pixels tall in the box: the arrow keys
        # and typing change the value too.)
        $part = $part -or $Parts -contains $type -or $id -in 'UpSpinButton', 'DownSpinButton'
        if (-not $c.IsOffscreen -and -not $part) {
                        # (A menu's own pop-up has no name in WinUI; a screen reader says "menu" and reads its items.)
            if (-not $c.Name -and $kind -ne 'Menu' -and ($Controls -contains $type -or $c.IsKeyboardFocusable)) { $found.Add("no name: $where") }
            $r = $c.BoundingRectangle
            if ($Pressed -contains $type -and $c.IsEnabled -and -not $clipped -and -not $r.IsEmpty -and ($r.Width / $dpi -lt $Target - 0.5 -or $r.Height / $dpi -lt $Target - 0.5)) {
                $found.Add(("small target ({0:0}x{1:0}): {2}" -f ($r.Width / $dpi), ($r.Height / $dpi), $where))
            }
            # A name in plain English in the pseudo-translation: three letters together, none of
            # them accented, and no bracket.
            if ($Translated -and -not $data -and $c.Name -cmatch '[A-Za-z]{3}' -and $c.Name -notmatch '[\[\]]' -and $c.Name -notmatch '[À-ɏḀ-ỿ]') {
                $found.Add("not translated: $where")
            }
        }
        $data = $data -or ($Data -contains $id)
        $names = @{}
        $items = 0
        # A row half scrolled out of view measures only the part in view: it is not small if
        # another of its kind beside it is big enough.
        $tall = @{}
        $child = $walker.GetFirstChild($e)
        while ($child) {
            $cr = $child.Current.BoundingRectangle
            if (-not $cr.IsEmpty -and $cr.Height / $dpi -ge $Target - 0.5) { $tall["$($child.Current.ControlType.ProgrammaticName)"] = $true }
            $child = $walker.GetNextSibling($child)
        }
        $child = $walker.GetFirstChild($e)
        while ($child) {
            $cc = $child.Current
            $isItem = $cc.ControlType -eq $T::ListItem
            if ($isItem) { $items++ }
            if (-not $isItem -or $items -le 3) {
                # Two controls of one kind beside each other with one name can't be told apart.
                if (-not $part -and -not $data -and $cc.Name -and -not $cc.IsOffscreen -and $Pressed -contains $cc.ControlType) {
                    $key = "$($cc.ControlType.Id)|$($cc.Name)"
                    if ($names[$key]) { $found.Add("same name twice: $($cc.ControlType.ProgrammaticName -replace 'ControlType\.', '') '$($cc.Name)'") }
                    $names[$key] = $true
                }
                Visit $child $data $part ([bool]$tall["$($cc.ControlType.ProgrammaticName)"])
            }
            $child = $walker.GetNextSibling($child)
        }
    }
    Visit $root $false $false $false
    $found | Sort-Object -Unique
}

function Check-Surface([string]$What, $root, [switch]$Translated) {
    if (-not $root) { Check $false "$What is there to audit"; return }
    $found = @(Audit $root -Translated:$Translated)
    Check ($found.Count -eq 0) "$What`: nothing wrong in its accessibility tree" ($found -join "`n")
}

function Root { & $UiModule { Get-TestAppRoot 0 } }
