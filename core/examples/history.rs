//! Prints this computer's restarts, shutdowns and application crashes (evtcore::history).
//! cargo run -p evtcore --example history [days]

fn main() {
    let days = std::env::args().nth(1).and_then(|d| d.parse().ok()).unwrap_or(30);
    let session = evtcore::Session::local();
    for s in evtcore::history::shutdowns(&session, days).unwrap() {
        println!(
            "{:?} at {} (started {}): reason={:?} by={:?} user={:?} bugcheck={:?} {:?} power_button={} event={:?}",
            s.ending,
            s.time.map(|t| evtcore::time::display_local(t, false)).or(s.time_text.clone()).unwrap_or_default(),
            evtcore::time::display_local(s.started, false),
            s.reason,
            s.process,
            s.user,
            s.bugcheck,
            s.bugcheck_name,
            s.power_button,
            s.event
        );
    }
    for c in evtcore::history::app_crashes(&session, days).unwrap() {
        println!(
            "{:?} {} {} v{:?} module={:?} code={} ({}) .net={:?} {:?}",
            c.kind,
            evtcore::time::display_local(c.time, false),
            c.app,
            c.version,
            c.module,
            c.exception.map(|e| format!("0x{e:08x}")).unwrap_or_default(),
            c.exception.and_then(evtcore::names::exception).unwrap_or_default(),
            c.dotnet_exception,
            c.event
        );
    }
}
