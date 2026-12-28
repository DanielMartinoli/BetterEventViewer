//! A page and an event as text, for Windows' on-device language model (the app's AI
//! insights): the facts the app has worked out, in the words the page uses, for the model to
//! put into sentences. The model is never given a page's raw events, and is never asked to
//! count: every number it is given is one the page shows.
//!
//! Like the rest of the engine this knows no log. What a page says comes from its model, and
//! what is known about a log from its definition (`about`, and the words its fields give an
//! event's values). The words around the facts ("Page:", "Tiles:") are the app's, from its
//! string table (`ai.digest.*`), so the model is given them in the app's language.

use super::definition::{Definition, Level, Show, Tone};
use super::event::{self, Account, Cell, Context, Event};
use super::model::{ChartModel, Item, Model, RowModel, TableModel, TimelineModel};
use crate::query::EventRecord;
use crate::xml::Element;

/// How the app writes what a page shows: its texts by key, a cell, a count, a time.
pub struct Words<'a> {
    pub translate: &'a dyn Fn(&str) -> String,
    pub cell: &'a dyn Fn(&Cell) -> String,
    pub number: &'a dyn Fn(u64) -> String,
    pub time: &'a dyn Fn(u64) -> String,
}

impl Words<'_> {
    /// The text of `key`, with each `{name}` in it replaced by its value.
    fn fill(&self, key: &str, args: &[(&str, &str)]) -> String {
        let mut s = (self.translate)(key);
        for (name, value) in args {
            s = s.replace(&format!("{{{name}}}"), value);
        }
        s
    }
    fn count(&self, n: usize) -> String {
        (self.number)(n as u64)
    }
}

/// What a page is of, besides its model: what the page's header shows.
pub struct Page<'a> {
    pub model: &'a Model,
    /// The log's name, as the app shows it.
    pub log: &'a str,
    /// The time range, as the page shows it ("Last 7 days").
    pub range: &'a str,
    pub search: Option<&'a str>,
    /// The definition's `about`, in the app's language.
    pub about: Option<&'a str>,
}

/// A page as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Digest {
    pub text: String,
    /// How many rows of the page's tables are not in the text.
    pub rows_left_out: usize,
    /// Whether the text has the whole page, but for rows left out: false when even with no
    /// rows it was too long, and lines were left out at its end.
    pub whole: bool,
}

/// How many rows of each table the text has, tried in turn until the text fits.
const ROWS: [usize; 7] = [12, 8, 5, 3, 2, 1, 0];
/// The most rows that a row opens to the text has.
const CHILD_ROWS: usize = 3;
/// The tallest columns of a chart the text has.
const CHART_COLUMNS: usize = 5;
/// The longest a cell is in the text, in characters.
const CELL_CHARS: usize = 160;
/// The longest an event's message is in the text, and each of its values, in characters.
pub const MESSAGE_CHARS: usize = 1500;
const VALUE_CHARS: usize = 300;
/// How deep a row is drawn: two spaces a level.
const INDENT: &str = "  ";

/// The page as text, no longer than `max_chars` characters. Rows are left out to make it fit,
/// whole rows, the table's last first; then, if it must be shorter still, whole lines at the
/// end.
pub fn page(p: &Page, w: &Words, max_chars: usize) -> Digest {
    let mut last = None;
    for rows in ROWS {
        let (text, left) = write_page(p, w, rows);
        if text.chars().count() <= max_chars {
            return Digest { text, rows_left_out: left, whole: true };
        }
        last = Some((text, left));
    }
    let (text, left) = last.unwrap_or_default();
    Digest { text: whole_lines(&text, max_chars), rows_left_out: left, whole: false }
}

