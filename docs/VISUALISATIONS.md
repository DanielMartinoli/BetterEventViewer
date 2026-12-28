# Visualisation definitions: the reference

A visualisation is another way to look at one log: a grouped table, a timeline, a chart. Each is described by a *definition*, an XML file in `ui/src/visuals` that ships
inside the app. The engine (`core/src/visual`) reads the definition and the log's events and
produces what to draw; a definition holds no code.

This page lists every element and attribute. A test checks that it does, so it can't fall
behind the engine. The design and the reasons are in [specs/visualisations.md](specs/visualisations.md);
the definitions themselves are the examples (`dns.xml` is the fullest).

## Working on a definition

- **Try it:** `cargo run --example visual -- ui/src/visuals/dns.xml target/sample-logs/dns.evtx`
- **Check it against a real log:** the same with `review` at the end, and a log's name in place
  of the file (`… ui/src/visuals/services.xml System review`). It prints counts only, nothing
  from the log's data: the events read, how many of them are in a table, the tiles, each
  chart's total, and the events in no table by provider, ID and level. A chart or tile that
  counts events no table explains, another provider's events with the same IDs, and events
  whose fields aren't read all show up there. (The events inside a span are counted as in no
  table unless the span's rows open to them.)
  prints what the app would show for a saved log (or a log's name).
- **Mistakes are build errors.** An unknown element or attribute, a field or row set that
  doesn't exist, a missing string: each fails `build.ps1 -Check` with the file and line.
- **Sample logs** are made in Windows Sandbox (`tools\sandbox\run-sample-logs.ps1`), never
  copied from a real PC. A new definition gets a script that makes its sample,
  `tools\sandbox\samples\<name>.ps1`, a test over it in `core/tests/visuals.rs`, and one that
  drives the app over it, `tools\tests\ui\visual-<name>.ps1` (see `tools/README.md`).
- **Start with a comment** that says what the log records and which events matter.

## What goes where

Everything about a particular log is in its definition: which log, which events, what their
data is called, what a value means, what counts as a failure, what the page shows. The engine
and the tab know no log, no provider and no event ID; a test reads their source to keep it
that way. So a new log is a new definition and its text, and no code:

| | Holds |
|---|---|
| The definition (`ui/src/visuals/<name>.xml`) | The log, its events and fields, what values mean, the rows and the page |
| Its text (`ui/Strings/<language>/Visualisations/<name>.resw`) | Every word a person reads |
| The engine (`core/src/visual`) | The rules on this page, the same for every log |
| The tab (`ui/src/visual.rs`) | How a page is drawn: sizes, colours, the narrow layout, keyboard |

If a log needs something the format can't say, the format gets a new element or attribute
that any log could use. A special case for one log in the engine is the wrong fix.

## The shape of a definition

A definition reads top to bottom, each part building on the ones above it:

```
<Visualisation name>          the tab
  <AppliesTo channel />       which log (one or more)
  <Events ids last …>         which events are read
    <From provider ids />       a provider's own IDs
  </Events>
  <Field name data|path|of>   a named value of an event
    <Value is text tone />      what particular values mean
    <Otherwise text tone />
  </Field>
  <Spans name start end … />  rows made of a start and an end event
  <Groups name of by>         rows made of rows that share a value
    <Count|First|Last|Min|Max|Sum|Distinct name … />
  </Groups>
  <Page>                      what is shown, top to bottom
    <Section label /> <Text text />
    <Tiles> <Tile label icon count … /> </Tiles>
    <Timeline of … /> <Chart of … />
    <Table of sort where>
      <Column field label />
      <Row sort> <Column field /> <Row>…</Row> </Row>
    </Table>
  </Page>
</Visualisation>
```

Names are case-sensitive. Attribute values that list things (`ids`, `data`, `key`, `sort`)
separate them with commas.

## Adding a log: a worked example

Say a backup program logs to `Contoso-Backup/Operational`: event 10 when a backup of a folder
starts, 11 when it finishes (with a result code and the bytes copied), 20 for each file it
had to skip. All three carry the backup's `JobId`.

1. **Look at the events.** Open the log in the app and read a few events' XML view: the names
   in `<EventData>` are what `Field data="…"` reads. Note which event starts something and
   which ends it, what ties the two together, and which value says whether it worked.
2. **Write the definition**, `ui/src/visuals/backup.xml`:

```xml
<!-- Backups: one row per folder, opening to its backups and the files each skipped.
     10 a backup started, 11 it finished (Result, Bytes), 20 a file was skipped. -->
<Visualisation name="$(name)">
  <AppliesTo channel="Contoso-Backup/Operational" />
  <Events ids="10,11,20" last="7d" />

  <Field name="Job" data="JobId" />
  <Field name="Folder" data="Folder" />
  <Field name="File" data="File" />
  <Field name="Size" data="Bytes" as="size" />
  <!-- 11 is logged at Information whatever happened: only Result says it failed. -->
  <Field name="Result" data="Result" as="win32">
    <Value is="0" text="$(result.ok)" tone="good" />
    <Otherwise tone="bad" />
  </Field>

  <!-- A backup: from its 10 to the 11 with the same job, with the job's other events as
       its detail rows. A backup with no 11 is still running, which is no problem here, so
       there is no unfinished="…". -->
  <Spans name="Backups" start="10" end="11" key="Job" include="Job" tone="Result" />

  <Groups name="Folders" of="Backups" by="Folder">
    <Count name="Backups" />
    <Count name="Failed" tone="bad" />
    <Sum name="Copied" field="Size" />
    <Last name="LastRun" field="Start" />
  </Groups>

  <Page>
    <Tiles>
      <Tile label="$(backups)" icon="sync" count="Backups" />
      <Tile label="$(failed)" count="Backups" tone="bad" />
    </Tiles>
    <Chart of="Backups" value="Duration" label="Folder" title="$(chart.duration)" />
    <Table of="Folders" sort="Failed desc, Folder">
      <Column field="Folder" label="$(col.folder)" />
      <Column field="Backups" label="$(backups)" />
      <Column field="Failed" label="$(failed)" />
      <Column field="Copied" label="$(col.copied)" />
      <Column field="LastRun" label="$(col.last)" />
      <Row sort="Start desc">
        <Column field="Start" />
        <Column field="Duration" />
        <Column field="Size" />
        <Column field="Result" />
        <Row>
          <Column field="Time" />
          <Column field="File" />
        </Row>
      </Row>
    </Table>
  </Page>
</Visualisation>
```

3. **Write its text**, `ui/Strings/en-US/Visualisations/backup.resw`, with one entry per
   `$(key)` (copy the header of an existing one). Each entry needs a `<comment>` that tells a
   translator where the text is shown and what it stands for:

```xml
<data name="name" xml:space="preserve"><value>Backups</value><comment>The tab of the backup log: each backup, and the ones that failed.</comment></data>
<data name="backups" xml:space="preserve"><value>Backups</value><comment>A tile: how many backups ran.</comment></data>
<data name="failed" xml:space="preserve"><value>Failed</value><comment>A tile and a column heading: how many backups failed.</comment></data>
…
```

4. **Try it** against a saved log with `cargo run --example visual` (above), then run
   `build.ps1 -Check`: it reads every definition, so a mistake fails there with its line.
5. **Add a sample log and tests** (`core/tests/samples`, `core/tests/visuals.rs`,
   `tools\tests\ui\visual-<name>.ps1`) so the definition is checked against real events from
   then on.

That is all: the build picks up the two files, and the log gets a "Backups" tab. (A test
reads this example out of this page and runs it, so it stays correct.)

## Text

Text a person reads is a string key, `$(key)`. Each definition has its own string file,
`ui/Strings/en-US/Visualisations/<name>.resw` for `ui/src/visuals/<name>.xml`. A key is looked
up there, then in the app's `Resources.resw`. A key in both files, a key in neither, and an
entry the definition doesn't use are build errors. Text that is the same in every language (a
record type such as `AAAA`) may be written as it is.

