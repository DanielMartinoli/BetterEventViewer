//! Prints a visualisation as text: what the app would draw for a definition and a log.
//! `cargo run --example visual -- ui/src/visuals/dns.xml target/sample-logs/dns.evtx [rows]`:
//! a definition, then a saved .evtx or a log's name, then how many rows of each level to print
//! (5 when left out). Texts come from the definition's own .resw, as in the app.
//! With `review` in place of the number, it prints counts only, and nothing from the log's
//! own data: how many events were read, how many of them are in a table (as a row or a
//! detail row), the tiles, each chart's total, and the events in no table by provider, ID and
//! level. For checking a definition against a real log: a chart or a tile that counts events
//! no table explains shows up here.
//! With `digest` in place of the number, it prints the page as the app gives it to Windows'
//! language model (`visual::digest`), with its length; `digest 2000` makes it fit 2,000
//! characters.
//! `cargo run --example visual -- event <log.evtx or log name> <record ID>` prints one event as
//! the app gives it to the model, with what every definition in `ui/src/visuals` makes of it.
use std::collections::HashMap;
use std::path::Path;

use evtcore::visual::{self, Cell, Definition, Item, RowModel, Tone, Value, digest};
use evtcore::{Origin, Session, Target, query, time, xml};

/// A definition's own string table, then the app's (where the model's words are).
fn strings(definition: &Path) -> HashMap<String, String> {
    let name = definition.file_stem().unwrap_or_default().to_string_lossy();
    let resw = definition.parent().unwrap().join(format!("../../Strings/en-US/Visualisations/{name}.resw"));
    let mut table = read_strings(&definition.parent().unwrap().join("../../Strings/en-US/Resources.resw"));
    table.extend(read_strings(&resw));
    table
}

fn read_strings(resw: &Path) -> HashMap<String, String> {
    let mut table = HashMap::new();
    if let Some(root) = std::fs::read_to_string(resw).ok().and_then(|t| xml::parse(t.trim_start_matches('\u{FEFF}'))) {
        for d in root.children_named("data") {
            if let (Some(key), Some(value)) = (d.attr("name"), d.child("value")) {
                table.insert(key.to_string(), value.all_text());
            }
        }
    }
    table
}

fn show(c: &Cell) -> String {
    let value = match &c.value {
        Value::Empty => String::new(),
        Value::Text(s) => s.clone(),
        Value::Number(n) if c.hex => format!("0x{n:X}"),
        Value::Number(n) => n.to_string(),
        Value::Time(t) => time::display_local(*t, true),
        Value::Duration(d) => format!("{:.1} ms", *d as f64 / 10_000.0),
        Value::Size(n) => format!("{n} bytes"),
    };
    match &c.text {
        Some(t) if value.is_empty() || !c.hex => t.clone(),
        Some(t) => format!("{t} ({value})"),
        None => value,
    }
}

fn tone(t: Tone) -> &'static str {
    match t {
        Tone::Good => "ok  ",
        Tone::Info => "    ",
        Tone::Warning => "warn",
        Tone::Bad => "BAD ",
        Tone::Critical => "CRIT",
    }
}

fn print_rows(rows: &[RowModel], depth: usize, limit: usize) {
    for r in rows.iter().take(limit) {
        let cells: Vec<String> = r.cells.iter().map(show).collect();
        println!("{}{} {}", "    ".repeat(depth), tone(r.tone), cells.join(" | "));
        print_rows(&r.children, depth + 1, limit);
    }
    if rows.len() > limit {
        println!("{}     … {} more", "    ".repeat(depth), rows.len() - limit);
    }
}

fn shown(rows: &[RowModel], into: &mut std::collections::HashSet<(String, u64)>) {
    for r in rows {
        if let Some(e) = &r.event {
            into.insert((e.channel.to_lowercase(), e.record_id));
        }
        shown(&r.children, into);
    }
}

