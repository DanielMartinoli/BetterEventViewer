//! The visualisation definitions that ship with the app (`ui/src/visuals`), run over sample
//! logs made for them in Windows Sandbox (`tests/samples`, from `tools/sandbox`): each case
//! the samples were made to hold must come out as the definition means it to.
//!
//! The samples are made again from time to time, so the tests check what a case looks like,
//! not how many events there happen to be.

use std::path::{Path, PathBuf};

use evtcore::visual::{self, Definition, Item, Model, RowModel, TableModel, TileModel, Tone, Value};
use evtcore::{Session, Target};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

/// The model of a definition for its sample log, with each text as its key in brackets.
fn model(definition: &str, sample: &str) -> Model {
    let source = std::fs::read_to_string(repo().join(format!("ui/src/visuals/{definition}.xml"))).unwrap();
    let def = Definition::parse(&source).unwrap_or_else(|e| panic!("{definition}.xml: {e}"));
    let log = repo().join(format!("core/tests/samples/{sample}.evtx"));
    let (events, capped) = visual::read(&Session::local(), &Target::file(&log.to_string_lossy()), &def, 0).expect("the sample log");
    assert!(!events.is_empty() && !capped, "{sample}.evtx has events for {definition}.xml");
    visual::build(&def, &events, capped, &|key| format!("[{key}]"))
}

fn tiles(m: &Model) -> &[TileModel] {
    m.items.iter().find_map(|i| if let Item::Tiles(t) = i { Some(t.as_slice()) } else { None }).expect("tiles")
}

fn table(m: &Model) -> &TableModel {
    m.items.iter().find_map(|i| if let Item::Table(t) = i { Some(t) } else { None }).expect("a table")
}

fn tile(m: &Model, label: &str) -> u64 {
    tiles(m).iter().find(|t| t.label == label).unwrap_or_else(|| panic!("a tile {label}")).value
}

/// The top row whose first cell is `name`.
fn row<'a>(t: &'a TableModel, name: &str) -> &'a RowModel {
    t.rows.iter().find(|r| r.cells[0].key().eq_ignore_ascii_case(name)).unwrap_or_else(|| panic!("a row for {name}"))
}

fn number(r: &RowModel, column: usize) -> i64 {
    r.cells[column].numeric().unwrap_or_else(|| panic!("a number in column {column}"))
}

/// Whether any of a row's detail rows has this text in a column.
fn has(r: &RowModel, column: usize, text: &str) -> bool {
    r.children.iter().any(|c| c.cells[column].text.as_deref() == Some(text))
}

#[test]
fn dns_lookups() {
    let m = model("dns", "dns");
    let t = table(&m);
    // The tiles agree with the table.
    assert_eq!(tile(&m, "[names]"), t.rows.len() as u64);
    assert_eq!(tile(&m, "[lookups]"), t.rows.iter().map(|r| number(r, 1) as u64).sum::<u64>());
    assert_eq!(tile(&m, "[failed]"), t.rows.iter().map(|r| number(r, 2) as u64).sum::<u64>());
    for r in &t.rows {
        assert_eq!(number(r, 1) as usize, r.children.len(), "a name opens to its lookups");
    }
    // Names with failures come first.
    assert!(number(&t.rows[0], 2) > 0);

    // A name that does not exist: every lookup failed, and the steps say why.
    let invalid = row(t, "name.invalid");
    assert_eq!(invalid.tone, Tone::Bad);
    assert_eq!(number(invalid, 2), number(invalid, 1));
    for lookup in &invalid.children {
        assert_eq!(lookup.tone, Tone::Bad);
        assert!(lookup.cells[3].numeric().is_some(), "a finished lookup has a duration");
        assert!(has(lookup, 1, "[step.notfound]") && has(lookup, 1, "[step.sent]"));
    }

    // A name with no records of one type is not a failure.
    assert_eq!(number(row(t, "nosuch.example.com"), 2), 0);

    // A name from the hosts file is answered from the cache: nothing is sent to a server.
    let hosts = row(t, "hosts.example.net");
    assert_eq!((hosts.tone, hosts.children.len()), (Tone::Good, 1));
    let lookup = &hosts.children[0];
    assert!(has(lookup, 1, "[step.cache.answered]") && !has(lookup, 1, "[step.sent]"));
    let answered = lookup.children.iter().find(|c| c.cells[1].text.as_deref() == Some("[step.cache.answered]")).unwrap();
    assert_eq!((answered.cells[3].value.clone(), answered.cells[3].tone), (Value::Number(0), Some(Tone::Good)));

    // A name asked twice of a server that lets answers be kept: one lookup goes to the
    // server, a later one is answered from the cache.
    let twice = row(t, "example.org");
    assert!(twice.children.iter().any(|l| has(l, 1, "[step.sent]")));
    assert!(twice.children.iter().any(|l| l.tone == Tone::Good && has(l, 1, "[step.cache.answered]") && !has(l, 1, "[step.sent]")));

    // Lookups are newest first, and their steps in order.
    for r in &t.rows {
        assert!(r.children.windows(2).all(|w| w[0].cells[0].numeric() >= w[1].cells[0].numeric()));
        for lookup in &r.children {
            assert!(lookup.children.windows(2).all(|w| w[0].cells[0].numeric() <= w[1].cells[0].numeric()));
            assert!(lookup.event.is_some() && lookup.children.iter().all(|s| s.event.is_some()));
        }
    }
}

