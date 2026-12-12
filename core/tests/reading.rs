//! Reading logs: newest first (also the analytic and debug logs and trace files that Windows
//! reads only oldest first), messages filled in afterwards, scans, and events by record.

use std::sync::atomic::AtomicBool;

use evtcore::channels::{self, ExportSource};
use evtcore::filter::query_list;
use evtcore::{Origin, Session, Target, query};

mod common;
use common::temp;

/// Reads a log newest first and checks the order; the number of events read.
///
/// Newest first is the order the events were written in, the other way round: it is checked
/// against the log read oldest first, not by the events' times, which go back when the clock
/// is changed. (A new Windows Sandbox's trace files have an event with an earlier time than the
/// one written before it.)
fn newest_first(session: &std::sync::Arc<Session>, target: &Target) -> usize {
    let read = |reverse| {
        let mut events = Vec::new();
        let stats = query::load(session, target, reverse, false, &AtomicBool::new(false), |batch| {
            events.extend(batch.iter().map(|e| (e.record_id, e.time)));
            true
        })
        .unwrap_or_else(|e| panic!("{target:?}: {e}"));
        assert_eq!(stats.events as usize, events.len());
        events
    };
    let mut newest = read(true);
    let oldest = read(false);
    newest.reverse();
    // Events written between the two reads are at the end of the second.
    assert!(oldest.starts_with(&newest), "{target:?} is not newest first");
    newest.len()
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
