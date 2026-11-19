# Tools

Not part of the app. They exist so that a change to the UI can be checked for real, by a
person or an agent.

## `ui-test\UiTest.psm1`

A PowerShell module that starts one instance of the app and drives it. It works on the
instance it started (or `-ProcessId`), never on another running copy.

| Function | For |
| --- | --- |
| `Start-TestApp [-AppArgs] [-Exe]` | Start an instance. Returns its process ID. |
| `Stop-TestApp` | End that instance. |
| `Get-AppScreenshot -Out file [-Crop w,h] [-Flip]` | A picture of the window, even when it is covered. `-Flip` for right-to-left layouts. |
| `Get-UiTree [-Under id] [-Depth] [-MaxItems]` | The accessibility tree: names, help text, access keys, patterns. |
| `Get-UiValue -Id id`, `Set-UiValue -Id id -Value text` | Read or set the text of a text box. |
| `Invoke-UiElement -Id id` | Press a button. The ID is the element's `x:Name`. |
| `Select-UiItem -Under id -NameStartsWith text` | Select a list item or tab. |
| `Open-AppMenu -Menu n -Item n` | Choose a menu-bar item by position. |
| `Close-AppDialog [-Button Close\|Primary\|Secondary]` | Press a dialog's button. |
| `Send-AppKey -Vk code [-Times]` | Post a key to the app (0x0D Enter, 0x1B Esc, 0x75 F6, 0x5D Menu). |
| `Send-AppText -Text text` | Type into whatever has focus inside the app. |

`AGENTS.md` has an example and the rules (and what cannot be tested this way).

## `uia-listen\`

A small Rust program that prints the UI Automation notifications a window raises: what a
screen reader would announce. It is outside the workspace because it uses the full `windows`
crate. Build it with `cargo build` in `tools\uia-listen`, then:

```powershell
$p = Get-Process -Id (Get-Content target\ui-test.pid)
Start-Process tools\uia-listen\target\debug\uia-listen.exe -ArgumentList $p.MainWindowHandle, 20 `
    -RedirectStandardOutput target\announcements.txt -WindowStyle Hidden
# drive the app, wait, then read target\announcements.txt
```

## `winmd-interface.ps1`

Prints a WinRT interface's IID and vtable slots from the WinUI metadata, for the few
interfaces the app calls that the projection does not include (`ui/src/a11y.rs`):

```powershell
.\tools\winmd-interface.ps1 IAutomationPropertiesStatics, IAutomationPeer
```

## `vs-cargo.ps1` and `Cargo.props`

Used by the Visual Studio projects (`BetterEventViewer.sln`), not run by hand: `Cargo.props` points
their Build, Rebuild and Clean at `vs-cargo.ps1`, which runs cargo for the configuration and
platform and rewrites compiler errors into the format Visual Studio's Error List reads. See
`docs/BUILDING.md`.