fn write_page(p: &Page, w: &Words, rows: usize) -> (String, usize) {
    let m = p.model;
    let mut out: Vec<String> = Vec::new();
    out.push(w.fill("ai.digest.page", &[("name", &one_line(&m.name))]));
    out.push(w.fill("ai.digest.log", &[("log", &one_line(p.log))]));
    out.push(w.fill("ai.digest.range", &[("range", &one_line(p.range))]));
    if let Some(search) = p.search.map(str::trim).filter(|s| !s.is_empty()) {
        out.push(w.fill("ai.digest.search", &[("search", &one_line(search))]));
    }
    out.push(match m.wanted {
        Some(wanted) => w.fill("ai.digest.events.wanted", &[("n", &w.count(m.events)), ("wanted", &w.count(wanted))]),
        None => w.fill("ai.digest.events", &[("n", &w.count(m.events))]),
    });
    if m.capped {
        out.push(w.fill("ai.digest.capped", &[]));
    }
    if let Some(about) = p.about.map(str::trim).filter(|s| !s.is_empty()) {
        out.push(w.fill("ai.digest.about", &[("about", &one_line(about))]));
    }
    let mut left = 0;
    for item in &m.items {
        match item {
            Item::Section(s) => {
                out.push(String::new());
                out.push(w.fill("ai.digest.section", &[("name", &one_line(s))]));
            }
            Item::Text(s) => out.push(one_line(s)),
            Item::Tiles(tiles) => {
                for t in tiles {
                    let (label, value) = (one_line(&t.label), (w.number)(t.value));
                    // A count of problems that is 0 is no problem.
                    out.push(match t.tone.and_then(|tone| tone_word(w, tone)).filter(|_| t.value > 0) {
                        Some(tone) => w.fill("ai.digest.tile.marked", &[("label", &label), ("value", &value), ("tone", &tone)]),
                        None => w.fill("ai.digest.tile", &[("label", &label), ("value", &value)]),
                    });
                }
            }
            Item::Table(t) => left += table(&mut out, t, w, rows),
            Item::Chart(c) => chart(&mut out, c, w),
            Item::Timeline(t) => timeline(&mut out, t, w),
        }
    }
    (out.join("\n"), left)
}

/// How bad a tone is, for putting the rows marked as problems first.
fn rank(t: Tone) -> u8 {
    match t {
        Tone::Critical => 3,
        Tone::Bad => 2,
        Tone::Warning => 1,
        Tone::Good | Tone::Info => 0,
    }
}

/// The word for a tone, None for a plain one.
fn tone_word(w: &Words, t: Tone) -> Option<String> {
    let key = match t {
        Tone::Info => return None,
        Tone::Good => "ai.digest.tone.good",
        Tone::Warning => "ai.digest.tone.warning",
        Tone::Bad => "ai.digest.tone.bad",
        Tone::Critical => "ai.digest.tone.critical",
    };
    Some(w.fill(key, &[]))
}

/// A table: its first `rows` rows, those marked as problems first (worst first), the rest in
/// the table's own order, each with the first rows it opens to. A row is written as its
/// columns' headings with their values; an empty value is left out. Returns how many rows
/// were left out.
fn table(out: &mut Vec<String>, t: &TableModel, w: &Words, rows: usize) -> usize {
    out.push(w.fill("ai.digest.table", &[]));
    if t.rows.is_empty() {
        out.push(w.fill("ai.digest.table.empty", &[]));
        return 0;
    }
    let mut order: Vec<&RowModel> = t.rows.iter().collect();
    // (The sort is stable: rows alike keep the table's order.)
    order.sort_by_key(|r| std::cmp::Reverse(rank(r.tone)));
    let mut left = 0;
    for r in order.iter().take(rows) {
        out.push(row_line(r, &t.columns, w, 0));
        let inner = t.inner.first().map_or(&[][..], Vec::as_slice);
        let shown = r.children.len().min(CHILD_ROWS.min(rows));
        for c in &r.children[..shown] {
            out.push(row_line(c, inner, w, 1));
        }
        if r.children.len() > shown {
            let more = r.children.len() - shown;
            out.push(format!("{INDENT}{}", w.fill("ai.digest.more", &[("n", &w.count(more))])));
            left += more;
        }
    }
    if t.rows.len() > rows {
        let more = t.rows.len() - rows;
        out.push(w.fill("ai.digest.more", &[("n", &w.count(more))]));
        left += more;
    }
    if t.truncated {
        out.push(w.fill("ai.digest.table.full", &[]));
    }
    left
}

/// A row: "Heading: value" for each of its values (the value alone where its column has no
/// heading), with its mark.
fn row_line(r: &RowModel, headings: &[String], w: &Words, depth: usize) -> String {
    let cells: Vec<String> = r
        .cells
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            let value = cut(&one_line(&(w.cell)(c)), CELL_CHARS);
            if value.is_empty() {
                return None;
            }
            let heading = headings.get(i).map(|h| one_line(h)).unwrap_or_default();
            Some(if heading.is_empty() { value } else { w.fill("ai.digest.cell", &[("heading", &heading), ("value", &value)]) })
        })
        .collect();
    let cells = cells.join("; ");
    let line = match tone_word(w, r.tone) {
        Some(tone) => w.fill("ai.digest.row.marked", &[("cells", &cells), ("tone", &tone)]),
        None => w.fill("ai.digest.row", &[("cells", &cells)]),
    };
    format!("{}{line}", INDENT.repeat(depth))
}

