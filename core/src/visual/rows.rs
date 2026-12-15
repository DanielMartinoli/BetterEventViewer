//! Row sets: `events` (one row per event read), and the sets a definition builds on it with
//! `Spans` (a start and an end event as one row) and `Groups` (rows that share a value, with
//! totals).

use std::collections::HashMap;

use super::definition::{Compare, Cond, Definition, Groups, Include, Op, Set, Spans, Tone};
use super::event::{self, Cell, Context, Event, Value};

/// A span: indexes into the events read.
#[derive(Debug, Clone)]
pub struct Span {
    pub start: usize,
    /// None for a span that never ended.
    pub end: Option<usize>,
    /// The events between its start and end that belong to it, oldest first.
    pub detail: Vec<usize>,
    pub tone: Tone,
}

/// A group: indexes into the rows of the set it is made of.
#[derive(Debug, Clone)]
pub struct Group {
    /// The values of the fields grouped by, in their order.
    pub keys: Vec<Cell>,
    pub members: Vec<usize>,
    pub totals: Vec<Cell>,
    pub tone: Tone,
}

#[derive(Debug, Clone)]
pub enum Made {
    Spans(Vec<Span>),
    Groups(Vec<Group>),
}

impl Made {
    pub fn len(&self) -> usize {
        match self {
            Made::Spans(s) => s.len(),
            Made::Groups(g) => g.len(),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Every row set of a definition, made from the events read.
pub struct Rows<'a> {
    pub def: &'a Definition,
    pub events: &'a [Event],
    /// Each event's defined fields, in the definition's order.
    cells: Vec<Vec<Cell>>,
    /// Each event's user.
    users: Vec<Cell>,
    /// With a search: whether each event is wanted.
    wanted: Option<Vec<bool>>,
    /// Each event's tone.
    tones: Vec<Tone>,
    /// The definition's sets, in its order.
    made: Vec<Made>,
}

impl<'a> Rows<'a> {
    /// `events` must be oldest first.
    pub fn new(def: &'a Definition, events: &'a [Event], translate: &dyn Fn(&str) -> String) -> Rows<'a> {
        Rows::with(def, events, &Context::new(translate))
    }

    /// `events` must be oldest first. With a search (`Context::wanted`), the rows of every
    /// set are the wanted ones: an event that is wanted, a span with a wanted event among
    /// its own (the span keeps all of them, for what happened around the one searched for),
    /// a group of the wanted rows.
    pub fn with(def: &'a Definition, events: &'a [Event], ctx: &Context) -> Rows<'a> {
        let cells: Vec<Vec<Cell>> = events.iter().map(|e| def.fields.iter().map(|f| event::field_cell(def, f, e, ctx)).collect()).collect();
        let users: Vec<Cell> = events.iter().map(|e| event::system_cell(e, "User", ctx).unwrap_or_default()).collect();
        let wanted = ctx.wanted.map(|wanted| {
            events
                .iter()
                .enumerate()
                .map(|(i, e)| {
                    // What the search reads: each field's value, and its text where it has one.
                    let mut text = String::new();
                    for c in cells[i].iter().chain(std::iter::once(&users[i])).filter(|c| !c.is_empty()) {
                        text.push_str(&c.key());
                        text.push('\n');
                        if let Some(t) = &c.text {
                            text.push_str(t);
                            text.push('\n');
                        }
                    }
                    wanted(e, &text)
                })
                .collect()
        });
        let mut rows = Rows { def, events, cells, users, wanted, tones: Vec::new(), made: Vec::new() };
        // An event's tone: the worst its tone fields have (info with none of them), or its level's.
        rows.tones = (0..events.len())
            .map(|i| match &def.events.tone {
                fields if fields.is_empty() => Tone::of_level(events[i].level),
                fields => fields.iter().filter_map(|f| rows.event_cell(i, f).tone).max().unwrap_or(Tone::Info),
            })
            .collect();
        for set in &def.sets {
            let made = match set {
                Set::Spans(s) => Made::Spans(rows.spans(s)),
                Set::Groups(g) => Made::Groups(rows.groups(g)),
            };
            rows.made.push(made);
        }
        rows
    }

