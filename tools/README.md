# Tools

Not part of the app: the test tools, which exist so that a change to the UI can be checked for
real, by a person or an agent, and the build helpers the scripts and Visual Studio share.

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
| `Invoke-UiMenuItem -Id id -NameStartsWith text` (or `-Item n`) | Press a button that opens a menu (`MoreButton`) and choose an item. |
| `Close-AppDialog [-Button Close\|Primary\|Secondary]` | Press a dialog's button. |
| `Send-AppKey -Vk code [-Times]` | Post a key to the app (0x0D Enter, 0x1B Esc, 0x75 F6, 0x5D Menu). |
| `Send-AppText -Text text` | Type into whatever has focus inside the app. |

`ui-test\Test-Visualisations.ps1` uses the module to drive the app through every
visualisation on its sample log (`core\tests\samples`): the tab, the tiles, opening and
closing rows with the keyboard, the bars of a timeline or chart, the preview pane, Enter to
the event, the time range and F5, in English, the pseudo-locale, the light theme, a narrow
window and a right-to-left layout. It prints what failed and exits 1 if anything did; pictures
of each run go to `target\visual-test`. Run it after changing `ui/src/visual.rs`, a
definition or the engine: `build.ps1 -Check` doesn't (it needs the app on screen).

`ui-test\Test-TreeTyping.ps1` drives the log tree's keyboard: text typed in the tree goes to
the Find a log box (first character, capitals, digits, typing with no pause), Esc, Down and
Enter go back to the tree, Ctrl+L still goes to the box, and the arrow keys, Space, Enter and
the numpad's +, - and * stay with the tree. It also posts characters as a keyboard sends them
(a dead key, AltGr, a surrogate pair, Ctrl or Alt held), uses the context menu's Expand and
Collapse, and runs right to left (`qps-plocm`). It exits 1 if anything failed. Its focus checks
read the system's focus: with another window in front they fail and say so, so run it again.
Run it after changing `ui/src/nav.rs`.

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

## Clean-machine tests (`sbx`)