/// A chart: its title, and its tallest columns in time order. A chart that counts says how
/// many it counts in all.
fn chart(out: &mut Vec<String>, c: &ChartModel, w: &Words) {
    let title = one_line(&c.title);
    let key = match (title.is_empty(), c.counts) {
        (false, false) => "ai.digest.chart",
        (false, true) => "ai.digest.chart.counts",
        (true, false) => "ai.digest.chart.untitled",
        (true, true) => "ai.digest.chart.untitled.counts",
    };
    let total: i64 = c.columns.iter().map(|b| b.height).sum();
    out.push(w.fill(key, &[("title", &title), ("n", &(w.number)(total.max(0) as u64))]));
    let mut tallest: Vec<usize> = (0..c.columns.len()).filter(|&i| c.columns[i].height > 0).collect();
    // The tallest; of two as tall, the newer.
    tallest.sort_by_key(|&i| std::cmp::Reverse((c.columns[i].height, c.columns[i].time)));
    tallest.truncate(CHART_COLUMNS);
    tallest.sort_by_key(|&i| c.columns[i].time);
    if tallest.is_empty() {
        out.push(w.fill("ai.digest.chart.empty", &[]));
    }
    for i in tallest {
        let b = &c.columns[i];
        let when = if c.counts {
            w.fill("ai.digest.chart.span", &[("from", &(w.time)(b.time)), ("to", &(w.time)(b.until))])
        } else {
            let label = one_line(&(w.cell)(&b.label));
            if label.is_empty() { (w.time)(b.time) } else { label }
        };
        let value = one_line(&(w.cell)(&b.value));
        out.push(match tone_word(w, b.tone) {
            Some(tone) => w.fill("ai.digest.column.marked", &[("when", &when), ("value", &value), ("tone", &tone)]),
            None => w.fill("ai.digest.column", &[("when", &when), ("value", &value)]),
        });
    }
}

/// A timeline: its time, and each lane with how many bars it has of each tone.
fn timeline(out: &mut Vec<String>, t: &TimelineModel, w: &Words) {
    out.push(w.fill("ai.digest.timeline", &[("from", &(w.time)(t.start)), ("to", &(w.time)(t.end))]));
    if t.lanes.is_empty() {
        out.push(w.fill("ai.digest.chart.empty", &[]));
    }
    for lane in &t.lanes {
        let name = one_line(&(w.cell)(&lane.name));
        let name = if name.is_empty() { w.fill("ai.digest.lane.one", &[]) } else { name };
        let n = w.count(lane.bars.len());
        let mut parts: Vec<String> = Vec::new();
        for tone in [Tone::Critical, Tone::Bad, Tone::Warning, Tone::Good] {
            let of = lane.bars.iter().filter(|b| b.tone == tone).count();
            if let (true, Some(word)) = (of > 0, tone_word(w, tone)) {
                parts.push(w.fill("ai.digest.part", &[("n", &w.count(of)), ("tone", &word)]));
            }
        }
        out.push(if parts.is_empty() {
            w.fill("ai.digest.lane", &[("lane", &name), ("n", &n)])
        } else {
            w.fill("ai.digest.lane.marked", &[("lane", &name), ("n", &n), ("parts", &parts.join(", "))])
        });
    }
    if t.truncated {
        out.push(w.fill("ai.digest.timeline.full", &[]));
    }
}

/// A definition, with its own string table: what the app's visualisations know about logs.
pub struct Known<'a> {
    pub def: &'a Definition,
    pub translate: &'a dyn Fn(&str) -> String,
}

/// An event as text: what its publisher says (the event's names, its message, its data), and
/// what each of the app's definitions for its log says about it (`known`): the page's name,
/// and the event's values as the definition names and decodes them. `xml` is the event's XML;
/// `account` names a SID's account, where the app knows it.
pub fn event(rec: &EventRecord, xml: &str, known: &[Known], account: Option<Account>, w: &Words) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut line = |key: &str, name: &str, value: &str| {
        let value = one_line(value);
        if !value.is_empty() {
            out.push(w.fill(key, &[(name, &value)]));
        }
    };
    line("ai.digest.event.log", "log", &rec.channel);
    line("ai.digest.event.source", "source", &rec.provider);
    line("ai.digest.event.id", "id", &rec.event_id.to_string());
    line("ai.digest.event.level", "level", &rec.level_name);
    line("ai.digest.event.task", "task", &rec.task_name);
    line("ai.digest.event.opcode", "opcode", &rec.opcode_name);
    line("ai.digest.event.keywords", "keywords", &rec.keywords_name);
    line("ai.digest.event.time", "time", &(w.time)(rec.time));
    // (Without its publisher's words, the message says only that they are missing, then the
    // values, which come below with their names. A model takes that for what happened.)
    let missing = rec.message.starts_with(&crate::query::no_description(&rec.provider, rec.event_id));
    let message = if missing { String::new() } else { message_text(&rec.message) };
    if !message.is_empty() {
        out.push(w.fill("ai.digest.event.message", &[]));
        out.push(message);
    }
    let parsed = Event::parse(xml);
    if let Some(e) = &parsed {
        // (A classic source's message is often its one value again: that is said once.)
        let said = one_line(&rec.message);
        let values: Vec<(String, String)> = data_values(&e.root).into_iter().filter(|(_, v)| one_line(v) != said).collect();
        if !values.is_empty() {
            out.push(w.fill("ai.digest.event.data", &[]));
            for (name, value) in values {
                out.push(w.fill("ai.digest.value", &[("name", &name), ("value", &cut(&one_line(&value), VALUE_CHARS))]));
            }
        }
        for k in known {
            let decoded = decoded(k, e, account);
            if !decoded.is_empty() {
                out.push(w.fill("ai.digest.event.known", &[("name", &one_line(&k.def.name.text(k.translate)))]));
                for (name, value) in decoded {
                    out.push(w.fill("ai.digest.value", &[("name", &name), ("value", &cut(&one_line(&(w.cell)(&value)), VALUE_CHARS))]));
                }
            }
        }
    }
    out.join("\n")
}

