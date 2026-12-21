# BetterEventViewer

A fast, modern replacement for the Windows Event Viewer: a native app written in Rust, with a
WinUI 3 interface.

![BetterEventViewer showing the System log, with an event's details in the preview pane](site/assets/events.jpg)

## What it is

BetterEventViewer opens the same logs as Event Viewer (Windows Logs, Applications and Services
Logs, saved `.evtx` files and other computers) and reads them in moments. It keeps Event Viewer's
names, columns and file formats, so everything you know still applies, and adds what Event Viewer
never had:

- **Fast**: events stream in as the log is read, and the list only builds the rows you can see.
- **Search as you type** over every field, including messages (`id:4624`, `source:…`, `-term`
  to exclude), plus level chips with live counts and quick filters from any event.
- **An overview** of the last week's problems, and of the last month's restarts, shutdowns and
  app crashes, each linked to its event.
- **Visualisations**: more than 30 kinds of log have tabs that show what the log is about, such
  as Windows Update's installations, a service's failures or who signed in, in counts, charts
  and tables that lead back to the events.
- **Readable details**: a preview pane beside or below the list, and highlighted XML.
- **Event Viewer's tools**: Filter Current Log, custom views (shared with Event Viewer), saving
  as `.evtx`, `.xml`, `.csv`, `.txt` or `.json`, log properties, subscriptions and Attach a Task.
- **Live updates**: new events appear as they're logged.
- **Light, dark and high-contrast themes**, and full keyboard and screen reader support.

[docs/FEATURES.md](docs/FEATURES.md) has the full list.

## Install

BetterEventViewer runs on Windows 11, on x64 and Arm PCs.

**Microsoft Store**:

<a href="https://apps.microsoft.com/detail/9nvrnq4jn7pd?referrer=appbadge&mode=full" target="_blank" rel="noopener noreferrer">
	<img src="https://get.microsoft.com/images/en-us%20dark.svg" width="200" alt="Get it from Microsoft"/>
</a>

**Or build and install it yourself.** This takes a few minutes the first time:

1. Install [Rust](https://rustup.rs). When the installer asks, let it install Visual Studio's
   C++ build tools; if you already have Visual Studio, add its *Desktop development with C++*
   workload instead.
2. Turn on Developer Mode: *Settings > System > For developers > Developer Mode*. It lets
   Windows install a package you built yourself without signing it.
3. In a terminal, from the repository folder:

   ```
   .\Build-Package.cmd -Register
   ```

"BetterEventViewer Dev" is then in the Start menu, and `BetterEventViewer` runs it from a terminal. Run
the same command again to update it after pulling changes; your settings are kept. Uninstall it
like any other app.

Some logs (such as Security) and actions (clearing a log, changing its settings) need
administrator rights: use **Restart as Administrator** in the toolbar's **More** (…) menu.

[docs/BUILDING.md](docs/BUILDING.md) covers the other ways to build, package and sign it.

## Contributing

Contributions are welcome: bug reports, fixes, features and translations. Bug reports are most
useful with the Windows version, what you did, what happened, and the contents of
`%TEMP%\BetterEventViewer.log` if it exists.

To work on the code, build and run it with `.\build.ps1 -Release -Run`, and check a change with
`.\build.ps1 -Check` (formatting, clippy and the tests). Start with:

| Read | For |
| --- | --- |
| [CONTRIBUTING.md](CONTRIBUTING.md) | The short guide: setup, checks, dependencies, and adding a language. |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | How the code is organised, and why. |
| [AGENTS.md](AGENTS.md) | Commands, conventions and known traps, for people and coding agents alike. |
| [docs/BUILDING.md](docs/BUILDING.md) | Building, the MSIX package, Arm builds, signing and the icon. |
| [docs/STORE.md](docs/STORE.md) | Publishing to the Microsoft Store. |

## License and privacy

BetterEventViewer is released under the [MIT License](LICENSE). The MSIX package also contains the
Windows App SDK runtime, which stays under Microsoft's terms; both are detailed in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md), which the app shows in Help, under About > Licenses.

The app collects nothing and sends nothing on its own: see [PRIVACY.md](PRIVACY.md).

BetterEventViewer is not affiliated with or endorsed by Microsoft.