    /// With a search: how many events it wants.
    pub fn wanted(&self) -> Option<usize> {
        self.wanted.as_ref().map(|w| w.iter().filter(|&&w| w).count())
    }

    fn made(&self, set: &str) -> Option<&Made> {
        self.def.sets.iter().position(|s| s.name() == set).and_then(|i| self.made.get(i))
    }

    /// How many rows a set has.
    pub fn len(&self, set: &str) -> usize {
        self.made(set).map_or(self.events.len(), Made::len)
    }

    fn event_cell(&self, index: usize, field: &str) -> Cell {
        if field == "User" {
            return self.users[index].clone();
        }
        match self.events[index].system(field) {
            Some(c) => c,
            None => self.def.field_for(field, self.events[index].id).map(|(f, _)| self.cells[index][f].clone()).unwrap_or_default(),
        }
    }

    /// A field of a row.
    pub fn cell(&self, set: &str, index: usize, field: &str) -> Cell {
        match self.made(set) {
            None => self.event_cell(index, field),
            Some(Made::Spans(spans)) => self.span_cell(&spans[index], field),
            Some(Made::Groups(groups)) => {
                let Some(Set::Groups(def)) = self.def.set(set) else { return Cell::default() };
                let g = &groups[index];
                if let Some(b) = def.by.iter().position(|b| b == field) {
                    return g.keys[b].clone();
                }
                def.totals.iter().position(|t| t.name == field).map(|t| g.totals[t].clone()).unwrap_or_default()
            }
        }
    }

    /// What tells a row from the others of its set, and stays the same when the log is read
    /// again: a group's value, a span's start event, an event's record.
    pub fn id(&self, set: &str, index: usize) -> String {
        let event = |i: usize| format!("{}#{}", self.events[i].channel, self.events[i].record_id);
        match self.made(set) {
            None => event(index),
            Some(Made::Spans(s)) => event(s[index].start),
            Some(Made::Groups(g)) => group_key(&g[index].keys),
        }
    }

    /// When a row is: its start, its end if it has one, and whether it is a span (which has
    /// an end, or has not ended yet). None for a group, which is at no one time.
    pub fn times(&self, set: &str, index: usize) -> Option<(u64, Option<u64>, bool)> {
        match self.made(set) {
            None => Some((self.events[index].time, None, false)),
            Some(Made::Spans(s)) => Some((self.events[s[index].start].time, s[index].end.map(|e| self.events[e].time), true)),
            Some(Made::Groups(_)) => None,
        }
    }

    /// A row's tone.
    pub fn tone(&self, set: &str, index: usize) -> Tone {
        match self.made(set) {
            None => self.tones[index],
            Some(Made::Spans(s)) => s[index].tone,
            Some(Made::Groups(g)) => g[index].tone,
        }
    }

    /// The event a row stands for: the row's own, or a span's end (else its start).
    pub fn event_of(&self, set: &str, index: usize) -> Option<&Event> {
        match self.made(set) {
            None => self.events.get(index),
            Some(Made::Spans(s)) => self.events.get(s[index].end.unwrap_or(s[index].start)),
            Some(Made::Groups(_)) => None,
        }
    }

    /// The rows a row opens to, as indexes into the set `Definition::detail_of` names.
    pub fn detail(&self, set: &str, index: usize) -> &[usize] {
        match self.made(set) {
            None => &[],
            Some(Made::Spans(s)) => &s[index].detail,
            Some(Made::Groups(g)) => &g[index].members,
        }
    }

    /// Whether a row passes a `where`.
    pub fn passes(&self, set: &str, index: usize, filter: &[Cond]) -> bool {
        // (Spans and groups are made of wanted rows only; events are told apart here.)
        if self.made(set).is_none() && self.wanted.as_ref().is_some_and(|w| !w[index]) {
            return false;
        }
        filter.iter().all(|c| holds(&self.cell(set, index, &c.field), c))
    }