## Fields every event has

`Time`, `EventID`, `Level`, `Provider`, `Log`, `Computer`, `User`, `ProcessID`, `ThreadID`,
`ActivityID`, `Task`, `Opcode`, `Keywords`.

`User` is the event's SID, shown as its account (as a field `as="sid"` is).

## Search

The app's search box narrows a visualisation with nothing in the definition: every row set
keeps the rows the search wants (an event that matches, a span with a matching event among
its own, a group of the matching rows), and tiles, charts and tables are made of those. Words
are looked for in the values of the definition's fields and the names it gives them, so a
value is only found if a `Field` reads it.

## Row sets

Tables and tiles show *row sets*. `events` always exists: one row per event read. `Spans` and
`Groups` make others, and a set can build on one defined above it.

A row has a *tone*, the one notion of status: `good`, `info`, `warning`, `bad`, `critical`. An
event's tone is its level (Critical `critical`, Error `bad`, Warning `warning`, anything else
`info`). A span's tone is what its `Spans` says; a group's is its worst row's, where `info`
says nothing either way (a group of `good` and `info` rows is `good`). Counting "failed" rows
is counting rows of tone `bad` or worse.

## How values are shown

A field's `as` decides how its value is read, sorted and written; the app writes it in the
user's language and formats.

| `as` | In the event | Shown as |
|---|---|---|
| `text` | Anything | As it is |
| `number` | A number | The number |
| `hex` | A number | `0x…` |
| `time` | An ISO 8601 time | A date and time |
| `duration` | Milliseconds | ms, s, min or h, whichever fits |
| `size` | Bytes | Bytes, KB, MB… |
| `win32`, `hresult`, `ntstatus` | An error code | Windows' text for it (WinINet's for its network errors, 12000 to 12199; BITS's for its own codes, `0x8020…`, and the HTTP statuses it reports, `0x8019…`) and the code; the code alone when Windows has no text for it; 0 as `0` |
| `sid` | A SID (`S-1-5-18`) | The account's name; the SID itself when it has no account here |
| `guid` | Text | As it is |
| `ipv4` | A number holding an IPv4 address, its first byte lowest (as DHCP logs one) | The address; an address written as text, as it is |
| `ipv6` | An IPv6 address as its 16 bytes: 32 hex digits, as binary data is written | The address; anything else, as it is |

