//! Integration tests against this computer's event logs (no administrator rights needed).

use std::sync::atomic::AtomicBool;

use evtcore::channels::{self, ExportSource};
use evtcore::filter::{Filter, Logged, level, parse_ids, query_list};
use evtcore::{Origin, Session, Target, query};

fn temp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join("evtcore-tests");
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

#[test]
fn ids_parse_like_event_viewer() {
    let s = parse_ids("1,3, 5-99,-76").unwrap();
    assert!(s.matches(1) && s.matches(3) && s.matches(50) && !s.matches(76) && !s.matches(2));
    assert!(parse_ids("abc").is_err());
    assert!(parse_ids("10-5").is_err());
}

#[test]
fn filter_builds_event_viewer_xpath() {
    let f =
        Filter { levels: level::ERROR | level::INFORMATION, ids: "7036,-7040".into(), logged: Logged::Last24Hours, ..Default::default() };
    let (select, suppress) = f.xpath(&|_| None).unwrap();
    assert_eq!(
        select,
        "*[System[(Level=2 or Level=4 or Level=0) and (EventID=7036) and TimeCreated[timediff(@SystemTime) &lt;= 86400000]]]"
    );
    assert_eq!(suppress.as_deref(), Some("*[System[(EventID=7040)]]"));
    let q = query_list(&[("System".into(), false)], &select, suppress.as_deref());
    assert!(q.contains("<Suppress Path=\"System\">"));
    // Round trip through the compact encoding used for custom views.
    assert_eq!(Filter::decode(&f.encode()), f);
}

#[test]
fn tree_paths() {
    use channels::Filing::{Classic, Declared, Undeclared};
    let declared = |channel, publisher| channels::tree_path(channel, Declared { publisher, display: publisher, name: channel });
    // Under the publisher that declares the log, split at its first two dashes.
    assert_eq!(
        declared("Microsoft-Windows-Kernel-Power/Thermal-Operational", "Microsoft-Windows-Kernel-Power"),
        ["Microsoft", "Windows", "Kernel-Power", "Thermal-Operational"]
    );
    assert_eq!(
        declared("Microsoft-Windows-Hyper-V-VmSwitch-Operational", "Microsoft-Windows-Hyper-V-VmSwitch"),
        ["Microsoft", "Windows", "Hyper-V-VmSwitch", "Operational"]
    );
    // A log named for something else keeps its name under its publisher.
    assert_eq!(
        declared("Camera_DeviceMFT", "Microsoft-Windows-MF-FrameServer"),
        ["Microsoft", "Windows", "MF-FrameServer", "Camera_DeviceMFT"]
    );
    // A publisher name with fewer than two dashes is one folder.
    assert_eq!(declared("OpenSSH/Operational", "OpenSSH"), ["OpenSSH", "Operational"]);
    assert_eq!(declared("Microsoft-IE/Diagnostic", "Microsoft-IE"), ["Microsoft-IE", "Diagnostic"]);
    // The log's declared (localized) name, and the publisher's.
    assert_eq!(
        channels::tree_path(
            "Els_Hyphenation/Analytic",
            Declared { publisher: "Microsoft-Windows-ELS-Hyphenation", display: "Microsoft-Windows-ELS-Hyphenation", name: "ELS Analytic" }
        ),
        ["Microsoft", "Windows", "ELS-Hyphenation", "ELS Analytic"]
    );
    // Not declared: under its owner by its whole name, or in a folder of its own.
    assert_eq!(
        channels::tree_path("Microsoft-AppV-Client/Debug", Undeclared { owner: "Microsoft-AppV-ServiceLog" }),
        ["Microsoft", "AppV", "ServiceLog", "Microsoft-AppV-Client/Debug"]
    );
    assert_eq!(
        channels::tree_path("NIS-Driver-WFP/Diagnostic", Undeclared { owner: "NisDrvWFP Provider" }),
        ["NIS-Driver-WFP/Diagnostic", "NIS-Driver-WFP/Diagnostic"]
    );
    assert_eq!(channels::tree_path("HardwareEvents", Classic), ["Hardware Events"]);
}

/// Every log on this computer gets a place in the tree, and no two share one.
#[test]
fn every_log_is_filed_once() {
    let session = Session::local();
    let infos: Vec<(String, channels::TreeInfo)> =
        channels::list(&session).unwrap().into_iter().filter_map(|n| channels::tree_info(&session, &n).map(|i| (n, i))).collect();
    let paths = channels::tree_paths(&session, &infos);
    assert_eq!(paths.len(), infos.len());
    let mut seen = std::collections::HashSet::new();
    for ((name, _), p) in infos.iter().zip(&paths) {
        assert!(!p.is_empty() && p.iter().all(|s| !s.is_empty()), "{name}: {p:?}");
        assert!(seen.insert(p.join("\\").to_lowercase()), "{name}: {p:?} is taken");
    }
}

