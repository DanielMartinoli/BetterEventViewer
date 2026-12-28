//! The visualisation definitions that ship with the app (`ui/src/visuals`), run over sample
//! logs made for them in Windows Sandbox (`tests/samples`, from `tools/sandbox`): each case
//! the samples were made to hold must come out as the definition means it to.
//!
//! The samples are made again from time to time, so the tests check what a case looks like,
//! not how many events there happen to be.

use evtcore::visual::{self, Definition, Item, Model, RowModel, TableModel, TileModel, Tone, Value};
use evtcore::{Session, Target};

mod common;
use common::repo;

/// The model of a definition (`ui/src/visuals/<name>.xml`) for its sample log
/// (`tests/samples/<name>.evtx`), with each text as its key in brackets.
fn model(name: &str) -> Model {
    let source = std::fs::read_to_string(repo().join(format!("ui/src/visuals/{name}.xml"))).unwrap();
    let def = Definition::parse(&source).unwrap_or_else(|e| panic!("{name}.xml: {e}"));
    let log = repo().join(format!("core/tests/samples/{name}.evtx"));
    let (events, capped) = visual::read(&Session::local(), &Target::file(&log.to_string_lossy()), &def, 0).expect("the sample log");
    assert!(!events.is_empty() && !capped, "{name}.evtx has events for {name}.xml");
    // Each text as its key in brackets; the app's list pattern as it is, which flags are named with.
    let key = |key: &str| if key == "visual.list" { "{list}, {item}".to_string() } else { format!("[{key}]") };
    visual::build(&def, &events, capped, &key)
}

/// Windows narrows what is read to the definition's event IDs and time (a query of its own).
/// That must never lose an event: for every definition with a sample, on its own and in a
/// view of several logs, with and without a time, the events are the ones found by looking
/// at every event of the log.
#[test]
fn windows_narrows_the_reading_without_losing_events() {
    let session = Session::local();
    let mut narrowed = 0;
    for entry in std::fs::read_dir(repo().join("ui/src/visuals")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        let log = repo().join(format!("core/tests/samples/{name}.evtx"));
        if path.extension().is_none_or(|e| e != "xml") || !log.exists() {
            continue;
        }
        let def = Definition::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let file = log.to_string_lossy().to_string();
        let list = Target::List(format!("<QueryList><Query Id=\"0\"><Select Path=\"file://{file}\">*</Select></Query></QueryList>"));
        let records = |target: &Target, since: u64, narrow: bool| -> Vec<u64> {
            let (events, _) = visual::read_as(&session, target, &def, since, narrow).unwrap_or_else(|e| panic!("{name}: {e:?}"));
            events.iter().map(|e| e.record_id).collect()
        };
        let all = records(&Target::file(&file), 0, false);
        assert_eq!(records(&Target::file(&file), 0, true), all, "{name}: the events of the file");
        assert_eq!(records(&list, 0, true), all, "{name}: the events of a view");
        // From the middle event on, whatever order the file stores them in.
        let (events, _) = visual::read_as(&session, &Target::file(&file), &def, 0, false).unwrap();
        let since = events[events.len() / 2].time;
        let newer: Vec<u64> = events.iter().filter(|e| e.time >= since).map(|e| e.record_id).collect();
        assert_eq!(records(&Target::file(&file), since, true), newer, "{name}: since a time");
        narrowed += usize::from(def.events.xpath(0).is_some());
    }
    assert!(narrowed > 20, "most definitions name their event IDs ({narrowed} do)");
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
    let m = model("dns");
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
    let m = model("certificates");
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
    let m = model("tasks");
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
    let m = model("device-sync");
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

#[test]
fn device_management() {
    let m = model("device-management");
    let [policies, apps, commands] = tables(&m)[..] else { panic!("three tables") };
    assert_eq!(tile(&m, "[policies]"), policies.rows.len() as u64);
    assert_eq!(tile(&m, "[apps]"), apps.rows.len() as u64);
    assert_eq!((tile(&m, "[policies.failed]"), tile(&m, "[apps.failed]"), tile(&m, "[commands.failed]")), (1, 3, 2));

    // The camera policy: set to 0, then 1, then refused 7. Failures first; its value is the
    // last one set, and what was done to it opens under it, newest first.
    let camera = &policies.rows[0];
    assert_eq!((camera.cells[0].key().as_str(), camera.cells[1].key().as_str()), ("AllowCamera", "Camera"));
    assert_eq!((camera.tone, camera.cells[2].value.clone(), text(camera, 3)), (Tone::Bad, Value::Number(1), "[step.set.failed]"));
    assert_eq!((number(camera, 5), text(camera, 6)), (1, "[for.device]"));
    let refused = &camera.children[0];
    assert_eq!(
        (refused.tone, refused.cells[2].value.clone(), refused.cells[3].numeric()),
        (Tone::Bad, Value::Number(7), Some(0x8600_0011))
    );
    assert_eq!(camera.children.len(), 3);
    assert!(refused.cells[4].key().len() == 36, "the enrollment that asked");
    // A text value; a policy removed is not set.
    assert_eq!(row(policies, "ConfigureTimeZone").cells[2].value, Value::Text("Pacific Standard Time".into()));
    let removed = row(policies, "AllowCortana");
    assert_eq!((text(removed, 2), text(removed, 3)), ("[value.none]", "[step.deleted]"));
    assert_eq!(row(policies, "AllowClipboardHistory").tone, Tone::Info);

    // MSI apps by product code (real installs, through local management); an MSIX app a
    // command failed for, by the package family in the command's URI.
    let installed = row(apps, "{6A1F3C2E-1B4D-4E7A-9C0B-1D2E3F405161}");
    assert_eq!(
        (installed.tone, text(installed, 1), text(installed, 2), text(installed, 5)),
        (Tone::Info, "MSI", "[step.installed]", "[for.device]")
    );
    assert!(has(installed, 1, "[step.downloaded]") && has(installed, 1, "[step.added]"));
    let failed = row(apps, "{2B7C9D1E-3F4A-4B5C-8D6E-7F8091A2B3C4}");
    assert_eq!((failed.tone, text(failed, 2)), (Tone::Bad, "[step.install.failed]"));
    assert_eq!(text(failed, 5), "[for.device]");
    let install = &failed.children[0];
    assert_eq!(install.cells[2].numeric(), Some(1603), "as Windows logs it: the Win32 code, not an HRESULT");
    assert!(install.cells[3].key().contains("msiexec.exe\" /l*v") && install.cells[4].key().ends_with(".log"));
    // A download that fails is retried, ten times in all.
    let download = row(apps, "{C3D4E5F6-0718-4293-A4B5-C6D7E8F90A1B}");
    assert_eq!((text(download, 2), number(download, 4)), ("[step.download.failed]", 10));
    // A 404 from BITS, which downloads the app: its text is from BITS (qmgr.dll).
    let tried = &download.children[0].cells[2];
    assert!(tried.numeric() == Some(0x8019_0194) && tried.text.as_deref().is_some_and(|t| t.contains("404")));
    let old = row(apps, "{D4E5F607-1829-43A4-B5C6-D7E8F90A1B2C}");
    assert!(text(old, 2) == "[step.uninstalled]" && has(old, 1, "[step.installed]"));
    let msix = row(apps, "Sample.NotValid_8wekyb3d8bbwe");
    assert_eq!((msix.tone, text(msix, 1), text(msix, 2)), (Tone::Bad, "MSIX", "[step.command.failed]"));

    // Failed commands by CSP, each with its URI.
    assert_eq!(commands.rows.len(), 2);
    assert!(row(commands, "Policy").children[0].cells[1].key().ends_with("/Policy/Config/Camera/AllowCamera"));
    assert_eq!(row(commands, "EnterpriseModernAppManagement").children[0].cells[2].numeric(), Some(0x8007_0057));
}

#[test]
fn app_packages() {
    let m = model("app-packages");
    let [packages, deployments] = tables(&m)[..] else { panic!("two tables") };
    assert_eq!(tile(&m, "[packages]"), packages.rows.len() as u64);
    assert_eq!(tile(&m, "[deployments]"), deployments.rows.len() as u64);
    assert_eq!((tile(&m, "[failed]"), tile(&m, "[by.mdm.tile]")), (2, 3));

    // Failures first: the package nothing trusts, which device management and then the user
    // tried to install. A failed deployment opens to why.
    let untrusted = &packages.rows[0];
    assert_eq!((untrusted.cells[0].key().as_str(), untrusted.tone, number(untrusted, 5)), ("Sample.Untrusted", Tone::Bad, 2));
    let tries = &untrusted.children;
    assert!(tries.iter().all(|d| d.tone == Tone::Bad && d.cells[3].numeric() == Some(0x800B_0109)));
    assert!(tries.iter().any(|d| text(d, 4) == "[by.mdm]") && tries.iter().any(|d| d.cells[4].key() == "powershell.exe"));
    assert!(tries.iter().all(|d| has(d, 1, "[step.noopen]") && has(d, 1, "[step.nosession]")));

    // A package device management installed, and updated: staged for the device, then
    // registered for the user when Windows saw it.
    let notes = row(packages, "Sample.Notes");
    assert_eq!((notes.tone, notes.cells[1].key().as_str()), (Tone::Good, "1.1.0.0"));
    let mut staged: Vec<String> = notes.children.iter().filter(|d| text(d, 1) == "[op.stage]").map(|d| d.cells[2].key()).collect();
    staged.sort();
    assert_eq!(staged, ["1.0.0.0", "1.1.0.0"]);
    assert!(notes.children.iter().filter(|d| text(d, 1) == "[op.stage]").all(|d| text(d, 4) == "[by.mdm]"));
    assert!(notes.children.iter().any(|d| text(d, 1) == "[op.registeruser]" && text(d, 4) == "[by.signin]"));
    // One the user added and removed: its last deployment is the removal.
    let tools = row(packages, "Sample.Tools");
    assert_eq!((text(tools, 2), text(tools, 3), tools.cells[6].key().as_str()), ("[op.remove]", "[result.ok]", "powershell.exe"));

    // Every deployment, newest first, with how long it took.
    assert!(deployments.rows.windows(2).all(|w| w[0].cells[0].numeric() >= w[1].cells[0].numeric()));
    assert!(deployments.rows.iter().all(|d| !d.cells[7].is_empty()));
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
    let m = model("group-policy");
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
    let m = model("boot");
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

#[test]
fn wifi_connections() {
    let m = model("wlan");
    let t = table(&m);
    assert_eq!(tile(&m, "[networks]"), t.rows.len() as u64);
    assert_eq!((tile(&m, "[networks]"), tile(&m, "[attempts]"), tile(&m, "[failed]")), (3, 4, 2));
    // Networks that failed come first.
    assert!(number(&t.rows[0], 2) > 0 && number(t.rows.last().unwrap(), 2) == 0);

    // A network that connects: one attempt, with the adapter's steps in order.
    let cafe = row(t, "Example Cafe");
    assert_eq!((cafe.tone, number(cafe, 1), number(cafe, 2)), (Tone::Good, 1, 0));
    let attempt = &cafe.children[0];
    assert_eq!(text(attempt, 1), "[step.connected]");
    assert!(attempt.cells[2].numeric().is_some(), "an attempt that ended has a duration");
    let steps: Vec<&str> = attempt.children.iter().map(|s| text(s, 1)).collect();
    assert_eq!(steps, ["[step.assoc.started]", "[step.assoc.done]", "[step.security.started]", "[step.security.done]"]);

    // A network out of range: association fails, and the attempt says why in Windows' words.
    let guest = row(t, "Example Guest");
    assert_eq!((guest.tone, number(guest, 2)), (Tone::Bad, 1));
    assert_eq!(text(&guest.children[0], 1), "[step.failed]");
    assert!(has(&guest.children[0], 1, "[step.assoc.failed]"));
    assert!(guest.children[0].cells[4].key().contains("not available"));

    // A network that signs in with 802.1X: refused once, then accepted. Newest first, and
    // each attempt has its own steps, not the other's.
    let office = row(t, "Example Office");
    assert_eq!((office.tone, number(office, 1), number(office, 2)), (Tone::Bad, 2, 1));
    let (worked, refused) = (&office.children[0], &office.children[1]);
    assert_eq!((worked.tone, refused.tone), (Tone::Good, Tone::Bad));
    assert!(has(worked, 1, "[step.onex.done]") && !has(worked, 1, "[step.onex.failed]"));
    assert!(has(refused, 1, "[step.onex.failed]") && has(refused, 1, "[step.security.failed]") && !has(refused, 1, "[step.onex.done]"));

    // Time on each network: the one that was left has an end and a reason, the one still
    // connected has neither.
    let lanes = &timeline(&m).lanes;
    assert_eq!(lanes.len(), 2, "the network that never connected has no lane");
    let sessions = tables(&m)[1];
    assert_eq!(sessions.rows.len(), 2);
    let left = row_by(sessions, 1, "Example Cafe");
    assert!(left.cells[2].numeric().is_some() && left.cells[4].key().contains("disconnected"));
    let on = row_by(sessions, 1, "Example Office");
    assert!(on.cells[2].is_empty() && on.cells[4].is_empty());
}

/// The top row with `name` in a column.
fn row_by<'a>(t: &'a TableModel, column: usize, name: &str) -> &'a RowModel {
    t.rows.iter().find(|r| r.cells[column].key().eq_ignore_ascii_case(name)).unwrap_or_else(|| panic!("a row for {name}"))
}

