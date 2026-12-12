//! Saving: a filtered log to .evtx and back, events as CSV and JSON, and a custom view to its
//! file and back.

use std::sync::atomic::AtomicBool;

use evtcore::channels::{self, ExportSource};
use evtcore::filter::{Filter, level};
use evtcore::{Origin, Session, Target, query};

mod common;
use common::temp;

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
