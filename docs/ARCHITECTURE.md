# Architecture

BetterEventViewer is two Rust crates in one workspace, plus packaging and test tools.

```
core/            evtcore: the event log engine. No UI. Everything that calls wevtapi.
ui/              the app: WinUI 3 through the winio-winui3 projection.
  src/           code (see "The app" below)
  src/markup/    static XAML, loaded at run time
  Strings/       every user-visible text, one .resw per language
  packaging/     the MSIX pipeline, manifest template, icon generator
  tests/         integration tests that need no UI
tools/           test tools (UI test module, announcement listener, metadata dump) and build
                 helpers (the toolchain check, Visual Studio's cargo wrapper): tools/README.md
site/            the website (GitHub Pages): home page, and the privacy policy from PRIVACY.md
docs/            this file, building, features, the Store
```

`README.md` says what the app is and how to install it; `docs/BUILDING.md` how to build and
package it. `AGENTS.md` is the working guide:
commands, conventions and the traps. This file explains how the code is put together and why.

## The engine (`core/`, crate `evtcore`)

| Module | What it owns |
| --- | --- |
| `wevt` | The raw Windows Event Log API: handles closed on drop, `Error`, rendering variant values, string helpers (`wz`, `from_wide`, `from_wide_ptr`), `buffer_call` (the call-twice-for-the-size pattern), `utf16_file` (text as a UTF-16 file with a BOM). |
| `session` | A connection to this computer or a remote one, with caches of publisher metadata and of level/task/opcode/keyword names; `event_fields` reads an event's field names from its publisher's template. `Session::fork` gives a thread its own metadata handles. |
| `channels` | Listing logs, their type and state, log properties and settings, clearing, exporting to .evtx, where each log goes in the tree (under the publisher that declares it, as in Event Viewer; the publishers are read on several threads). |
| `query` | `EventRecord`, `Target` (what to read) and `Origin` (where one event can be read again). `load` streams events in batches with the columns only; `scan` gives each event in brief, for counting (the Overview); `fill_messages` reads the events once more and formats their messages on several threads, each provider on as few threads as keep up. |
| `filter` | `Filter` (the Filter Current Log fields) to XPath and QueryList XML, event ID lists and other comma lists (`list`), the Administrative Events query. |
| `subscribe` | A pull subscription for live updates. |
| `subscriptions` | Event forwarding subscriptions over the Windows Event Collector API (wecapi): list, read, save, enable, retry, delete, runtime status, the collector service's state. |
| `history` | Restarts, shutdowns and their reasons, and app crashes and hangs, pieced together from the System and Application logs (the Overview's history). Fields are read by their template names; restart or power off comes from Kernel-Power 109's `POWER_ACTION`. |
| `par` | `map`: work spread over a few threads, in order. |
| `names` | Names Windows has for codes, from system message tables: standard levels, opcodes and keywords (wevtapi.dll), bug check names (ntoskrnl.exe), exception texts (ntdll.dll, else the Win32 error they map to). |
| `views` | Custom views, stored in Event Viewer's own format and folders. |
| `export` | CSV, tab-separated text, JSON and the copy-to-clipboard text. |
| `visual` | Visualisations, without the UI: reading a definition (`definition`, with every check), an event's values as typed cells (`event`), spans and groups (`rows`), and what to draw (`model`: tiles, tables, timelines, charts). Its tests run every definition over a sample log made in Windows Sandbox (`core/tests/visuals.rs`, `core/tests/samples`). The format is in `docs/VISUALISATIONS.md`. |
| `xml` | A small XML reader, pretty printer, the "friendly" view of event XML, and `highlight` (the spans to colour, for the XML views). |
| `time`, `users` | FILETIME formatting and parsing; SID and account names. |
| `text` | The engine's own user-visible strings, with a translator hook the app installs. |

Three measurements shaped the engine. Reading an event's system properties takes about 7 µs
(nearly all of it in Windows), but formatting its message takes about 100 µs. Message
formatting only scales across threads when each thread has its own publisher metadata. And
opening a publisher's metadata takes about a millisecond: the work of a dozen messages.

So a log is read in two passes: the columns first (fast, so the list fills at once), then
the messages in parallel, newest first, matched back to rows by (channel, record ID). In the
second pass one thread reads the events and hands each to a formatting thread. A provider's
events go to one thread, which uses the metadata the session opened in the first pass;
another thread joins it, with metadata of its own, only when the first has fallen behind.
A log of a few thousand events from a hundred providers (System, Application) then opens
almost no metadata twice, and a large log from one provider still uses every thread.

`examples/bench.rs` times both passes and the log tree; run it before and after a change to
the read path.

The engine has no dependency on the app. Its tests (`core/tests`, a file per subject: filters,
the log tree, reading, saving, live updates, the history, the visualisations) read this
computer's logs and need no administrator rights; `tools\tests\run-tests.ps1 -Sandbox` also runs
them on a fresh machine's logs.

## The app (`ui/`, binary `BetterEventViewer`)

### One window, one `Main`

`window::Main` is the main window and all shared state. It is created once and reached from
anywhere on the UI thread with `window::app()`. Behaviour is written as `impl Main` blocks,
spread over the modules by subject. That is the central pattern of the app: to find where
something is done, find the module for the subject, not a class.

| Module | Subject |
| --- | --- |
| `main` | Entry point, the XAML `Application`, the optional XAML changes it opts in to before XAML starts (`XAML_CHANGES`), the log file (`log`). |
| `window` | `Main` itself: layout, panes and splitters, theme, text size, accelerators, F6 pane cycling, settings on exit, announcements (`announce`, `set_status`). |
| `compact` | A small window (the Overview's and the event details' own narrow layouts are in `overview` and `details`): the level chips drop their counts, the title bar drops its name and folds the search box into a button (as Task Manager does), the preview pane moves below the list (or steps aside) when it would squeeze it; the minimum window size. Follows the size, changes no setting. |
| `header` | The toolbar's row: the view's name, its tabs, what is said of it and the level chips, fitted to the room there is. Short of room, what is said is cut short first, then the chips drop their counts, then the tabs that are not selected go into a More tabs menu (as NavigationView's do), and only then is the name cut short. |
| `nav` | The log tree: `Node` (the model) and the flat list of visible nodes shown in a ListBox. |
| `table/` | The event list. `mod` has its state (`Table`) and what it shows (`Current`); `columns`, `search` (the search language, pure logic), `view` (the list control and rows), `filtering` (sort, search box, level chips), `loading` (the load pipeline and live updates). |
| `details` | The event details view, used by the preview pane and the Event Properties dialog. |
| `xml_view` | Highlighted XML with line numbers: a TextBlock coloured by TextHighlighters (one per kind of token, theme brushes `Xml…Brush`). The XML tabs and the Filter dialog's read-only query. |
| `visual` | Visualisations: the tabs beside the name of a log that has any (Events, then one each), and the tab itself, drawn from the engine's model: the time range, tiles, tables whose rows open (a virtual list of the visible rows), timelines and charts (bars that are one tab stop, with the arrow keys between them). The page is built once and filled with each reading, so it can follow a live log without moving. The definitions are in `src/visuals`, their text in `Strings/<language>/Visualisations`. |
| `overview` | The other content panels: Overview and Summary, and the folder view. Opening tree nodes, and what the command line asks for at startup. |
| `cmdline` | Reading Event Viewer's command line (`[computer] /c: /l: /v: /f: /?`), pure logic. |
| `history` | The Overview's Restarts and shutdowns and App crashes sections, each row a link to its event (`reveal_event`). |
| `subscriptions` | The Subscriptions page (the tree node), in the overview's scrolling panel. |
| `commands/` | What the buttons, menus and shortcuts do: `menus` (every menu, and which toolbar buttons are enabled), `views`, `files`, `logs`, `events`, `session`, `settings` (the Settings dialog), `tasks` (Attach Task), `subscriptions`. |
| `dialogs/` | The app's own ContentDialogs: shared plumbing in `mod`, then one file per dialog. |
| `platform/` | Win32 and shell calls behind plain functions: standard dialogs, elevation, clipboard, text collation, window helpers, scheduled tasks (`tasks`, through schtasks.exe). No XAML. |
| `strings` | Localization: the string table, plurals, number and size formats, the pseudo-locale. |
| `a11y` | Accessibility calls the projection lacks: automation names and screen reader announcements, the system text size. |
| `xaml` | Loading markup, escaping text for markup, bound rows (`Row`), tabs (`wire_tabs`), finding parts of the visual tree. |
| `rt` | The async runtime on the UI thread, background work, `Local`. |
| `vlist` | The virtual list behind the event list. |
| `settings` | Settings in the registry; `settings::key` lists every one. |

### Threads

All XAML objects live on the UI thread. Three things cross threads, all through `rt`:

- `rt::spawn(async { … })` runs a future on the UI thread. `rt::background(|| …).await`
  runs a closure on a worker thread and resumes on the UI thread; `rt::sta` does the same
  on a single-threaded apartment thread, which the standard Windows dialogs need.
- `rt::Poster` posts a closure to the UI thread from any thread. The load pipeline uses it:
  worker threads post batches back, tagged with the view's *generation* number, and
  `Main` drops batches whose generation is no longer current.
- `rt::Local<T>` lets a UI-thread value ride in a closure that WinRT requires to be `Send`.
  Event handlers are only ever called on the UI thread; `Local::get` asserts that.

Event handlers capture nothing tied to the window: they call `app()` when they run. Event
registrations are kept alive with `rt::keep` (or `.forget()`); dropping the revoker would
unsubscribe.

### XAML without a XAML compiler

The projection (`winio-winui3`) is a subset of WinUI and there is no markup compiler, so:

- Markup is text, parsed at run time by `xaml::load` (XamlReader). Static markup is in
  `ui/src/markup/*.xaml`; markup that depends on data is built with `format!` next to the
  code that uses it. In markup, `{NS}` stands for the namespace declarations, `$(key)` for a
  text from the string table, and `{FLOW}` for the reading direction.
- Elements are found by `x:Name` with `xaml::find` (from the window's root or a dialog's
  panel) and events are attached in code. `xaml` also has the small helpers every page uses:
  `visibility`, `text_of`/`set_text` and `checked`/`set_checked`.
- List rows are `IObservableMap`s (`xaml::Row`); templates bind to them with
  `{Binding [Key]}`, and updating an entry updates the row.
- The event list is virtual: `vlist::Virtual` implements `IObservableVector` and asks `Main`
  for a row only when XAML scrolls it into view. Do not hold a `RefCell` borrow across
  `vlist.reset()`: XAML calls back synchronously.
- A control the projection lacks can still be used from markup. What code must set on it is
  bound to the window's row (`Main::theme_row`, the root's DataContext): the title bar's
  title and subtitle (TitleBar), the notice over a log that cannot be read (InfoBar). A
  part of its template is found with `xaml::descendant` (the title bar's pane button).
- Where a WinUI type or interface is missing from the projection but its factory or IID is
  known, it is called through the vtable: see `window::set_resize_cursor`, `main::enable_xaml_changes`, `a11y` and
  `xaml::descendant` (VisualTreeHelper, for parts of a control's template), all with
  `rt::slot`. The slots come from the WinUI metadata (`tools/winmd-interface.ps1`), never
  from memory.

### Where the commands are

There is no menu bar. A command is offered where it applies, and its context menu has it too
(the keyboard's way to everything: Shift+F10).

| Where | Commands |
| --- | --- |
| Title bar | The log tree's button; the search box and its options; and the app's own, Help and Settings, in the RightHeader beside the caption buttons (Main::fit_caption_padding works around the TitleBar control leaving too wide a gap before them above 100% scaling). |
| Tree rows | Buttons for what a folder is for (`Node::actions`): connect to another computer and back, create and import a custom view, open a saved log, create a subscription. A row button is disabled when its command can't be used (`NodeAction::enabled`): create a subscription follows the Subscriptions page's Create button (`subscriptions::can_create`). |
| Toolbar | On the open log or view: Refresh, Live Updates, Filter and Clear Filter, Save, Properties, and under More (`Main::show_more_menu`) the rest: custom view commands, Clear Log, Attach Task, Add/Remove Columns, Restart as Administrator. |
| Preview pane | On the event shown, in a CommandBar beside the tabs: Ask Copilot, Copy, the quick filters (`fill_event_filter_menu`, as the menu opens), Event Properties, and in its "…" menu what has no button (`fill_event_bar`): Copy As other formats, Save Selected Events, Attach Task. The bar moves buttons into "…" itself when the row has no room (a narrow pane, longer translations, larger text), so the event's title keeps the header's width. A link in the pane searches the web. The event list's context menu has every one of these. A menu does not repeat a button or link beside it. The Event Properties dialog keeps Copy and Ask Copilot: the others change the list under it or open another dialog. |
| Settings | What the View menu had: theme, panes, status bar, which logs the tree lists, how times are written. `ViewState` and a few cells of `Main` hold them; the dialog's switches are bound both ways to a row, and `apply_setting` applies an entry when it changes. |
| Help | Search and Shortcuts, Command Line and About as tabs of one dialog (F1). |

The tree's row buttons are in the row template, where code cannot attach a Click handler: the
tree's Tapped handler finds which part of a row was tapped (`xaml::ancestor_name`).

Menus are built with the helpers in `commands::menus` (`menu`, `add`, `text_item`,
`text_toggle`, `show_under`), which the Filter dialog's Sources menu uses too.

### Text

No user-visible text is written in code or markup. `ui/Strings/en-US/Resources.resw` is the
source; `tr!("key")`, `tr!("key", name = value)` and `trn!("key", count)` read it, and the
build embeds every language folder. `strings.rs` documents the rules (named values, plural
forms, no sentences built from fragments). Tests check that every key used exists. Numbers
and sizes are written with `strings::number` and `strings::size`.

### Accessibility

Names, help text and heading levels are attributes in the markup. Names that change, and
announcements for screen readers, go through `a11y`. `Main::set_status` shows text in the
status bar and announces it; `Main::announce` only announces. The rule: when something
changes away from the keyboard focus, say so.

The projection has no `Microsoft.UI.Xaml.Automation` namespace, so `a11y` calls the few
statics it needs through their vtables (IIDs and slots from Microsoft.UI.Xaml.winmd).

## Packaging

`ui/packaging/package.ps1` builds the release executable and lays out a self-contained MSIX
package: the Windows App SDK runtime files are copied into the package, their activatable
classes are added to the package manifest, and their resource indexes are merged into the
package's `resources.pri`. By default that is a Dev package for this PC, registered from its
folder (`-Register`); `-Store` builds both architectures with the Store identity and bundles
them. Run from a build folder the app uses the installed runtime instead
(`main.rs` checks `platform::is_packaged`). `docs/BUILDING.md` has the details.

## Decisions worth knowing

- **MSVC toolchain, hybrid CRT.** The app is built with Rust's MSVC toolchain
  (`rust-toolchain.toml`) for two targets, `x86_64-pc-windows-msvc` and
  `aarch64-pc-windows-msvc` (the package has both), with the linker and `rc.exe` (the
  resources) from Visual Studio and the Windows SDK. The Visual C++
  runtime is linked in statically and the Universal C Runtime stays a DLL
  (`.cargo/config.toml`), so the package needs no Visual C++ Redistributable.
- **No native Find dialog.** The search box in the title bar is the Find (Ctrl+F, F3, Enter for next).
- **Standard dialogs where Windows has them** (Open/Save, Select Computer, credentials);
  ContentDialogs for the app's own.
- **Own icon.** Drawn by `ui/packaging/make-assets.ps1` (the title bar and About show the
  same drawings, which are part of the executable: `window::icon_image`); nothing of Microsoft's is shipped
  except the Windows App SDK runtime in the package, under its own license.
- **Settings in a file in the app's data folder** (`ui/src/settings.rs`), as Microsoft recommends
  for packaged apps: `settings.ini` in the package's LocalState folder (kept across updates,
  removed with the app), or `%LOCALAPPDATA%\BetterEventViewer` for a build run from `target`.
  Not the registry: a packaged app's HKCU writes go to a private copy whose reads blend with the
  real HKCU, so settings written outside the package leak in. Settings from the registry key of
  earlier versions are imported once.