/// Reads a log newest first and checks the order; the number of events read.
fn newest_first(session: &std::sync::Arc<Session>, target: &Target) -> usize {
    let mut times = Vec::new();
    let stats = query::load(session, target, true, false, &AtomicBool::new(false), |batch| {
        times.extend(batch.iter().map(|e| e.time));
        true
    })
    .unwrap_or_else(|e| panic!("{target:?}: {e}"));
    assert_eq!(stats.events as usize, times.len());
    assert!(times.windows(2).all(|w| w[0] >= w[1]), "{target:?} is not newest first");
    times.len()
}

/// Analytic and debug logs, and trace files (.etl), can only be read oldest first; asked for
/// newest first, they still come newest first.
#[test]
fn trace_logs_read_newest_first() {
    let session = std::sync::Arc::new(Session::local());
    // Windows' own trace files, readable without administrator rights (if there are any).
    let mut etl: Vec<std::path::PathBuf> = Vec::new();
    let mut dirs = vec![std::path::PathBuf::from(r"C:\Windows\Logs")];
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                dirs.push(p);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("etl")) {
                etl.push(p);
            }
        }
    }
    let (mut read, mut forward) = (0, 0);
    for p in etl.iter().take(10) {
        let path = p.to_string_lossy().into_owned();
        // Some are in use or in a format this Windows cannot read.
        if let Ok(rs) = query::open(&session, &Target::file(&path), true) {
            forward += usize::from(rs.forward_only);
            read = read.max(newest_first(&session, &Target::file(&path)));
        }
    }
    eprintln!("{} trace files, {forward} read oldest first; the largest had {read} events", etl.len());
}

#[test]
fn analytic_logs_read_newest_first() {
    let session = std::sync::Arc::new(Session::local());
    let trace: Vec<String> = channels::list(&session)
        .unwrap()
        .into_iter()
        .filter(|n| channels::tree_info(&session, n).is_some_and(|i| i.kind.is_trace() && !i.enabled))
        .collect();
    assert!(!trace.is_empty(), "no analytic or debug logs");
    // One with a few events, if there is one; otherwise one that is empty still reads.
    let log = trace.iter().find(|n| channels::log_info(&session, n, false).is_ok_and(|i| i.records >= 2)).unwrap_or(&trace[0]).clone();
    newest_first(&session, &Target::channel(&log));
}

/// Watches a target for a moment; what `watch` returned when it was stopped.
fn watch_briefly(session: &std::sync::Arc<Session>, target: Target) -> Result<(), String> {
    let cancel = std::sync::Arc::new(AtomicBool::new(false));
    let (c, s) = (cancel.clone(), session.clone());
    let t = std::thread::spawn(move || evtcore::subscribe::watch(&s, &target, &c, |_| {}).map_err(|e| e.to_string()));
    std::thread::sleep(std::time::Duration::from_millis(800));
    cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    t.join().unwrap()
}

