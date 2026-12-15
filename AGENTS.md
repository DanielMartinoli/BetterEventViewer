# Working on BetterEventViewer

For anyone changing this code, human or agent. Read `docs/ARCHITECTURE.md` first for how the
code is organised; this file is how to work in it without breaking things.

## Commands

The build uses the MSVC Rust toolchain (rustup installs it from `rust-toolchain.toml`) and
Visual Studio's C++ build tools with a Windows 11 SDK, which Rust and `ui/build.rs` find
themselves: plain `cargo` works in any shell. `build.ps1` also checks the tools are installed.

| Task | Command |
| --- | --- |
| Build (debug) | `.\build.ps1` or `cargo build` |
| Build and run release | `.\build.ps1 -Release -Run` |
| Everything a change must pass | `.\build.ps1 -Check` (format check, clippy with warnings as errors, all tests) |
| The tests that drive the app, in Windows Sandbox | `.\tools\tests\run-tests.ps1 -Sandbox` (`-Only visual-dns, tree-*` for some) |
| Tests only | `cargo test --workspace` |
| Format | `cargo fmt --all` |
| Dev package, installed on this PC | `ui\packaging\package.ps1 -Register` (or `Build-Package.cmd -Register`): this PC's architecture, no tests, no bundle |
| Store release bundle | `ui\packaging\package.ps1 -Store`: only for a Store release (see `docs/STORE.md`) |
| Visual Studio | `BetterEventViewer.sln`: Build runs cargo, F5 debugs the app (see `docs/BUILDING.md`) |