/// Counts only: see the top of the file.
fn review(model: &visual::Model, events: &[visual::Event]) {
    let mut in_tables = std::collections::HashSet::new();
    for item in &model.items {
        match item {
            Item::Tiles(tiles) => {
                let tiles: Vec<String> = tiles.iter().map(|t| format!("{} {}", t.label, t.value)).collect();
                println!("  tiles: {}", tiles.join(", "));
            }
            Item::Chart(c) => {
                let total: u64 = c.columns.iter().flat_map(|b| b.parts.iter().map(|(_, n)| *n)).sum();
                println!("  chart \"{}\": {total}{}", c.title, if c.counts { "" } else { " (not a count)" });
            }
            Item::Table(t) => {
                println!(
                    "  table ({}): {} rows{}",
                    t.columns.first().cloned().unwrap_or_default(),
                    t.rows.len(),
                    if t.truncated { ", cut" } else { "" }
                );
                shown(&t.rows, &mut in_tables);
            }
            Item::Timeline(t) => {
                for bar in t.lanes.iter().flat_map(|l| &l.bars) {
                    if let Some(e) = &bar.event {
                        in_tables.insert((e.channel.to_lowercase(), e.record_id));
                    }
                }
            }
            _ => {}
        }
    }
    let mut rest: std::collections::BTreeMap<(String, u32, u8), usize> = std::collections::BTreeMap::new();
    for e in events {
        if !in_tables.contains(&(e.channel.to_lowercase(), e.record_id)) {
            *rest.entry((e.provider.clone(), e.id, e.level)).or_default() += 1;
        }
    }
    let hidden: usize = rest.values().sum();
    println!("  events: {} read, {} in a table or timeline, {hidden} in none", events.len(), events.len() - hidden);
    for ((provider, id, level), n) in rest {
        println!("    in none: {n} x {provider} {id} (level {level})");
    }
}

/// How the example writes a page's values for the model: as `show` does, counts plainly.
fn words<'a>(translate: &'a dyn Fn(&str) -> String) -> digest::Words<'a> {
    digest::Words { translate, cell: &show, number: &|n| n.to_string(), time: &|t| time::display_local(t, false) }
}

/// A definition's way of looking up its texts.
type Translate<'a> = Box<dyn Fn(&str) -> String + 'a>;