A `Value` or `Otherwise` with `text` replaces what is shown (an error code other than 0 keeps
its number beside the text); the value itself is still what
rows are sorted, compared (`where`) and grouped by.

A value of several lines (a script, an explanation) is shown on one: its lines joined with a
space, without their indentation. The preview pane shows the event as it is.

## Elements

### `Visualisation`

The root. `name` is the tab's name, a string key. It holds, in any order: `AppliesTo`,
`Events`, `Field`, `Spans`, `Groups` and one `Page`. A `Field`, `Spans` or `Groups` can only
name what is defined above it.

`about` (a string key, optional) says in a sentence or two what the log records and what is
worth noticing in it: "Each crash of a program, with the module it failed in. One module that
many programs crash in points to a driver, an add-in or a security product." It is not shown.
It is given to Windows' on-device language model with the page, when a person asks for a
summary (AI insights), as the knowledge of the log the model lacks. Write it for someone who
doesn't know the log, and say nothing in it the page can't back up. The translator comment
says it is given to the model.

When the model is given a page, it is written as text from the page's model
(`core/src/visual/digest.rs`): the tiles, each table's first rows (marked rows first) with
their columns' headings, a chart's tallest bars and a timeline's lanes. A row's value is given
with its column's heading, so a column of the rows inside a table that needs a heading to be
understood ("from", "to") should have one, even though the page shows no headings there.

### `AppliesTo`

`channel`: the log this is for. Several `AppliesTo` are allowed, and a name may end in `*`.