#[test]
fn certificates() {
    let m = model("certificates", "capi2");
    let t = table(&m);
    assert_eq!(tile(&m, "[certificates]"), t.rows.len() as u64);
    assert_eq!(tile(&m, "[checks]"), t.rows.iter().map(|r| number(r, 1) as u64).sum::<u64>());
    assert_eq!(tile(&m, "[failed]"), t.rows.iter().map(|r| number(r, 2) as u64).sum::<u64>());

    // The certificate nothing trusts: its checks failed, with Windows' text for why.
    let untrusted = row(t, "Sample Untrusted");
    assert_eq!(untrusted.tone, Tone::Bad);
    assert!(number(untrusted, 2) > 0 && number(untrusted, 1) as usize == untrusted.children.len());
    let failed = untrusted.children.iter().find(|c| c.tone == Tone::Bad).expect("a failed check");
    // CERT_E_UNTRUSTEDROOT, written in the log as "800B0109".
    assert_eq!(failed.cells[2].value, Value::Number(0x800B_0109));
    assert!(failed.cells[2].text.as_deref().is_some_and(|t| !t.is_empty()) && failed.cells[2].tone == Some(Tone::Bad));
    assert!(failed.cells[3].key().to_lowercase().ends_with(".exe"), "the process that asked");

    // A check that passed says so.
    assert!(t.rows.iter().flat_map(|r| &r.children).any(|c| c.cells[2].text.as_deref() == Some("[result.ok]")));
    // Every check names what it was.
    assert!(t.rows.iter().flat_map(|r| &r.children).all(|c| c.cells[1].text.as_deref().is_some_and(|s| s.starts_with("[check."))));
}

#[test]
fn scheduled_tasks() {
    let m = model("tasks", "tasks");
    let t = table(&m);
    assert_eq!(tile(&m, "[tasks]"), t.rows.len() as u64);
    assert_eq!(tile(&m, "[runs]"), t.rows.iter().map(|r| number(r, 1) as u64).sum::<u64>());
    assert_eq!(tile(&m, "[failed]"), 2);

    // A task that works, run twice.
    let works = row(t, r"\Sample\Backup files");
    assert_eq!((works.tone, number(works, 1), number(works, 2)), (Tone::Good, 2, 0));
    assert_eq!(works.cells[5].text.as_deref(), Some("[result.ok]"));
    for run in &works.children {
        assert_eq!(run.tone, Tone::Good);
        assert!(has(run, 1, "[step.action.started]") && has(run, 1, "[step.action.completed]"));
    }

    // An action that returns an error: the log calls it completed, at level Information.
    let fails = row(t, r"\Sample\Sync settings");
    assert_eq!((fails.tone, number(fails, 2)), (Tone::Bad, 1));
    let run = &fails.children[0];
    assert_eq!((run.tone, run.cells[3].tone), (Tone::Bad, Some(Tone::Bad)));
    assert_ne!(run.cells[3].numeric(), Some(0));

    // A task whose program is missing never starts: a run with no duration, and why.
    let missing = row(t, r"\Sample\Clean up");
    assert_eq!((missing.tone, number(missing, 2)), (Tone::Bad, 1));
    let run = &missing.children[0];
    assert_eq!(run.cells[1].text.as_deref(), Some("[step.nostart]"));
    assert!(run.cells[2].is_empty() && run.children.is_empty());
    // ERROR_FILE_NOT_FOUND as an HRESULT.
    assert_eq!(run.cells[3].value, Value::Number(0x8007_0002));

    // A task that takes a few seconds.
    let slow = row(t, r"\Sample\Build index");
    assert!(matches!(slow.cells[3].value, Value::Duration(ticks) if ticks >= 2 * 10_000_000), "{:?}", slow.cells[3]);
}