#[test]
fn wired_sign_ins() {
    let m = model("wired");
    let t = table(&m);
    assert_eq!((tile(&m, "[adapters]"), tile(&m, "[signins]"), tile(&m, "[failed]"), tile(&m, "[unplugged]")), (1, 3, 1, 1));
    let adapter = row(t, "Sample Ethernet Adapter");
    assert_eq!((adapter.tone, number(adapter, 1), number(adapter, 2)), (Tone::Bad, 3, 1));
    // Newest first: one the switch never answered, one it refused, one that worked.
    let [waiting, refused, worked] = adapter.children.as_slice() else { panic!("three sign-ins") };
    assert_eq!((waiting.tone, text(waiting, 1)), (Tone::Warning, "[step.started]"));
    assert!(waiting.cells[2].is_empty(), "a sign-in with no end has no duration");
    assert_eq!((refused.tone, text(refused, 1)), (Tone::Bad, "[step.failed]"));
    assert!(refused.cells[5].key().contains("rejected") && refused.cells[6].numeric() == Some(0x8042_0406));
    // The restart is the refused sign-in's, with its reason.
    assert!(has(refused, 1, "[step.restarted]") && refused.children[0].cells[2].key() == "Onex Auth Timeout");
    assert_eq!((worked.tone, text(worked, 1)), (Tone::Good, "[step.done]"));
    assert_eq!(worked.cells[3].key(), "sample.alice@example.com");
    assert!(worked.children.is_empty());

    // The cable: plugged in twice and pulled out once, newest first.
    let cable: Vec<&str> = tables(&m)[1].rows.iter().map(|r| text(r, 1)).collect();
    assert_eq!(cable, ["[step.plugged]", "[step.unplugged]", "[step.plugged]"]);
}

