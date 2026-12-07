# Visualisation definitions: the reference

A visualisation is another way to look at one log: a grouped table, a timeline, a chart. Each is described by a *definition*, an XML file in `ui/src/visuals` that ships
inside the app. The engine (`core/src/visual`) reads the definition and the log's events and
produces what to draw; a definition holds no code.

This page lists every element and attribute. A test checks that it does, so it can't fall
behind the engine. The design and the reasons are in [specs/visualisations.md](specs/visualisations.md);
the definitions themselves are the examples (`dns.xml` is the fullest).

## Working on a definition

- **Try it:** `cargo run --example visual -- ui/src/visuals/dns.xml target/sample-logs/dns.evtx`
  prints what the app would show for a saved log (or a log's name).
- **Mistakes are build errors.** An unknown element or attribute, a field or row set that
  doesn't exist, a missing string: each fails `build.ps1 -Check` with the file and line.
- **Sample logs** are made in Windows Sandbox (`tools\sandbox\run-sample-logs.ps1`), never
  copied from a real PC.
- **Start with a comment** that says what the log records and which events matter.

## Text

Text a person reads is a string key, `$(key)`. Each definition has its own string file,
`ui/Strings/en-US/Visualisations/<name>.resw` for `ui/src/visuals/<name>.xml`. A key is looked
up there, then in the app's `Resources.resw`. A key in both files, a key in neither, and an
entry the definition doesn't use are build errors. Text that is the same in every language (a
record type such as `AAAA`) may be written as it is.

## Fields every event has

`Time`, `EventID`, `Level`, `Provider`, `Log`, `Computer`, `User`, `ProcessID`, `ThreadID`,
`ActivityID`, `Task`, `Opcode`, `Keywords`.

## Row sets

Tables and tiles show *row sets*. `events` always exists: one row per event read. `Spans` and
`Groups` make others, and a set can build on one defined above it.

A row has a *tone*, the one notion of status: `good`, `info`, `warning`, `bad`, `critical`. An
event's tone is its level. Counting "failed" rows is counting rows of tone `bad` or worse.

## Elements

### `Visualisation`

The root. `name` is the tab's name, a string key. It holds, in any order: `AppliesTo`,
`Events`, `Field`, `Spans`, `Groups` and one `Page`. A `Field`, `Spans` or `Groups` can only
name what is defined above it.

### `AppliesTo`

`channel`: the log this is for. Several `AppliesTo` are allowed, and a name may end in `*`.

### `Events`

Which events are read. All attributes are optional.

- `ids`: event IDs, in the Filter dialog's syntax (`3006,3008-3011`, `-213` to leave one out).
- `providers`: provider names, separated by commas.
- `levels`: any of `critical`, `error`, `warning`, `information`, `verbose`.
- `last`: the default range: `30m`, `1h`, `7d`.
- `max`: the most events read, newest first (50,000 when left out).

### `Field`

A named value of an event. `name` is what the rest of the definition calls it.

- `data`: a field of the event's own data, by the name its publisher gives it. Several names
  (`data="QueryStatus, Status"`) mean the first of them the event has a value for.
- `path`: a path into the event's XML, for nested data: element names separated by `/`, `*`
  for any one element, `@name` for an attribute at the end. The first match is used. A field
  has `data` or `path`, not both.
- `of`: another field's value, usually to name its values (what each event ID means). With
  `data` or `path` as well, it is read when the event has none of those.
- `ids`: the field exists only for these events. For publishers that reuse a data name with
  a different meaning per event.
- `as`: what the value is: `text` (the default), `number`, `hex`, `time`, `duration` (a number
  of milliseconds), `size` (bytes), `win32`, `hresult`, `ntstatus`, `sid`, `guid`. Numbers are
  decimal, or hexadecimal with `0x`; an `hresult` or `ntstatus` of exactly eight hexadecimal
  digits is hexadecimal without it. Error codes other than 0 are shown with Windows' text.

### `Value`

Inside a `Field`: a name and a tone for particular values. `is` is the value, or several
separated by commas; `text` is what to show for it; `tone` is its tone. At least one of
`text` and `tone` is needed. The first `Value` that matches is used.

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
  tones. Left out: the worst level among the span's
  events. A start with no end is an unfinished span: `warning`, or worse when its `tone`
  field says so (a start event that is itself a failure).
- `where`: which spans are kept (see `Table`).

### `Groups`

Gathers the rows of another set that share a value. `name` is the row set's name, `of` the
set grouped, `by` the field they share (rows without it are in no group), `where` which rows
are counted. A group's fields are the `by` field and its totals; its tone is its worst row's;
it opens to its rows.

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