    fn spans(&self, def: &Spans) -> Vec<Span> {
        let key_of =
            |i: usize, fields: &[String]| -> Vec<String> { fields.iter().map(|f| self.event_cell(i, f).key().to_lowercase()).collect() };
        // Open spans by key, the newest last: an end closes the newest open start with its key.
        let mut open: HashMap<Vec<String>, Vec<usize>> = HashMap::new();
        let mut spans: Vec<Span> = Vec::new();
        // For each span, the next start with its key; found as the events go by, so that no
        // span has to look through the events after it.
        let mut next_start: Vec<Option<usize>> = Vec::new();
        let mut newest: HashMap<Vec<String>, usize> = HashMap::new();
        for (i, e) in self.events.iter().enumerate() {
            if def.start.matches(e.id) && !def.start.include.is_empty() {
                let key = key_of(i, &def.key);
                if let Some(before) = newest.insert(key.clone(), spans.len()) {
                    next_start[before] = Some(i);
                }
                open.entry(key).or_default().push(spans.len());
                spans.push(Span { start: i, end: None, detail: Vec::new(), tone: Tone::Info });
                next_start.push(None);
            } else if def.end.matches(e.id) && !def.end.include.is_empty() {
                // An end with no start is dropped.
                if let Some(s) = open.get_mut(&key_of(i, &def.key)).and_then(Vec::pop) {
                    spans[s].end = Some(i);
                }
            }
        }
        let boundary = |e: &Event| def.start.matches(e.id) || def.end.matches(e.id);
        for (span, next) in spans.iter_mut().zip(next_start) {
            let (start, end) = (span.start, span.end);
            // An unfinished span's events stop at the next start with its key.
            let stop = end.or(next).unwrap_or(self.events.len());
            let between = (start + 1..stop).filter(|&i| !boundary(&self.events[i]));
            span.detail = match &def.include {
                Include::None => Vec::new(),
                Include::All => between.collect(),
                Include::Same(fields) => {
                    let own = key_of(start, fields);
                    // A span with none of those values has nothing to tell its events by.
                    if own.iter().all(String::is_empty) { Vec::new() } else { between.filter(|&i| key_of(i, fields) == own).collect() }
                }
            };
        }
        for span in &mut spans {
            // The worst of the tones its tone fields have.
            let named = def.tone.iter().filter_map(|field| self.span_cell(span, field).tone).max();
            let tone = match named {
                Some(tone) => tone,
                None if !def.tone.is_empty() => Tone::Info,
                // With no field named, the worst tone among the span's own events.
                None => [Some(span.start), span.end]
                    .into_iter()
                    .flatten()
                    .chain(span.detail.iter().copied())
                    .map(|i| self.tones[i])
                    .max()
                    .unwrap_or(Tone::Info),
            };
            // A start with no end is an unfinished span. Whether that is a problem is the
            // definition's to say (`unfinished`): at least that tone, or worse if its own is.
            let tone = match (span.end, def.unfinished) {
                (None, Some(least)) => tone.max(least),
                _ => tone,
            };
            span.tone = tone;
        }
        if !def.filter.is_empty() || self.wanted.is_some() {
            let wanted = |s: &Span| match &self.wanted {
                None => true,
                Some(w) => [Some(s.start), s.end].into_iter().flatten().chain(s.detail.iter().copied()).any(|i| w[i]),
            };
            let keep: Vec<bool> =
                spans.iter().map(|s| wanted(s) && def.filter.iter().all(|c| holds(&self.span_cell(s, &c.field), c))).collect();
            let mut keep = keep.into_iter();
            spans.retain(|_| keep.next().unwrap_or(true));
        }
        spans
    }

    /// A field of a span.
    fn span_cell(&self, s: &Span, field: &str) -> Cell {
        let (start, end) = (self.events[s.start].time, s.end.map(|e| self.events[e].time));
        match field {
            "Start" => Cell::of(Value::Time(start)),
            "End" => end.map(|t| Cell::of(Value::Time(t))).unwrap_or_default(),
            "Duration" => end.map(|t| Cell::of(Value::Duration(t.saturating_sub(start) as i64))).unwrap_or_default(),
            // A span's other fields come from its end event, else its start event, else the
            // last of its detail events that has the field.
            _ => [s.end, Some(s.start)]
                .into_iter()
                .flatten()
                .chain(s.detail.iter().rev().copied())
                .map(|i| self.event_cell(i, field))
                .find(|c| !c.is_empty())
                .unwrap_or_default(),
        }
    }

