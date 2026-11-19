# BetterEventViewer

A fast, modern replacement for the Windows Event Viewer: a native app written in Rust, with a WinUI 3 interface.

| Folder | What it is |
| --- | --- |
| `core/` | `evtcore`, the event log engine over wevtapi: channels and their settings, queries, rendering with per-session name caches, message formatting, live subscriptions, filters (XPath / QueryList), custom views, export, restart/crash history, and event subscriptions over wecapi. |
| `ui/` | The app. WinUI 3 driven from Rust through [`winio-winui3`](https://crates.io/crates/winio-winui3) and the `windows` crates, linking `evtcore` directly. |
| `tools/` | Test tools: drive and inspect the running app in the background, listen for screen reader announcements. |
| `site/` | The website (GitHub Pages, https://danielmartinoli.github.io/BetterEventViewer/): the home page and the privacy policy, built from `PRIVACY.md` by `node site/build.mjs`. |
| `docs/` | [`ARCHITECTURE.md`](docs/ARCHITECTURE.md): how the code is organised. [`STORE.md`](docs/STORE.md): publishing to the Microsoft Store. |

Changing the code? [`AGENTS.md`](AGENTS.md) has the commands, conventions and traps (for people and for coding
agents alike), and [`CONTRIBUTING.md`](CONTRIBUTING.md) the short version.

## Build and run

Requires Rust (`rustup`) and MinGW-w64 binutils (`dlltool`, `as`, `windres`):

```
winget install BrechtSanders.WinLibs.POSIX.UCRT
```

```
.\build.ps1 -Release -Run
```

The output is a single ~2 MB `target\release\BetterEventViewer.exe`. Run on its own, it needs the Windows
App SDK 2 runtime (framework package `Microsoft.WindowsAppRuntime.2`), loaded through the dynamic dependency
API; the MSIX package below brings its own copy.

Tests, lints and formatting (the engine tests read this computer's logs; no administrator rights needed):

```
.\build.ps1 -Check
```

## MSIX package

Double-click `Build-Package.cmd` (or run `ui\packaging\package.ps1`). It runs the tests, builds the release
executable and writes `dist\BetterEventViewer_<version>_x64.msixbundle` (about 24 MB). It takes about 30 s.

- **Self-contained**: the Windows App SDK runtime the app uses (WinUI 3, Foundation, InteractiveExperiences,
  DWriteCore, from Windows App SDK 2.5.1) is inside the package, with its activatable classes in the package
  manifest and its XAML resources merged into `resources.pri`. Installing it needs no runtime package.
  Run from a build folder, the app still uses the installed runtime as before.
- **Package**: Start menu entry and icon, the `BetterEventViewer` command (an app execution alias, taking the same
  arguments as the executable), *Open with* for `.evtx`, `.evt` and `.etl`, and Restart as Administrator
  (the standard consent prompt; no `allowElevation`). Windows 11 only. Settings and custom views written by the
  packaged app are kept per package.
- **Tools**: `makeappx` and `makepri` (Microsoft.Windows.SDK.BuildTools) and the runtime come from the NuGet cache,
  or are downloaded from nuget.org on first use. Versions are pinned at the top of `package.ps1`.
- **Options**: `-Version 0.2.0.0` (default: `ui\Cargo.toml`'s version), `-Publisher "CN=…"`, `-SkipTests`,
  `-Architectures x64,arm64` (default: x64, or both with `-Store`).
- **Arm (arm64)**: cross-compiled on an x64 PC with llvm-mingw and the `aarch64-pc-windows-gnullvm` Rust target
  (`winget install MartinStorsjo.LLVM-MinGW.UCRT`, `rustup target add aarch64-pc-windows-gnullvm`).
  `package.ps1` finds llvm-mingw where winget puts it. A bundle with both is about 47 MB; each PC installs only
  its own architecture's package.
- **Unsigned**: Windows only installs a package that contains an app when it is signed with a trusted
  certificate. Sign the bundle with `signtool` using a certificate whose subject matches `-Publisher` to install
  it. To try a build without signing, turn on Developer Mode and run `package.ps1 -Register`: this
  installs the package folder, as Visual Studio does when debugging packaged apps.
- **Microsoft Store**: `package.ps1 -Store` builds the bundle for Partner Center with the Store identity in
  `ui\packaging\store-identity.json`; [docs/STORE.md](docs/STORE.md) has the steps and the listing draft.
- The icon is drawn by `ui\packaging\make-assets.ps1`, which writes the package logos and the executable's `app.ico`.

## What it does

Everything the built-in Event Viewer does for logs, with the same names and file formats:

- **Console tree**: Custom Views (Server Roles, Administrative Events, your views), Windows Logs, Applications
  and Services Logs (grouped by publisher as Event Viewer does), Saved Logs, Subscriptions. Record counts next to every log.
- **Event list** with Event Viewer's columns (Level, Date and Time, Source, Event ID, Task Category, Keywords, User,
  Op Code, Log, Computer, Process/Thread ID, Record ID, Correlation IDs) plus a **Message** column (not shown at
  first: the preview pane has the message). Add/remove
  columns (View menu or right-click the header), resize, sort by any column.
- **Preview pane** (to the right of the list, or below it) and **Event Properties** with General, Details (friendly view) and XML
  (syntax highlighted, with line numbers), previous/next and Copy. Copy produces Event Viewer's text format (fields plus event XML).
- **Filter Current Log** with every field of the original (Logged, levels, sources, Event IDs with ranges and
  exclusions, task category, keywords, user, computer) and an **XML** tab with *Edit query manually*.
  Filters are evaluated by the event log service (XPath/QueryList), like Event Viewer.
- **Custom views**: create, edit, delete, import and export. They are stored as Event Viewer stores them
  (`%ProgramData%\Microsoft\Event Viewer\Views`, shared with Event Viewer; or `%LOCALAPPDATA%\BetterEventViewer\Views`
  when that folder is not writable).
- **Save All / Selected Events As** `.evtx` (with display information archived), `.xml`, tab-delimited `.txt`,
  `.csv`, and `.json`.
- **Open Saved Log** (`.evtx`, `.evt`, `.etl`), **Clear Log** (with *Save and Clear*), **Log Properties**
  (size, path, dates, enable logging, maximum size, retention policy), **Enable/Disable Log**,
  **Show Analytic and Debug Logs**.
- **Subscriptions** (event forwarding): list with status, Create Subscription and Properties (destination log,
  collector-initiated computers or source-initiated with an SDDL, Select Events with the filter dialog, delivery
  optimization, HTTP/HTTPS and port, the computer account or a specific user asked for with the Windows Security
  prompt), Runtime Status per computer, Enable/Disable, Retry, Delete. Like Event Viewer, it offers to start and set
  up the Windows Event Collector service (`wecutil qc`). Needs administrator rights; this computer only.
- **Attach Task To This Event** and **Attach a Task To This Log**: a Task Scheduler task, in the *Event Viewer Tasks*
  folder as Event Viewer makes them, that starts a program when the event is logged.
- **Connect to Another Computer**: Browse uses the standard Select Computer dialog; other credentials are asked for with the
  standard Windows Security prompt (also when the computer refuses your own account).
- **Overview and Summary**: counts of administrative events by type for the last hour, 24 hours and 7 days, and the
  most frequent problems (select one to see those events).
- **Restarts and shutdowns** and **App crashes** on the Overview (last 30 days): when the computer restarted, shut
  down, lost power or stopped with a bug check, and why (the reason and comment given, who asked for it, the stop
  code); which apps crashed or hung, with the exception (named, such as *Access violation*) and the faulting module.
  Each row opens the event it was read from.
- Command line like eventvwr: `/c:<channel>`, `/l:<file>`, `/v:<custom view file>`, or a log file path.

Standard Windows dialogs are used where Event Viewer has an equivalent: Open/Save (`IFileDialog`) and Select
Computer (object picker). Find is the toolbar search box rather than a dialog (Ctrl+F).

## Made for 2026

- **Fast**: the list streams in as the log is read (tens of thousands of events per second) and is fully virtual —
  rows are built only as they scroll into view. Messages are formatted in parallel in the background
  (each thread with its own publisher metadata, which is what makes it scale), newest first.
- **Instant search** in the toolbar (Ctrl+F) over everything, including messages: `words`, `id:4624,4625`, `id:1000-1100`, `source:…`,
  `level:`, `user:`, `task:`, `log:`, `computer:`, `message:`, `keywords:`, `"exact phrase"`, and `-term` to exclude.
  Enter (or F3) steps through the results like Find Next, Shift+Enter (Shift+F3) goes back, and focus stays in
  the box. Its menu has Match case, Match whole word and recent searches; matches are highlighted in the preview.
- **Ask Copilot** (the ✨ button in the preview, or the Event menu): sends the event to the Microsoft Copilot app
  (`ms-copilot:`), or to Copilot on the web when the app is not installed, and copies the question to the clipboard.
- **Level chips** with live counts: click to show one level, Ctrl+click to combine.
- **Live updates**: new events appear at the top as they are logged (a pull subscription per view).
- **Quick filters** from any event: only this Event ID, only this source, hide this Event ID.
- **Events around this time**: everything within ±5 minutes across the Windows logs.
- **Find a log** box over all ~1,300 channels; hide empty logs; remembers filters per log, layout, columns and the
  last log opened.
- Show milliseconds, show times in UTC, relative times in the preview; light/dark/system theme on Mica; compact
  desktop density; keyboard first (F5, Ctrl+F, F3, Ctrl+L, Ctrl+B, Ctrl+Shift+F, Ctrl+S, Ctrl+O, Enter, Ctrl+C).

## Accessibility

- **Keyboard**: everything the mouse does. F6 / Shift+F6 move between the log tree, the content, the preview and
  the search box. Alt shows the menus' access keys. Shift+F10 or the Menu key opens the context menu of the
  selected log, event or column header. The pane splitters take focus and move with the arrow keys; Ctrl+Left /
  Ctrl+Right resize the focused column. The detail tabs are a radio group (arrow keys switch tabs).
- **Screen readers**: every control has a name; icons are hidden from the accessibility tree. An event row reads as
  its level, time, source, event ID, task and message. Tree rows say their event count and whether a folder is
  expanded; column headers say how the list is sorted. What changes away from the focus is announced (UI
  Automation notifications): a log finishing loading, how many events a search leaves, the result Find Next
  selected, sort order, live updates, errors in a dialog.
- **Not colour alone**: every level has its own icon shape; errors in dialogs have an icon; option and sort
  indicators are also in names and tooltips.
- **Contrast**: text and the search highlight meet WCAG AA in the light and dark themes. In a contrast theme the
  app uses only the system's colours and outlines the selected row.
- **Text size**: row heights, the menu bar and fixed column widths follow *Settings > Accessibility > Text size*;
  controls have minimum rather than fixed sizes.

Checked with UI Automation (names, focus order, announcements). Not yet checked with a real contrast theme or a
larger system text size, which cannot be switched for one app.

The projection has no `Microsoft.UI.Xaml.Automation` namespace, so `ui/src/a11y.rs` calls the few statics it needs
through their vtables (IIDs and slots from Microsoft.UI.Xaml.winmd).

## Translating

All text is in `ui/Strings/en-US/Resources.resw` (a standard .resw file; the comment at its top explains the
conventions). To add a language, copy it to `ui/Strings/<language>/Resources.resw` and translate the values: the
build embeds every language it finds there, and a `Strings\<language>\Resources.resw` beside the executable is
picked up without rebuilding. The app follows the Windows display language; `/lang:<tag>` on the command line or
the `Language` setting overrides it. Only English ships so far.

- Values are named (`{count}`), counted text has plural forms (`.one`, `.other`, …), and no sentence is built from
  fragments. Numbers, sizes, dates and sorting follow the user's regional settings.
- Right-to-left languages mirror the whole window.
- `/lang:qps-ploc` shows a pseudo-translation (accented, a third longer, in brackets) for spotting text that is
  not in the table or does not fit; `/lang:qps-plocm` also mirrors the layout.
- `cargo test` checks that every key the code uses exists, and that translations only use the values the
  English text has.
- The engine's own text (level and opcode names, validation errors, export labels) is in `core/src/text.rs`; the
  app's table overrides it, so translators see it in the same file.

## Notes

- Runs as the invoking user. The Security log, clearing logs and changing log settings need administrator rights:
  **File > Restart as Administrator**.
- Settings live in `settings.ini` in `%LOCALAPPDATA%\Packages\BetterEventViewer_<id>\LocalState` (installed)
  or `%LOCALAPPDATA%\BetterEventViewer` (run from a build); unhandled errors are written to `%TEMP%\BetterEventViewer.log`.
- `ui\build.rs` embeds the app manifest (Common Controls 6 for the standard dialogs, per-monitor DPI, long paths),
  the icon and the version information (version and author from `Cargo.toml`).
  MinGW's GCC links its own `default-manifest.o`, so the build supplies ours under that name with `-B`.
- Not (yet) included from the built-in Event Viewer: Subscriptions (event forwarding) and *Attach Task To This Event*.

## License

BetterEventViewer is released under the [MIT License](LICENSE).

The source uses only MIT and MIT/Apache-2.0 licensed crates. The MSIX package also contains the Windows App SDK
runtime, which stays under Microsoft's license terms. Both are detailed in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md), which the app shows under Help > About > Licenses.
BetterEventViewer is not affiliated with or endorsed by Microsoft.

Privacy: the app collects nothing and sends nothing on its own; see [PRIVACY.md](PRIVACY.md).