### `Events`

Which events are read. All attributes are optional.

- `ids`: event IDs, in the Filter dialog's syntax (`3006,3008-3011`, `-213` to leave one out).
- `providers`: provider names, separated by commas.
- `levels`: any of `critical`, `error`, `warning`, `information`, `verbose`.
- `last`: the default range: `30m`, `1h`, `7d`.
- `max`: the most events read, newest first (50,000 when left out).

Name the IDs (`ids`, or every `From`'s): Windows then hands over only those events, and only
back to the time range, in a query of its own, so a tab on a large log opens as fast as one on
a small one. Without IDs every event of the log is looked at. Providers and levels are checked
after the events are read. Text in a sorted column is ordered as the user's language orders
it, without regard to case.
- `tone`: the fields whose tone is an event's, for publishers whose levels don't say how it
  went (an install that failed, logged as information): the worst of their tones, `info` when
  the event has none of them. Left out: its level's (an error is `bad`, a warning `warning`,
  anything else `info`). Spans and groups made of the events take their tones from these.

`From` elements inside it pair providers with their own IDs.

### `From`

Inside `Events`: a provider and its own event IDs, for logs where two providers use the same
ID for different things. In the Application log, Application Error's 1000 is a crash, and the
.NET Runtime's 1000 a program's own message. With `From` elements, an event is read only
when it is from one of them, and the `Events` attributes still hold.

- `provider`: the provider's name.
- `ids`: its event IDs, as for `Events`; all of its events when left out.

```xml
<Events last="7d">
  <From provider="Application Error" ids="1000" />
  <From provider=".NET Runtime" ids="1023,1025,1026" />
</Events>
```

### `Field`

A named value of an event. `name` is what the rest of the definition calls it.

- `data`: a field of the event's own data, by the name its publisher gives it. Several names
  (`data="QueryStatus, Status"`) mean the first of them the event has a value for. `%` and a
  number is a value by its place, as the event's message counts them (`%4`, the fourth): for
  classic sources, whose data has no names. An event Windows couldn't lay out by its
  publisher's template has no named data either (its XML has `ProcessingErrorData`): its
  strings are read by their place, so name both for a publisher that logs such events
  (`data="param1, %1"`, as the Service Control Manager's are).
- `path`: a path into the event's XML, for nested data: element names separated by `/`, `*`
  for any one element, `@name` for an attribute at the end. The first match is used. A field
  has `data` or `path`, not both.
- `of`: another field's value, usually to name its values (what each event ID means). With
  `data` or `path` as well, it is read when the event has none of those.
- `pick`: keep only a part of the value read, for a name inside a path or a longer name.
  Patterns, separated by commas: text, `*` for any text (or none), and one `{}` for the part
  kept (at least one character). A pattern must match the whole value; text matches letters
  in either case, and a space any white space (line breaks too); `*` and `{}` match as little as they can. The first pattern that matches is
  used, and a value none matches is no value. `pick="*/Config/{}/*"` keeps `Camera` of
  `./Device/Vendor/MSFT/Policy/Config/Camera/AllowCamera`; `pick="{}_*"` keeps `Sample.App`
  of `Sample.App_1.2.0.0_neutral__8wekyb3d8bbwe`, and `pick="*_{}_*"` its `1.2.0.0`. A comma
  in a pattern is written twice: `pick="{},,*, {}"` keeps `time.windows.com` of
  `time.windows.com,0x9`, and all of a value with no comma.
- `ids`: the field exists only for these events. For publishers that reuse a data name with
  a different meaning per event. A field can be defined again with the same `name` for other
  events, when its value is under another data name in those: each definition has `ids`,
  and no event is in two of them. Each has its own `as`, `Value` and `Otherwise`.
- `as`: what the value is: `text` (the default), `number`, `hex`, `time`, `duration` (a number
  of milliseconds), `size` (bytes), `win32`, `hresult`, `ntstatus`, `sid`, `guid`, `ipv4`. Numbers are
  decimal, or hexadecimal with `0x`; an `hresult` or `ntstatus` of exactly eight hexadecimal
  digits is hexadecimal without it, and one written as a negative number (`-2147418113`) is
  the same code as `0x8000FFFF`. Error codes other than 0 are shown with Windows' text.

### `Value`

Inside a `Field`: a name and a tone for particular values. `is` is the value, or several
separated by commas; or, instead, `contains` is text the value contains, in either case, or
several separated by commas (for values that are lists or sentences:
`contains="EntAppSvc"` names `svchost.exe,EntAppSvc,StateRepository`). `text` is what to
show for it; `tone` is its tone. At least one of `text` and `tone` is needed. The first
`Value` that matches is used.

For a value that is flags, `bits` is a number of one or more bits, each `Value` naming one
(`bits="0x8"`). Every `Value` whose bits the value has is used: their texts as a list, in the
order the definition gives them, in the user's language ("Client, Special poll interval"
for `0x9` with `bits="0x8"` and `bits="0x1"`), with the worst of their tones. A value with
none of them gets `Otherwise`. A field's `Value`s use `bits` all of them, or none.

