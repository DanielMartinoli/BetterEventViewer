//! Times what the app waits for: the log tree, then a log's list and its messages.
//! `cargo run --release --example bench -- System [sample] [data]`: a log, or a saved .evtx;
//! `sample` prints one event, `data` times reading each event's own data.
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
    let channel = args.iter().find(|a| !matches!(a.as_str(), "sample" | "data")).map(String::as_str).unwrap_or("System");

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
    // A saved log (.evtx) is read as a file.
    let target = if channel.ends_with(".evtx") { Target::file(channel) } else { Target::channel(channel) };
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

    // Each event's own data, the two ways a visualisation could read it: as XML (rendered,
    // then parsed), or as values by position.
    if args.iter().any(|a| a == "data") {
        let each = |f: &mut dyn FnMut(isize)| {
            let rs = query::open(&Session::local(), &target, true).unwrap();
            let mut n = 0usize;
            loop {
                let batch = rs.next(128, u32::MAX).unwrap();
                if batch.is_empty() {
                    return n;
                }
                n += batch.len();
                batch.iter().for_each(|h| f(h.raw()));
            }
        };
        let per = |d: Duration, n: usize| d.as_secs_f64() * 1e6 / n.max(1) as f64;
        let (d, n) = best(3, || timed(|| each(&mut |_| {})));
        println!("{channel}: {n} events fetched, nothing read, in {d:.1?} ({:.1} µs each)", per(d, n));
        let (d, n) = best(3, || {
            timed(|| {
                let mut n = 0usize;
                query::scan(&Session::local(), &target, true, &cancel, |_| {
                    n += 1;
                    true
                })
                .unwrap();
                n
            })
        });
        println!("{channel}: read in brief in {d:.1?} ({:.1} µs each)", per(d, n));
        let mut bytes = 0usize;
        let (d, n) = best(3, || {
            bytes = 0;
            timed(|| each(&mut |h| bytes += query::event_xml(h).map_or(0, |x| x.len())))
        });
        println!("{channel}: rendered as XML in {d:.1?} ({:.1} µs each, {} bytes each)", per(d, n), bytes / n.max(1));
        let mut parsed = 0usize;
        let (d, n) = best(3, || {
            parsed = 0;
            timed(|| each(&mut |h| parsed += query::event_xml(h).ok().and_then(|x| evtcore::xml::parse(&x)).is_some() as usize))
        });
        println!("{channel}: rendered as XML and parsed in {d:.1?} ({:.1} µs each, {parsed} parsed)", per(d, n));
        let mut values = 0usize;
        let (d, n) = best(3, || {
            values = 0;
            let mut r = query::Renderer::new(Session::local(), None).unwrap();
            timed(|| each(&mut |h| values += r.user_values(h).len()))
        });
        println!(
            "{channel}: data values by position in {d:.1?} ({:.1} µs each, {:.1} values each)",
            per(d, n),
            values as f64 / n.max(1) as f64
        );
    }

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