fn timeline(m: &Model) -> &visual::TimelineModel {
    m.items.iter().find_map(|i| if let Item::Timeline(t) = i { Some(t) } else { None }).expect("a timeline")
}

#[test]
fn device_policy_syncs() {
    let m = model("device-sync", "device-management-sync");
    let t = table(&m);
    // A sync that works, one that cannot reach its server, one that never ends: newest first.
    assert_eq!((tile(&m, "[sessions]"), tile(&m, "[failed]")), (3, 1));
    let tones: Vec<Tone> = t.rows.iter().map(|r| r.tone).collect();
    assert_eq!(tones, [Tone::Warning, Tone::Bad, Tone::Good]);
    let (unfinished, failed, worked) = (&t.rows[0], &t.rows[1], &t.rows[2]);
    assert!(unfinished.cells[1].is_empty() && unfinished.cells[2].is_empty(), "no duration and no result yet");
    assert!(unfinished.cells[3].key().starts_with("https://"), "the server, from the start event");
    // The failure's result is the session's, and the event that explains it is under it.
    assert_eq!(failed.cells[2].value, Value::Number(0x8007_2EE7));
    assert!(failed.children.iter().any(|c| c.tone == Tone::Bad && c.cells[2].text.as_deref() == Some("[step.noconnect]")));
    assert_eq!(worked.cells[2].text.as_deref(), Some("[result.ok]"));
    assert_eq!(worked.children.iter().filter(|c| c.cells[2].text.as_deref() == Some("[step.sent]")).count(), 2);

    // The same sessions on the timeline: one lane (one server), a bar each, oldest first.
    let line = timeline(&m);
    assert_eq!(line.lanes.len(), 1);
    let bars = &line.lanes[0].bars;
    assert_eq!(bars.iter().map(|b| b.tone).collect::<Vec<_>>(), [Tone::Good, Tone::Bad, Tone::Warning]);
    assert!(bars[0].end.is_some() && bars[2].end.is_none() && bars.iter().all(|b| b.span && b.event.is_some()));
    assert_eq!((line.start, line.end), (bars[0].start, bars[2].start));
}

fn charts(m: &Model) -> Vec<&visual::ChartModel> {
    m.items.iter().filter_map(|i| if let Item::Chart(c) = i { Some(c) } else { None }).collect()
}

fn tables(m: &Model) -> Vec<&TableModel> {
    m.items.iter().filter_map(|i| if let Item::Table(t) = i { Some(t) } else { None }).collect()
}

fn text(r: &RowModel, column: usize) -> &str {
    r.cells[column].text.as_deref().unwrap_or_default()
}