    fn groups(&self, def: &Groups) -> Vec<Group> {
        let mut index: HashMap<String, usize> = HashMap::new();
        let mut groups: Vec<Group> = Vec::new();
        for row in 0..self.len(&def.of) {
            if !self.passes(&def.of, row, &def.filter) {
                continue;
            }
            // A row without a value of each field grouped by belongs to no group.
            let keys: Vec<Cell> = def.by.iter().map(|b| self.cell(&def.of, row, b)).collect();
            if keys.iter().any(Cell::is_empty) {
                continue;
            }
            let at = *index.entry(group_key(&keys)).or_insert_with(|| {
                groups.push(Group { keys, members: Vec::new(), totals: Vec::new(), tone: Tone::Good });
                groups.len() - 1
            });
            groups[at].members.push(row);
        }
        for g in &mut groups {
            let tones: Vec<Tone> = g.members.iter().map(|&m| self.tone(&def.of, m)).collect();
            // The worst of its rows. Information says nothing either way, so rows that are fine
            // make a group fine even when others are only information.
            let rank = |t: &Tone| if *t == Tone::Info { 0 } else { 1 + *t as u8 };
            g.tone = tones.iter().copied().max_by_key(rank).unwrap_or(Tone::Info);
            g.totals = def
                .totals
                .iter()
                .map(|t| {
                    let cells = || g.members.iter().map(|&m| self.cell(&def.of, m, t.field.as_deref().unwrap_or_default()));
                    match t.op {
                        Op::Count => Cell::number(tones.iter().filter(|&&tone| t.tone.is_none_or(|least| tone >= least)).count() as i64),
                        Op::First => cells().find(|c| !c.is_empty()).unwrap_or_default(),
                        Op::Last => cells().rfind(|c| !c.is_empty()).unwrap_or_default(),
                        Op::Min => cells().filter(|c| !c.is_empty()).min_by(Cell::order).unwrap_or_default(),
                        Op::Max => cells().filter(|c| !c.is_empty()).max_by(Cell::order).unwrap_or_default(),
                        Op::Sum => {
                            let mut sum = Cell::default();
                            for c in cells() {
                                if let Some(n) = c.numeric() {
                                    let total = sum.numeric().unwrap_or(0).saturating_add(n);
                                    sum = Cell::of(match c.value {
                                        Value::Duration(_) => Value::Duration(total),
                                        Value::Size(_) => Value::Size(total),
                                        _ => Value::Number(total),
                                    });
                                }
                            }
                            sum
                        }
                        Op::Distinct => {
                            let mut seen: Vec<String> = cells().filter(|c| !c.is_empty()).map(|c| c.key().to_lowercase()).collect();
                            seen.sort();
                            seen.dedup();
                            Cell::number(seen.len() as i64)
                        }
                    }
                })
                .collect();
        }
        groups
    }
}

/// What tells a group from the others: its values, in either case. (A character no value
/// holds keeps "a" and "b c" apart from "a b" and "c".)
fn group_key(keys: &[Cell]) -> String {
    keys.iter().map(|k| k.key().to_lowercase()).collect::<Vec<_>>().join("\u{1f}")
}

/// Whether a cell passes one comparison. Numbers compare by size (a duration with a number of
/// milliseconds), anything else as text without regard to case.
pub fn holds(cell: &Cell, cond: &Cond) -> bool {
    use std::cmp::Ordering::*;
    let wanted = cond.number.map(|n| match cell.value {
        Value::Duration(_) => n.saturating_mul(crate::time::TICKS_PER_MS as i64),
        _ => n,
    });
    let text = || cell.text.clone().unwrap_or_else(|| cell.key()).to_lowercase();
    let order = match (cell.numeric(), wanted) {
        (Some(a), Some(b)) => a.cmp(&b),
        _ => cell.key().to_lowercase().as_str().cmp(cond.lower.as_str()),
    };
    match cond.op {
        Compare::Eq => order == Equal || text() == cond.lower,
        Compare::Ne => order != Equal && text() != cond.lower,
        Compare::Lt => order == Less,
        Compare::Le => order != Greater,
        Compare::Gt => order == Greater,
        Compare::Ge => order != Less,
        Compare::Contains => text().contains(&cond.lower) || cell.key().to_lowercase().contains(&cond.lower),
    }
}
