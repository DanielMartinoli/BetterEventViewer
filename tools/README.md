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

The tests in `tests\` use it; `AGENTS.md` has an example and the rules (and what cannot be
tested this way).

## `tests\`: tests, one script each

Each test is a script of its own, in its suite's folder, sharing what is in `lib\`.
`run-tests.ps1` runs them one by one, each with an app of its own, here or in a fresh Windows
Sandbox:

```powershell
.\tools\tests\run-tests.ps1 -Sandbox                     # every suite, in the sandbox
.\tools\tests\run-tests.ps1 -Sandbox -Only visual-dns    # some tests; wildcards work: tree-*
.\tools\tests\run-tests.ps1 -Only tree-*                 # here, on the debug build
.\tools\tests\ui\visual-dns.ps1                          # one test by hand, here
```

The sandbox is the place to run them. Nothing opens on this PC's desktop, the checks that read
the keyboard focus don't fail because someone is using this PC, the admin tests can change what
they test, and the engine's tests read a fresh machine's logs. `-Sandbox` builds the Dev bundle
(`package.ps1 -Bundle`) and the engine's test programs, installs the bundle in a sandbox with
no network (signed with a throwaway certificate, as below), copies in the repository's files
(with new ones not yet committed), runs each test there and copies the results back. It takes
about a minute to start. The sandbox's account is an administrator with UAC off, so the app
runs elevated there: the access-denied messages and Restart as Administrator are not tested.
To test the Store bundle, pass it: `-Bundle dist\store\<name>.msixbundle`.

Here, the UI tests drive the debug build (`cargo build` first), or with `-Installed` the
installed Dev package. The admin tests refuse to run anywhere but in a sandbox.

While they run, each test's checks are printed as they come, under a line with its place in the
run, the time so far and how many tests have failed so far (`=== [12/52] search  (0:09:41 so
far, 1 failed)`); a failed check is red. In the sandbox they come through a file it shares with
this PC, so there is no need to watch the sandbox's window.

While the tests run, this PC's screen stays on (`SetThreadExecutionState`, until the run ends).
While it is off, Windows is in Modern Standby: no window is in front, here or in the sandbox's
session, and every check that reads the keyboard focus fails. If the screen goes off all the
same (the lid closed, say), the end of the run says when, from Modern Standby's start in the
System log.

Each test's result is in `target\test-out\<name>.txt` (PASS or FAIL, then what failed), what it
printed in `<name>.log` and its pictures in `<name>\`; `results.txt` lists them all.

| Suite | Tests | Run it after changing |
| --- | --- | --- |
| `ui` | `visual-<name>`: a visualisation on its sample log (`core\tests\samples`): the tab, the tiles, opening and closing rows with the keyboard, the bars of a timeline or chart, the preview pane, Enter to the event, the time range, F5 and the search box, in English and the pseudo-locale. `visual-dns` is also run in the light theme, a narrow window and right to left, and `visual-code-integrity` in a narrow window, where its tab is in the More tabs menu. `visual-views`: visualisations in custom views, and what a tab says when its events make no row. | `ui/src/visual.rs`, a definition, the engine |
| | `tree-typing`, `tree-characters`, `tree-menu`, `tree-keys`, `tree-rtl`: the log tree's keyboard. Text typed in the tree goes to the Find a log box (its first character, capitals, digits, typing with no pause), and Esc, Down (wherever the caret is) and Enter go back to the tree; Ctrl+L goes to the box; characters as a keyboard sends them (a dead key, AltGr, a surrogate pair, Ctrl or Alt held); the context menu's Expand and Collapse; the keys the tree keeps (the arrows, Space, Enter, F6, the numpad's +, - and *); right to left. | `ui/src/nav.rs` |
| | The event list, on the `tasks` sample, checked against what Windows reads from the file: `list-sort` (the headers, with the mouse and the keyboard, and column widths), `list-columns` (the header menu and Add/Remove Columns), `preview` (it follows the selection; its tabs), `event-properties` (Enter, Next and Previous, Copy), `copy` (Ctrl+C and Copy's formats, one event or several), `levels` (the chips, Ctrl to combine), `search` (each part of the syntax, no match, the pseudo-locale), `search-next` (Enter, F3 and Shift with them, wrapping; Down to the list, wherever the caret is; Match Case, Match Whole Word, recent searches), `quick-filters` (Show Only, Hide, Events Around This Time), `filter` (Filter Current Log's fields, XML, mistakes, Clear), `save-as` (each format, read back; a search; the selection; Cancel), `saved-logs` (Ctrl+O, Saved Logs, a restart, Remove from List, files it refuses). | `ui/src/table/`, `ui/src/details.rs`, `ui/src/dialogs/`, `ui/src/commands/` |
| | `accessibility`: an audit of the accessibility tree of the window, a visualisation, the Overview, the menus and the dialogs. Every control has a name, nothing pressed is smaller than 24 by 24, no two controls side by side share a name; and in the pseudo-translation every name is from the string table. A new dialog or pane is added to it. |
| | The rest of the window: `command-line` (each switch, and its mistakes), `overview` (the first page: its tiles and tables, and what their rows open), `settings` (each switch applies at once; the theme and times are kept), `help` (F1, its tabs, Licenses), `panes` (F6 and Shift+F6, Ctrl+B, the splitters), `small-window` (a narrow window's search button and chips, the preview pane below the list or stepping aside). | `ui/src/window.rs`, `ui/src/compact.rs`, `ui/src/overview.rs`, `ui/src/cmdline.rs` |
| `admin` | What needs an administrator or changes the machine (below). Only in the sandbox. | log properties, clearing, tasks, subscriptions, custom views, live updates, elevation |
| `engine` | `engine-unit` (the library's own tests), and `engine-<file>` for each file in `core\tests`: filters, the log tree, reading, saving, live updates, the history, the visualisations on their samples. `build.ps1 -Check` runs them here too. | the engine |

| Admin test | What it does |
| --- | --- |
| `security` | Opens the Security log: the title says Administrator and events load. |
| `properties` | Sets the Application log's size and policy; `wevtutil gl` shows them. |
| `enable` | Turns on the Task Scheduler Operational log. |
| `clear` | Clears the Application log: it is empty and event 104 is logged. |
| `task` | Attaches a task to the log; it appears in `schtasks` and runs on a new event. |
| `subscriptions` | Starts the collector service, creates a subscription, then disables and deletes it. |
| `custom-views` | Creates a custom view of events it writes, edits, exports, deletes and imports it; checks the file Event Viewer reads, and runs its query with `wevtutil`. |
| `live-updates` | Writes events to the Application log: they appear by themselves (only those the search lets through), not with Live updates off, until F5 or turning them on. |

To add a test, add a script to its suite's folder. It takes `-Out` and `-Installed`,
dot-sources `lib\common.ps1` (or `lib\visual.ps1`, `lib\tree.ps1`, `lib\events.ps1` or
`lib\admin.ps1`, which do; each says what it has), puts its checks in `Invoke-Run` blocks (each starts the app with `Start-App`; the app is
ended after it and its log checked) and ends with `Complete-Test`. A new visualisation gets
`ui\visual-<name>.ps1`, which describes its page to `Test-Sample` (see `lib\visual.ps1`). Write
characters outside ASCII by their codes (`[char]0xE9`): Windows PowerShell, the only one in the
sandbox, reads a script without a byte-order mark as ANSI.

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

`sandbox\upgrade-test.ps1 -From <bundle> -To <bundle>` tests updating the app, as the Store does
it: in one sandbox it installs the earlier version, uses it (`upgrade\before.ps1`: a first run,
changed settings, a saved log open, a custom view), installs the new version over it, and checks
that all of that is still there and used (`upgrade\after.ps1`), then runs a few of the UI tests
on the updated app. Results: `target\test-out\upgrade`.

`sandbox\sandbox-common.ps1` holds what the scripts that use a sandbox share: finding `sbx`,
signing a copy of a bundle that way (`New-SignedBundle`), and running a command there while
showing what it writes as it comes (`Invoke-SbxWatched`: `sbx exec` prints a command's output
only when the command ends, so the command also writes it to `C:\sbx\out\files`, the folder
`sbx pull` copies into, which is the run's `out\files` folder on this PC).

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
| `app-packages` | Real deployments of made-up packages, which `run-sample-logs.ps1` makes with the SDK build tools and signs with a throwaway certificate (removed from this PC's store straight away; the sandbox is given its `.cer`). Through the MDM WMI bridge, as a management service would, it installs Sample Notes, updates it, and tries to install a package whose certificate nothing trusts; then the sandbox's user adds Sample Tools, tries the untrusted one too, and removes Sample Tools. Only those packages' deployments are kept. |
| `device-management` | Real policy events: as SYSTEM, it asks the MDM WMI bridge to set, change and remove policies (one with a value the policy doesn't take, which fails), and to run an app install command that isn't valid. The bridge can't install MSI apps, so for them the sandbox is enrolled in local management (allowed by Embedded Mode, which it turns on for the run: its `Flags` value is the SHA-256 of the SMBIOS UUID), which takes the SyncML a management service sends: the EnterpriseDesktopAppManagement CSP downloads made-up packages (`New-Package`) from a server on localhost and installs one, fails to install one (it stops with an error), fails to download one (404) and installs and then uninstalls one. The enrollment and Embedded Mode are undone afterwards. Only the events since it started are kept. |
| `services` | Real Service Control Manager events: installs services: one whose program doesn't exist, one that depends on it, one that never answers; changes two start types; ends the Print Spooler and Windows Installer as a crash would; and builds a small service of its own that stops with an error, stops with an error of its own, or crashes and is disabled so that Windows can't restart it. |
| `app-crashes` | Real crashes: builds a .NET program that throws an exception nothing catches and runs it twice, ends a PowerShell with FailFast, and breaks into rundll32. An app that stops responding can't be made on purpose, so that event is written under its provider's identity. Two messages a .NET program logs under the .NET Runtime's name with ID 1000 are written too: they aren't crashes, and the tab leaves them out. |
| `software-installs` | Builds three small Windows Installer packages that install nothing, with Windows Installer's own objects: installs one and repairs it, installs one that fails on purpose (a custom action that ends it), and installs and removes the third. |
| `restarts` | Restarts the sandbox twice (`-Restarts 2`), with a reason; at the first start-up after a restart, writes the events of an unexpected shutdown and a bug check under their sources' identities. A sandbox's first start-up has its clock wrong, so its events are left out. |
| `disks` | A sandbox's disks are virtual and don't fail, so this writes the disk, storage, NTFS and WHEA events under each source's identity: retried and failed reads, bad blocks, a disk predicting it will fail, one removed, a controller reset, a corrupt volume repaired, and corrected and fatal hardware errors. |
| `defender` | Microsoft Defender doesn't run in a sandbox, so this writes its events under its identity: the EICAR test file and an unwanted app found and quarantined, a threat it couldn't remove, three scans, updates (one failed), a setting changed, protection turned off and a change Tamper Protection stopped. |
| `remote-desktop` | Writes Local Session Manager events under its identity: three made-up accounts from documentation addresses signing in, one disconnecting and coming back, one left idle, one taken over by another session. The sandbox's own session is in it too. |
| `remote-connections` | Writes Remote Connection Manager connections (1149) under its identity: three made-up accounts from documentation addresses, and an unknown address trying the administrator's account three times. Only what the script writes is saved; the sandbox's own connection is left out. |
| `firewall` | Real firewall changes: adds four rules, changes two and deletes one, then turns the Public profile's notifications off, logs dropped packets and turns the firewall off and on. |
| `powershell` | Real PowerShell events: turns script block logging on and runs a made-up script twice, a command, one that names a function malware uses (which PowerShell flags as suspicious), and a command that fails. Only the PowerShells it starts are kept. |
| `security-changes` | Real Security events: clears the log, turns auditing up for five subcategories and down for one, installs a service, creates, changes, disables, enables and deletes a scheduled task, and gives a new account two rights, then takes one away. |
| `devices` | Removes one of the sandbox's virtual devices; a sandbox has no hardware to fail, so a USB device that stops for reporting problems (code 43), one with no driver (code 28) and one that needs more installing are written under Plug and Play's identity. A log that names the host's processor is never kept. |
| `printing` | Real printing: turns the Operational log on, adds a printer that prints to a file, changes it, prints two documents, deletes one while the printer is paused, deletes the printer. A sandbox's spooler may never print them; then the printer and its documents are written under the spooler's identity, and only the real driver added is kept. Failures on a network printer, a share, a driver download and a vendor's plug-in are written under the spooler's identity. |
| `laps`, `bitlocker`, `entra`, `dhcp` | Windows LAPS and Microsoft Entra need a joined PC, BitLocker can't run in a sandbox, and taking its network away would cut it off, so these are written under each provider's own identity: made up, from the logs' documented events. `dhcp` writes both DHCP clients' events, IPv4 and IPv6, into one sample, with a routine DHCPv6 event the tab leaves out. |
| `smb-client` | Real failures to reach a share on a server that doesn't exist (`.invalid`) and on a documentation address; a sandbox has no file servers, so dropped sessions, a request timed out, a share the user may not open, a refused sign-in and an SMB 1 server are written under the SMB client's identity. |
| `time-sync` | Real clock changes (two minutes ahead and back, and a time zone changed and back); a sandbox takes its time from its host, so Windows Time's events (syncing, a server not answering or not found, a change too big to make) are written under its identity. |
| `bits-transfers` | Real BITS jobs, made up, from a web server on localhost the script runs: one of two files that downloads, one whose file isn't there (404) and that is run again once it is, one the server answers with an error (500), one whose server isn't there, one suspended and resumed, one made with `bitsadmin` that runs a program when done, and one of SYSTEM's (from a scheduled task). Only these jobs' events are kept: Windows' own jobs log too. |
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

- `msvc.ps1`: dot-sourced by `build.ps1`, `vs-cargo.ps1`, `package.ps1`,
  `tests\run-tests.ps1` and `sandbox\sandbox-common.ps1`. `Assert-Msvc` checks that Visual Studio's C++ build tools are
  installed, with a message saying what to add; `Add-CargoToPath` puts cargo on PATH;
  `Get-HostArch` says whether this PC is arm64 or x64 (the machine's, even in an emulated x64
  PowerShell).
- `Cargo.props` and `vs-cargo.ps1`: for the Visual Studio projects (`BetterEventViewer.sln`).
  `Cargo.props` points their Build, Rebuild and Clean at `vs-cargo.ps1`, which runs cargo for the
  configuration and platform and rewrites compiler errors into the format Visual Studio's Error
  List reads. See `docs/BUILDING.md`.