#[test]
fn group_policy() {
    let m = model("group-policy", "group-policy");
    let t = table(&m);
    assert_eq!(tile(&m, "[runs]"), t.rows.len() as u64);
    assert_eq!(tile(&m, "[failed]"), t.rows.iter().filter(|r| r.tone >= Tone::Bad).count() as u64);
    // Policy was applied at start-up, at sign-in and by hand: each run says why.
    for why in ["[why.boot]", "[why.logon]", "[why.manual]"] {
        assert!(t.rows.iter().any(|r| text(r, 1) == why), "a run with {why}");
    }
    assert!(t.rows.iter().all(|r| !text(r, 1).is_empty() && !r.cells[2].is_empty() && r.cells[3].numeric().is_some()));

    // The run with the policy file that could not be read: Windows says it completed, the
    // registry extension says it failed, and the run counts as failed.
    let failed = t.rows.iter().find(|r| text(r, 5) == "[problem.failed]").expect("a run whose extension failed");
    assert_eq!((failed.tone, text(failed, 4)), (Tone::Bad, "[outcome.done]"));
    let extension = failed.children.iter().find(|c| text(c, 1) == "[step.extension.failed]").expect("the extension's event");
    assert_eq!((extension.tone, extension.cells[2].key().as_str()), (Tone::Bad, "Registry"));
    assert!(extension.cells[4].numeric().is_some_and(|code| code != 0) && extension.cells[4].tone == Some(Tone::Bad));

    // A run that applied the policy: its extension, and how long it took.
    let applied = t
        .rows
        .iter()
        .find(|r| r.tone == Tone::Good && r.children.iter().any(|c| text(c, 1) == "[step.extension.done]"))
        .expect("a clean run");
    let done = applied.children.iter().find(|c| text(c, 1) == "[step.extension.done]").unwrap();
    assert!(matches!(done.cells[3].value, Value::Duration(_)) && text(applied, 5).is_empty());
    // An error logged during a run that is otherwise fine does not make it a failed run.
    assert!(t.rows.iter().any(|r| r.tone == Tone::Good && r.children.iter().any(|c| c.tone == Tone::Bad)));

    // The timeline: the computer's policy and users', every run a bar, the failed one too.
    let line = timeline(&m);
    let lanes: Vec<&str> = line.lanes.iter().map(|l| l.name.text.as_deref().unwrap_or_default()).collect();
    assert_eq!(lanes.len(), 2);
    assert!(lanes.contains(&"[half.computer]") && lanes.contains(&"[half.user]"), "{lanes:?}");
    assert_eq!(line.lanes.iter().map(|l| l.bars.len()).sum::<usize>(), t.rows.len());
    let computer = line.lanes.iter().find(|l| l.name.text.as_deref() == Some("[half.computer]")).unwrap();
    assert!(computer.bars.iter().any(|b| b.tone == Tone::Bad));
    assert!(computer.bars.iter().all(|b| b.label.text.as_deref() != Some("[why.logon]")), "sign-in is a user's");
    assert!(line.lanes.iter().all(|l| l.bars.windows(2).all(|w| w[0].start <= w[1].start)));
}

#[test]
fn start_up_and_shutdown() {
    let m = model("boot", "boot");
    let (starts, shutdowns) = (tile(&m, "[starts]"), tile(&m, "[shutdowns]"));
    assert!(starts >= 3 && shutdowns >= 2, "{starts} start-ups, {shutdowns} shutdowns");
    let charts = charts(&m);
    assert_eq!(charts.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["[chart.start]", "[chart.shutdown]"]);
    // A bar for each start-up, as tall as the time it took, oldest first.
    let chart = charts[0];
    assert_eq!((chart.columns.len() as u64, chart.counts, chart.truncated), (starts, false, false));
    assert!(chart.columns.iter().all(|b| b.height > 0 && matches!(b.value.value, Value::Duration(_)) && b.event.is_some()));
    assert!(chart.columns.windows(2).all(|w| w[0].time <= w[1].time));
    assert_eq!(chart.max, chart.columns.iter().map(|b| b.height).max().unwrap());
    // Start-ups take seconds, not milliseconds or hours.
    assert!(
        chart.columns.iter().all(|b| (10_000_000..36_000_000_000).contains(&b.height)),
        "{:?}",
        chart.columns.iter().map(|b| b.height).collect::<Vec<_>>()
    );
    assert_eq!(charts[1].columns.len() as u64, shutdowns);

    // The same start-ups in a table, newest first: the whole time is at least the time to
    // the desktop, and Windows' own rating is there.
    let tables = tables(&m);
    let table = tables[0];
    assert_eq!(table.rows.len() as u64, starts);
    assert!(table.rows.windows(2).all(|w| w[0].cells[0].numeric() >= w[1].cells[0].numeric()));
    for r in &table.rows {
        assert!(r.cells[2].numeric() >= r.cells[3].numeric() && r.cells[3].numeric() > Some(0));
        assert!(!text(r, 1).is_empty() && r.event.is_some());
    }

    // What slowed them down, when Windows named anything: each opens to the times it did.
    let culprits = tables[1];
    assert_eq!(tile(&m, "[culprits]"), culprits.rows.len() as u64);
    for r in &culprits.rows {
        assert!(!r.cells[0].is_empty() && number(r, 1) as usize == r.children.len());
        assert!(r.children.iter().all(|c| text(c, 1).starts_with("[what.") && c.event.is_some()));
    }
    assert!(culprits.rows.windows(2).all(|w| w[0].cells[2].numeric() >= w[1].cells[2].numeric()), "whatever cost most first");
}