#[test]
fn windows_update() {
    // The sample holds both logs: installations from System, checks and downloads from
    // Windows Update's own.
    let m = model("windows-update");
    assert_eq!(tile(&m, "[installed]"), 1);
    assert_eq!(tile(&m, "[failed.installs]"), 2);
    assert_eq!(tile(&m, "[failed.downloads]"), 1);
    assert_eq!(tile(&m, "[failed.checks]"), 1);

    let t = table(&m);
    // An update that failed to install, twice, comes first, with the error.
    let driver = &t.rows[0];
    assert_eq!(driver.cells[0].key(), "Sample Driver Update (KB5000002)");
    assert_eq!((driver.tone, number(driver, 1), number(driver, 2)), (Tone::Bad, 2, 2));
    // ERROR_INSTALL_FAILURE as an HRESULT, with Windows' text for it.
    assert_eq!(driver.cells[4].value, Value::Number(0x8007_0643));
    assert!(driver.cells[4].text.as_deref().is_some_and(|t| !t.is_empty()));
    for install in &driver.children {
        assert_eq!((install.tone, text(install, 1)), (Tone::Bad, "[step.install.failed]"));
        assert!(install.cells[2].numeric().is_some());
    }
    // One that installed.
    let security = row(t, "Sample Security Update (KB5000001)");
    assert_eq!((security.tone, number(security, 1), number(security, 2)), (Tone::Good, 1, 0));
    assert_eq!(text(&security.children[0], 1), "[step.installed]");
    // One still being installed: not failed, and no duration yet.
    let feature = row(t, "Sample Feature Update (KB5000003)");
    assert_eq!(number(feature, 2), 0);
    assert!(feature.children[0].cells[2].is_empty());

    // What went wrong, newest first: the check, the download and both installations.
    let wrong: Vec<&str> = tables(&m)[1].rows.iter().map(|r| text(r, 1)).collect();
    assert_eq!(wrong, ["[step.check.failed]", "[step.download.failed]", "[step.install.failed]", "[step.install.failed]"]);

    // Everything it did: the check that found updates and the downloads are only here.
    let all = &tables(&m)[2];
    let steps: Vec<&str> = all.rows.iter().map(|r| text(r, 1)).collect();
    assert_eq!(steps.iter().filter(|s| **s == "[step.download.started]").count(), 4);
    assert_eq!(steps.iter().filter(|s| **s == "[step.downloaded]").count(), 3);
    // The oldest is the check, with how many updates it found.
    let check = all.rows.last().unwrap();
    assert_eq!((text(check, 1), number(check, 3)), ("[step.checked]", 3));
    assert!(check.cells[2].is_empty());
}

#[test]
fn applocker_blocks() {
    // The sample also holds what was allowed, the policy being applied, Managed Installer
    // checks that failed (one of them an error) and publisher information: none is counted.
    let m = model("applocker");
    let t = table(&m);
    assert_eq!(tile(&m, "[files]"), t.rows.len() as u64);
    assert_eq!((tile(&m, "[files]"), tile(&m, "[blocked]"), tile(&m, "[audited]")), (7, 5, 3));
    assert_eq!(t.rows.iter().map(|r| number(r, 2)).sum::<i64>(), 8);
    assert!(t.rows.iter().all(|r| !r.cells[0].key().contains("notepad") && !r.cells[0].key().contains("allowed")));

    // A program blocked twice comes first.
    let game = &t.rows[0];
    assert_eq!(game.cells[0].key(), r"C:\Users\Sample\Downloads\game.exe");
    assert_eq!((game.tone, number(game, 1), number(game, 2), number(game, 3)), (Tone::Bad, 2, 2, 1));
    for block in &game.children {
        assert_eq!((block.tone, text(block, 1), block.cells[2].key().as_str()), (Tone::Bad, "[outcome.blocked]", "EXE"));
        assert!(block.cells[4].key().starts_with("S-1-5-21-"), "the account it ran as");
    }
    // A program that was only audited: nothing blocked, and its publisher.
    let audited = row(t, r"C:\Tools\portable.exe");
    assert_eq!((audited.tone, number(audited, 1), number(audited, 2)), (Tone::Warning, 0, 1));
    assert_eq!(text(&audited.children[0], 1), "[outcome.audited]");
    assert!(audited.children[0].cells[5].key().contains("EXAMPLE CORP"));
    // A script and a packaged app, from AppLocker's other logs: a package has a name, not a path.
    assert_eq!(row(t, r"C:\Users\Sample\Desktop\install.ps1").children[0].cells[2].key(), "SCRIPT");
    let app = row(t, "Example.SampleApp_1.0.0.0_x64__abcdefghjkmnp");
    assert_eq!((app.tone, app.children[0].cells[2].key().as_str()), (Tone::Bad, "APPX"));
}

#[test]
fn code_integrity_blocks() {
    // The sample has a signature event after each block (two after one of them), a policy
    // refresh and a Managed Installer check: only the blocks themselves are counted.
    let m = model("code-integrity");
    let t = table(&m);
    assert_eq!((tile(&m, "[files]"), tile(&m, "[events]"), tile(&m, "[blocked]")), (3, 4, 3));
    assert_eq!(t.rows.iter().map(|r| number(r, 2)).sum::<i64>(), 4);

    // A file blocked once and audited once: newest first, each with its own signature's publisher.
    let tool = row(t, r"\Device\HarddiskVolume3\Users\Sample\Downloads\tool.exe");
    assert_eq!((tool.tone, number(tool, 1), number(tool, 2)), (Tone::Bad, 1, 2));
    let (audit, block) = (&tool.children[0], &tool.children[1]);
    assert_eq!((audit.tone, text(audit, 1)), (Tone::Warning, "[outcome.audited]"));
    assert_eq!((block.tone, text(block, 1)), (Tone::Bad, "[outcome.blocked]"));
    assert_eq!((text(block, 3), text(block, 4)), ("[level.enterprise]", "[level.unsigned]"));
    assert_eq!((block.cells[5].key().as_str(), block.cells[6].key().as_str()), ("Example Tools Ltd", "Sample App Control Policy"));
    assert!(block.cells[2].key().ends_with("explorer.exe"));

    // A file with two signatures is one block.
    let plugin = row(t, r"\Device\HarddiskVolume3\Program Files\Sample\plugin.dll");
    assert_eq!((number(plugin, 2), plugin.children.len()), (1, 1));
    assert_eq!(plugin.children[0].cells[5].key(), "Example Plugins Inc");

    // A library below the signing level its process requires (an older event, with other
    // field names): the levels by name.
    let shim = row(t, r"\Device\HarddiskVolume3\Windows\System32\sampleshim.dll");
    assert_eq!((shim.tone, text(&shim.children[0], 3), text(&shim.children[0], 4)), (Tone::Bad, "[level.microsoft]", "[level.unsigned]"));
}

