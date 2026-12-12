//! Live updates: what can be watched, and a query whose logs cannot all be.

use std::sync::atomic::AtomicBool;

use evtcore::filter::query_list;
use evtcore::{Session, Target};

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
