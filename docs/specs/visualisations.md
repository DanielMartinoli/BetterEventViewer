# Visualisations: a spec for review

Status: **draft, nothing built**. For version 1.1.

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
| DNS lookups | Grouped by domain name, not drawn as lanes: every event in that log is Information, so its levels tell nothing, and the name is what you troubleshoot by. Three levels: a name opens to its lookups, a lookup to what happened during it (the cache, each server asked and its answer). |
| Device management samples | There is no enrolled device to take a log from. Sample events are generated in Windows Sandbox (see Testing). |
| The Overview | A future goal: it moves to this engine after 1.1, not in it. |

## Goals

- One engine, many logs: adding a visualisation for a log means writing a definition, not Rust.
- Cover the three first cases (below) without special cases in the engine.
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
- The search box and level chips filtering a visualisation (Filter Current Log does).
- The Overview (a future goal, below).
- The on-device AI experiment. This feature uses no model.

## What you see

When the open log has one or more visualisations, the content area gets a tab strip. Logs with
none look exactly as they do today.

```
┌ Content ────────────────────────────────────────────────────┐
│ [ Events ]  [ DNS lookups ]                      Last hour ▾ │
├─────────────────────────────────────────────────────────────┤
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
<Visualisation name="$(visual.dns.name)">
  <AppliesTo channel="Microsoft-Windows-DNS-Client/Operational" />

  <!-- Which events to read, and how far back by default.
       3006: a query is called. 3008: it completed, with its status and results.
       Between them, for the same name: 3016/3018 the cache is asked and answers,
       3009 a network query starts, 3010 the query is sent to a server, 3011 that server
       answers, 3019/3020 the query on the wire and its response. -->
  <Events ids="3006,3008-3011,3016,3018-3020" last="1h" />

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
    <Otherwise tone="bad" />
  </Field>
  <Field name="Results" data="QueryResults" />
  <Field name="Server" data="DnsServerIpAddress, DNSServerAddress" />
  <!-- What each event is, in words: a name for its event ID. -->
  <Field name="Step" of="EventID">
    <Value is="3016" text="$(visual.dns.step.cache.asked)" />
    <Value is="3018" text="$(visual.dns.step.cache.answered)" />
    <Value is="3009" text="$(visual.dns.step.network)" />
    <Value is="3010" text="$(visual.dns.step.sent)" />
    <Value is="3011" text="$(visual.dns.step.answered)" />
    <Value is="3019" text="$(visual.dns.step.wire.asked)" />
    <Value is="3020" text="$(visual.dns.step.wire.answered)" />
  </Field>

  <!-- A lookup starts with 3006 and ends with the 3008 for the same name and type. The
       other events for that name in between are what happened during it. -->
  <Spans name="Lookups" start="3006" end="3008" key="Name, Type" include="Name" tone="Status" />

  <!-- The lookups for one name, with what you would ask about it. -->
  <Groups name="Names" of="Lookups" by="Name">
    <Count name="Lookups" />
    <Count name="Failed" tone="bad" />
    <Max name="Slowest" field="Duration" />
    <Last name="LastSeen" field="Start" />
  </Groups>

  <Page>
    <Tiles>
      <Tile label="$(visual.dns.names)" count="Names" />
      <Tile label="$(visual.dns.lookups)" count="Lookups" />
      <Tile label="$(visual.dns.failed)" count="Lookups" tone="bad" />
    </Tiles>
    <!-- Names with failures first, then the busiest. -->
    <Table of="Names" sort="Failed desc, Lookups desc">
      <Column field="Name" label="$(visual.dns.col.name)" />
      <Column field="Lookups" label="$(visual.dns.lookups)" />
      <Column field="Failed" label="$(visual.dns.failed)" />
      <Column field="Slowest" label="$(visual.dns.col.slowest)" />
      <Column field="LastSeen" label="$(visual.dns.col.last)" />
      <!-- A name opens to its lookups, newest first. -->
      <Row>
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

Text a person reads (`name`, `label`, `text`) is a string table key, `$(key)`, as in the app's
own markup: the project keeps all user-visible text in `Resources.resw`, so it is translated.
Comments carry the explanation a maintainer needs, as in the example.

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
  (what each event ID means, in words).
- `path="UserData/*/Certificate/@subjectName"`: a path into the event's XML, for events whose
  data is nested (CAPI2). Paths are element names separated by `/`, `*` for any one element, and
  `@name` for an attribute at the end. Nothing else of XPath.
- `ids="208"`: only for those events. Needed where a publisher reuses a field name with a
  different meaning per event (device management calls everything `Message1`, `HRESULT`…).
- `as="…"`: what the value is, so it is written and sorted properly: `text` (the default),
  `number`, `hex`, `time`, `duration`, `size`, `win32`, `hresult`, `ntstatus`, `sid`, `guid`.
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
- A start with no end becomes an unfinished span (tone `warning`). An end with no start is
  dropped.
- `include`: which events between a span's start and end become its detail rows. `all` is
  every event read (what happened during a sync); a field list (`include="Name"`) is those
  with the span's own values of those fields (the other events for the same name).

**`Groups`** gathers the rows of another set that share a value (`by`), with totals: `Count`
(optionally of one tone), `First`, `Last`, `Min`, `Max`, `Sum`, `Distinct`. A group keeps its
rows, so a table of groups can be opened to them.

Row sets, tables and tiles may take `where="Status != 0"`. That is the whole expression
language: a field, one of `=  !=  <  <=  >  >=  contains`, a value, joined with `and`. It is kept
this small on purpose.

### 3. What to show

A `Page` lays its elements out top to bottom. The app chooses sizes, wrapping and the narrow
layout (as the Overview does today: tiles wrap, table rows stack).

| Element | Shows |
| --- | --- |
| `Section label="…"` | A heading. |
| `Tiles` / `Tile` | Numbers with labels: a count of a row set (optionally of one tone), or a distinct count. |
| `Table of="…"` / `Column` | Rows with columns, sortable, virtual like the event list. A `Row` inside it makes each row open to its detail rows (a group's members, a span's events), drawn with that `Row`'s columns. A `Row` may hold another, for a third level. |
| `Timeline of="…" lane="…" label="…"` | Spans as bars (and single events as marks) on a time axis, one lane per value of `lane`, with a cap on lanes. |
| `Chart of="…"` | Rows counted over time, as bars, each bar split by tone. The app picks the bar width from the range. |
| `Text` | A line of explanation. |

## The three first cases

**DNS lookups** (`Microsoft-Windows-DNS-Client/Operational`): the example above. One row per
name, failures first. A name opens to its lookups, and a lookup to what happened during it:
whether the cache had it, each server asked and what it answered. That answers "which server
gave the wrong answer" without leaving the tab.

That log is off by default and off on this PC, so I have read its event templates but not a
real sequence. Which events fall between a lookup's start and end, and in what order, is
checked against a log made in Windows Sandbox before the definition is written.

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
Windows 11 they are in `/Admin`, hence two `AppliesTo`.

**Certificates** (`Microsoft-Windows-CAPI2/Operational`): fields by `path` (the subject, the
certificate's file reference as its identity, the result, the process), then `Groups` by
certificate with counts of events and errors, and a table of certificates that opens to each
one's events.

I could not read a CAPI2 log here (it is off by default and needs administrator rights), so its
paths are from memory of the event format and must be checked against a real log before this
definition is written.

## How it is built

```
core/src/visual/     definition (parse, validate), fields (read values from an event),
                     rows (spans, groups, totals), model (what to draw, as plain data)
