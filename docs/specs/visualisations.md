# Visualisations: a spec for review

Status: **built** (all three steps), for version 1.1. The sections up to "How it is built" are the design as it was written; [Steps](#steps) says what was built and how it differs, and `docs/VISUALISATIONS.md` is the reference for the format as it is.

## Summary

A *visualisation* is another way to look at one log: a grouped table, a timeline, a chart. Each
one is defined in a small XML file (a *definition*) that says which log it is for, which events
and values to read, how to turn them into rows, and what to show. The app reads the definition
and draws it; a definition contains no code and no XAML.

A log that has a visualisation gets a tab for it beside its event list.

Definitions are part of the app: they are written in this repository and ship inside the
executable. People using the app never see or edit them. They are written to be read and
maintained by the people and agents who work on the app.

## Decisions so far

| Decided | |
| --- | --- |
| Who writes definitions | We do. They ship with the app and are not user-facing. They must be human-readable and maintainable. |
| Format | XML. |
| Text | Each definition has its own .resw in each language folder (`ui/Strings/<language>/Visualisations/`), read by the app's string loader; keys are local to the definition, then the app's table. Not a separate format: see [Where the text is](#where-the-text-is). |
| DNS lookups | Grouped by domain name, not drawn as lanes: every event in that log is Information, so its levels tell nothing, and the name is what you troubleshoot by. Three levels: a name opens to its lookups, a lookup to what happened during it (the cache, each server asked and its answer). |
| Device management samples | There is no enrolled device to take a log from. Sample events are generated in Windows Sandbox, under the provider's own identity; that works (see Testing). |
| First cases | Six: DNS lookups, certificates, scheduled tasks, device policy syncs, Group Policy, boot performance. The last three were added on 2026-12-07; their event IDs and fields are read from the providers' manifests, and their real order is checked when their samples are made. |
| The Overview | A future goal: it moves to this engine after 1.1, not in it. |

## Goals

- One engine, many logs: adding a visualisation for a log means writing a definition, not Rust.
- Cover the six first cases (below) without special cases in the engine.
- The same look, keyboard use, screen reader support and theming as the rest of the app, for
  every definition, because the app draws everything.
- A definition reads top to bottom as a description of the visualisation, so the next person
  can change one without reading the engine.
- Fast enough to open like a log does: content within about a second for a typical log.

## Not in scope

- Definitions written or imported by the app's users.
- Scripting, regular expressions over messages, or XAML in definitions.
- Joining events across logs.
- Zooming and panning a timeline, and live updates of a visualisation, in the first version.
- The level chips filtering a visualisation (Filter Current Log does, and the search box:
  see "As built").
- The Overview (a future goal, below).
- The on-device AI experiment. This feature uses no model.

## What you see

When the open log has one or more visualisations, it gets tabs, in the toolbar's row after the
log's name. The Events tab carries the count of events the list shows ("15,809", or "56 of
15,809" when a search or the level chips leave some out), which a log without tabs has beside
its name. "Filtered" stays beside the tabs, as it goes for the visualisations too; what the view
is doing (loading, reading messages, new events) is in the status bar, for every log. Logs with
no visualisations look as they always have.

```
  ⟳ ▶ ⧩ …   Microsoft-Windows-DNS-Client/Operational   [ Events 1,204 ]  [ DNS lookups ]
┌ Content ────────────────────────────────────────────────────┐
│                                                  Last hour ▾ │
│  Names 212       Lookups 1,204       Failed 37               │
│                                                              │
│    Name                 Lookups  Failed  Slowest  Last       │
│  ˅ intranet.example          14      14     3 ms  14:02:09   │
│    ˅ 14:02:09  A      Name error      3 ms                   │
│          14:02:09.101  Not in the cache                      │
│          14:02:09.102  Sent to server   192.0.2.53           │
│          14:02:09.104  Server answered  192.0.2.53  No name  │
│    › 14:01:51  AAAA   Name error      2 ms                   │
│  › example.com               96       0    41 ms  14:02:11   │
│  › update.example.net        22       1   812 ms  13:58:40   │
└─────────────────────────────────────────────────────────────┘
```

- **Tabs.** *Events* is first and is the list as it is now. Each visualisation's tab carries the
  definition's name. Tabs are the app's existing tab style (`xaml::wire_tabs`): one tab stop,
  arrow keys to switch.
- **Narrow windows.** The log's name keeps its place. Tabs that do not fit go into the menu of a
  **More tabs** button after the others, as NavigationView's do: the selected tab always stays in
  the row, and choosing one from the menu brings it there. The arrow keys still go through every
  tab. Before the tabs go, the level chips drop their counts; only when the selected tab alone
  does not fit beside it is the name cut short (`header.rs`).
- **Range.** A visualisation reads a span of time: the definition gives the default (such as the
  last hour), and a control on the tab changes it (last hour, 24 hours, 7 days, everything).
- **Filter.** A visualisation reads the log through the filter set with Filter Current Log, so
  filtering the log filters the visualisation. It also works for saved logs, custom views and
  other computers, because it reads whatever the Events tab reads.
- **Selection.** Selecting a row, bar or mark shows its event in the preview pane. Enter (or a
  double-click) switches to *Events* with that event selected (`Main::reveal_event`).
- **Refresh.** F5 reads again. The tab says when it was read.

## The definition

One XML file per visualisation, in `ui/src/visuals/`. XML because the engine already has a
reader for it (no new dependency), custom views and queries are XML already, and event data is
XML, so paths into an event read naturally.

A complete example, the DNS lookups case:

```xml
<Visualisation name="$(name)">
  <AppliesTo channel="Microsoft-Windows-DNS-Client/Operational" />

  <!-- Which events to read, and how far back by default.
       The app that asks logs 3006 (a query is called) and 3008 (it completed, with its
       status and results). In between, the DNS Client service logs, for the same name and
       with the app's process ID as ClientPID: 3009 a network query starts, 3016/3018 the
       cache is asked and answers, 3019 the query goes on the wire, 3010 it is sent to a
       server, 3011 that server answers, 3020 the wire query's result. 1016 (name not
       found), 1017 (no records of that type) and 1024 (an answer that didn't match, so the
       server is asked again) come just before the 3011 they explain. -->
  <Events ids="1016,1017,1024,3006,3008-3011,3016,3018-3020" last="1h" />

  <!-- Named values. "data" is a field of the event's own data, by its template name;
       several names mean the first of them the event has. -->
  <Field name="Name" data="QueryName" />
  <Field name="Type" data="QueryType">
    <Value is="1" text="A" />
    <Value is="28" text="AAAA" />
    <Value is="5" text="CNAME" />
    <Value is="65" text="HTTPS" />
  </Field>
  <Field name="Status" data="QueryStatus, ResponseStatus, Status" as="win32">
    <Value is="0" tone="good" />
    <!-- Not in the cache (3018): the servers are asked next. -->
    <Value is="9701" tone="info" />
    <!-- The name exists but has no records of that type: normal for AAAA. -->
    <Value is="9501" tone="info" />
    <!-- .NET asks first with options the call refuses, then asks again. -->
    <Value is="87" tone="info" />
    <Otherwise tone="bad" />
  </Field>
  <Field name="Results" data="QueryResults" />
  <Field name="Server" data="DnsServerIpAddress, DNSServerAddress" />
  <!-- The app that asked: the service's events name it ClientPID, the app's own events
       are logged by it. -->
  <Field name="App" data="ClientPID" of="ProcessID" />
  <!-- What each event is, in words: a name for its event ID. -->
  <Field name="Step" of="EventID">
    <Value is="3016" text="$(step.cache.asked)" />
    <Value is="3018" text="$(step.cache.answered)" />
    <Value is="3009" text="$(step.network)" />
    <Value is="3010" text="$(step.sent)" />
    <Value is="3011" text="$(step.answered)" />
    <Value is="3019" text="$(step.wire.asked)" />
    <Value is="3020" text="$(step.wire.answered)" />
    <Value is="1016" text="$(step.notfound)" />
    <Value is="1017" text="$(step.notype)" />
    <Value is="1024" text="$(step.mismatch)" />
  </Field>

  <!-- A lookup starts with 3006 and ends with the 3008 for the same name, type and app.
       The other events for that name and app in between are what happened during it (by
       name, not type: one lookup can have the service ask for both A and AAAA). -->
  <Spans name="Lookups" start="3006" end="3008" key="Name, Type, App" include="Name, App" tone="Status" />

  <!-- The lookups for one name, with what you would ask about it. -->
  <Groups name="Names" of="Lookups" by="Name">
    <Count name="Lookups" />
    <Count name="Failed" tone="bad" />
    <Max name="Slowest" field="Duration" />
    <Last name="LastSeen" field="Start" />
  </Groups>

  <Page>
    <Tiles>
      <Tile label="$(names)" icon="globe" count="Names" />
      <Tile label="$(lookups)" icon="search" count="Lookups" />
      <Tile label="$(failed)" count="Lookups" tone="bad" />
    </Tiles>
    <!-- Lookups over time, the failed ones in their own colour: when it went wrong. -->
    <Chart of="Lookups" title="$(chart.lookups)" />
    <!-- Names with failures first, then the busiest. -->
    <Table of="Names" sort="Failed desc, Lookups desc">
      <Column field="Name" label="$(col.name)" />
      <Column field="Lookups" label="$(lookups)" />
      <Column field="Failed" label="$(failed)" />
      <Column field="Slowest" label="$(col.slowest)" />
      <Column field="LastSeen" label="$(col.last)" />
      <!-- A name opens to its lookups, newest first. -->
      <Row sort="Start desc">
        <Column field="Start" />
        <Column field="Type" />
        <Column field="Status" />
        <Column field="Duration" />
        <Column field="Results" />
        <!-- A lookup opens to what happened during it, in order. -->
        <Row>
          <Column field="Time" />
          <Column field="Step" />
          <Column field="Server" />
          <Column field="Status" />
        </Row>
      </Row>
    </Table>
  </Page>
</Visualisation>
```

Text a person reads (`name`, `label`, `text`) is a string key, `$(key)`, as in the app's own
markup, so it is translated. Each definition has its own string file in each language, and its
keys are local to it (see [Where the text is](#where-the-text-is)). Comments carry the
explanation a maintainer needs, as in the example.

A definition has three parts: what to read, how to make rows, what to show.

### 1. What to read

| Element | Meaning |
| --- | --- |
| `AppliesTo channel="…"` | The log this is for. Several are allowed, and a name may end in `*`. A saved log or custom view gets the tab when all its events come from those logs. |
| `Events ids="…" providers="…" levels="…" last="…" max="…"` | Which events are used. `ids` has the Filter dialog's syntax (`3006,3008`, `200-230`, `-213`), read by the same code (`filter::parse_ids`). `last` is the default range. `max` caps how many events are read (newest first), with a default cap when left out. |
| `Field name="…"` | A named value of an event (below). |

Every event already has its system values as fields without declaring them: `Time`, `EventID`,
`Level`, `Provider`, `Log`, `Computer`, `User`, `ProcessID`, `ThreadID`, `ActivityID`, `Task`,
`Opcode`, `Keywords`.

A `Field` reads one more value:

- `data="QueryName"`: a field of the event's data, by the name its publisher gives it. Several
  names (`data="QueryStatus, ResponseStatus"`) mean the first of them the event has, for a
  value that different events of a log call different things.
- `of="EventID"`: another field's value under a new name, usually to give its values names
  (what each event ID means, in words). A field may have both: `data="ClientPID"
  of="ProcessID"` reads the data field, and the other field when the event has none of
  those names.
- `path="UserData/*/Certificate/@subjectName"`: a path into the event's XML, for events whose
  data is nested (CAPI2). Paths are element names separated by `/`, `*` for any one element, and
  `@name` for an attribute at the end. Nothing else of XPath. When several elements match,
  the first is used.
- `ids="208"`: only for those events. Needed where a publisher reuses a field name with a
  different meaning per event (device management calls everything `Message1`, `HRESULT`…).
- `as="…"`: what the value is, so it is written and sorted properly: `text` (the default),
  `number`, `hex`, `time`, `duration`, `size`, `win32`, `hresult`, `ntstatus`, `sid`, `guid`.
  Codes are read in decimal or hexadecimal, with or without `0x` (CAPI2 writes `80092013`).
  Error codes are shown with Windows' own text for them, read from Windows as the app already
  does for exception and bug check codes (`evtcore::names`); a SID is shown as its account.
- `Value is="…" text="…" tone="…"` and `Otherwise`: names for particular values, and their
  *tone*.

**Tone** is the one notion of status: `good`, `info`, `warning`, `bad`, `critical`. A row's tone
comes from a field (`tone="Status"`), or from the event's level when none is named. Tone picks
the icon and colour (the same icons and theme brushes the event list uses for levels), so
status is never shown by colour alone, and "how many failed" is a count of rows by tone with no
expression to write. It is what makes a log of nothing but Information events readable.

### 2. Rows

Visual elements show *row sets*. `events` (one row per event read) always exists. Two elements
make others, and one can build on the other (DNS: lookups, then names).

**`Spans`** pairs a start event with an end event into one row with `Start`, `End` and
`Duration`.

- `start`, `end`: event IDs.
- `key`: the fields that must be equal in both. With no key, an end closes the open start
  before it (device syncs: one at a time).
- A span's other fields come from its end event, else its start event.
- A start with no end becomes an unfinished span. Whether that is a problem is the log's to
  say: `unfinished="warning"` gives it that tone (as built: at first every unfinished span
  was a warning, a judgement that belonged in the definition). An end with no start is
  dropped.
- `include`: which events between a span's start and end become its detail rows. `all` is
  every event read (what happened during a sync); a field list (`include="Name"`) is those
  with the span's own values of those fields (the other events for the same name).

**`Groups`** gathers the rows of another set that share a value (`by`), with totals: `Count`
(optionally of one tone), `First`, `Last`, `Min`, `Max`, `Sum`, `Distinct`. A group keeps its
rows, so a table of groups can be opened to them.

Details the engine settled (the reference page has them all): a `Row` may take `sort`, as a
table does; `Value is` may list several values; a row with no value for a group's `by` is
in no group; a count "of tone bad" counts rows of that tone or worse; `as="duration"` reads
a number of milliseconds.

Row sets, tables and tiles may take `where="Status != 0"`. That is the whole expression
language: a field, one of `=  !=  <  <=  >  >=  contains`, a value, joined with `and`. It is kept
this small on purpose.

### 3. What to show

A `Page` lays its elements out top to bottom. The app chooses sizes, wrapping and the narrow
layout (as the Overview does today: tiles wrap, table rows stack).

| Element | Shows |
| --- | --- |
| `Section label="…"` | A heading. |
| `Tiles` / `Tile` | Numbers with labels: a count of a row set (optionally of one tone), or a distinct count. Each has an icon: a picture of what it counts (`icon="…"`), or its tone's mark. |
| `Table of="…"` / `Column` | Rows with columns, sortable, virtual like the event list. A `Row` inside it makes each row open to its detail rows (a group's members, a span's events), drawn with that `Row`'s columns. A `Row` may hold another, for a third level. |
| `Timeline of="…" lane="…" label="…"` | Spans as bars (and single events as marks) on a time axis, one lane per value of `lane`, with a cap on lanes. |
| `Chart of="…"` | Rows counted over time, as bars, each bar split by tone. The app picks the bar width from the range. |
| `Text` | A line of explanation. |

## The first cases

Six, in three steps: DNS lookups, certificates and scheduled tasks need tables only; device
policy syncs and Group Policy need the timeline; boot performance needs the chart.

**DNS lookups** (`Microsoft-Windows-DNS-Client/Operational`): the example above. One row per
name, failures first. A name opens to its lookups, and a lookup to what happened during it:
whether the cache had it, each server asked and what it answered. That answers "which server
gave the wrong answer" without leaving the tab.

The event order in the example is read from a log made in Windows Sandbox (step 0). What it
showed:

- Every event is Information, failures included.
- The app's own events (3006, 3008) and the service's (everything between) have different
  process IDs; the service's carry the app's as `ClientPID`. That tells apart two apps looking
  up the same name at once, hence the `App` field.
- One 3006 can lead the service to ask for both A and AAAA (.NET does), so a lookup's events
  are matched by name, not type.
- A status other than 0 is not always a failure: 9701 is "not in the cache", 9501 "no records
  of that type", and .NET's first try is refused with 87 and then made again.
- A step can fail and the lookup still succeed: an answer that didn't match (1024, then 3011
  with 9502) is followed by the server being asked again.
- An answer from the cache is a 3018 with status 0 and the addresses, and no network events
  (3019, 3010, 3011, 3020): 3006, 3009, 3016, 3018, 3008. The definition handles it as it is.
  When an app asks for both types, each is checked on its own: A can come from the cache
  while AAAA is not there (9701).
- The sandbox's own DNS server gives every answer a time to live of 0, so Windows keeps
  nothing and a second lookup asks again. The sample script gets its two cache answers
  another way: a name in the hosts file (Windows keeps those in the cache), and a public
  server (1.1.1.1) for one name asked twice.

**Device policy syncs** (`Microsoft-Windows-DeviceManagement-Enterprise-Diagnostics-Provider`):

```xml
<AppliesTo channel="Microsoft-Windows-DeviceManagement-Enterprise-Diagnostics-Provider/Admin" />
<AppliesTo channel="Microsoft-Windows-DeviceManagement-Enterprise-Diagnostics-Provider/Sync" />
<Events last="7d" />
<Field name="Server" data="Message2" ids="208" />
<Field name="Result" data="HRESULT" ids="209" as="hresult">
  <Value is="0" tone="good" /> <Otherwise tone="bad" />
</Field>
<!-- 208: a session started. 209: it ended, with its status. -->
<Spans name="Sessions" start="208" end="209" include="all" tone="Result" />
<Page>
  <Tiles> … syncs, failed … </Tiles>
  <Timeline of="Sessions" label="Server" />
  <Table of="Sessions"> … <Row> … </Row> </Table>
</Page>
```

On this PC's Windows build 208 and 209 are declared for the `/Sync` log; on released
Windows 11 they are in `/Admin` (from memory, not checked), hence two `AppliesTo`.

The sample log is generated (step 0): a script in Windows Sandbox writes sync events under the
provider's own identity, as its manifest declares them, and Windows formats them with the real
templates and levels. It shows what a definition reads, not how a real sync behaves: which
events a real session logs, and in what order, stays untested until someone with a managed
device tries it. What it showed:

- 208 holds the session's number (`UInt1`, "SessionID") and 209 does not, so sessions can't
  be keyed: an end closes the open start before it, as the example does.
- Windows writes 209's status badly ("Unknown Win32 Error code: 0x80072ee7": an HRESULT
  declared as a Win32 error). `as="hresult"` names it properly.

**Certificates** (`Microsoft-Windows-CAPI2/Operational`): fields by `path` (the subject, the
certificate's file reference as its identity, the result, the process), then `Groups` by
certificate with counts of events and errors, and a table of certificates that opens to each
one's events.

```xml
<AppliesTo channel="Microsoft-Windows-CAPI2/Operational" />
<!-- 11: a chain was built. 30: it was checked against a policy (SSL, Authenticode…).
     41: revocation was checked. Each follows a start event (10, 40) without a result. -->
<Events ids="11,30,41" last="1h" />
<Field name="Subject" path="UserData/*/Certificate/@subjectName" />
<!-- The certificate's SHA-1 thumbprint as a file name: what tells two certificates apart. -->
<Field name="Certificate" path="UserData/*/Certificate/@fileRef" />
<Field name="Result" path="UserData/*/Result/@value" as="hresult">
  <Value is="0" tone="good" /> <Otherwise tone="bad" />
</Field>
<Field name="Process" path="UserData/*/EventAuxInfo/@ProcessName" />
<!-- The events of one operation share this. -->
<Field name="Operation" path="UserData/*/CorrelationAuxInfo/@TaskId" />
<Groups name="Certificates" of="events" by="Certificate"> … </Groups>
```

The paths are checked against a log made in Windows Sandbox (step 0: a web site, a signed file
and a certificate nothing trusts). What it showed:

- Each event's data is one element under `UserData`, named for what was done
  (`CertGetCertificateChain`, `CertVerifyRevocation`…), so paths start `UserData/*/`.
- The certificate is a direct child of that element, with `subjectName` and `fileRef`; the
  chain's other certificates are deeper (`CertificateChain/ChainElement/Certificate`), so the
  paths above read the certificate the operation was about.
- `Result/@value` is 0, or hexadecimal without `0x` with Windows' text for it as the element's
  text. Failed operations are logged as Error.
- 90 (`X509Objects`) lists several certificates in one event, and is left out.
- The log is busy: over 400 events for those three checks, about 2.3 KB each.

**Scheduled tasks** (`Microsoft-Windows-TaskScheduler/Operational`, `ui/src/visuals/tasks.xml`):
one row per task, failures first, opening to its runs, and a run to its actions.

Checked against tasks run in Windows Sandbox (one that works, one whose action returns an
error, one whose program is missing, one that takes a while). What that showed:

- A run is 100 (started) to 102 (finished) with the same run ID, its actions (200, then 201 or
  202) in between. The run ID is `InstanceId` in 100 and 102 and `TaskInstanceId` in the
  action events, hence a field with both names.
- **An action that returns an error is still "completed"**: 201, at level Information, then
  102 as usual. Only `ResultCode` says it failed. So the run's tone comes from that value,
  not from levels, and a span reads a field from its detail events when its start and end
  have none (an addition to `Spans`).
- A task whose program is missing logs 203 (the action could not be launched) and 101 (the
  task failed to start), and no 100. 101 has no run ID. It is shown as a run that never
  started: `start="100,101"`, and a start with no end that is itself a failure is `bad`,
  not just unfinished (another addition).
- 325 (a launch was queued) is logged at Warning for every run started by hand: left out.
- The log is off on some PCs (Task Scheduler's "Enable All Tasks History").
- The field can't be called `Task`: that is already every event's task category.

**Group Policy** (`Microsoft-Windows-GroupPolicy/Operational`, `group-policy.xml`): each time
policy was applied, as a bar on a timeline with a lane for the computer's policy and one for
users', and a table that opens a run to its extensions and how long each took.

Checked against a sandbox with a local policy, applied by hand, with a broken policy file, and
by Windows itself over three restarts. What that showed:

- A run starts with one of 4000 to 4007 (which says why: start-up, sign-in, by hand,
  regular refresh) and ends with the matching 8000 to 8007. Every event of a run has the
  run's activity ID, so that is the key.
- An extension with policy to apply logs 4016 and then 5016 with how long it took
  (`CSEElaspedTimeInMilliSeconds`, the provider's spelling), or 7016 when it failed. With no
  policy at all, a run has no extension events.
- **A run whose extension failed still ends "completed"** (8004), so the run's tone is the
  worse of how it ended and what its extensions said: `Spans tone` takes several fields (an
  addition).
- 7320 (an error, code 2) turns up inside runs where nothing is wrong: it is shown under the
  run and does not make the run a failure.
- Lanes are the two halves of policy (`IsMachine`), not the account: the sandbox renames
  itself at each restart, and a PC that many people sign in to would have a lane each.
- Not seen: a run that ends with 6000 to 6007 or 7000 to 7007 (warnings, failure), a domain's
  policy, the regular refresh. The definition handles them from the manifest.

**Start-up and shutdown** (`Microsoft-Windows-Diagnostics-Performance/Operational`,
`boot.xml`): how long each start-up and shutdown took, as two charts, the start-ups in a table,
and what slowed them down, grouped.

Checked against a sandbox restarted three times. What that showed:

- 100 is a start-up, with `BootTime` (until Windows is ready for use), `MainPathBootTime`
  (until the desktop) and `BootPostBootTime` (settling down after), in milliseconds. 200 is
  a shutdown with `ShutdownTime`. Windows logs each at a level that says how slow it was, so
  the bars' tone is the level.
- Windows logs a start-up about a minute and a half after the desktop shows, not at once.
- 101 to 110 name what slowed a start-up (an app, a driver, a service, policy, the session
  manager), with `DegradationTime`. `FriendlyName` is there but blank for some, so a field's
  list of names takes the first that has a value (a fix).
- The charts are the first to show a value, not a count: `Chart value="…"`.
- The page has two tables. With more than one, each is as tall as its rows up to a limit and
  the page scrolls; a single table takes the room that is left.
- **This log needs administrator rights**, so the tab is for someone running the app as
  administrator, or a saved copy of the log.
- One shutdown in the sample is recorded as taking 44 hours (the sandbox's first, measured
  from when its image was made). It is what the log says, so it is shown.

## How it is built

```
core/src/visual/     definition (parse, validate), fields (read values from an event),
                     rows (spans, groups, totals), model (what to draw, as plain data)
ui/src/visual/       the tab, drawing a model as markup, selection, the range control
ui/src/visuals/      the definitions, one .xml each, embedded at build time
ui/Strings/<language>/Visualisations/
                     each definition's text, one .resw each (see "Where the text is")
```

- **The engine does everything up to "what to draw".** `evtcore::visual` turns a definition and
  a stream of events into a model: tiles with their numbers, a table's rows, a timeline's bars.
  It has no UI, so it is tested like the rest of the engine.
- **The app draws the model.** One function per element builds markup with `format!` and
  `xaml::esc`, as the Overview does today. Tables use the event list's virtual list
  (`vlist::Virtual`, which is already generic).
- **Reading.** A visualisation reads the open view's own query (`Current::target`), newest
  first, on a background thread with the load pipeline's generation number, and stops at the
  start of the range. Each event is first read in brief (the cheap pass `query::scan` uses) to
  apply `Events`; only the events kept have their data read.
- **Reading an event's data.** Today only the Overview's history reads event data, by rendering
  the event as XML and parsing it (`history::Raw`). The engine would share that code. It works
  for saved logs and nested data. Step 0 measured it (`bench -- <log> data`): rendering an
  event as XML and parsing it takes 13 to 16 µs (32 µs for CAPI2's larger events), against
  about 6 µs to read it in brief and about 100 µs to format its message. 10,000 events take
  about 0.15 s, so every field is read from the XML. Reading by position
  (`Renderer::user_values`, 7 to 9 µs) isn't worth a second way: it saves little, and can't
  read CAPI2's nested data.
- **Reuse.** ID lists (`filter::parse_ids`), error and code names (`names`), accounts (`users`),
  time and number formats (`time`, `strings`), tabs, the level icons and brushes,
  `reveal_event`. The XML reader needs one addition: where in the file an error is.

## Keeping definitions maintainable

- **Mistakes fail the build, not the user.** Unknown elements and attributes, a field or row set
  that doesn't exist, a string key that is in neither the definition's .resw nor the app's, or
  is in both, an entry in a definition's .resw that it doesn't use: each is an error with its
  file and line. A test parses every definition, so `build.ps1 -Check` catches them.
- **One page of reference.** `docs/VISUALISATIONS.md` lists every element and attribute, and
  the test checks it lists them all, so it can't fall behind the engine.
- **The definitions are the examples.** Each starts with a comment saying what its log records
  and which events matter, as the DNS one does.
- **Limits.** The engine caps events read, rows, groups, lanes and bars. A tab that hits a cap
  says so.

A definition is data: it can't run code, read files or reach the network, and nothing a
visualisation reads leaves the device.

## Accessibility and translation

- Every tile, row, bar and mark has a name for screen readers, built by the app from the same
  fields it draws.
- A table that opens rows works as a tree does from the keyboard: Right opens, Left closes.
- Timelines and charts are one tab stop each, with arrow keys between bars or marks. Every
  definition with one also has its rows in a table, so nothing is only a picture.
- Tone is always an icon and a colour. In a contrast theme only system colours are used.
- Sizes follow the system text size; a timeline runs right to left in a right-to-left language.
- Times and numbers follow the app's settings (UTC, milliseconds).

### Where the text is

Each definition has its own string file in each language, in the way policy definitions have
an .adml beside each .admx, but in the app's own format and folders:

```
ui/src/visuals/dns.xml                          the definition
ui/Strings/en-US/Visualisations/dns.resw        its text in English (the source)
ui/Strings/de-DE/Visualisations/dns.resw        and in each other language
```

- **Keys are local to the definition.** `$(step.cache.asked)` is looked up in the definition's
  own file, then in the app's `Resources.resw`, so words the app already has (level names,
  Server, Status) aren't repeated. A key in both is a build error, so a key never means two
  things.
- **One language system.** The files are read by the app's string loader (`ui/src/strings.rs`):
  embedded at build time, in the language the app chose (`/lang:`, the Language setting or
  Windows'), with the same fallback to English and the same pseudo-translations (`qps-ploc`).
  A `Strings\<language>\Visualisations\dns.resw` beside the executable replaces the built-in
  text, as `Resources.resw` does. A tab is never in a different language from the app around it.
- **A translation is still one folder.** Translating the app means copying
  `ui/Strings/en-US`, its `Visualisations` folder included. A text missing from a
  translation falls back to English, as it does in the rest of the app.
- **A visualisation is one unit.** Adding, reviewing or removing one touches its .xml and its
  .resw files, not the table the whole app shares.

Why not a separate format beside the definitions, as .adml files are: policy definitions are
shipped by many vendors into a shared store, and their languages are installed separately.
Ours ship inside the executable, so a second language system would only repeat the app's
choice of language and fallback, and could disagree with it.

## Testing

- **Engine:** unit tests over event XML written for the tests: fields by name and by path,
  spans (keys, unfinished, overlapping), groups and totals, `where`, the caps, every error
  message with its line.
- **Definitions:** the test above.
- **UI:** `tools\ui-test` against saved logs made for the purpose, in the light, dark and
  pseudo-locale runs the project already does.
- **Sample logs must be synthetic.** A DNS client log is a browsing history, and CAPI2 and
  device management logs name the device and its organisation. Samples are made in Windows
  Sandbox (turn the log on there, look up `example.com`), never copied from a real PC, and the
  same goes for screenshots.
- **Device management events are generated.** A sandbox isn't enrolled, so it logs no syncs,
  and there is no enrolled device to take a log from. A small test tool, run as administrator
  in the sandbox, writes sync events under the provider's own identity (a start, the events
  of a session, an end with a status), so Windows formats them with the provider's real
  templates; the log is then saved as a file. This works (step 0). Until someone tries the
  definition on a managed device, the feature list says it hasn't been.
- **Making the samples.** `tools\sandbox\run-sample-logs.ps1` makes them in a fresh sandbox,
  each with its visualisation's own script (`tools\sandbox\samples\<name>.ps1`), and copies them
  to `target\sample-logs`. Step 1 adds them to the repository for the UI tests.

## Steps

All three steps are built. `build.ps1 -Check` runs the engine's tests, among them every
definition over its sample log (`core/tests/visuals.rs`); the tests in `tools\tests\ui`
(`visual-<name>.ps1`, one per visualisation) drive the app through each.

0. **Measure and collect.** Done: see [Step 0 results](#step-0-results).
1. **Engine and tab.** Done. The engine (`core/src/visual`), the tab (`ui/src/visual.rs`),
   the reference page, and *DNS lookups*, *Certificates* and *Scheduled tasks*.
2. **Timeline.** Done. Bars in lanes on a time axis, one tab stop with the arrow keys between
   bars. *Device policy syncs* and *Group Policy*.
3. **Chart.** Done. A value per row, or rows counted over time and split by tone. *Start-up
   and shutdown*.

How what was built differs from the sections above, which are kept as they were written:

- **Live.** A visualisation is read again when its log gets new events (while Live Updates is
  on), a second and a half after the first of a burst. The page is built once and filled
  with each reading, so rows stay open and selected (by what they are, not where) and the
  keyboard stays on its bar. "Live updates" is no longer a future goal.
- **Preview pane.** A row's or bar's event is shown by selecting it in the list of events
  when the list has it, else by reading it from the log. Enter goes to it in the list, and
  says so when a search or the level chips hide it there. The pane is the page's while the
  tab shows: it is empty until a row or bar is selected, and empty again for a row of many
  events (a name's lookups) or a chart's bar of a count; back on the Events tab it shows the
  list's event again.
- **Time range.** A saved log opens on "Any time": its events are as old as the file.
- **Tables** are virtual lists of the visible rows, as the event list is. A table wider than
  the tab scrolls sideways, headings and rows together; rows are not stacked in a narrow
  tab. Tiles wrap, and share the tab's width up to 320 each (a few tiles in a wide tab stay at
  the start of the line). They are laid out as the Overview's and the WinUI Gallery's (one
  `Tile` style for both): an icon in a square tinted with its colour, and beside it the
  number with its label under it. Every tile has an icon. A page taller than the tab scrolls;
  a page with one table makes it as tall as the room left, with five rows at the least, so
  its rows scroll and not the page.
- **How timelines and charts look.** WinUI has no chart control, so they are built from its
  own parts: a card each, the type ramp's sizes, the accent colour for bars. Status colours
  are kept for what is wrong. On a timeline a bar with a warning or a failure has that
  status's colour and is taller than the others; on a chart a bar's status is the icon over
  it, with its value, and a count's worse parts are in their colours. A chart has a value
  axis with lines at a round value over its tallest bar (in the unit its values are shown
  in: 50 s, 50 h), half of it and nothing, and each bar's time under it
  while there is room. The selected bar has a ring. Two charts sit side by side in a wide
  tab. Every bar also says its status in its tooltip and its name for screen readers, and
  every definition with a timeline or chart has the same rows in a table.
- **Screen readers** hear a top-level row with its columns' names ("name.invalid, Lookups
  2, Failed 2"); a table is named by the section it is in. What is drawn only to be seen (a
  row's cells, headings, axis values, the values over bars, icons) is kept out of the
  accessibility tree, as it is in the rows', tiles' and bars' names already.
- **Contrast themes** fill bars, and draw a selected tab's line, in the theme's highlight
  colour: WinUI's accent fill is the window's own colour there, so they would vanish. A
  bar's worse parts are the theme's text colour. A value over a bar has the window's colour
  behind it, as grid lines are the full text colour there and would strike through it.
- **Zooming** a timeline is still not there: many short bars far apart are slivers at the
  same spot. The worse are drawn over the better, so a failure stays in sight, and the
  table under it has every row.
- **Format additions** made along the way, all in the reference page: `Row sort`, `Value is`
  with several values, `Spans start`/`end` as ID lists, `Spans tone` with several fields, a
  span's fields from its detail events, `Chart value`, `label` and `title`, `Tile distinct`.

Added after the three steps:

- **Custom views.** A view has a visualisation's tab when every event it shows is from a
  log the visualisation is for: a view of one log does, a view of several does not. A view
  of saved logs only is read as a saved log is (all of it, "Any time"), and its events are
  shown in the preview pane from the file. A view whose filter leaves out the events rows
  are made from (a lookup's first, say) says so, instead of a page of zeros.
- **The search box narrows a visualisation.** It keeps the rows the search wants: an event
  that matches, a span with a matching event among its own (the span stays whole, so what
  happened around the match is still there), a group of the matching rows, with its totals
  counted again. Tiles, charts and timelines are made of the same rows, so everything on the
  page agrees. Words are looked for in what the visualisation shows of an event (its fields'
  values and the names the definition gives them); `id:`, `source:`, `level:`, `log:`,
  `computer:`, `user:` and `time:` work as in the event list, and so do `-exclusions` and
  the Match Case and Whole Word options. The events are kept from the last reading, so
  typing reads nothing again. Enter does nothing more: there is no "next result".
- **The level chips are hidden** while a visualisation shows: its rows are not events of one
  level.
- **SIDs are shown as accounts**: the `User` of an event and any field `as="sid"`. The SID
  stays the value (what rows are grouped and compared by); a SID with no account on the
  computer read (another PC's user in a saved log) is shown as it is.

Not done, and not planned for 1.1: zooming a timeline.

## Future goals

- **The Overview on this engine.** Its tiles and "most frequent problems" are counts over the
  administrative logs for three windows: `Events` over several logs, `Groups` with counts per
  window, `Tiles` and a `Table`, plus a row action that opens a log with a search. Restarts,
  shutdowns and app crashes are pieced together by code (`evtcore::history`), which a
  definition can't express and shouldn't; a definition would name them as a row set the engine
  provides. That removes `render_overview` and the history sections' markup (roughly 350 lines
  of `format!`), not `evtcore::history`. It must look and behave as it does now, so it is a
  change of its own with screenshots compared at each width.
- **The level chips** filtering a visualisation, if a use for it turns up.

## Step 0 results

| Assumption | Result |
| --- | --- |
| Reading event data is fast enough | Yes: 13 to 16 µs an event as XML (32 µs in CAPI2), about 0.15 s for 10,000 events. See How it is built. |
| The CAPI2 paths | Right, with `UserData/*/` at the start. See Certificates. |
| The order of a DNS lookup's events | Known, with four changes to the example: three more event IDs, statuses that aren't failures, matching by name and app, and the `App` field (a field with both `data` and `of`). An answer from the cache is in the sample too. See DNS lookups. |
| Generating device management events | Works. Windows formats them with the provider's templates and levels. See Device policy syncs. |

Still not known, and where it is settled:

- **A real device sync**: which events a real session logs, and in what order. Only on a
  managed device.
- **Group Policy from a domain**, and a run that ends with warnings or fails outright: the
  sandbox has only a local policy.
- **Where released Windows 11 files 208 and 209**: `/Admin` from memory; both logs are listed.

## 1.1 Step 0 results

What the logs of the 1.1 visualisations record, found in Windows Sandbox: for each provider, its
catalogue (`Get-WinEvent -ListProvider`), and the events real actions log where a sandbox can
cause them.

### Device management

A sandbox isn't enrolled, but the MDM WMI bridge (`root\cimv2\mdm\dmmap`, as SYSTEM) takes the
commands a management service sends. It logs them under its own enrollment (`Enrollment Type
0xC`, the source `WMIBridge`).

| Action | What the Admin log gets |
| --- | --- |
| Set a number policy | 813: `Message1` policy, `Message2` area, `Message3` enrollment, `Message4` `Device` or a SID, `HexInt1` value |
| Set a text policy | 814: as 813, with the value in `Message5` |
| Set a value the policy doesn't take (AllowCamera 7) | 809 (Error) with the value in `HexInt1` and the result (0x86000011) in `HexInt5`, and 454 (Error), with the same activity: the enrollment, `WMIBridge`, the CSP (`Policy`), the URI (`./Device/Vendor/MSFT/Policy/Config/Camera/AllowCamera`) and the result |
| Remove one policy | 819: `Message1`–`Message4` |
| Remove a whole area | Nothing in Admin; a Debug event only |
| Install an MSIX (`EnterpriseModernAppManagement` `HostedInstall`), whether it works or not | Nothing in Admin or Operational. A failure is only in the CSP's `LastError` (0x80070002 for a missing file, 0x800B0109 for an untrusted one). A command the CSP refuses outright gives 404 (Error), with the URI of the package family |
| Install an MSI (`EnterpriseDesktopAppManagement`) | The bridge doesn't offer it, but local management enrollment does (`mdmlocalmanagement.dll`, allowed in Embedded Mode). 1901 the app added (product code, upgrade code, SID: S-0-0-00-… for the device), 1904/1910/1912 the installer process, 1905 to 1907 each download (with its BITS job; a 404 is retried ten times, about 11 s apart), 1920 then 1922 or 1924 (msiexec's command line and log) the install; a `Delete` of the node gives 601, then 1921 and 1923 once the installer is free. Each ends with 1927, or 1928 when there is no service to report to. Installs for a user (`./User/…`) don't run under local management: the node is made, then the status says the download failed without one |

The Operational log gets 802 (an area was told of a change) and DcSvc's 40xx: nothing about a
policy's value or an app.

So an MSIX app a management service installs is seen in the **App packages** log, not this one.

### App packages (AppXDeploymentServer/Operational)

| Action | Events, all with one activity ID |
| --- | --- |
| The CSP installs a package | 603 (`DeploymentOperation` 4, Stage; `Path` the file; `CallingProcess` `svchost.exe,EntAppSvc,StateRepository`), 607, then 400 (`PackageFullName`, `CallingProcess`). Then AppReadiness registers it for users: 604 OnDemandRegister (27) and 603 RegisterByPackageFamilyName (20), with `CallingProcess` `svchost.exe,AppReadiness` |
| A user runs `Add-AppxPackage` | 603 (1, Add; `CallingProcess` `powershell.exe`), then 400; Remove (2) the same |
| An install fails (an untrusted package) | 603, 465, 497, 403, then 404 with no `PackageFullName`, the error (0x800B0109) and `CallingProcess`, then 613. The package's name is only in the 603's `Path` |

`DeploymentOperation`: 1 Add, 2 Remove, 4 Stage, 5 DeStage, 6 Register, 10 Register by full
name, 12 Pre-register, 19 Set default volume, 20 Register by family name, 27 On-demand register,
29 Provision, 34 Set mutable packages online.

A package family name's publisher ID is the first 8 bytes of the SHA-256 of the publisher (as
UTF-16), as 13 base-32 characters.

Still not known: the events of a real Intune MSI install and MSIX install on an enrolled PC, to
check against.

### The other logs

From the providers' own catalogues and message tables, and from what real actions in the sandbox
logged. Classic sources (Service Control Manager, Application Error, MsiInstaller, EventLog, disk,
Ntfs) list their IDs with the severity bits set; the IDs below are without them.

| Log | What it records, and its data |
| --- | --- |
| Services (System, Service Control Manager) | 7000 failed to start (`param1` service, `param2` the error as `%%<code>`; a real one had `%%0`), 7009 timed out (`param1` ms, `param2` service), 7011, 7022, 7023 ended with an error (`param2`), 7024 with a service-specific error, 7031 crashed (`param1` service, `param2` how many times, `param3` ms, `param5` the action), 7032, 7034 crashed with no action, 7040 start type changed (`param1` service, `param2` from, `param3` to, `param4` its key name), 7045 installed (`ServiceName`, `ImagePath`, `ServiceType`, `StartType`, `AccountName`). On some builds (seen on 29716: 196 of 3,000 System events) the Service Control Manager's own 7040, 7043 and 7045 can't be laid out by Windows: the event has `ProcessingErrorData` (`ErrorCode` 13, `EventPayload` the bytes) and no `EventData`. The payload is the strings in order, so the tab reads each value by name or by place |
| App crashes (Application) | Application Error 1000 (`AppName`, `AppVersion`, `ModuleName`, `ExceptionCode` as 8 hex digits without `0x`, `FaultingOffset`, `AppPath`, `IntegratorReportId`, which is the WER 1001 `ReportId`), Application Hang 1002 (`AppName`, `HangType`, `ReportId`), Windows Error Reporting 1001 (`EventName`, `P1` app, `P4` module, `P7` code), .NET Runtime 1025/1026 (one unnamed text: `Application: X.exe`, a line break, `Framework Version: …`). The .NET Runtime's 1000 is not a crash: .NET's event log logger writes programs' own messages under that source with ID 1000 (Information and Warning, one unnamed text: `Category: …`), so the tab takes 1000 from Application Error only |
| Software installs (Application, MsiInstaller) | Data without names: 1033 installed, 1034 removed, 1035 reconfigured (%1 name, %2 version, %3 language, %4 status, %5 manufacturer); 1036/1037 an update (%4 its name, %5 status); 1038 restart needed; 11707, 11708, 11724, 11725, 11728, 11729 (%1 the product) |
| Restarts (System) | EventLog 6005 started, 6006 stopped, 6008 unexpected (%1 time, %2 date), 6009 version, 6013 up-time (%5 seconds); Kernel-General 12 start (`StartTime`), 13 stop; Kernel-Power 41 (`BugcheckCode`), 42 sleep, 107 resume, 109; User32 1074 (`param1` process, `param3` reason, `param4` code, `param5` type, `param6` comment, `param7` user); WER-SystemErrorReporting 1001 (`param1` the bug check, `param2` the dump) |
| Disks (System) | disk 7, 11, 15, 51, 52, 153, 154, 157; storport 129 (reset); Ntfs 55, 98, 130, 137, 140 (the volume as text). Microsoft-Windows-Ntfs has a 7 too (a torn write), which is not disk's 7 (a bad block): each source is read with its own IDs |
| Defender (Windows Defender/Operational) | Not running in the sandbox, so made up. 1116 detected, 1117 acted, 1118/1119 failed to act (`Threat Name`, `Severity Name`, `Category Name`, `Path`, `Process Name`, `Detection User`, `Action Name`, `Error Code`); scans 1000 → 1001/1002/1005 (`Scan ID`, `Scan Type`, `Scan Parameters`); updates 2001/2003 (`Error Code`, `Error Description`); 5001, 5010, 5012 protection off, 5007 a setting (`Old Value`, `New Value`). Names have spaces |
| Remote Desktop (LocalSessionManager/Operational) | 21 sign-in, 22 shell, 23 sign-out, 24 disconnect, 25 reconnect (`User`, `SessionID`, `Address`), 39, 40 (`Session`, `Reason`). RemoteConnectionManager 1149 is in another log |
| Firewall (Firewall With Advanced Security/Firewall) | Each kind has had three IDs over the years: rule added 2004/2071/2097, changed 2005/2073/2099, deleted 2006/2052; settings 2003/2082 (per profile, `SettingType`, `SettingValueString`), 2002/2083; all with `RuleName`, `ApplicationPath`, `Direction`, `Action`, `ModifyingUser`, `ModifyingApplication` (`WmiPrvSE.exe` for `New-NetFirewallRule`) |
| PowerShell (PowerShell/Operational) | 4104 script block (`ScriptBlockText`, `ScriptBlockId`, `Path`; logged as Warning when it looks suspicious, as `GetDelegateForFunctionPointer` did), 4100 error (`ContextInfo` with the host, `Payload` the message), 40961/40962 a console started. 4103 a command ran, with module logging on (`ContextInfo`). PowerShell 7 logs the same events with the same fields to `PowerShellCore/Operational` (provider `PowerShellCore`) |
| Microsoft Entra (AAD/Operational) | 1081, 1088, 1097, 1098 (`Error`, `ErrorMessage`/`ErrorDescription`), 1104 (`API`, `Result`). Needs a joined PC, so made up |
| Windows LAPS (LAPS/Operational) | 10003 → 10004/10005 a policy cycle (`Data1` the error), 10018/10029 password saved to AD or Entra, 10020 the account updated, 10032, 10059 failures. Needs a joined PC, so made up |
| BitLocker (BitLocker-API/Management) | 768 encryption started, 770 decryption, 773/774 suspended and resumed, 775/776 protectors (`ProtectorGUID`, `ProtectorType`), 784/785 recovery key to AD, 845/846 to Entra (`ErrorCode`), 851–854 silent encryption failed. Not supported in the sandbox, so made up |
| Security changes (Security) | 1102 cleared, 4719 audit policy (`SubcategoryId` and `AuditPolicyChanges` as `%%` codes), 4697 service installed, 4698/4699/4702 scheduled tasks (`TaskName`), 4704/4705 user rights; all with `SubjectUserName` and `SubjectDomainName` |
| Devices (Kernel-PnP/Configuration) | 400 configured, 410 started, 411 a problem starting, 420 deleted (`DeviceInstanceId`, `DriverName`, `ClassGuid`, `Problem`, `Status`) |
| Printing (PrintService/Admin and Operational) | Data under `UserData` (`Param1`…): 300 printer added, 301 deleted, 307 printed (Operational, off by default), 315 failed to share, 372 failed to print, 600/601 driver import failed, 808 a plug-in failed to load (`PluginDllName`, `ErrorCode`). The sandbox has no PDF or XPS printer, so made up |
| Network addresses (Dhcp-Client/Admin and Dhcpv6-Client/Admin) | 1000 lease lost, 1001 not given an address, 1002 lease refused, 1003 not renewed, 1005, 1006 (`HWAddress`, `StatusCode`). DHCPv6 uses 1000, 1003, 1005 and 1008 for the same things (its 1000 and 1005 hold the address as text, in a field named `InterfaceGUID`), and 51044 an adapter not set up (`InterfaceId`, `StatusCode`), 51061 an address already set (`Address` as 16 bytes, `InterfaceId`); its 1006 is routine (a router advertisement changed the settings: `InterfaceId`, `Flag1`, `Flag2`), as is 1009 (a new DUID). Made up |
| File shares (SMBClient/Connectivity and Security) | 30800 name not found, 30803 failed to connect (`ServerName`, `Status`, `Reason`), 30804 disconnected, 30805–30808 lost and re-established, 30809 time-out; Security 31001 (`UserName`, `ServerName`), 31010, 31017. Real failures to a documentation address |
| Time sync (System, Time-Service) | 35 syncing with a source, 37 receiving, 34 too big a change, 36 not synced, 47, 129, 131, 134 a peer failed (`ErrorMessage`, `DomainPeer`); Kernel-General 1 the time changed (`NewTime`, `OldTime`, `Reason`). Kernel-General also logs 14, 15 (a registry hive reorganized), 24 (the time zone refreshed) and 29 to System, which are not about time sync: only its 1 is read |
| BITS transfers (Bits-Client/Operational) | Every event names its job by ID, as `jobId`, `Id` or `JobGuid`, and by title (`jobTitle`, `name`, `Title`). 3 job made (`jobOwner`, `processPath`), 16403 a file added (`RemoteName` URL, `LocalName`), 59 a try at a file started (`url`, `bytesTotal`), 60 ended (`hr` 0, or 0x40008 when the job was suspended; `bytesTransferred`), 61 ended with an error (Warning; `hr` such as 0x80190194 for a 404, 0x801901F4 for a 500, 0x80072EFD when nothing listens), 4 complete and 5 cancelled (`fileCount`, `bytesTransferred`), 6 a program to run when done (`program`, `parameters`). A 404 makes the job fail at once; other errors are retried. A synchronous `Start-BitsTransfer` fails in a session with no desktop (the sandbox agent's), so the sample's jobs are asynchronous. Windows' own jobs (Font Download) run too and are left out |
