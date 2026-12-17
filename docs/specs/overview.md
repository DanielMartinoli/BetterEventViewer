# The Overview's history on the visualisation engine: a spec for review

Status: **draft**, for a version after 1.1. Nothing here is built.

## Summary

The Overview page has three parts. The first, the summary (six tiles and "Most frequent
problems"), counts events across every administrative log. The other two, "Restarts and
shutdowns" and "App crashes", are pieced together by code of their own (`evtcore::history`),
and drawn by markup of their own (`ui/src/history.rs`).

The System log's **Restarts** tab and the Application log's **App crashes** tab answer the same
two questions through the visualisation engine, from definitions (`restarts.xml`,
`app-crashes.xml`). So the app has two sets of logic for each, with different wording, and
they can drift apart.

This spec moves the Overview's two history sections onto the engine: each is drawn from a
short block in the definition that already exists. The code that pieces them together and the
markup that draws them are deleted. The summary is not touched.

## Decisions so far

| Decided | |
| --- | --- |
| The summary | Stays as it is, on its own counting code. It is out of this spec entirely (see [Why not the summary](#why-not-the-summary)). |
| When | After 1.1. Nothing of this is in 1.1. |

## Goals

- One set of logic for restarts and one for app crashes: the definitions'.
- The Overview's sections and the logs' tabs say the same thing in the same words.
- No log-specific code left in the app for these two sections: what a section shows is in its
  definition.
- The sections get what every visualisation has: rows that open in place, the same keyboard
  use and screen reader names, the same look.
- The Overview opens as fast as it does now.

## Not in scope

- The summary: its tiles, "Most frequent problems", and how they are read.
- A search box or a time range on the Overview.
- Blocks on the Overview from definitions other than Restarts and App crashes. The mechanism
  allows them; which ones to add is a later decision.
- Live updates of the Overview: it is read when opened and on Refresh, as now.

## Why not the summary

It was considered and left out, for these reasons.

- The engine reads one log's events, keeps them, and builds rows from them. The summary is a
  count across every enabled administrative log (88 on the PC this was measured on) that keeps
  nothing.
- Moving it would need three additions to the engine that only the summary would use: many
  logs as one source, reading events without their XML, and counting with no cap. That moves
  the Overview's special cases into the engine; it does not remove them.
- The engine stops at 50,000 events. A busy server's Security log has more than that in 7
  days, so the week's totals would be wrong there.
- The summary's own code is about 60 lines of counting, and it works.

## What you see

### Today

| Section | Rows | Columns | A row |
| --- | --- | --- | --- |
| Restarts and shutdowns (last 30 days) | One per time Windows stopped, newest first, 30 at most | When, What happened, Why, Started by, Started again | Opens the System log with its event selected |
| App crashes (last 30 days) | One per crash or hang, newest first, 30 at most | When, Application, What happened, Why | Opens the Application log with its event selected |

In a narrow window each row is stacked: what happened and when on one line, why and who under
it.

### After

| Section | Rows | Columns | A row |
| --- | --- | --- | --- |
| Restarts (last 30 days) | One per time Windows ran, newest first | Started, Ran for, Ended, Started after, Stop code, Shut down by, Reason | Opens to its events in place. Enter on an event opens the System log with it selected |
| App crashes (last 30 days) | One per app, the one that crashed last first | App, Times, Version, Module, Exception code, .NET exception, Last seen | Opens to its crashes in place. Enter on a crash opens the Application log with it selected |

Each section's heading has a link to the full tab ("Restarts" in the System log, "App
crashes" in the Application log), which has the tiles, the chart, the time range and search.

The tables are the engine's: in a narrow window they keep their columns and scroll sideways,
as on a tab. They are not stacked.

### What changes for the person using it

- **Restarts are listed by run, not by shutdown.** Today a row is one shutdown, with the
  start that followed. After, a row is one run of Windows: when it started and what came
  before (a normal start, an unexpected shutdown, a bug check), how long it ran, and how it
  ended (who asked, and why). The same facts, arranged as the Restarts tab arranges them.
- **App crashes are listed by app, not one by one.** A row is an app, with how many times it
  crashed; it opens to each crash.
- **Rows open in place.** Today a row is a link that leaves the page.
- **The narrow layout is the tabs'.**

These are visible changes to the first page a person sees. They are the price of one set of
logic; see [Open questions](#open-questions) for the alternative.

## The definition

A definition can have an `Overview` block beside its `Page`. The block is what the definition
puts on the Overview page: a heading and one table.

```xml
<!-- In restarts.xml, after </Page>. -->
<Overview label="$(overview)" last="30d" order="10">
  <Table of="Runs" sort="Start desc">
    <Column field="Start" label="$(col.start)" />
    <Column field="Duration" label="$(col.ran)" />
    <Column field="End" label="$(col.end)" />
    <Column field="After" label="$(col.after)" />
    <Column field="BugCheck" label="$(col.bugcheck)" />
    <Column field="By" label="$(col.by)" />
    <Column field="Reason" label="$(col.reason)" />
    <Row sort="Time">
      <Column field="Time" />
      <Column field="Step" />
      <Column field="By" />
      <Column field="Reason" />
    </Row>
  </Table>
</Overview>
```

- `label`: the section's heading, a string key.
- `last`: how far back the section reads (`30d`). Its own, not the tab's: the App crashes
  tab starts at 7 days, its section reads 30.
- `order`: where the section goes among the others, lowest first. The definitions say the
  order; the app has no list of them.
- It holds one `Table`, written as in a `Page`. Tiles, charts and timelines stay on the tab.
- A definition with an `Overview` block has one `AppliesTo`, with no `*`: the section reads
  that log.

The section uses the definition's own `Events`, `Field`, `Spans` and `Groups`. Nothing is
defined twice.

### What the definitions can't say yet

What `evtcore::history` works out today, and where it goes.

**Restarts**

| Today | After |
| --- | --- |
| A bug check has Windows' name for it (`DRIVER_POWER_STATE_FAILURE` for `0x9f`) | A new value kind, `as="bugcheck"`: the code with Windows' own name. The one addition to the engine's values. |
| Restart or shutdown, from what the power manager was asked to do (Kernel-Power 109) | Read 109 in the definition; its action named with `Value`s. |
| Restart or shutdown, guessed from a start within 15 minutes of the request | Dropped. 109 and the request's own kind (`param5`) say it. |
| The power button was held down (Kernel-Power 41) | A field of 41 in the definition, named with `Value`s. |
| A reason given afterwards for an unexpected shutdown (User32 1076) | Read 1076 in the definition. |
| When an unexpected shutdown happened, as Windows writes it (EventLog 6008) | Fields of 6008 in the definition. |
| Starts and stops from EventLog 6005 and 6006 when the log has no Kernel-General 12 | Dropped. Every supported Windows logs 12 and 13. |
| Each start explained by the events before and after it | The definition's `Runs`: a run's row has how it started and how it ended. No row reads from the run before it. |

**App crashes**

| Today | After |
| --- | --- |
| A .NET crash's two events (Application Error 1000, .NET Runtime 1026) are one row, matched by app and time within 30 seconds | The definition counts crash reports, not events, so an app's count is right. In an app's opened rows the two events are two rows. |
| An exception's name from Windows (`0xc0000005`) | Already there: `as="ntstatus"`. |
| App and version in one cell | Two columns. |

The additions to the definitions (109, 1076, the power button, 6008's time) also improve the
Restarts tab.

## How it is built

### The engine (`core/src/visual`)

- `Overview` in the definition format: read, checked (one `AppliesTo`, one `Table`, row sets
  that exist) and documented in `docs/VISUALISATIONS.md`.
- Building a model from a definition's `Overview` block instead of its `Page`: the same row
  sets, another list of items.
- `as="bugcheck"`, from `names::bugcheck`, which exists.

Nothing about reading changes: a section is read as a tab is, narrowed by Windows to the
definition's event IDs and its time range.

### The renderer (`ui/src/visual.rs`)

This is the largest piece. The renderer assumes it draws one definition on a tab of the open
log. About 40 places in it use the open view, the Events tab, the event list or the preview
pane. To draw a section on the Overview:

- **A page's state is its own.** The model, the events, the tables and what is open in them
  are kept per page, not once for the window. The tab has one page; the Overview has one per
  section.
- **Where a page reads from** is given to it: the open view (a tab), or the definition's own
  log (a section).
- **What Enter does on an event** is given to it: go to the event in the Events tab (a tab),
  or open the event's log with it selected (a section; `reveal_event`, which exists).
- **What a selected row does** is given to it: show its event in the preview pane (a tab), or
  nothing (the Overview has no event list to select in).
- The page's frame (what was read, the time range) belongs to the tab, not to the page.

Done first and alone, this changes nothing a person sees, and the 34 visualisation tests say
so.

### The Overview (`ui/src/overview.rs`)

- After the summary, one section for each definition with an `Overview` block, in their
  `order`. Each is read in the background, alongside the summary, and drawn when it is ready.
- A section whose log can't be read says why, as now.
- The heading's link opens the log on the definition's tab. Opening a log on a named tab is
  new.
- Refresh reads the sections again.

### What is deleted

| | Lines |
| --- | --- |
| `core/src/history.rs`, with its tests | 548 |
| `ui/src/history.rs` | 316 |
| `core/examples/history.rs`, `core/tests/history.rs` | small |
| 37 strings (`history.*`, `crash.*`, the sections' `overview.*`) | |

`names::bugcheck` stays: the new value kind uses it. `stacked_row` stays: the summary's narrow
layout uses it.

## Accessibility and translation

- A section's table is the engine's: a list whose rows say their status, their cells and
  whether they are open, with the tabs' keys. Today's rows are buttons.
- Each section's heading is a heading for screen readers, as now.
- The sections' text moves to the definitions' own string tables, each entry with its comment
  for the translator.
- The `accessibility` test already audits the Overview; it then covers the sections' tables.

## Testing

- **Engine tests** for the `Overview` block (what is allowed, what is refused, the model it
  gives) and for `as="bugcheck"`.
- **The cases `evtcore::history`'s tests cover today** become checks of the definitions over
  their sample logs: a requested restart, a requested shutdown, an unexpected shutdown, a bug
  check, a start with nothing before it, a .NET crash with both its events. The samples
  (`core/tests/samples/restarts.evtx`, `app-crashes.evtx`) get the cases they lack, made in
  Windows Sandbox.
- **Old against new** on a real PC before the old code is deleted, counts only: the number of
  shutdowns the old code finds and the number of runs the definition finds, and the same for
  crashes. A difference is explained or fixed.
- **The `overview` UI test** is rewritten for rows that open in place and Enter that goes to
  the log. `visual-restarts` and `visual-app-crashes` cover the definitions' additions.
- **Screenshots** of the Overview at each width, light, dark and a contrast theme, from a
  test instance on sample data.
- **Speed**: the time from opening the Overview to its last section drawn, before and after.

## Steps

Three changes, each its own pull request.

1. **The renderer's pages.** A page's state, source and actions are its own. Nothing visible
   changes.
2. **The format and the definitions.** `Overview` blocks and `as="bugcheck"` in the engine;
   109, 1076, the power button and 6008's time in `restarts.xml`. The Restarts tab gains
   those; the Overview is as before.
3. **The Overview.** The sections drawn from the blocks, the heading links, the old code and
   strings deleted, tests and documents updated.

Steps 1 and 2 can ship without step 3.

## Risks

- **It is the first page.** A fault here is seen by everyone. Step 3 is small because steps 1
  and 2 are done and tested before it.
- **The renderer change is wide.** It touches most of a 2,000-line file. It is guarded by
  every visualisation test, and it ships alone.
- **People who know today's lists** find them arranged differently.
- **Speed.** On the PC this was measured on, the two tabs read 13 and 17 events in 19 and
  82 ms. A section reads the same way, over 30 days. Today's time has not been measured, so
  there is nothing yet to compare with.

## Open questions

1. **By run and by app, or as today?** This spec lists restarts by run and crashes by app, as
   the tabs do. Keeping today's lists (one row per shutdown, one per crash) needs more from
   the engine: a row that reads from the row before it, and two events joined into one row by
   app and time. Recommended: as the tabs do.
2. **The narrow layout.** The sections would scroll sideways where the summary above them
   stacks its rows. Recommended: accept it, and look at the screenshots before deciding
   whether the summary should follow.
3. **Other definitions on the Overview.** Disks predicted to fail, threats Defender found and
   services that crashed are candidates. Recommended: none in the first version.
4. **The headings.** "Restarts and shutdowns" and "App crashes" today; the tabs are "Restarts"
   and "App crashes". Recommended: the tabs' names.