/// What one definition makes of an event of its log: each of its fields that reads the event
/// and puts its value into words (a name the definition gives the value, Windows' text for an
/// error code, an account's name), labelled as its page labels it. Nothing when the
/// definition is not for the event's log or doesn't read the event.
fn decoded(k: &Known, e: &Event, account: Option<Account>) -> Vec<(String, Cell)> {
    if !k.def.applies_to(&e.channel) || !k.def.events.wants(e) {
        return Vec::new();
    }
    let ctx = Context { translate: k.translate, account, wanted: None };
    let mut seen: Vec<&str> = Vec::new();
    let mut out = Vec::new();
    for f in &k.def.fields {
        if seen.contains(&f.name.as_str()) {
            continue;
        }
        let Some((_, field)) = k.def.field_for(&f.name, e.id) else { continue };
        seen.push(&f.name);
        let cell = event::field_cell(k.def, field, e, &ctx);
        if cell.is_empty() || cell.text.is_none() {
            continue;
        }
        let label = column_label(k.def, &f.name, k.translate).unwrap_or_else(|| f.name.clone());
        out.push((label, cell));
    }
    out
}

/// The heading of the first column of the definition's page that shows a field.
fn column_label(def: &Definition, field: &str, translate: &dyn Fn(&str) -> String) -> Option<String> {
    fn find(level: &Level, field: &str) -> Option<super::definition::Label> {
        level
            .columns
            .iter()
            .find(|c| c.field == field && c.label.is_some())
            .and_then(|c| c.label.clone())
            .or_else(|| level.row.as_deref().and_then(|r| find(r, field)))
    }
    def.page
        .iter()
        .find_map(|s| match s {
            Show::Table(t) => find(&t.level, field),
            _ => None,
        })
        .map(|l| one_line(&l.text(translate)))
        .filter(|l| !l.is_empty())
}

/// The event's own values, by name: its `EventData` (a value with no name by its place, `%1`),
/// or the values in its `UserData`. Empty values are left out.
fn data_values(root: &Element) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Some(data) = root.child("EventData") {
        for (i, d) in data.children_named("Data").enumerate() {
            let name = d.attr("Name").map(str::to_string).unwrap_or_else(|| format!("%{}", i + 1));
            let value = d.all_text().trim().to_string();
            if !value.is_empty() {
                out.push((name, value));
            }
        }
    } else if let Some(user) = root.child("UserData") {
        fn leaves(e: &Element, out: &mut Vec<(String, String)>) {
            for c in &e.children {
                if c.children.is_empty() {
                    let value = c.text.trim();
                    if !value.is_empty() {
                        out.push((c.local().to_string(), value.to_string()));
                    }
                } else {
                    leaves(c, out);
                }
            }
        }
        leaves(user, &mut out);
    }
    out
}

/// An event's message: its lines trimmed, no blank lines, no longer than `MESSAGE_CHARS`.
fn message_text(message: &str) -> String {
    let lines: Vec<&str> = message.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    cut(&lines.join("\n"), MESSAGE_CHARS)
}

/// A text on one line: its lines joined by spaces.
fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The first `max` characters of a text, ending in "…" when it was longer.
fn cut(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// As many of a text's whole lines as fit in `max` characters.
fn whole_lines(s: &str, max: usize) -> String {
    let mut out = String::new();
    let mut used = 0;
    for line in s.lines() {
        let n = line.chars().count() + usize::from(!out.is_empty());
        if used + n > max {
            break;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(line);
        used += n;
    }
    out
}