/// `event <log> <record ID>`: see the top of the file.
fn event(log: &str, record: &str) {
    let record: u64 = record.parse().expect("a record ID");
    let origin = if log.ends_with(".evtx") { Origin::File(log.into()) } else { Origin::Channel(log.into()) };
    let (rec, event_xml) = query::message_of(&Session::local(), &origin, record).expect("the event");
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/src/visuals");
    let mut defs: Vec<(Definition, HashMap<String, String>)> = Vec::new();
    for entry in std::fs::read_dir(&dir).expect("ui/src/visuals").flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "xml") {
            let def = Definition::parse(&std::fs::read_to_string(&path).unwrap()).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            defs.push((def, strings(&path)));
        }
    }
    let translates: Vec<Translate> = defs
        .iter()
        .map(|(_, table)| {
            Box::new(move |key: &str| table.get(key).cloned().unwrap_or_else(|| format!("$({key})"))) as Box<dyn Fn(&str) -> String>
        })
        .collect();
    let known: Vec<digest::Known> =
        defs.iter().zip(&translates).map(|((def, _), t)| digest::Known { def, translate: t.as_ref() }).collect();
    let app = read_strings(&dir.join("../../Strings/en-US/Resources.resw"));
    let translate = |key: &str| app.get(key).cloned().unwrap_or_else(|| format!("$({key})"));
    let text = digest::event(&rec, &event_xml, &known, None, &words(&translate));
    println!("{text}");
    eprintln!("({} characters)", text.chars().count());
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "event") {
        let (Some(log), Some(record)) = (args.get(1), args.get(2)) else {
            eprintln!("usage: visual event <log.evtx or log name> <record ID>");
            std::process::exit(2);
        };
        event(log, record);
        return;
    }
    let (Some(definition), Some(log)) = (args.first(), args.get(1)) else {
        eprintln!("usage: visual <definition.xml> <log.evtx or log name> [rows]");
        std::process::exit(2);
    };
    let reviewing = args.get(2).is_some_and(|a| a == "review");
    let digesting = args.get(2).is_some_and(|a| a == "digest");
    let limit = args.get(2).and_then(|n| n.parse().ok()).unwrap_or(5);
    let def = match Definition::parse(&std::fs::read_to_string(definition).expect("the definition file")) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{definition}: {e}");
            std::process::exit(1);
        }
    };
    let table = strings(Path::new(definition));
    let translate = |key: &str| table.get(key).cloned().unwrap_or_else(|| format!("$({key})"));
    let target = if log.ends_with(".evtx") { Target::file(log) } else { Target::channel(log) };
    let started = std::time::Instant::now();
    let (events, capped) = visual::read(&Session::local(), &target, &def, 0).expect("reading the log");
    let read = started.elapsed();
    let model = visual::build(&def, &events, capped, &translate);
    // (In digest mode stdout has the text alone, for tools/ai-trial/make-set.ps1.)
    let header = format!(
        "{}: {} events read in {read:.1?}, rows made in {:.1?}{}",
        model.name,
        model.events,
        started.elapsed() - read,
        if capped { " (capped)" } else { "" }
    );
    if digesting {
        eprintln!("{header}")
    } else {
        println!("{header}")
    }
    if reviewing {
        review(&model, &events);
        return;
    }
    if digesting {
        let max = args.get(3).and_then(|n| n.parse().ok()).unwrap_or(usize::MAX);
        let about = def.about.as_ref().map(|a| a.text(&translate));
        // (A saved log by its file name, as the app shows it.)
        let shown =
            if log.ends_with(".evtx") { Path::new(log).file_name().map_or(log.as_str(), |n| n.to_str().unwrap_or(log)) } else { log };
        let page = digest::Page { model: &model, log: shown, range: &translate("visual.range.all"), search: None, about: about.as_deref() };
        let d = digest::page(&page, &words(&translate), max);
        println!("{}", d.text);
        eprintln!(
            "({} characters; {} rows left out{})",
            d.text.chars().count(),
            d.rows_left_out,
            if d.whole { "" } else { "; lines cut at the end" }
        );
        return;
    }
    for item in &model.items {
        match item {
            Item::Section(s) => println!("\n== {s}"),
            Item::Text(s) => println!("{s}"),
            Item::Tiles(tiles) => {
                let tiles: Vec<String> = tiles.iter().map(|t| format!("{} {}", t.label, t.value)).collect();
                println!("\n[ {} ]", tiles.join(" ]  [ "));
            }
            Item::Timeline(t) => {
                println!(
                    "
timeline {} to {}",
                    time::display_local(t.start, true),
                    time::display_local(t.end, true)
                );
                for lane in &t.lanes {
                    println!("  lane {}", show(&lane.name));
                    for b in lane.bars.iter().take(limit) {
                        let took = b.end.map_or("…".to_string(), |e| format!("{:.1} ms", (e - b.start) as f64 / 10_000.0));
                        println!("    {} {} {} | {}", tone(b.tone), time::display_local(b.start, true), took, show(&b.label));
                    }
                }
                if t.truncated {
                    println!("(lanes or bars left out: the timeline is full)");
                }
            }
            Item::Chart(c) => {
                println!(
                    "
chart {} (tallest {})",
                    c.title, c.max
                );
                for b in c.columns.iter().take(limit.max(12)) {
                    let parts: Vec<String> = b.parts.iter().map(|(t, n)| format!("{}{n}", tone(*t).trim())).collect();
                    println!(
                        "    {} {} | {} {} {}",
                        tone(b.tone),
                        time::display_local(b.time, false),
                        show(&b.value),
                        show(&b.label),
                        parts.join(" ")
                    );
                }
            }
            Item::Table(t) => {
                println!("\n     {}", t.columns.join(" | "));
                print_rows(&t.rows, 0, limit);
                if t.truncated {
                    println!("(rows left out: the table is full)");
                }
            }
        }
    }
}