#[test]
fn sign_ins_and_accounts() {
    let m = model("sign-ins");
    assert_eq!((tile(&m, "[signins]"), tile(&m, "[failed]"), tile(&m, "[lockouts]")), (2, 7, 1));
    let [failed, signed_in, changes] = tables(&m).try_into().unwrap_or_else(|_| panic!("three tables"));

    // The account that failed most comes first: wrong passwords until it was locked out,
    // then refused for that reason.
    let bob = &failed.rows[0];
    assert_eq!((bob.cells[0].key().as_str(), number(bob, 1)), ("sample.bob", 5));
    assert_eq!(text(bob, 3), "[reason.locked]");
    let reasons: Vec<&str> = bob.children.iter().map(|c| text(c, 2)).collect();
    assert_eq!(reasons, ["[reason.locked]", "[reason.locked]", "[reason.credentials]", "[reason.credentials]", "[reason.credentials]"]);
    assert_eq!((text(&bob.children[0], 3), text(&bob.children[4], 3)), ("[detail.none]", "[detail.password]"));
    assert!(bob.children.iter().all(|c| text(c, 1) == "[kind.network]"));
    // A wrong password at the PC, and an account that does not exist.
    let alice = row(failed, "sample.alice");
    assert_eq!(
        (number(alice, 1), text(&alice.children[0], 1), text(&alice.children[0], 3)),
        (1, "[kind.interactive]", "[detail.password]")
    );
    assert_eq!(text(&row(failed, "sample.nobody").children[0], 3), "[detail.nouser]");

    // Who signed in: one account, twice, in two ways.
    assert_eq!(signed_in.rows.len(), 1);
    let alice = row(signed_in, "sample.alice");
    assert_eq!((number(alice, 1), number(alice, 2)), (2, 2));
    assert_eq!((text(&alice.children[0], 1), text(&alice.children[1], 1)), ("[kind.network]", "[kind.interactive]"));

    // What was done to the accounts, newest first: the last thing was deleting one.
    assert_eq!(tile(&m, "[changes]") + tile(&m, "[lockouts]"), changes.rows.len() as u64);
    assert_eq!((text(&changes.rows[0], 1), changes.rows[0].cells[2].key().as_str()), ("[step.deleted]", "sample.alice"));
    let did = |step: &str, account: &str| changes.rows.iter().any(|r| text(r, 1) == step && r.cells[2].key() == account);
    assert!(did("[step.created]", "sample.alice") && did("[step.created]", "sample.bob"));
    assert!(did("[step.locked]", "sample.bob") && did("[step.unlocked]", "sample.bob"));
    assert!(did("[step.disabled]", "sample.bob") && did("[step.enabled]", "sample.bob"));
    assert!(did("[step.password.reset]", "sample.alice"));
    // A member added to a group: the group, the member (as a SID) and who did it.
    let member = changes
        .rows
        .iter()
        .find(|r| text(r, 1) == "[step.member]" && r.cells[2].key() == "Remote Desktop Users")
        .expect("added to a group");
    assert!(member.cells[3].key().starts_with("S-1-5-21-") && member.cells[4].key() == "WDAGUtilityAccount");
}

#[test]
fn microsoft_defender() {
    let m = model("defender");
    let [threats, protection, scans, updates] = tables(&m)[..] else { panic!("four tables") };
    assert_eq!(tile(&m, "[threats]"), threats.rows.len() as u64);
    assert_eq!((tile(&m, "[failed]"), tile(&m, "[off]"), tile(&m, "[update.failed]")), (1, 1, 1));

    // The threat Defender couldn't remove comes first, with why.
    let trojan = &threats.rows[0];
    assert_eq!((trojan.cells[0].key().as_str(), trojan.tone, text(trojan, 2)), ("Trojan:Win32/SampleThreat.A", Tone::Bad, "[step.failed]"));
    assert_eq!((trojan.cells[1].key().as_str(), trojan.children[0].cells[7].numeric()), ("Severe", Some(0x8050_8023)));
    assert!(has(trojan, 1, "[step.found]"));
    // The test file and an unwanted app: found, then quarantined, with no error.
    for name in ["Virus:DOS/EICAR_Test_File", "PUA:Win32/SampleBundler"] {
        let threat = row(threats, name);
        assert_eq!((text(threat, 2), threat.cells[3].key().as_str()), ("[step.dealt]", "Quarantine"));
        assert!(has(threat, 1, "[step.found]") && threat.children.iter().all(|c| c.cells[7].is_empty()));
    }

    let steps = |t: &TableModel| t.rows.iter().map(|r| text(r, 1).to_owned()).collect::<Vec<_>>();
    assert_eq!(steps(protection), ["[step.tamper]", "[step.off]", "[step.setting]"]);
    // Scans: one failed, one stopped, one finished, each with how long it took.
    let results: Vec<(&str, Tone)> = scans.rows.iter().map(|r| (text(r, 2), r.tone)).collect();
    assert_eq!(results, [("[step.scan.failed]", Tone::Bad), ("[step.scan.stopped]", Tone::Warning), ("[step.scan.done]", Tone::Good)]);
    assert!(scans.rows.iter().all(|r| !r.cells[3].is_empty()) && scans.rows[0].cells[5].numeric() == Some(0x8050_8019));
    // Updates: one that timed out, an error written as a Windows error.
    assert_eq!(steps(updates), ["[step.update.failed]", "[step.engine]", "[step.intelligence]"]);
    assert_eq!(updates.rows[0].cells[3].numeric(), Some(0x8007_2EE2));
}

#[test]
fn disks_and_hardware() {
    let m = model("disks");
    let t = table(&m);
    // The tile counts devices with problems; a volume found healthy is a row too.
    assert_eq!(tile(&m, "[devices]"), t.rows.iter().filter(|r| r.tone >= Tone::Warning).count() as u64);
    assert_eq!(text(row(t, "C:"), 2), "[step.checked]");
    assert_eq!((tile(&m, "[predicted]"), tile(&m, "[hardware]")), (1, 4));

    // The failing disk first: retried and failed reads, bad blocks, then a warning that it
    // will fail. A disk is named by its device, from \Device\Harddisk1\DR1.
    let disk = &t.rows[0];
    assert_eq!(
        (disk.cells[0].key().as_str(), disk.tone, number(disk, 1), text(disk, 2)),
        ("Harddisk1", Tone::Critical, 6, "[step.predicted]")
    );
    for step in ["[step.retried]", "[step.ioerror]", "[step.badblock]"] {
        assert!(has(disk, 1, step), "{step}");
    }
    assert!(disk.children.iter().any(|c| c.cells[3].key() == "0x1a2b3d00"));
    // Hardware errors are one row, by the kind of hardware.
    let hardware = t.rows.iter().find(|r| text(r, 0) == "[device.hardware]").expect("a row for hardware");
    assert_eq!((hardware.tone, number(hardware, 1)), (Tone::Critical, 4));
    for kind in ["[device.pcie]", "[device.processor]", "[device.memory]"] {
        assert!(has(hardware, 4, kind), "{kind}");
    }
    // A volume found corrupt, repaired, then checked and found to need a scan.
    let volume = row(t, "D:");
    assert!(has(volume, 1, "[step.corrupt]") && has(volume, 1, "[step.repaired]") && has(volume, 2, "[health.check]"));
    assert_eq!(text(row(t, "Harddisk2"), 2), "[step.removed]");
    assert_eq!(text(row(t, "RaidPort0"), 2), "[step.reset]");
}

#[test]
fn firewall_changes() {
    let m = model("firewall");
    let [rules, settings] = tables(&m)[..] else { panic!("two tables") };
    assert_eq!(tile(&m, "[rules]"), rules.rows.len() as u64);
    assert_eq!(tile(&m, "[settings.changed]"), settings.rows.len() as u64);
    assert_eq!((tile(&m, "[blocked]"), tile(&m, "[off]")), (2, 1));

    // A rule that allowed a server in, changed to block it, by the program that changed it.
    let server = row_by(rules, 0, "Sample Server");
    assert_eq!((text(server, 1), text(server, 2), text(server, 3)), ("[step.changed]", "[action.block]", "[direction.in]"));
    assert!(server.cells[5].key().ends_with("WmiPrvSE.exe"));
    assert_eq!(server.children.iter().map(|c| text(c, 2)).collect::<Vec<_>>(), ["[action.block]", "[action.allow]"]);
    assert!(server.children.iter().all(|c| c.cells[5].key() == "8080"));
    assert_eq!(text(row_by(rules, 0, "Sample Remote Admin"), 1), "[step.deleted]");
    assert_eq!(
        (text(row_by(rules, 0, "Block test address"), 2), text(row_by(rules, 0, "Block test address"), 3)),
        ("[action.block]", "[direction.out]")
    );

    // The Public profile: notifications off, dropped packets logged, the firewall off and on.
    let changed: Vec<(&str, String)> = settings.rows.iter().map(|r| (text(r, 2), r.cells[3].key())).collect();
    assert_eq!(
        changed,
        [
            ("[setting.enabled]", "Yes".into()),
            ("[setting.enabled]", "No".into()),
            ("[setting.log.dropped]", "Yes".into()),
            ("[setting.notify]", "Yes".into())
        ]
    );
}