/// Analytic and debug logs cannot be watched, and a QueryList naming one cannot be watched at
/// all: the list is watched without them.
#[test]
fn live_updates_leave_out_analytic_logs() {
    use evtcore::subscribe::without_trace_logs;
    let session = std::sync::Arc::new(Session::local());
    let analytic = "Microsoft-Windows-Kernel-Boot/Analytic";
    let mixed = query_list(&[("System".into(), false), (analytic.into(), false)], "*", None);
    let kept = without_trace_logs(&session, &mixed).unwrap();
    assert!(kept.contains("System") && !kept.contains(analytic), "{kept}");
    // The query's own path was the analytic log: it becomes one that stays.
    let first = query_list(&[(analytic.into(), false), ("System".into(), false)], "*", None);
    let kept = without_trace_logs(&session, &first).unwrap();
    assert!(!kept.contains(analytic) && kept.contains(r#"Path="System""#), "{kept}");
    assert_eq!(without_trace_logs(&session, &query_list(&[(analytic.into(), false)], "*", None)), None);

    assert_eq!(watch_briefly(&session, Target::List(mixed)), Ok(()));
    assert_eq!(watch_briefly(&session, Target::channel(analytic)), Ok(()));
}

#[test]
fn time_round_trip() {
    let now = evtcore::time::now();
    let iso = evtcore::time::iso8601(now);
    assert_eq!(evtcore::time::parse_iso8601(&iso), Some(now));
    let local = evtcore::time::edit_local(now);
    let parsed = evtcore::time::parse_local(&local).unwrap();
    assert!(now.abs_diff(parsed) < 10_000_000, "{local}");
}

/// The messages filled in afterwards, on several threads, are the ones a load with messages
/// gives: every event once, with the same text. Checked on a saved copy of System (which does
/// not change between the two reads) and on a query of two logs.
#[test]
fn filled_messages_match_loaded_messages() {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    let session = Session::local();
    let file = temp("system-messages.evtx");
    let _ = std::fs::remove_file(&file);
    let path = file.to_string_lossy().into_owned();
    channels::export(&session, ExportSource::Channel("System"), "*", &path).unwrap();
    let file2 = temp("application-messages.evtx");
    let _ = std::fs::remove_file(&file2);
    let path2 = file2.to_string_lossy().into_owned();
    channels::export(&session, ExportSource::Channel("Application"), "*", &path2).unwrap();
    let both = Target::List(query_list(&[(path.clone(), true), (path2, true)], "*", None));
    for target in [Target::file(&path), both] {
        let cancel = Arc::new(AtomicBool::new(false));
        let mut loaded: HashMap<(String, u64), String> = HashMap::new();
        query::load(&session, &target, true, true, &cancel, |b| {
            loaded.extend(b.into_iter().map(|e| ((e.channel.to_string(), e.record_id), e.message.into_string())));
            true
        })
        .unwrap();
        assert!(loaded.len() > 100, "{target:?}: {} events", loaded.len());
        for workers in [1, 3, 8] {
            let filled: Arc<Mutex<Vec<query::MessageUpdate>>> = Arc::default();
            let f = filled.clone();
            query::fill_messages(&session, &target, true, workers, &cancel, move |u| f.lock().unwrap().extend(u)).unwrap();
            let filled = std::mem::take(&mut *filled.lock().unwrap());
            assert_eq!(filled.len(), loaded.len(), "{workers} workers: every event once");
            for u in filled {
                let key = (u.channel.to_string(), u.record_id);
                assert_eq!(loaded.get(&key).map(String::as_str), Some(&*u.message), "{workers} workers: {key:?}");
            }
        }
    }
}

/// A scan gives the events a load gives, in the same order, with the same values, and stops
/// when told to.
#[test]
fn a_scan_sees_what_a_load_sees() {
    let session = Session::local();
    let file = temp("system-scan.evtx");
    let _ = std::fs::remove_file(&file);
    let path = file.to_string_lossy().into_owned();
    channels::export(&session, ExportSource::Channel("System"), "*", &path).unwrap();
    let target = Target::file(&path);
    let cancel = AtomicBool::new(false);
    let mut loaded = Vec::new();
    query::load(&session, &target, true, false, &cancel, |b| {
        loaded.extend(b);
        true
    })
    .unwrap();
    let mut scanned = Vec::new();
    query::scan(&session, &target, true, &cancel, |e| {
        scanned.push(e);
        true
    })
    .unwrap();
    assert!(loaded.len() > 100 && loaded.len() == scanned.len());
    for (l, s) in loaded.iter().zip(&scanned) {
        assert_eq!(
            (l.record_id, l.time, l.event_id, l.level, l.keywords, &*l.provider, &*l.channel, l.level_class()),
            (s.record_id, s.time, s.event_id, s.level, s.keywords, &*s.provider, &*s.channel, s.level_class())
        );
    }
    let mut n = 0;
    query::scan(&session, &target, true, &cancel, |_| {
        n += 1;
        n < 10
    })
    .unwrap();
    assert_eq!(n, 10);
}

/// Exports System to .evtx with a filter, reads the file back, and finds an event by record.
#[test]
fn export_and_read_saved_log() {
    let session = Session::local();
    let file = temp("system-errors.evtx");
    let _ = std::fs::remove_file(&file);
    let path = file.to_string_lossy().into_owned();
    channels::export(&session, ExportSource::Channel("System"), "*[System[(Level=2 or Level=3)]]", &path).unwrap();
    let cancel = AtomicBool::new(false);
    let mut from_file = Vec::new();
    query::load(&session, &Target::file(&path), true, true, &cancel, |b| {
        from_file.extend(b);
        true
    })
    .unwrap();
    let mut from_channel = Vec::new();
    let t = Target::Channel { name: "System".into(), xpath: "*[System[(Level=2 or Level=3)]]".into() };
    query::load(&session, &t, true, false, &cancel, |b| {
        from_channel.extend(b);
        true
    })
    .unwrap();
    assert!(from_file.len() <= from_channel.len() && from_file.len() + 50 >= from_channel.len());
    assert!(from_file.iter().all(|e| e.level == 2 || e.level == 3));
    if let Some(e) = from_file.first() {
        assert!(!e.message.is_empty());
        let info = channels::log_info(&session, &path, true).unwrap();
        assert_eq!(info.records, from_file.len() as u64);
        // Saved logs number their records afresh; find the first one by its ID.
        let h = query::fetch(&session, &Origin::File(path.clone()), e.record_id).unwrap();
        assert!(query::event_xml(h.raw()).unwrap().contains(&format!("<EventRecordID>{}</EventRecordID>", e.record_id)));
    }
}

#[test]
fn fetch_by_record_matches() {
    let session = Session::local();
    let cancel = AtomicBool::new(false);
    let mut events = Vec::new();
    query::load(&session, &Target::channel("Application"), true, false, &cancel, |b| {
        events.extend(b);
        events.len() < 300
    })
    .unwrap();
    for e in events.iter().step_by(37) {
        let (rec, xml) = query::message_of(&session, &Origin::Channel(e.channel.to_string()), e.record_id).unwrap();
        assert_eq!(rec.record_id, e.record_id);
        assert_eq!(rec.event_id, e.event_id);
        assert!(xml.contains("<Event "));
    }
}

#[test]
fn custom_view_round_trip() {
    let f = Filter { levels: level::CRITICAL | level::ERROR, sources: vec!["Service Control Manager".into()], ..Default::default() };
    let q = f.query_list(&[("System".into(), false), ("Application".into(), false)], &|_| None).unwrap();
    let view = evtcore::views::CustomView {
        name: "Test & <view>".into(),
        description: "d".into(),
        query: q.clone(),
        filter: Some(f.clone()),
        ..Default::default()
    };
    let file = temp("view.xml");
    evtcore::views::export(&view, &file).unwrap();
    let back = evtcore::views::read(&file).unwrap();
    assert_eq!(back.name, "Test & <view>");
    assert_eq!(back.filter, Some(f));
    assert_eq!(evtcore::filter::query_list_paths(&back.query), vec![("System".to_string(), false), ("Application".to_string(), false)]);
    // The view's query runs.
    let cancel = AtomicBool::new(false);
    query::load(&Session::local(), &Target::List(back.query), true, false, &cancel, |_| true).unwrap();
}

#[test]
fn csv_and_json_export() {
    let session = Session::local();
    let cancel = AtomicBool::new(false);
    let mut events = Vec::new();
    query::load(&session, &Target::channel("System"), true, true, &cancel, |b| {
        events.extend(b);
        events.len() < 20
    })
    .unwrap();
    let refs: Vec<_> = events.iter().collect();
    let mut csv = Vec::new();
    evtcore::export::write_table(&mut csv, &refs, ',').unwrap();
    let text = String::from_utf8(csv).unwrap();
    assert!(text.starts_with("\u{feff}Level,Date and Time,Source,Event ID,Task Category,Message"));
    let mut json = Vec::new();
    evtcore::export::write_json(&mut json, &refs).unwrap();
    let j = String::from_utf8(json).unwrap();
    assert!(j.trim_start().starts_with('[') && j.contains("\"eventId\""));
}

#[test]
fn history_reads_this_computers_logs() {
    let session = Session::local();
    // Every computer that has started has at least one start in its System log; the history
    // must at least read without error and give sensible results.
    let shutdowns = evtcore::history::shutdowns(&session, 3650).unwrap();
    for s in &shutdowns {
        assert!(s.started > 0);
        if let Some(t) = s.time {
            assert!(t <= s.started, "a shutdown comes before the start that follows it");
        }
    }
    let crashes = evtcore::history::app_crashes(&session, 3650).unwrap();
    assert!(crashes.windows(2).all(|w| w[0].time >= w[1].time), "newest first");
    for c in &crashes {
        assert!(!c.app.is_empty());
        assert_eq!(c.event.channel, "Application");
    }
}

#[test]
fn history_fields_are_in_the_publishers_templates() {
    // The history reads events by the field names their publishers declare: Windows' own
    // templates must have every one of them (the newest version of each event).
    let session = Session::local();
    let expected: &[(&str, u32, &[&str])] = &[
        ("Application Error", 1000, &["AppName", "AppVersion", "ModuleName", "ExceptionCode", "AppPath"]),
        ("Application Hang", 1002, &["AppName", "AppVersion", "ExeFileName"]),
        ("Microsoft-Windows-Kernel-Power", 41, &["BugcheckCode", "PowerButtonTimestamp", "LongPowerButtonPressDetected"]),
        ("Microsoft-Windows-Kernel-Power", 109, &["ShutdownActionType"]),
        ("Microsoft-Windows-Kernel-General", 12, &["StartTime"]),
        ("Microsoft-Windows-WER-SystemErrorReporting", 1001, &["param1"]),
    ];
    for (provider, id, names) in expected {
        let fields = session.event_fields(provider, *id, u8::MAX).unwrap_or_else(|| panic!("{provider} {id} has a template"));
        for n in *names {
            assert!(fields.iter().any(|f| f == n), "{provider} {id} declares {n}: {fields:?}");
        }
    }
}
