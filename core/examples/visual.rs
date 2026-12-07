//! Prints a visualisation as text: what the app would draw for a definition and a log.
//! `cargo run --example visual -- ui/src/visuals/dns.xml target/sample-logs/dns.evtx [rows]`:
//! a definition, then a saved .evtx or a log's name, then how many rows of each level to print
//! (5 when left out). Texts come from the definition's own .resw, as in the app.
use std::collections::HashMap;
use std::path::Path;

use evtcore::visual::{self, Cell, Definition, Item, RowModel, Tone, Value};
use evtcore::{Session, Target, time, xml};

fn strings(definition: &Path) -> HashMap<String, String> {
    let name = definition.file_stem().unwrap_or_default().to_string_lossy();
    let resw = definition.parent().unwrap().join(format!("../../Strings/en-US/Visualisations/{name}.resw"));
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

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(definition), Some(log)) = (args.first(), args.get(1)) else {
        eprintln!("usage: visual <definition.xml> <log.evtx or log name> [rows]");
        std::process::exit(2);
    };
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
    println!(
        "{}: {} events read in {read:.1?}, rows made in {:.1?}{}",
        model.name,
        model.events,
        started.elapsed() - read,
        if capped { " (capped)" } else { "" }
    );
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