#[test]
fn remote_desktop_connections() {
    let m = model("remote-connections");
    let [addresses, accounts] = tables(&m)[..] else { panic!("two tables") };
    assert_eq!(tile(&m, "[connections]"), 7);
    assert_eq!(tile(&m, "[addresses]"), addresses.rows.len() as u64);
    assert_eq!(tile(&m, "[accounts]"), accounts.rows.len() as u64);
    assert_eq!((addresses.rows.len(), accounts.rows.len()), (4, 4));

    // An address that tried one account three times: it opens to each connection.
    let unknown = row(addresses, "203.0.113.99");
    assert_eq!((number(unknown, 1), number(unknown, 2), unknown.cells[3].key().as_str()), (3, 1, "administrator"));
    assert_eq!(unknown.children.len(), 3);
    assert!(unknown.children.iter().all(|c| c.cells[1].key() == "administrator" && c.cells[2].key() == "SAMPLE"));
    // The newest connection comes first; its account connected twice, from one address.
    assert_eq!(addresses.rows[0].cells[0].key(), "192.0.2.15");
    let avery = row(accounts, "avery");
    assert_eq!((number(avery, 1), number(avery, 2), avery.cells[3].key().as_str()), (2, 1, "192.0.2.15"));
}

#[test]
fn remote_desktop_sessions() {
    let m = model("remote-desktop");
    let [sessions, accounts] = tables(&m)[..] else { panic!("two tables") };
    assert_eq!(tile(&m, "[sessions]"), sessions.rows.len() as u64);
    assert_eq!((tile(&m, "[remote]"), tile(&m, "[addresses]")), (3, 3));
    assert_eq!(tile(&m, "[accounts]"), accounts.rows.len() as u64);

    // A session disconnected by its user and taken up again, then signed out of.
    let avery = row_by(sessions, 1, r"SAMPLE\avery");
    assert_eq!((avery.cells[2].key().as_str(), avery.cells[5].numeric()), ("192.0.2.15", Some(3)));
    assert!(!avery.cells[3].is_empty() && !avery.cells[4].is_empty());
    assert!(has(avery, 1, "[step.disconnect]") && has(avery, 3, "[reason.user]") && has(avery, 1, "[step.reconnect]"));
    // One left disconnected for being idle: no end, so no length.
    let admin = row_by(sessions, 1, r"SAMPLE\sam.admin");
    assert_eq!(admin.tone, Tone::Warning);
    assert!(admin.cells[3].is_empty() && has(admin, 3, "[reason.idle]"));
    // One another session took over.
    let jordan = row_by(sessions, 1, r"SAMPLE\jordan");
    assert!(has(jordan, 1, "[step.disconnect.by]") && has(jordan, 3, "[reason.app]"));
    // Each account, with the time its sessions lasted.
    assert!(!row(accounts, r"SAMPLE\avery").cells[4].is_empty());
}

#[test]
fn app_crashes() {
    let m = model("app-crashes");
    let [apps, modules] = tables(&m)[..] else { panic!("two tables") };
    assert_eq!(tile(&m, "[apps]"), apps.rows.len() as u64);
    assert_eq!(tile(&m, "[modules]"), modules.rows.len() as u64);
    assert_eq!(tile(&m, "[hangs]"), 1);
    // Every crash is an app's: what a .NET program logs as the .NET Runtime's 1000 (its own
    // messages, two in the sample) isn't counted.
    let times: i64 = apps.rows.iter().map(|r| number(r, 1)).sum();
    assert_eq!((tile(&m, "[crashes]") + tile(&m, "[hangs]"), times), (5, 5));

    // A .NET app that crashed twice: each crash once, with its exception, though .NET and
    // Windows Error Reporting both log it.
    let tool = &apps.rows[0];
    assert_eq!((tool.cells[0].key().as_str(), number(tool, 1)), ("SampleTool.exe", 2));
    assert_eq!((tool.cells[4].numeric(), tool.cells[5].key().as_str()), (Some(0xE043_4352), "System.InvalidOperationException"));
    assert!(has(tool, 1, "[step.crashed]") && has(tool, 1, "[step.exception]"));
    // An app that ended itself (FailFast), with its message; one that stopped responding.
    let shell = row(apps, "powershell.exe");
    assert!(shell.children.iter().any(|c| text(c, 1) == "[step.failfast]" && c.cells[6].key() == "The sample stopped on purpose."));
    let viewer = row(apps, "SampleViewer.exe");
    assert!(has(viewer, 1, "[step.hung]"));
    assert_eq!(row(apps, "rundll32.exe_kernel32.dll").cells[4].numeric(), Some(0x8000_0003));

    // The module crashed in: KERNELBASE.dll, for two apps.
    let kernelbase = row(modules, "KERNELBASE.dll");
    assert_eq!((number(kernelbase, 1), number(kernelbase, 2)), (2, 3));
}

#[test]
fn security_changes() {
    let m = model("security-changes");
    let [changes, persistence, accounts] = tables(&m)[..] else { panic!("three tables") };
    assert_eq!(tile(&m, "[changes]"), changes.rows.len() as u64);
    assert_eq!(
        tile(&m, "[persistence]"),
        persistence.rows.iter().filter(|r| matches!(text(r, 1), "[step.service]" | "[step.task.created]")).count() as u64
    );
    assert_eq!(tile(&m, "[cleared]"), 1);
    assert_eq!(tile(&m, "[audit]"), changes.rows.iter().filter(|r| text(r, 1) == "[step.audit]").count() as u64);

    // Clearing the log is the one change marked bad.
    let cleared = changes.rows.iter().find(|r| text(r, 1) == "[step.cleared]").expect("the log cleared");
    assert_eq!(cleared.tone, Tone::Bad);
    // An audit policy change: which subcategory, and that success auditing was taken away.
    let less = changes.rows.iter().find(|r| text(r, 3) == "[change.less]").expect("less auditing");
    assert_eq!((less.tone, text(less, 2)), (Tone::Warning, "[sub.12800]"));
    // A scheduled task's life, with what it runs; a service installed, with its program.
    let task: Vec<&str> = persistence.rows.iter().filter(|r| r.cells[2].key() == r"\Sample nightly backup").map(|r| text(r, 1)).collect();
    assert_eq!(task, ["[step.task.deleted]", "[step.task.enabled]", "[step.task.disabled]", "[step.task.changed]", "[step.task.created]"]);
    assert!(
        persistence.rows.iter().any(|r| r.cells[2].key() == r"\Sample nightly backup" && r.cells[3].key().ends_with("BackupAgent.exe"))
    );
    assert!(persistence.rows.iter().any(|r| text(r, 1) == "[step.service]" && r.cells[2].key() == "SampleBackupAgent"));
    // Rights given and taken away, by name.
    assert!(changes.rows.iter().any(|r| text(r, 1) == "[step.right.removed]" && r.cells[4].key() == "SeBackupPrivilege"));
    assert_eq!(number(&accounts.rows[0], 2), changes.rows.len() as i64);
}

