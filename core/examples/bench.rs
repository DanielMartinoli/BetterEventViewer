//! Times loading a log: `cargo run --release --example bench -- System [nomsg]`.
use std::sync::atomic::AtomicBool;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let channel = args.first().map(String::as_str).unwrap_or("System");
    let messages = !args.iter().any(|a| a == "nomsg");
    let session = evtcore::Session::local();
    let t = std::time::Instant::now();
    let names = evtcore::channels::list(&session).unwrap();
    println!("{} channels listed in {:?}", names.len(), t.elapsed());
    let t = std::time::Instant::now();
    let kinds = names.iter().filter_map(|n| evtcore::channels::kind_and_enabled(&session, n)).count();
    println!("{kinds} channel configs in {:?}", t.elapsed());

    let cancel = AtomicBool::new(false);
    let mut first = None;
    let start = std::time::Instant::now();
    let mut sample = None;
    let stats = evtcore::query::load(&session, &evtcore::Target::channel(channel), true, messages, &cancel, |b| {
        if first.is_none() {
            first = Some(start.elapsed());
            sample = b.first().cloned();
        }
        true
    })
    .unwrap();
    println!(
        "{channel}: {} events in {:?} (first batch after {:?}, messages: {messages})",
        stats.events,
        stats.elapsed,
        first.unwrap_or_default()
    );
    if let Some(s) = sample {
        println!("{s:#?}");
        let h = evtcore::query::fetch(&session, &evtcore::Origin::Channel(s.channel.to_string()), s.record_id).unwrap();
        println!("{}", evtcore::query::event_xml(h.raw()).unwrap());
    }
}
