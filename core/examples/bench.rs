//! Times what the app waits for: the log tree, then a log's list and its messages.
//! `cargo run --release --example bench -- System [sample]` (`sample` prints one event).
//!
//! Each line is the best of a few runs, each in a session of its own (nothing cached), the
//! way the app meets a log for the first time.
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use evtcore::{Origin, Session, Target, channels, par, query};

fn best<T>(runs: usize, mut f: impl FnMut() -> (Duration, T)) -> (Duration, T) {
    (0..runs).map(|_| f()).min_by_key(|(d, _)| *d).unwrap()
}

fn timed<T>(f: impl FnOnce() -> T) -> (Duration, T) {
    let t = Instant::now();
    let r = f();
    (t.elapsed(), r)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let channel = args.iter().find(|a| *a != "sample").map(String::as_str).unwrap_or("System");

    // The tree: every log's settings, then where each is filed.
    let session = Session::local();
    let (d, names) = best(3, || timed(|| channels::list(&session).unwrap()));
    println!("{} logs listed in {d:.1?}", names.len());
    let (d, infos) =
        best(3, || timed(|| names.iter().filter_map(|n| channels::tree_info(&session, n).map(|i| (n.clone(), i))).collect::<Vec<_>>()));
    println!("their settings read in {d:.1?}");
    let (d, paths) = best(3, || timed(|| channels::tree_paths(&Session::local(), &infos)));
    println!("{} filed in the tree in {d:.1?}", paths.len());

    // A log: the list, then the messages (as the app reads it), and both in one pass.
    let target = Target::channel(channel);
    let cancel = Arc::new(AtomicBool::new(false));
    let workers = par::threads().max(2);
    let (total, (list, first, events)) = best(5, || {
        let s = Session::local();
        let start = Instant::now();
        let mut first = None;
        let stats = query::load(&s, &target, true, false, &cancel, |_| {
            first.get_or_insert(start.elapsed());
            true
        })
        .unwrap();
        let list = start.elapsed();
        query::fill_messages(&s, &target, true, workers, &cancel, |_| {}).unwrap();
        (start.elapsed(), (list, first.unwrap_or_default(), stats.events))
    });
    println!(
        "{channel}: {events} events listed in {list:.1?} ({:.0} a second, the first after {first:.1?}); with their messages, on {workers} threads, in {total:.1?}",
        events as f64 / list.as_secs_f64()
    );
    let (d, _) = best(3, || timed(|| query::load(&Session::local(), &target, true, true, &cancel, |_| true).unwrap()));
    println!("{channel}: list and messages in one pass, on one thread, in {d:.1?}");

    if args.iter().any(|a| a == "sample") {
        let mut sample = None;
        query::load(&session, &target, true, true, &cancel, |b| {
            sample = b.into_iter().next();
            false
        })
        .unwrap();
        if let Some(s) = sample {
            println!("{s:#?}");
            let h = query::fetch(&session, &Origin::Channel(s.channel.to_string()), s.record_id).unwrap();
            println!("{}", query::event_xml(h.raw()).unwrap());
        }
    }
}