#[test]
fn restarts() {
    let m = model("restarts");
    let [runs, reasons] = tables(&m)[..] else { panic!("two tables") };
    assert_eq!(tile(&m, "[starts]"), runs.rows.len() as u64);
    assert_eq!((tile(&m, "[unexpected]"), tile(&m, "[bugchecks]")), (1, 1));
    assert_eq!(tile(&m, "[asked]"), reasons.rows.iter().map(|r| number(r, 1)).sum::<i64>() as u64);

    // The start-up after a bug check: critical, with its stop code; it ran until a restart that
    // was asked for, with who asked.
    let crashed = runs.rows.iter().find(|r| text(r, 3) == "[after.bugcheck]").expect("a start-up after a bug check");
    assert_eq!(crashed.tone, Tone::Critical);
    assert_eq!(crashed.cells[4].numeric(), Some(0x9F));
    assert!(crashed.cells[5].key().ends_with("shutdown.exe"));
    assert!(matches!(crashed.cells[1].value, Value::Duration(d) if d > 0));
    assert!(has(crashed, 1, "[step.bugcheck]") && has(crashed, 1, "[step.asked]"));
    // The latest start-up is still running.
    assert!(runs.rows[0].cells[2].key().is_empty());
}

#[test]
fn software_installs() {
    let m = model("software-installs");
    let [installs, removals, changes] = tables(&m)[..] else { panic!("a table for each operation") };
    assert_eq!((tile(&m, "[installed]"), tile(&m, "[removed]"), tile(&m, "[changed]"), tile(&m, "[failed]")), (2, 1, 1, 1));

    // The install that failed comes first, with Windows Installer's error.
    let agent = &installs.rows[0];
    assert_eq!((agent.cells[0].key().as_str(), agent.tone), ("Sample Agent", Tone::Bad));
    assert_eq!((agent.cells[2].numeric(), number(agent, 4)), (Some(1603), 1));
    assert_eq!(installs.rows.len(), 3);
    // A product is in each table it had something done to: one installed then removed, one
    // installed then repaired.
    let names = |t: &TableModel| t.rows.iter().map(|r| r.cells[0].key()).collect::<Vec<_>>();
    assert_eq!(names(removals), ["Sample Legacy Tool"]);
    assert_eq!(names(changes), ["Sample Reader"]);
    assert!(names(installs).contains(&"Sample Legacy Tool".to_string()) && names(installs).contains(&"Sample Reader".to_string()));
    let reader = row(changes, "Sample Reader");
    assert_eq!((text(reader, 1), reader.cells[3].key().as_str(), reader.tone), ("[step.change]", "2.4.0", Tone::Good));
}
#[test]
fn powershell_scripts() {
    let m = model("powershell");
    let [flagged, blocks, errors, commands] = tables(&m)[..] else { panic!("four tables") };
    // The commands module logging recorded, by name, with the PowerShell that logged them.
    let item = row(commands, "Get-Item");
    assert_eq!((number(item, 1), text(&item.children[0], 4)), (1, "[edition.windows]"));
    assert!(row(commands, "Get-Service").cells[2].key().ends_with("Select-Object Name, Status"));
    assert_eq!(tile(&m, "[suspicious]"), flagged.rows.len() as u64);
    assert_eq!(tile(&m, "[errors]"), errors.rows.len() as u64);
    assert_eq!(tile(&m, "[blocks]"), blocks.rows.iter().map(|r| number(r, 2)).sum::<i64>() as u64);

    // The script block PowerShell flagged, as it ran; the sample's script, by its file.
    assert!(flagged.rows[0].cells[1].key().contains("GetDelegateForFunctionPointer"));
    assert!(blocks.rows.iter().any(|r| r.cells[1].key().ends_with(r"\Get-Inventory.ps1")));
    // The command that failed, with its error.
    let failed = &errors.rows[0];
    assert_eq!(failed.cells[1].key(), "Get-Item");
    assert!(failed.cells[2].key().contains("missing.txt"));
}

#[test]
fn network_addresses() {
    let m = model("dhcp");
    let [adapters, numbered] = tables(&m)[..] else { panic!("two tables") };
    assert_eq!(tile(&m, "[adapters]"), adapters.rows.len() as u64);
    assert_eq!((tile(&m, "[no.address]"), tile(&m, "[not.renewed]"), tile(&m, "[automatic]")), (1, 2, 1));

    // An adapter that lost its lease and fell back to an automatic address, as a warning; the
    // addresses as Windows writes them, not the numbers in the event.
    let wifi = row(adapters, "025A11223344");
    let step = |r: &RowModel, protocol: &str, step: &str| {
        r.children.iter().find(|c| text(c, 1) == protocol && text(c, 2) == step).unwrap_or_else(|| panic!("{protocol} {step}")).clone()
    };
    assert_eq!(step(wifi, "[protocol.v4]", "[step.lost]").cells[3].key(), "192.168.1.23");
    assert_eq!(step(wifi, "[protocol.v4]", "[step.automatic]").tone, Tone::Warning);
    // The same adapter's IPv6 problems, from the DHCPv6 client's log: its address as text.
    assert_eq!(step(wifi, "[protocol.v6]", "[step.lost]").cells[3].key(), "2001:db8:1::23");
    assert!(step(wifi, "[protocol.v6]", "[step.not.renewed]").cells[5].numeric() == Some(121));
    // An address a server refused, and the server.
    let dock = step(row(adapters, "025A55667788"), "[protocol.v4]", "[step.refused]");
    assert_eq!((dock.cells[3].key().as_str(), dock.cells[4].key().as_str()), ("10.0.5.40", "10.0.0.2"));
    // By adapter number: IPv6's address already set, as an address, not its bytes. The routine
    // DHCPv6 event (a router advertisement, 1006) isn't a problem: DHCPv4's 1006 is.
    assert_eq!(numbered.rows.len(), 2);
    let v6 = &numbered.rows[0];
    assert_eq!((text(v6, 1), text(v6, 2), v6.cells[4].key().as_str()), ("[protocol.v6]", "[step.in.use]", "2001:db8:5::41"));
    assert!(adapters.rows.iter().flat_map(|r| &r.children).all(|c| text(c, 2) != "[step.no.settings]"));
}
#[test]
fn microsoft_entra() {
    let m = model("entra");
    let errors = table(&m);
    assert_eq!(tile(&m, "[kinds]"), errors.rows.len() as u64);
    assert_eq!((tile(&m, "[errors]"), tile(&m, "[warnings]"), tile(&m, "[signin]")), (8, 2, 1));

    // The same error three times is one row, with Entra ID's own code.
    let mfa = &errors.rows[0];
    assert_eq!((number(mfa, 2), mfa.cells[1].key().as_str()), (3, "50076"));
    // A code Windows has no text for (Entra ID's own) is its number alone.
    assert_eq!((mfa.cells[0].numeric(), mfa.cells[0].text.as_deref()), (Some(0xCAA2_000C), None));
    assert!(has(mfa, 1, "[step.token]"));
    // A refusal, by its OAuth error, with the code from its description.
    assert_eq!(row(errors, "invalid_grant").cells[1].key(), "700082");
}
#[test]
fn windows_laps() {
    let m = model("laps");
    let [runs, passwords] = tables(&m)[..] else { panic!("two tables") };
    assert_eq!(tile(&m, "[runs]"), runs.rows.len() as u64);
    assert_eq!(tile(&m, "[failed]"), runs.rows.iter().filter(|r| r.tone == Tone::Bad).count() as u64);
    assert_eq!((tile(&m, "[changed]"), tile(&m, "[blocked]")), (1, 1));

    // The latest run failed, with the error; the account it manages and where its password
    // goes, as the policy says.
    let failed = &runs.rows[0];
    assert_eq!((text(failed, 2), failed.cells[5].numeric()), ("[step.failed]", Some(0x8007_2EE7)));
    assert_eq!((failed.cells[3].key().as_str(), text(failed, 4)), ("SampleAdmin", "[dir.entra]"));
    // Why each run happened: an administrator asked for this one, the others were on schedule.
    assert_eq!(text(failed, 1), "[why.admin]");
    assert!(runs.rows[1..].iter().all(|r| text(r, 1) == "[why.schedule]"));
    // A run that changed the password and saved it.
    assert!(runs.rows.iter().any(|r| has(r, 1, "[saved.account]") && has(r, 1, "[saved.entra]")));
    assert!(passwords.rows.iter().any(|r| text(r, 1) == "[saved.entra.failed]"));
}

