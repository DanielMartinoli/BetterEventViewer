//! The computer's history (starts, shutdowns, crashes), read from this computer's logs by the
//! field names Windows' own templates declare.

use evtcore::Session;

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