```xml
<Field name="Type" data="TimeSource" pick="*,,{} (*" as="hex">
  <Value bits="0x8" text="$(type.client)" />
  <Value bits="0x2" text="$(type.fallback)" />
  <Value bits="0x1" text="$(type.special)" />
</Field>
```

### `Otherwise`

Inside a `Field`, for values no `Value` names: `text`, `tone` or both. An event without the
field gets neither.

### `Spans`

Pairs a start event with an end event into one row, with the fields `Start`, `End` and
`Duration` besides its events' fields (read from the end event, else the start event, else
the last of its detail events that has the field).

- `name`: the row set's name.
- `start`, `end`: event IDs, in the syntax of `Events` `ids`.
- `key`: fields that must be equal in both. An end closes the newest open start with its
  key; with no key, the newest open start. An end with no start is dropped.
- `include`: which events between the start and the end are the span's detail rows: `all`,
  or a list of fields (those with the span's own values of them; a span that has none of
  those values gets no detail rows). Left out: none.
- `tone`: the field whose tone is the span's; with several fields, the worst of their
  tones (`info` when the span has none of them). Left out: the worst level among the span's
  events.
- `unfinished`: the tone of a span whose start has no end, for logs where that is a problem
  (`unfinished="warning"`). It is the least bad such a span is: a worse tone of its own
  still counts (a start event that is itself a failure). Left out: a span with no end has
  the tone it would have anyway, which suits logs where it only means "still going".
- `where`: which spans are kept (see `Table`).

### `Groups`

Gathers the rows of another set that share a value. `name` is the row set's name, `of` the
set grouped, `by` the field they share, or several separated by commas for rows that share
all of them (`by="Area, Setting"`: a setting of the same name in two areas is two groups);
rows without a value of each are in no group. `where` is which rows are counted. A group's
fields are its `by` fields and its totals; its tone is its worst row's; it opens to its rows.

### `Count`

A total of a group: how many rows. `name` is the field it makes. With `tone`, only rows of
that tone or worse.

### `First`

A total: the `field` of the group's oldest row that has it, as the field `name`.

### `Last`

A total: the `field` of the group's newest row that has it, as the field `name`.

### `Min`

A total: the smallest `field` among the group's rows, as the field `name`.

### `Max`

A total: the largest `field` among the group's rows, as the field `name`.

### `Sum`

A total: the `field` of the group's rows added up, as the field `name`.

### `Distinct`

A total: how many different values of `field` the group's rows have, as the field `name`.

### `Page`

What the tab shows, top to bottom: `Section`, `Text`, `Tiles`, `Timeline`, `Chart`,
`Table`. The app chooses sizes
and the narrow layout.

### `Section`

A heading: `label`.

### `Text`

A line of explanation: `text`.

### `Tiles`

A row of `Tile`s.