#[test]
fn bitlocker() {
    let m = model("bitlocker");
    let [drives, automatic] = tables(&m)[..] else { panic!("two tables") };
    assert_eq!(tile(&m, "[drives]"), drives.rows.len() as u64);
    assert_eq!(tile(&m, "[suspended]"), 1);

    // A drive whose recovery key couldn't be saved, with the error.
    let d = row(drives, "D:");
    assert_eq!((d.cells[0].key().as_str(), d.tone, text(d, 3)), ("D:", Tone::Bad, "[saved.entra.failed]"));
    assert!(d.children.iter().any(|c| c.cells[4].numeric() == Some(0x8007_2EE7)));
    // One encrypted, suspended and resumed, with its key saved.
    let c = row(drives, "C:");
    assert_eq!(text(c, 3), "[saved.entra]");
    assert!(has(c, 1, "[step.suspended]"));
    // Automatic encryption that failed, with why.
    let failed = automatic.rows.iter().find(|r| text(r, 1) == "[step.automatic.failed]").expect("automatic encryption failed");
    assert_eq!((failed.tone, failed.cells[4].numeric()), (Tone::Bad, Some(0x8031_00C7)));
}
#[test]
fn devices() {
    let m = model("devices");
    let devices = table(&m);
    assert_eq!(tile(&m, "[devices]"), devices.rows.len() as u64);
    assert_eq!(tile(&m, "[problems]"), devices.rows.iter().filter(|r| r.tone == Tone::Bad).count() as u64);
    assert_eq!((tile(&m, "[drivers]"), tile(&m, "[deleted]")), (1, 1));

    // A USB device that stopped twice with Device Manager's code 43, after its driver was
    // installed: its kind, driver and version, and the maker on the install.
    let usb = row(devices, r"USB\VID_1234&PID_5678\SAMPLE0001");
    assert_eq!((usb.tone, text(usb, 1), text(usb, 3)), (Tone::Bad, "[class.usb]", "[problem.43]"));
    assert_eq!((usb.cells[4].key().as_str(), usb.cells[5].key().as_str()), ("oem42.inf", "2.3.1.0"));
    assert_eq!(usb.children.iter().filter(|c| text(c, 1) == "[step.problem]").count(), 2);
    assert!(usb.children.iter().any(|c| text(c, 1) == "[step.configured]" && c.cells[6].key() == "Sample Devices"));
    // A device with no driver; the device the sandbox removed, for real.
    assert_eq!(text(row(devices, r"ACPI\SMP0001\1"), 3), "[problem.28]");
    assert!(has(row(devices, r"ROOT\COMPOSITEBUS\0000"), 1, "[step.deleted]"));
}

#[test]
fn printing() {
    let m = model("printing");
    let [printers, failed, printed] = tables(&m)[..] else { panic!("three tables") };
    assert_eq!(tile(&m, "[printers]"), printers.rows.len() as u64);
    assert_eq!(tile(&m, "[printed]"), printed.rows.len() as u64);
    assert_eq!(tile(&m, "[failed]"), failed.rows.len() as u64);
    assert_eq!(tile(&m, "[drivers]"), 1);

    // A network printer two people's documents failed on, first, with the error.
    let network = &printers.rows[0];
    assert_eq!((network.cells[0].key().as_str(), number(network, 1), number(network, 3)), (r"\\print01.sample.test\Floor 3 Colour", 2, 2));
    assert!(network.children.iter().all(|c| c.cells[5].numeric() == Some(0x6BA)));
    // The printer the sandbox used: its pages printed, its life in order.
    let office = row(printers, "Sample Office Printer");
    assert_eq!(number(office, 2), 4);
    assert!(has(office, 1, "[step.printed]") && has(office, 1, "[step.deleted]"));
    // Documents printed, by whom, with their pages and size.
    let figures = printed.rows.iter().find(|r| r.cells[1].key() == "Quarterly figures.txt").expect("a document printed");
    assert_eq!((figures.cells[2].key().as_str(), number(figures, 4), figures.cells[5].value.clone()), ("avery", 3, Value::Size(738)));
    // A plug-in that couldn't load.
    assert!(failed.rows.iter().any(|r| r.cells[5].key().ends_with("SampleSpoolerPlugin.dll") && r.cells[6].numeric() == Some(0x7E)));
}

#[test]
fn file_shares() {
    let m = model("smb-client");
    let servers = table(&m);
    assert_eq!(tile(&m, "[servers]"), servers.rows.len() as u64);
    assert_eq!(tile(&m, "[signin]"), 1);
    // Only what dropped or timed out, not every failure: a session and a share lost, a request.
    assert_eq!(tile(&m, "[dropped]"), 3);

    // A server whose share dropped and came back, then timed out and refused a share: its shares.
    let fs01 = row(servers, "fs01.sample.test");
    assert_eq!((fs01.tone, text(fs01, 1), number(fs01, 4)), (Tone::Bad, "[step.open]", 2));
    assert!(fs01.children.iter().any(|c| c.cells[2].key() == r"\fs01.sample.test\Finance"));
    assert!(fs01.children.iter().any(|c| matches!(c.cells[5].value, Value::Duration(d) if d == 60_000 * 10_000)));
    // Real failures: a name that doesn't resolve, an address nothing answers (twice).
    assert_eq!(text(row(servers, "files.sample.invalid"), 1), "[step.name]");
    assert_eq!((text(row(servers, "192.0.2.1"), 1), number(row(servers, "192.0.2.1"), 3)), ("[step.connect]", 2));
    // A refused sign-in, with the account; a NAS that only speaks SMB 1.
    assert!(row(servers, "fs02.sample.test").children.iter().any(|c| c.cells[3].key() == r"SAMPLE\avery"));
    assert_eq!(text(row(servers, "nas-old.sample.test"), 1), "[step.guest.refused]");
}

#[test]
fn time_sync() {
    let m = model("time-sync");
    let [sources, changes, service] = tables(&m)[..] else { panic!("three tables") };
    assert_eq!(tile(&m, "[sources]"), sources.rows.len() as u64);
    assert_eq!(tile(&m, "[changes]"), changes.rows.len() as u64);
    assert_eq!(tile(&m, "[too.big]"), 1);

    // A server that stopped answering, by its name in either event, without the flags
    // Windows Time writes after it (",0x8").
    let company = row(sources, "ntp.sample.test");
    assert_eq!((text(company, 2), number(company, 3)), ("[step.gave.up]", 2));
    // How Windows Time uses each server, from those flags: 0x8 client mode; 0x9 that and at
    // the special poll interval.
    assert_eq!(text(company, 1), "[type.client]");
    let windows = row(sources, "time.windows.com");
    assert_eq!(text(windows, 1), "[type.client], [type.special]");
    // The change too big to make, under the source it came from.
    assert!(has(windows, 1, "[step.too.big]"));
    // The clock set back two minutes, by what and why; the time zone changed.
    assert!(changes.rows.iter().any(|r| r.cells[3].value == Value::Duration(-120_000 * 10_000)
        && text(r, 4) == "[reason.app]"
        && r.cells[5].key().ends_with("powershell.exe")));
    assert!(changes.rows.iter().any(|r| text(r, 4) == "[reason.zone]"));
    // Windows Time's own events, not the kernel's that share their IDs (the time zone refreshed).
    assert!(!service.rows.is_empty() && service.rows.iter().all(|r| !text(r, 1).is_empty()));
}