Output is in `target\` at the repository root. Tests need no administrator rights; the
engine tests read this computer's event logs.

## Before you call a change done

1. `.\build.ps1 -Check` passes.
2. If it touches the UI, run the app and look at it. Use `tools\ui-test` (below); do not
   rely on the code compiling. Run the tests that drive what it changed, in Windows Sandbox:
   `tools\tests\run-tests.ps1 -Sandbox -Only <tests>` (`tools/README.md` says which test
   covers what; with no `-Only`, all of them). Check the log: `%TEMP%\BetterEventViewer.log` gets every
   panic, unhandled exception, XAML parse error (with the markup) and missing string.
3. If it adds or changes text, run with `/lang:qps-ploc` and look for plain English (text
   that is not in the string table) and for text cut off before its closing `]`.
4. If it touches packaging, run `ui\packaging\package.ps1 -Register` (Developer Mode on) and
   start the installed app ("BetterEventViewer Dev" in Start). If it changes what goes into the
   package, also build the Store bundle (`-Store -SkipTests`) and look at its manifest.

## Testing the UI

`tools\ui-test\UiTest.psm1` starts an instance and drives it from a script:

```powershell
Import-Module .\tools\ui-test\UiTest.psm1
Start-TestApp -AppArgs '/c:System'          # starts target\debug\BetterEventViewer.exe
Get-UiTree -Under List -Depth 2             # what a screen reader is told
Get-AppScreenshot -Out target\shot.png      # a picture of the window, even when covered
Invoke-UiElement -Id FilterButton           # press a button by its x:Name
Set-UiValue -Id SearchBox -Value 'error'    # type into a text box
Send-AppKey -Vk 0x75 -Times 3               # F6 three times
Stop-TestApp
```

Rules:

- **Never act on "the BetterEventViewer process".** There may be another copy running that
  someone is using. Every function works on the instance `Start-TestApp` started.
- A test instance keeps its settings in `settings-Test.ini` (`Start-TestApp -Settings`), not
  in the person's `settings.ini`; never start one with `-Settings ''`. `Stop-TestApp` exits
  without saving; close the window (WM_CLOSE) to test saving. Unit tests never read or write
  settings.
- Screen reader announcements are checked with `tools\uia-listen` (see `tools\README.md`).
- A right-to-left window (`/lang:qps-plocm`) is captured mirrored: pass `-Flip`.
- A check worth keeping becomes a test: a script of its own in `tools\tests\<suite>`, run in
  Windows Sandbox by `tools\tests\run-tests.ps1 -Sandbox` (see `tools/README.md`). Never run
  the `admin` tests, `tools\sandbox\sample-logs.ps1` or a script in `tools\sandbox\samples` on a
  real PC: they change its logs, tasks, services and accounts.

Not testable this way, so say so when it matters: anything behind a UAC prompt, Ctrl+click
and other combinations that read the real keyboard, a real contrast theme, the system text
size, a real screen reader.

## Conventions

**Text.** No user-visible text in code or markup. Add a key to
`ui/Strings/en-US/Resources.resw` and use `tr!`, `trn!` (counted text: `.one`/`.other`) or
`$(key)` in markup. Values are named (`{count}`); never join fragments into a sentence. Menu
texts mark their access key with `&`: keep them unique within a menu. The engine's own text
is in `core/src/text.rs` and must also be in the .resw (a test checks). Every entry has a
`<comment>` for the translator: where the text is shown, what its `{values}` are, and what must
stay as written (a test checks that none is missing).

**Accessibility.** Every control needs a name: visible text, or `AutomationProperties.Name`.
Icons use the `Glyph` style, which hides them from screen readers. State shown only by
colour or an icon also goes in a name or tooltip. When something changes away from the
focus, call `Main::announce` (or `set_status`). Everything must work from the keyboard;
context menus use `ContextRequested`, not `RightTapped`. Tabs are radio buttons in the `Tab`
style passed to `xaml::wire_tabs` (one tab stop, arrow keys select). Text beside a control
that is also the control's name is left out of the accessibility tree
(`AutomationProperties.AccessibilityView="Raw"`), or it is read twice. Text a dialog may have
to scroll goes in a ScrollViewer that is a tab stop, so the keyboard can scroll it.

**Layout.** Sizes are minimums (`MinWidth`, `MinHeight`), not fixed, so controls grow with
longer translations and with the system text size. Fixed widths that cannot be avoided are
multiplied by `Main::text_scale`. A dialog's content takes its width (and the height of
a scroll area) from `Dialogs::room`, which gives less in a small window: content wider than
the window is cut off.

**Markup.** Static markup goes in `ui/src/markup/`; text for attributes built with
`format!` goes through `xaml::esc`. A XAML mistake is a run-time error: it is logged with the
whole markup, so check the log.

**Styles.** How a thing looks is said once, in `ui/src/markup/app_resources.xaml`, and named
where it is used: `Hint` (small quiet text), `Section`, `ColumnHeading`, `Code`, `Glyph` /
`SmallGlyph` / `RowGlyph` (icons), `DenseList` with `DenseRow` (lists), `SideButton`, `Tile`, `Link` (a link flush with text).
Before writing `FontSize`, `Foreground` or a font on an element, look for the style that has
them; when the same attributes are wanted a third time, make one. A status's icon and colour
come from `xaml::status`; a dialog's error line is `{ERROR_ROW}`.

**Structure.** Behaviour is `impl Main` in the module for its subject (see the table in
`docs/ARCHITECTURE.md`); keep each file to one subject (one that passes about 800 lines usually holds two). Win32 goes in
`platform/`, never inline in UI code. New settings get a constant in `settings::key`.
The engine (`core/`) never depends on the app.

**Reuse.** Look for a helper before writing one: `xaml` (`find` from any element,
`visibility`, `text_of`/`set_text`, `checked`/`set_checked`), `strings` (`number`, `size`),
`commands::menus` (`menu`, `add`, `text_item`, `text_toggle`, `show_under`), `rt::slot` for
vtable calls, `evtcore::wevt` (`wz`, `from_wide`, `from_wide_ptr`, `buffer_call`,
`utf16_file`). Scripts dot-source `tools/build/msvc.ps1` (`Add-CargoToPath`, `Get-HostArch`,
`Assert-Msvc`).

**Errors.** `unwrap`/`expect` only for our own static markup and names (a failure is a bug in
this repository, found on first run). Anything that depends on the system, a file or the user
returns a `Result` and ends in a dialog or the status bar.

**Unsafe.** Only for Win32 and WinRT calls, kept in `platform/`, `a11y`, `rt`, `settings`,
`strings` and the engine (two more: `main` initialises WinRT and opts in to XAML's optional changes, `window` sets the resize cursor). Calls through a vtable (`rt::slot`) need the IID and slot from the metadata
(`tools\winmd-interface.ps1`), in a comment.

**Windows' own values and names.** Constants, structures, flags and error codes come from
`windows-sys` (or the `windows` subset), never re-declared as numbers: add the feature to the
crate's `Cargo.toml` if needed. Only what no crate has is declared, with where it comes from
(vtable slots, an interface IID). Names Windows already has are read from it, not translated
again: standard levels, opcodes and keywords, bug check names and exception texts are in
`evtcore::names` (message tables of wevtapi.dll, ntoskrnl.exe, ntdll.dll); an event's data
fields are read by the names in its publisher's template (`Session::event_fields`), not by
position.

**Dependencies.** Adding a crate needs an entry in `THIRD-PARTY-NOTICES.md` (a test checks)
and a license compatible with MIT.

## Traps

- The projection is a subset. Missing: the `Automation` namespace, `Border`, `SizeChanged`,
  `FlowDirection` setters, `InputSystemCursor`, `VisualTreeHelper`. Use markup, a Grid,
  `LayoutUpdated`, or a vtable call; check `~/.cargo/registry/src/*/winio-winui3-*/` for what exists.
- An attribute value starting with `{` is a markup extension to XAML; `xaml::esc` handles it.
- `IObservableMap` rows get their screen reader name from `AutomationProperties.Name` on
  the template's root element, which also needs `AccessibilityView="Raw"`.
- `cargo clippy --fix` once rewrote `1 as *const u16` (MAKEINTRESOURCE) to a dangling
  pointer with a different address. Read what automatic fixes change.
- PowerShell 5.1 runs the packaging scripts: no `??`, no ternary, and `$PSScriptRoot` is
  empty in parameter defaults.
- `EvtQueryTolerateQueryErrors` turns a log that cannot be read (Security without
  administrator rights) into an empty result, with no error. `query::open` uses it only for
  queries of several logs.
- Analytic and debug logs and trace files (.etl) cannot be read newest first:
  `EvtQueryReverseDirection` fails with "The request is not supported". `query::open` then
  reads them oldest first and sets `forward_only`; `query::load` hands them over newest
  first. Code that calls `open` itself gets them oldest first. They cannot be watched either,
  and a QueryList that names one cannot be watched at all: `subscribe::watch` leaves them
  out.
- Windows no longer reads .evt files (Windows XP and Server 2003): it recognizes them, then
  refuses them with "The request is not supported", even oldest first. BetterEventViewer
  does not offer them and refuses them itself (`open_log_file`), with a message that says why.
- Windows will not install an unsigned package that contains an app. Test packages with
  Developer Mode and `package.ps1 -Register`.
- The Dev package and the app from the Store are two packages with the same command,
  `BetterEventViewer`: with both installed, the command starts whichever Windows gave it to
  (Settings > Apps > Advanced app settings > App execution aliases). To start one for certain,
  use `%LOCALAPPDATA%\Microsoft\WindowsApps\<package family name>\BetterEventViewer.exe`, as
  `platform::restart_elevated` does.
- `package.ps1` builds a Dev package unless it is given `-Store`. Do not build the Store bundle
  to try a change: it compiles both architectures and takes about three times as long.