Not in this repository: [sandbox-mcp](https://github.com/shanselman/sandbox-mcp)'s `sbx` command
installs a signed bundle in a fresh Windows Sandbox, starts the app and reports missing
dependencies and crashes. It is how the package is checked on a PC with nothing installed:

```powershell
sbx run <bundle> --cert <file.cer> --network off
```

The bundle needs a signature the sandbox trusts: sign a copy with a throwaway self-signed
certificate whose subject is the package's publisher, and pass its `.cer`.

## `sandbox\`: administrator features

The app runs as an administrator in the sandbox, so the features that need it can be tested
there without changing this PC. `run-admin-test.ps1` signs a copy of the newest Dev bundle in `dist`
(as above), installs it in a sandbox with no network and runs `admin-test.ps1` there, which
drives the app with `UiTest.psm1` and checks each result with Windows' own tools:

| Check | What it does |
| --- | --- |
| `security` | Opens the Security log: the title says Administrator and events load. |
| `properties` | Sets the Application log's size and policy; `wevtutil gl` shows them. |
| `enable` | Turns on the Task Scheduler Operational log. |
| `clear` | Clears the Application log: it is empty and event 104 is logged. |
| `task` | Attaches a task to the log; it appears in `schtasks` and runs on a new event. |
| `subscriptions` | Starts the collector service, creates a subscription, then disables and deletes it. |

```powershell
.\ui\packaging\package.ps1 -Bundle            # the Dev build, packed into dist
.\tools\sandbox\run-admin-test.ps1            # or -Only clear, task
```

The results and screenshots are copied to `target\sandbox-out`. To test the Store bundle
instead, pass it: `-Bundle dist\store\<name>.msixbundle`. UAC is off in the sandbox, so this cannot test the app running without administrator rights
(the access-denied messages and Restart as Administrator). Never run `admin-test.ps1` itself
on a real PC: it changes the logs, tasks and services.

## `sandbox\`: sample logs

Each visualisation is tested with a sample log made for it in a fresh sandbox
(`docs/VISUALISATIONS.md`), by a script of its own: `samples\<name>.ps1` makes `<name>.evtx`,
the sample of `ui\src\visuals\<name>.xml`. `sample-logs.ps1` runs them one by one in the
sandbox; `sample-common.ps1` holds what they share. `run-sample-logs.ps1` starts the sandbox,
with network access, runs them there and copies the saved logs to `target\sample-logs`
(`-Install` also copies them to `core\tests\samples`, where the tests read them). All of them
take about a quarter of an hour, most of it restarting the sandbox for the start-up and Group
Policy samples; `-Only wlan, wired` makes just those.

```powershell
.\tools\sandbox\run-sample-logs.ps1            # or -Only wlan, wired; -Install to use them
```

| Script | How its sample is made |
| --- | --- |
| `dns` | Turns on the DNS client log and looks up example names (found, not found, both address types, answered from the cache). Only those lookups are kept. For the cache answers it adds a name to the sandbox's hosts file and asks a public DNS server (1.1.1.1) for one name twice: the sandbox's own server gives answers no time to live, so Windows keeps none of them. |
| `certificates` | Turns on the CAPI2 log, then checks a web site's certificate, a signed file and a certificate nothing trusts. |
| `tasks` | Turns on the Task Scheduler's history log and runs four tasks made for it: one that works (twice), one whose action returns an error, one whose program doesn't exist, one that takes a few seconds. Only those tasks are kept. |
| `group-policy` | Sets a local policy with one registry setting and applies policy by hand: as it is, and once with a policy file that can't be read, so that applying it fails. After each restart it adds the runs Windows does itself, at start-up and at sign-in. |
| `boot` | Start-up times are only logged by starting up, and a sandbox logs none when it first starts. After each restart it waits for Windows to log the start-up, and saves the log again. |
| `device-sync` | A sandbox isn't enrolled, so this writes sync events under the device management provider's own identity. They are made up: a real sync may log more, or in another order. |
| `sign-ins` | Real Security events: creates two accounts, signs in as one, fails to (a wrong password, an account that doesn't exist), locks the other out with wrong passwords, then disables, enables and deletes them. Only those accounts' sign-ins and the account changes made meanwhile are kept. |
| `wlan`, `wired`, `windows-update`, `applocker`, `code-integrity` | A sandbox has no Wi-Fi adapter, no 802.1X switch, no updates to install and no policy that blocks anything, so these are written under each provider's own identity. They are made up: a real log may hold more, or in another order. Each also holds events its visualisation must leave out (what was allowed, Managed Installer checks, policy refreshes, signature information), which the tests check. `windows-update.evtx` and `applocker.evtx` hold events of several logs, as a view of those logs would. |

To add a sample for a new visualisation, add `samples\<name>.ps1`: it takes `-Out`, dot-sources
`sample-common.ps1` and saves `<name>.evtx` there, holding only what it did. For a log the
sandbox can't cause events in, `Open-Provider` and `Write-Event` write them under the
provider's own identity, as its manifest declares them (the fields by name, each as its
template's type), and `Save-Sample` saves what this process wrote. If the log only gets events
when Windows starts up, give the script an `-AfterStartUp` switch and a `-Since` time: the
sandbox is then restarted, and the script is run again with them after each start-up, to wait
for its events and save its sample again. A task left in the sandbox does that, as the test
agent doesn't come back after a restart; the samples go to the folder the sandbox shares with
this PC.

Everything in the samples is made up or public, so they can be shared; real logs of these kinds
are a browsing history or name a device and its organisation. Never run `sample-logs.ps1` or a
script in `samples\` on a real PC: they turn logs on, create accounts, change the lockout
policy and write events.
## `build`

Build helpers, used by the scripts and projects rather than run by hand:

- `msvc.ps1`: dot-sourced by `build.ps1`, `vs-cargo.ps1`, `package.ps1` and
  `run-admin-test.ps1`. `Assert-Msvc` checks that Visual Studio's C++ build tools are
  installed, with a message saying what to add; `Add-CargoToPath` puts cargo on PATH;
  `Get-HostArch` says whether this PC is arm64 or x64 (the machine's, even in an emulated x64
  PowerShell).
- `Cargo.props` and `vs-cargo.ps1`: for the Visual Studio projects (`BetterEventViewer.sln`).
  `Cargo.props` points their Build, Rebuild and Clean at `vs-cargo.ps1`, which runs cargo for the
  configuration and platform and rewrites compiler errors into the format Visual Studio's Error
  List reads. See `docs/BUILDING.md`.