#[test]
fn bits_transfers() {
    let m = model("bits-transfers");
    let [names, servers] = tables(&m)[..] else { panic!("two tables") };
    assert_eq!(tile(&m, "[names]"), names.rows.len() as u64);
    assert_eq!((tile(&m, "[jobs]"), tile(&m, "[jobs.failed]"), tile(&m, "[transfers.failed]")), (8, 3, 3));
    assert_eq!(tile(&m, "[servers]"), servers.rows.len() as u64);

    // A job run twice: first its file wasn't there (404) and it was cancelled; then it was
    // downloaded. Its last result is the last run's; the failed run is still counted.
    let installer = row(names, "Sample Agent Installer");
    assert_eq!(
        (text(installer, 1), text(installer, 2), number(installer, 4), number(installer, 5)),
        ("[result.ok]", "[step.complete]", 2, 1)
    );
    let [last, first] = &installer.children[..] else { panic!("two runs, newest first") };
    assert_eq!(
        (last.tone, first.tone, first.cells[1].numeric(), text(first, 2)),
        (Tone::Good, Tone::Bad, Some(0x8019_0194), "[step.cancelled]")
    );
    // BITS's own text for the 404, from qmgr.dll.
    assert!(first.cells[1].text.as_deref().is_some_and(|t| t.contains("404")));
    assert!(has(first, 1, "[step.failed]") && first.children.iter().any(|e| e.cells[3].key().ends_with("/agent-7.2.msi")));
    // A server that isn't there: WinINet's error, with its text.
    let sync = row(names, "Sample Policy Sync");
    assert!(sync.cells[1].numeric() == Some(0x8007_2EFD) && sync.cells[1].text.is_some());
    // A job suspended and resumed: the try that was stopped isn't a failure.
    let maps = row(names, "Sample Maps");
    assert_eq!((maps.tone, number(maps, 5)), (Tone::Good, 0));
    assert_eq!(maps.children[0].children.iter().filter(|e| text(e, 1) == "[step.stopped]").count(), 2);
    // Who made each job: the program and its owner; a job of SYSTEM's; one with a program to run.
    assert!(installer.cells[6].key().ends_with("powershell.exe"));
    assert_eq!(row(names, "Sample Service Content").cells[7].key(), "NT AUTHORITY\\SYSTEM");
    let notify = row(names, "Sample Notify");
    assert!(notify.cells[6].key().ends_with("bitsadmin.exe"));
    assert!(notify.children[0].children.iter().any(|e| e.cells[5].key().ends_with("cmd.exe")));

    // The servers, by their tries: the one that isn't there has only failures.
    let local = row(servers, "localhost:8124");
    assert_eq!((number(local, 3), number(local, 4)), (9, 2));
    assert_eq!((number(row(servers, "localhost:8199"), 4), servers.rows.len()), (1, 2));
}
#[test]
fn services() {
    let m = model("services");
    let [services, installed] = tables(&m)[..] else { panic!("two tables") };
    assert_eq!(tile(&m, "[failing]"), services.rows.iter().filter(|r| r.tone == Tone::Bad).count() as u64);
    assert_eq!(tile(&m, "[installed]"), installed.rows.len() as u64);

    // A service that stopped with an error, which Windows has text for; one that stopped with
    // an error of its own, which is only a number.
    let worker = row(services, "Sample Worker");
    assert!(worker.children.iter().any(|c| text(c, 1) == "[step.stopped]" && c.cells[2].numeric() == Some(5)));
    assert_eq!(number(row(services, "Sample Sync"), 3), 42);
    // A start that failed with no error given ("%%0"): no error is shown, not a zero.
    let slow = row(services, "Sample Slow");
    assert_eq!(text(slow, 3), "");
    assert!(slow.children.iter().any(|c| text(c, 1) == "[step.failed]" && text(c, 2).is_empty()));
    // A crash, then a restart that failed: the service was disabled first.
    let updater = row(services, "Sample Updater");
    assert_eq!((text(updater, 2), updater.cells[3].numeric()), ("[step.recovery]", Some(1058)));
    assert!(has(updater, 1, "[step.crashed]"));
    // A service that needs one that failed; the program an installed service runs.
    assert!(has(row(services, "Sample Client"), 1, "[step.needs]"));
    // Start type changes Windows couldn't lay out (no named data, only the bytes): read by
    // place, one of them with a value missing.
    let indexer = row(services, "Sample Indexer");
    assert_eq!((text(indexer, 2), indexer.cells[4].key().as_str()), ("[step.starttype]", "disabled"));
    assert_eq!(row(services, "Sample Reporter").cells[4].key(), "auto start");
    assert!(installed.rows.iter().any(|r| r.cells[1].key() == "Sample Updater" && r.cells[2].key().ends_with("SampleWorker.exe crash")));
}

/// About what Windows' language model can be given for a page, in characters: the model reads
/// about 3,500 tokens, which its question and its answer share. The app asks the model how much
/// fits (`GetUsablePromptLength`); this is the length the pages are held to here.
const DIGEST_CHARS: usize = 6000;

/// Every definition's page over its sample, written as text for the language model, fits the
/// model whole (rows may be left out) and keeps every tile.
#[test]
fn every_page_as_text_fits_the_language_model() {
    let resw = std::fs::read_to_string(repo().join("ui/Strings/en-US/Resources.resw")).unwrap();
    let root = evtcore::xml::parse(resw.trim_start_matches('\u{FEFF}')).unwrap();
    let app: std::collections::HashMap<String, String> =
        root.children_named("data").filter_map(|d| Some((d.attr("name")?.to_string(), d.child("value")?.all_text()))).collect();
    let translate = |k: &str| app.get(k).cloned().unwrap_or_else(|| format!("[{k}]"));
    let cell = |c: &visual::Cell| c.text.clone().unwrap_or_else(|| c.key());
    let words = visual::digest::Words { translate: &translate, cell: &cell, number: &|n| n.to_string(), time: &|t| t.to_string() };
    let mut pages = 0;
    for entry in std::fs::read_dir(repo().join("ui/src/visuals")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        if path.extension().is_none_or(|e| e != "xml") || !repo().join(format!("core/tests/samples/{name}.evtx")).exists() {
            continue;
        }
        let m = model(&name);
        let page = visual::digest::Page { model: &m, log: "Log", range: "Any time", search: None, about: None };
        let d = visual::digest::page(&page, &words, DIGEST_CHARS);
        assert!(d.whole, "{name}: the page doesn't fit in {DIGEST_CHARS} characters even with no rows");
        for tile in m.items.iter().filter_map(|i| if let Item::Tiles(t) = i { Some(t) } else { None }).flatten() {
            assert!(d.text.contains(&format!("{}: {}", tile.label, tile.value)), "{name}: the tile {} is in the text", tile.label);
        }
        pages += 1;
    }
    assert!(pages > 30, "every sample's page is written ({pages})");
}