### `Tile`

A number with a label. `label` is its text and `count` the row set counted. With `tone`, only
rows of that tone or worse (and the tile is drawn in that tone); with `distinct`, the number
of different values of that field; with `where`, only the rows that pass.

Every tile has an icon beside its label. `icon` names it: a tone (`good`, `info`, `warning`,
`bad`, `critical`: that tone's mark, in its colour) or a picture of what is counted, drawn in
the accent colour:

| `icon` | Picture | For |
| --- | --- | --- |
| `file` | a document | files |
| `list` | a bulleted list | events, entries |
| `eye` | an eye | things watched or audited |
| `play` | ▶ | starts, runs |
| `power` | the power symbol | shutdowns |
| `stopwatch` | a stopwatch | delays, slow things |
| `certificate` | a certificate | certificates |
| `checklist` | a ticked list | checks |
| `sync` | two arrows in a circle | syncs |
| `clipboard` | a ticked clipboard | policy or settings applied |
| `globe` | a globe | names, places on the internet |
| `search` | a magnifying glass | lookups |
| `key` | a key | sign-ins |
| `lock` | a padlock | lockouts |
| `person` | a person | accounts |
| `calendar` | a calendar with a clock | scheduled things |
| `ethernet` | a computer with a network cable | network adapters |
| `ethernet-off` | a network drive crossed out | a cable unplugged |
| `wifi` | Wi-Fi waves | wireless networks |
| `link` | a chain link | connections, attempts to connect |
| `shield` | a shield | protection, threats |
| `package` | a box | app packages, installs |
| `drive` | a hard drive | drives, storage |
| `printer` | a printer | printers, print jobs |
| `terminal` | a command prompt | scripts, commands |
| `remote` | a remote control | remote sessions |
| `device` | a keyboard and a phone | devices, hardware |
| `clock` | a clock with an arrow | time, time syncs |
| `network` | computers on a network | addresses, shares |
| `fingerprint` | a fingerprint | identities, credentials |

Left out, the tile has its `tone`'s mark; a tile with neither is a mistake. A tile can show a
tone's mark without counting by tone (`icon="bad"` for failures picked out with `where`).

### `Timeline`

Rows as bars on a time axis: a span from its start to its end (one that has not ended runs on
to the end of the axis), an event as a mark. `of` is the row set: spans or `events`, not
groups. `lane` is the field whose values are the lanes, one above the other (left out: one
lane); `label` the field that names a bar, for its tooltip and for screen readers; `where`
leaves rows out, as for `Table`. A bar has its row's tone. A timeline shows at most 12 lanes
and the newest 1,000 bars, and says so when it leaves some out. Put the same rows in a
`Table` too: a picture alone tells a screen reader's user little.

### `Chart`

Rows as bars side by side, oldest first. `of` is the row set, `where` leaves rows out and
`title` is the chart's heading.

- With `value`: one bar per row that has that field, as tall as it (a number, a duration or
  a size), in the row's tone. `label` is the field that names a bar. The newest 120 are shown.
- Without `value`: rows counted over time. Each bar stands for the same length of time,
  picked from the range (a minute to a month) to give about 50 bars at most, and is split
  by tone. `of` can't be groups here: they are at no one time.

### `Table`

Rows with columns. `of` is the row set; `sort` is the order: fields separated by commas, each
optionally followed by `desc` (rows equal in all of them stay oldest first). `where` leaves
rows out: `Status != 0 and Duration > 100`. A comparison is a field, one of `=`, `!=`, `<`,
`<=`, `>`, `>=`, `contains`, and a value; several are joined with `and`. That is the whole
expression language.

### `Column`

A column of a `Table` or `Row`: `field`, and `label` for its heading. A table's own columns
need a label; a `Row`'s don't have headings.

### `Row`

Inside a `Table` or another `Row`: makes each row open to its detail rows (a group's rows, a
span's events), drawn with this `Row`'s columns. `sort` orders them, as for `Table`.