ui/src/visual/       the tab, drawing a model as markup, selection, the range control
ui/src/visuals/      the definitions, one .xml each, embedded at build time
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
  for saved logs and nested data. How fast it is over tens of thousands of events is not
  measured yet: that is step 0 below. If it is too slow, fields declared with `data` can be
  read by position without XML (`Renderer::user_values` with `Session::event_fields`).
- **Reuse.** ID lists (`filter::parse_ids`), error and code names (`names`), accounts (`users`),
  time and number formats (`time`, `strings`), tabs, the level icons and brushes,
  `reveal_event`. The XML reader needs one addition: where in the file an error is.

## Keeping definitions maintainable

- **Mistakes fail the build, not the user.** Unknown elements and attributes, a field or row set
  that doesn't exist, a string key that isn't in the table: each is an error with its file and
  line. A test parses every definition, so `build.ps1 -Check` catches them.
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
  templates; the log is then saved as a file. This is not tried yet. If Windows refuses it,
  the definition is built from the event templates alone, and says in the feature list that
  it has not been tried against a managed device.

## Steps

0. **Measure and collect.** Time reading event data as XML (`examples/bench.rs`). Make sample
   DNS and CAPI2 logs in Windows Sandbox, and try generating device management events there.
   Check the CAPI2 paths and the order of a DNS lookup's events.
1. **Engine and tab.** Definitions, fields, spans, groups; the tab with tiles and tables that
   open; selection to the preview pane; the range control; the reference page. Ships *DNS
   lookups* and *Certificates*.
2. **Timeline.** The drawn element. Ships *Device policy syncs*. `Chart` waits until a
   definition needs it.

Each step is a pull request of its own that leaves the app working.

## Future goals

- **The Overview on this engine.** Its tiles and "most frequent problems" are counts over the
  administrative logs for three windows: `Events` over several logs, `Groups` with counts per
  window, `Tiles` and a `Table`, plus a row action that opens a log with a search. Restarts,
  shutdowns and app crashes are pieced together by code (`evtcore::history`), which a
  definition can't express and shouldn't; a definition would name them as a row set the engine
  provides. That removes `render_overview` and the history sections' markup (roughly 350 lines
  of `format!`), not `evtcore::history`. It must look and behave as it does now, so it is a
  change of its own with screenshots compared at each width.
- **The search box and level chips** filtering a visualisation.
- **Live updates** of an open visualisation.

## Not yet known

No questions are open. Four things in this spec are assumptions until step 0 checks them:

1. **Speed.** Reading event data as XML for tens of thousands of events is not measured.
2. **CAPI2 paths.** Written from memory of the event format.
3. **DNS event order.** Read from the templates, not from a real lookup.
4. **Generating device management events.** Not tried.
