# Features

Everything BetterEventViewer does, in detail. The [README](../README.md) has the short version.

Runs as the invoking user. The Security log, clearing logs and changing log settings need
administrator rights: **Restart as Administrator** in the toolbar's **More** (…) menu, or the button a log that needs
them shows.

## Everything Event Viewer does

Everything the built-in Event Viewer does for logs, with the same names and file formats:

- **Console tree**: Custom Views (Server Roles, Administrative Events, your views), Windows Logs, Applications
  and Services Logs (grouped by publisher as Event Viewer does), Saved Logs, Subscriptions. Record counts next to every log.
- **Event list** with Event Viewer's columns (Level, Date and Time, Source, Event ID, Task Category, Keywords, User,
  Op Code, Log, Computer, Process/Thread ID, Record ID, Correlation IDs) plus a **Message** column (not shown at
  first: the preview pane has the message). Add/remove
  columns (the toolbar's More menu or right-click the header), resize, sort by any column.
- **Preview pane** (to the right of the list, or below it) and **Event Properties** with General, Details (friendly view) and XML
  (syntax highlighted, with line numbers), previous/next and Copy. Copy produces Event Viewer's text format (fields plus event XML).
- **Small windows**: the level buttons drop their
  counts (their tooltips keep them), a log's tabs that do not fit go into a **More tabs** menu (the selected one stays, and
  so does the log's name), the title bar drops the app's name and the search box folds into a button beside the
  icon, as in Task Manager (Ctrl+F or a click opens it; it folds again when left empty), and the preview pane moves below the list when it would squeeze the list on the
  right (shorter, if the window is short; Settings greys out *Preview pane on the right* meanwhile, and says why), stepping aside only
  when there is no room below either (double-click an
  event for its properties; turning the pane on in Settings shows it anyway). A narrow preview pane lists the
  event's fields one to a line. The Overview wraps its tiles (two or one to a line) and stacks the rows of its
  tables. Dialogs take the width the window has. The window has a minimum size.
- **Filter Current Log** with every field of the original (Logged, levels, sources, Event IDs with ranges and
  exclusions, task category, keywords, user, computer) and an **XML** tab with *Edit query manually*.
  Filters are evaluated by the event log service (XPath/QueryList), like Event Viewer.
- **Custom views**: create, edit, delete, import and export. They are stored as Event Viewer stores them
  (`%ProgramData%\Microsoft\Event Viewer\Views`, shared with Event Viewer; or `%LOCALAPPDATA%\BetterEventViewer\Views`
  when that folder is not writable).
- **Save All / Selected Events As** `.evtx` (with display information archived), `.xml`, tab-delimited `.txt`,
  `.csv`, and `.json`.
- **Open Saved Log** (`.evtx`, `.etl`), **Clear Log** (with *Save and Clear*), **Log Properties**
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
- **The same command line as Event Viewer** (`eventvwr`): `[computer] [/c:<log>] [/l:<log file>] [/v:<view or query
  file>] [/f:<filter>] [/?]`. `/f:` filters the log from `/c:` or `/l:` with an XPath query, or on its own opens a
  QueryList; a log file path on its own opens the file.

Standard Windows dialogs are used where Event Viewer has an equivalent: Open/Save (`IFileDialog`) and Select
Computer (object picker). Find is the search box in the title bar rather than a dialog (Ctrl+F).

## Beyond Event Viewer

- **Fast**: the list streams in as the log is read (tens of thousands of events per second) and is fully virtual —
  rows are built only as they scroll into view. Messages are formatted in parallel in the background,
  newest first (a provider's events on as few threads as keep up, since each thread needs its own
  copy of the provider's metadata).
- **Instant search** in the title bar (Ctrl+F) over everything, including messages: `words`, `id:4624,4625`, `id:1000-1100`, `source:…`,
  `level:`, `user:`, `task:`, `log:`, `computer:`, `message:`, `keywords:`, `"exact phrase"`, and `-term` to exclude. `time:` takes a day, hour or minute in local time (`time:2026-11-11`, `time:2026-11-11T14:30`) or a range (`time:2026-11-11T14:25..2026-11-11T14:35`).
  Enter (or F3) steps through the results like Find Next, Shift+Enter (Shift+F3) goes back, and focus stays in
  the box. Its menu has Match case, Match whole word and recent searches; matches are highlighted in the preview.
- **Ask Copilot** (the ✨ button in the preview, or an event's context menu): sends the event to the Microsoft Copilot app
  (`ms-copilot:`), or to Copilot on the web when the app is not installed, and copies the question to the clipboard.
- **Visualisations**: some logs have a second tab beside their events that shows what the log is about, not one
  event after another. The tabs are in the toolbar's row beside the log's name, and the Events tab says how many events
  the list shows. Each visualisation is read from the open log (with its filter, for a time range of its own), follows the
  log as new events arrive, and leads back to the events: select a row or bar to see its event in the preview pane,
  press Enter to go to it in the list. The search box narrows the tab to what matches (the level chips are the
  event list's, and step aside).
  - **DNS lookups** (the DNS client log): every name looked up, with how many lookups failed and the slowest; a
    name opens to its lookups, and a lookup to what happened: the cache, each server asked and what it answered.
  - **Certificates** (CAPI2): every certificate Windows checked, with its failed checks and why.
  - **Scheduled tasks** (the Task Scheduler's history): every task with its runs, the ones that failed (also when
    Windows logs them as completed) and how long they took.
  - **Group Policy**: each time policy was applied, on a timeline for the computer and for users, with why it ran,
    which extension was slow and which failed.
  - **Device management** (a managed PC's device management log): every policy the management service set, with
    its value, who it is for and the ones Windows refused; the apps it installs (MSI, and MSIX commands that
    failed), with each step and why one failed; and the commands a CSP failed, with their URI. Policies and MSI apps
    are real events, from the MDM bridge and local management enrollment in Windows Sandbox.
  - **App packages** (the app deployment log): every MSIX and APPX package added, updated, registered for a user
    or removed, with who asked for it (device management, Windows Update, the Microsoft Store, a program) and
    why a deployment failed. This is where an app that Intune installs shows up.
  - **Device policy syncs** (a managed PC's device management log): each sync on a timeline, with its result.
    Made from the log's documented events; not yet tried on a managed PC.
  - **Start-up and shutdown** (Diagnostics-Performance, which needs administrator rights): how long each took, as
    charts, and what Windows blamed for the slow ones.
  - **Sign-ins and accounts** (the Security log, which needs administrator rights): who signed in and how, the
    accounts whose sign-ins failed with why and from where, lockouts, and what was done to accounts and groups.
    Tried on a sandbox's Security log, not yet on a domain's.
  - **AppLocker blocks** (AppLocker's four logs): the files and packages that were blocked, or only audited, with
    the rule and the account. Made from the log's documented events; not yet tried on a PC with AppLocker rules.
  - **Code Integrity blocks**: the files Windows refused to load, or would have under an enforced policy, with the
    process that loaded them, the signing level it required and the file's publisher.
  - **Windows Update** (its own log for checks and downloads, System for installations): every update with its
    installations, the ones that failed and the error, and the checks and downloads that failed.
  - **Wi-Fi connections** (WLAN AutoConfig): every network with its connection attempts and why they failed, each
    attempt's steps, and a timeline of the time spent on each network with why it ended.
  - **Wired network sign-ins** (Wired AutoConfig): each 802.1X sign-in per adapter, with its result, and when the
    cable was plugged in and pulled out. Made from the log's documented events; not yet tried on an 802.1X network.
  - **Services** (System): every service that crashed, failed to start, timed out or had its start type changed,
    with the error and what Windows did about it; and the services installed, with their program and account.
  - **App crashes** (Application): every app that crashed or stopped responding, with the module it crashed in,
    the exception code and, for .NET apps, the exception; and the modules apps crash in.
  - **Software installs** (Application): Windows Installer's products in a table for each operation: installs,
    removals, and changes, repairs and updates; each with its version, maker and result, the ones that failed or
    need a restart first.
  - **Restarts** (System): each time Windows ran, how long for and how it ended; the start-ups after an unexpected
    shutdown, with the bug check; and who or what asked for each shutdown, and why.
  - **Disks and hardware** (System): every disk, volume and controller with problems (retried and failed reads,
    bad blocks, resets, a disk that predicts it will fail, file system corruption) and hardware errors.
  - **Microsoft Defender**: every threat found and what was done about it, scans, updates that failed, and when
    protection was turned off or a setting changed. Made from the log's documented events.
  - **Remote Desktop** (Local Session Manager): every session on a timeline by account, with where from, how long
    and why it was disconnected; and each account's sessions.
  - **Remote Desktop connections** (Remote Connection Manager): who connected to this PC and from where, by address
    and by account, also when no session followed.
  - **Firewall**: every rule added, changed or deleted, with what it allows or blocks and the program that changed
    it; and the profile settings changed, such as the firewall turned off.
  - **PowerShell** (Windows PowerShell's log and PowerShell 7's): the script blocks PowerShell flagged as
    suspicious, every script run with its parts, errors, the commands run (with module logging on), and each
    PowerShell started (script block logging must be turned on to see scripts).
  - **Security changes** (the Security log, which needs administrator rights): the log cleared, audit policy
    changed (less auditing marked), services and scheduled tasks added, user rights given, by who made them.
  - **Devices** (Plug and Play): every device with a problem starting, with Device Manager's problem code, the
    drivers installed and devices removed.
  - **Printing** (the print spooler's logs): every printer with its failures and the pages printed, drivers and
    plug-ins that failed, and the documents printed (when the Operational log is on).
  - **Windows LAPS**: each time it processed its policy, why and how it ended, and each password change, with
    whether it was saved to Active Directory or Microsoft Entra ID. Made from the log's documented events.
  - **BitLocker**: every drive with what BitLocker did to it, how it's encrypted and whether its recovery key was
    saved; and automatic encryption that failed, and why. Made from the log's documented events.
  - **Microsoft Entra**: sign-in and token errors, grouped by error, with Entra ID's own code (AADSTS…) and
    message. Made from the log's documented events; not yet tried on a joined PC.
  - **Network addresses** (the DHCP clients, IPv4 and IPv6): every network adapter that couldn't get or keep an
    address, with why; on either client's log, or a view of both. Made from the logs' documented events.
  - **File shares** (the SMB client's logs): every file server with names that didn't resolve, connections and
    shares that dropped, requests with no answer, and sign-ins refused.
  - **Time sync** (System): every time source with whether Windows could reach it, Windows Time's problems, and
    each time the clock was changed, from what to what and by which program.
  - **BITS transfers** (the Background Intelligent Transfer Service): every job by name, with the program that
    made it, its owner, how many times it ran and failed and its last result, opening to each run and each try at a
    file; and the servers files came from, with the tries that failed. Windows' errors for a server that can't be
    reached have their text.
- **Level chips** with live counts: click to show one level, Ctrl+click to combine.
- **Live updates**: new events appear at the top as they are logged (a pull subscription per view). The status bar says
  how many have come in, and when a log is still loading or reading its messages.
- **Quick filters** from any event: only this Event ID, only this source, hide this Event ID.
- **Events around this time**: everything within ±5 minutes, in the current log, or in a view of all the Windows logs (Application, System, Setup, and Security when running as administrator) with the event's own log. Both put the range in the search box as a `time:` term: widen it, narrow it or add other terms.
- **Find a log** box over all ~1,300 channels (Ctrl+L, or just start typing in the tree: the typing goes into the box,
  first letter included; Down or Enter opens the first match, Esc clears it and goes back to the tree); hide empty
  logs; remembers filters per log, layout, columns and the last log opened.
- **Windows 11 look**: the standard title bar with the search box in it and a button for the log tree, InfoBar
  notices (a log that needs administrator rights has the button to restart with them), Mica, the WinUI type sizes.
- **No menu bar**: every command is where it applies. The tree's rows have buttons for what their folder is for
  (connect to another computer or go back to this one, create or import a custom view, open a saved log, create a
  subscription). The toolbar has the open log's commands, the rest of them under More (…). Help and Settings are in the title bar, beside the window's buttons.
  The preview pane has the event's beside its tabs: Ask Copilot, Copy, the quick filters, Event Properties, and in
  the "…" menu the rest (Copy As other formats, Save Selected Events, Attach Task), along with the buttons a narrow
  pane has no room for. Every context menu (log, event, column header) still has its commands, for the keyboard too.
- **Settings** (the gear): theme, which panes and the status bar show, analytic and debug logs, hiding empty logs,
  milliseconds and UTC. Each applies at once. **Help** (F1) has Search and Shortcuts (with what visualisations are and their keys), Command Line and About.
- Show milliseconds, show times in UTC, relative times in the preview; light/dark/system theme on Mica; compact
  desktop density; keyboard first (F5, Ctrl+F, F3, Ctrl+L, Ctrl+B, Ctrl+Shift+F, Ctrl+S, Ctrl+O, Enter, Ctrl+C).

## Accessibility

- **Keyboard**: everything the mouse does. F6 / Shift+F6 move between the log tree, the content, the preview and
  the search box. In the tree, Right and Left (or the numpad's + and -) expand and collapse a folder, the numpad's *
  expands every folder in it, and typing a letter, digit or other character finds a log (Space, Enter and the
  shortcuts stay with the tree). Shift+F10 or the Menu key opens the context menu of the
  selected log, event or column header. The pane splitters take focus and move with the arrow keys; Ctrl+Left /
  Ctrl+Right resize the focused column. Tabs (the event details, Filter, Help) are one tab stop each: Left and Right switch tabs. A dialog's long text scrolls with the arrow keys. In a visualisation, Right opens a row and Left closes it, as in the tree; a timeline or chart is one tab stop, with the arrow keys, Home and End between its bars; Enter goes to the row's or bar's event.
- **Screen readers**: every control has a name; icons are hidden from the accessibility tree. A visualisation's rows read as their status and cells, and whether they are open; its bars as what, when, how long and how it went, and every bar's row is also in a table. An event row reads as
  its level, time, source, event ID, task and message. Tree rows say their event count and whether a folder is
  expanded; column headers say how the list is sorted. What changes away from the focus is announced (UI
  Automation notifications): a log finishing loading, how many events a search leaves, the result Find Next
  selected, sort order, live updates, errors in a dialog.
- **Not colour alone**: every level has its own icon shape; errors in dialogs have an icon; option and sort
  indicators are also in names and tooltips.
- **Contrast**: text and the search highlight meet WCAG AA in the light and dark themes. In a contrast theme the
  app uses only the system's colours and outlines the selected row.
- **Text size**: row heights and fixed column widths follow *Settings > Accessibility > Text size*;
  controls have minimum rather than fixed sizes.
- **Pointer targets**: nothing that is pressed is smaller than 24 by 24 (WCAG 2.2).

Checked with UI Automation (names, focus order, announcements), and by a test that audits the accessibility
tree of each window, menu and dialog. Not yet checked with a real contrast theme or a
larger system text size, which cannot be switched for one app.
