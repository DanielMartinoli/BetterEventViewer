//! A definition: what to read, how to make rows, what to show. Reading one checks it
//! completely, so a mistake is an error with its line, found when the app is built (a test
//! reads every definition), never by the person using the app.

use std::fmt;

use super::event::{Event, SYSTEM_FIELDS};
use crate::filter::{self, IdSet};
use crate::xml::{self, Element};

/// A mistake in a definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

/// Text a person reads: a key of the string table (`$(key)`), or text that is the same in
/// every language (a record type such as "AAAA").
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Label {
    Key(String),
    Plain(String),
}

impl Label {
    fn read(s: &str) -> Label {
        match s.strip_prefix("$(").and_then(|r| r.strip_suffix(')')) {
            Some(key) => Label::Key(key.to_string()),
            None => Label::Plain(s.to_string()),
        }
    }
    pub fn text(&self, translate: &dyn Fn(&str) -> String) -> String {
        match self {
            Label::Key(k) => translate(k),
            Label::Plain(s) => s.clone(),
        }
    }
}

/// The one notion of status, from best to worst.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tone {
    Good,
    Info,
    Warning,
    Bad,
    Critical,
}

impl Tone {
    fn read(s: &str) -> Option<Tone> {
        Some(match s {
            "good" => Tone::Good,
            "info" => Tone::Info,
            "warning" => Tone::Warning,
            "bad" => Tone::Bad,
            "critical" => Tone::Critical,
            _ => return None,
        })
    }
    /// The tone of an event's level.
    pub fn of_level(level: u8) -> Tone {
        use windows_sys::Win32::System::Diagnostics::TraceLogging::{
            WINEVENT_LEVEL_CRITICAL, WINEVENT_LEVEL_ERROR, WINEVENT_LEVEL_WARNING,
        };
        match i32::from(level) {
            WINEVENT_LEVEL_CRITICAL => Tone::Critical,
            WINEVENT_LEVEL_ERROR => Tone::Bad,
            WINEVENT_LEVEL_WARNING => Tone::Warning,
            _ => Tone::Info,
        }
    }
}

/// The picture beside a tile's label (`icon="…"`): a tone's mark, in the tone's colour, or a
/// picture of what the tile counts. The app draws them (from Segoe Fluent Icons).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    Tone(Tone),
    /// A document.
    File,
    /// A bulleted list: events, entries.
    List,
    /// An eye: watched, audited.
    Eye,
    /// ▶: started, run.
    Play,
    /// The power symbol: shut down.
    Power,
    /// A stopwatch: slow, delayed.
    Stopwatch,
    Certificate,
    /// A list ticked off: checks, verifications.
    Checklist,
    /// Two arrows in a circle: syncs.
    Sync,
    /// A clipboard ticked off: settings or policy applied.
    Clipboard,
    /// A globe: names, places on the internet.
    Globe,
    /// A magnifying glass: lookups, searches.
    Search,
    /// A key: sign-ins.
    Key,
    /// A padlock: lockouts.
    Lock,
    /// A person: accounts.
    Person,
    /// A calendar with a clock: scheduled things.
    Calendar,
    /// A computer with a network cable: network adapters.
    Ethernet,
    /// A network drive crossed out: a cable unplugged, a connection lost.
    EthernetOff,
    Wifi,
    /// A chain link: connections, attempts to connect.
    Link,
    /// A shield: protection, threats.
    Shield,
    /// A box: app packages, installs.
    Package,
    /// A hard drive: drives, storage.
    Drive,
    Printer,
    /// A command prompt: scripts, commands.
    Terminal,
    /// A remote control: remote sessions.
    Remote,
    /// A keyboard and a phone: devices, hardware.
    Device,
    /// A clock with an arrow: time, time syncs.
    Clock,
    /// Computers on a network: addresses, shares.
    Network,
    /// A fingerprint: identities, credentials.
    Fingerprint,
}

impl Icon {
    pub const NAMES: [(&'static str, Icon); 30] = [
        ("file", Icon::File),
        ("list", Icon::List),
        ("eye", Icon::Eye),
        ("play", Icon::Play),
        ("power", Icon::Power),
        ("stopwatch", Icon::Stopwatch),
        ("certificate", Icon::Certificate),
        ("checklist", Icon::Checklist),
        ("sync", Icon::Sync),
        ("clipboard", Icon::Clipboard),
        ("globe", Icon::Globe),
        ("search", Icon::Search),
        ("key", Icon::Key),
        ("lock", Icon::Lock),
        ("person", Icon::Person),
        ("calendar", Icon::Calendar),
        ("ethernet", Icon::Ethernet),
        ("ethernet-off", Icon::EthernetOff),
        ("wifi", Icon::Wifi),
        ("link", Icon::Link),
        ("shield", Icon::Shield),
        ("package", Icon::Package),
        ("drive", Icon::Drive),
        ("printer", Icon::Printer),
        ("terminal", Icon::Terminal),
        ("remote", Icon::Remote),
        ("device", Icon::Device),
        ("clock", Icon::Clock),
        ("network", Icon::Network),
        ("fingerprint", Icon::Fingerprint),
    ];

    fn read(s: &str) -> Option<Icon> {
        Tone::read(s).map(Icon::Tone).or_else(|| Icon::NAMES.iter().find(|(name, _)| *name == s).map(|(_, icon)| *icon))
    }
}

/// What a field's value is (`as="…"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Number,
    Hex,
    Time,
    /// Milliseconds in the event; shown as a duration.
    Duration,
    Size,
    Win32,
    Hresult,
    Ntstatus,
    Sid,
    Guid,
    /// An IPv4 address held in a number, its first byte lowest; shown as the address.
    Ipv4,
    /// An IPv6 address as its 16 bytes, written as 32 hex digits (as binary data is); shown as
    /// the address.
    Ipv6,
}

impl Kind {
    fn read(s: &str) -> Option<Kind> {
        Some(match s {
            "text" => Kind::Text,
            "number" => Kind::Number,
            "hex" => Kind::Hex,
            "time" => Kind::Time,
            "duration" => Kind::Duration,
            "size" => Kind::Size,
            "win32" => Kind::Win32,
            "hresult" => Kind::Hresult,
            "ntstatus" => Kind::Ntstatus,
            "sid" => Kind::Sid,
            "guid" => Kind::Guid,
            "ipv4" => Kind::Ipv4,
            "ipv6" => Kind::Ipv6,
            _ => return None,
        })
    }
}

/// `Events`: which events are used.
#[derive(Debug, Clone)]
pub struct Events {
    pub ids: IdSet,
    pub providers: Vec<String>,
    /// Levels as `filter::levels` bits; 0 for every level.
    pub levels: u8,
    /// The default range, in milliseconds back from now; None for everything.
    pub last_ms: Option<u64>,
    pub max: usize,
    /// The fields whose tone is an event's (the worst of them); empty for its level's.
    pub tone: Vec<String>,
    /// `From`: providers, each with its own event IDs; empty for any.
    pub from: Vec<Source>,
}

/// `From provider="…" ids="…"`: a provider's events with these IDs (all of them without).
/// For logs where providers use the same IDs for different things.
#[derive(Debug, Clone)]
pub struct Source {
    pub provider: String,
    pub ids: IdSet,
}

impl Events {
    pub fn wants(&self, e: &Event) -> bool {
        let class = crate::query::level_class(e.level);
        self.ids.matches(e.id)
            && (self.providers.is_empty() || self.providers.iter().any(|p| p.eq_ignore_ascii_case(&e.provider)))
            && (self.levels == 0 || self.levels & filter::level::bit(class) != 0)
            && (self.from.is_empty() || self.from.iter().any(|s| s.provider.eq_ignore_ascii_case(&e.provider) && s.ids.matches(e.id)))
    }

    /// A query Windows runs for these events (an XPath over `System`), so that it reads only
    /// the IDs wanted, back to `since` (a file time; 0 for everything). It may let more
    /// through than `wants`, never less: `wants` still decides. None when there is nothing
    /// to narrow by.
    pub fn xpath(&self, since: u64) -> Option<String> {
        // The IDs: the definition's own, else every source's (unless one takes all of its
        // provider's events).
        let mut ranges: Vec<(u32, u32)> = if !self.ids.include.is_empty() {
            self.ids.include.clone()
        } else if !self.from.is_empty() && self.from.iter().all(|s| !s.ids.include.is_empty()) {
            self.from.iter().flat_map(|s| s.ids.include.iter().copied()).collect()
        } else {
            Vec::new()
        };
        // Ranges that touch are one range: a shorter query.
        ranges.sort_unstable();
        let mut merged: Vec<(u32, u32)> = Vec::new();
        for (a, b) in ranges {
            match merged.last_mut() {
                Some(last) if a <= last.1.saturating_add(1) => last.1 = last.1.max(b),
                _ => merged.push((a, b)),
            }
        }
        let ids: Vec<String> =
            merged.iter().map(|&(a, b)| if a == b { format!("EventID={a}") } else { format!("(EventID>={a} and EventID<={b})") }).collect();
        let mut terms = Vec::new();
        if !ids.is_empty() {
            terms.push(format!("({})", ids.join(" or ")));
        }
        if since > 0 {
            terms.push(format!("TimeCreated[@SystemTime>='{}']", crate::time::iso8601(since)));
        }
        (!terms.is_empty()).then(|| format!("*[System[{}]]", terms.join(" and ")))
    }
}

/// `Value is="…" text="…" tone="…"` (or `contains="…"`, or `bits="…"`), and `Otherwise`.
#[derive(Debug, Clone)]
pub struct Named {
    pub is: Vec<String>,
    /// Text the value contains, in either case: for values that are lists or sentences.
    pub contains: Vec<String>,
    /// Bits the value has all of: for values that are flags, each of which a `Value` names.
    pub bits: Option<i64>,
    pub text: Option<Label>,
    pub tone: Option<Tone>,
}

/// `Field`: a named value of an event.
#[derive(Debug, Clone)]
pub struct Field {
    pub name: String,
    /// Names in the event's data: the first the event has.
    pub data: Vec<String>,
    /// A path into the event's XML: element names, `*`, and `@attribute` last.
    pub path: Vec<String>,
    /// Another field, read when `data` and `path` find nothing (or are not given).
    pub of: Option<String>,
    /// `pick`: patterns that keep a part of the value read; empty to keep all of it.
    pub pick: Vec<Pattern>,
    pub ids: Option<IdSet>,
    pub kind: Kind,
    pub values: Vec<Named>,
    pub otherwise: Option<Named>,
}

/// A part of a `pick` pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    /// Text that must be there (letters in either case).
    Text(String),
    /// `*`: any text, or none.
    Any,
    /// `{}`: the part kept, at least one character.
    Keep,
}

/// One pattern of a `pick`: parts that match a whole value, with one `Keep`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern(pub Vec<Part>);

impl Pattern {
    fn read(s: &str) -> Option<Pattern> {
        let mut parts = Vec::new();
        let mut rest = s.trim();
        while !rest.is_empty() {
            let (part, len) = if rest.starts_with("{}") {
                (Part::Keep, 2)
            } else if rest.starts_with('*') {
                (Part::Any, 1)
            } else {
                // Text up to the next * or {; a { that doesn't start {} is text itself.
                let end = if rest.starts_with('{') { 1 } else { rest.find(['*', '{']).unwrap_or(rest.len()) };
                (Part::Text(rest[..end].to_string()), end)
            };
            match (parts.last_mut(), part) {
                (Some(Part::Text(t)), Part::Text(more)) => t.push_str(&more),
                (_, part) => parts.push(part),
            }
            rest = &rest[len..];
        }
        (parts.iter().filter(|p| **p == Part::Keep).count() == 1).then_some(Pattern(parts))
    }

    /// The kept part of `value`, if the whole of it matches; each `*` and `{}` matches as
    /// little as it can.
    pub fn pick<'v>(&self, value: &'v str) -> Option<&'v str> {
        fn at(parts: &[Part], value: &str, from: usize, kept: Option<(usize, usize)>) -> Option<(usize, usize)> {
            let Some((first, rest)) = parts.split_first() else {
                return if from == value.len() { kept } else { None };
            };
            match first {
                Part::Text(t) => at(rest, value, text_at(t, value, from)?, kept),
                Part::Any | Part::Keep => {
                    let least = if *first == Part::Keep { 1 } else { 0 };
                    let mut ends = value[from..].char_indices().map(|(i, _)| from + i).chain(std::iter::once(value.len()));
                    ends.find_map(|end| {
                        if value[from..end].chars().count() < least {
                            return None;
                        }
                        let kept = if *first == Part::Keep { Some((from, end)) } else { kept };
                        at(rest, value, end, kept)
                    })
                }
            }
        }
        at(&self.0, value, 0, None).map(|(start, end)| &value[start..end])
    }
}

/// A `pick`'s patterns: separated by commas, with a comma in a pattern written twice
/// (`{},,*` keeps `time.windows.com` of `time.windows.com,0x9`).
fn pick_patterns(text: &str) -> Vec<String> {
    let (mut all, mut one) = (Vec::new(), String::new());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == ',' && chars.next_if_eq(&',').is_none() {
            all.push(std::mem::take(&mut one));
        } else {
            one.push(c);
        }
    }
    all.push(one);
    all
}

/// Where `text` ends if it is at `from` in `value`: letters match in either case, and a space
/// matches any run of white space (line breaks too).
fn text_at(text: &str, value: &str, from: usize) -> Option<usize> {
    let mut have = value[from..].char_indices().map(|(i, c)| (from + i, c)).peekable();
    let mut end = from;
    let mut want = text.chars().peekable();
    while let Some(c) = want.next() {
        if c.is_whitespace() {
            while want.next_if(|c| c.is_whitespace()).is_some() {}
            let before = end;
            while let Some((i, d)) = have.next_if(|(_, d)| d.is_whitespace()) {
                end = i + d.len_utf8();
            }
            if end == before {
                return None;
            }
        } else {
            let (i, d) = have.next()?;
            if !d.eq_ignore_ascii_case(&c) {
                return None;
            }
            end = i + d.len_utf8();
        }
    }
    Some(end)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compare {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Contains,
}

/// One comparison of `where="…"`; all of a `where`'s comparisons must hold.
#[derive(Debug, Clone)]
pub struct Cond {
    pub field: String,
    pub op: Compare,
    pub value: String,
    /// The value in lower case, and as a number when it is one: read once, compared with
    /// every row.
    pub lower: String,
    pub number: Option<i64>,
}

impl Cond {
    pub fn new(field: String, op: Compare, value: String) -> Cond {
        Cond { field, op, lower: value.to_lowercase(), number: super::event::parse_number(&value, false), value }
    }
}

/// Which events between a span's start and end are its detail rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Include {
    None,
    All,
    /// Those with the span's own values of these fields.
    Same(Vec<String>),
}

/// `Spans`: a start event and an end event as one row.
#[derive(Debug, Clone)]
pub struct Spans {
    pub name: String,
    pub start: IdSet,
    pub end: IdSet,
    pub key: Vec<String>,
    pub include: Include,
    /// The fields whose tones make the span's: the worst of them. Empty for the worst level
    /// among the span's events.
    pub tone: Vec<String>,
    /// The least bad a span with no end is (`unfinished`): None when a missing end is no
    /// problem in this log.
    pub unfinished: Option<Tone>,
    pub filter: Vec<Cond>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Count,
    First,
    Last,
    Min,
    Max,
    Sum,
    Distinct,
}

/// A total of a group: `Count`, `Max field="…"`…
#[derive(Debug, Clone)]
pub struct Total {
    pub name: String,
    pub op: Op,
    pub field: Option<String>,
    /// `Count` only: rows of this tone or worse.
    pub tone: Option<Tone>,
}

/// `Groups`: the rows of another set that share a value, with totals.
#[derive(Debug, Clone)]
pub struct Groups {
    pub name: String,
    pub of: String,
    /// The fields the rows share: one or more.
    pub by: Vec<String>,
    pub totals: Vec<Total>,
    pub filter: Vec<Cond>,
}

#[derive(Debug, Clone)]
pub enum Set {
    Spans(Spans),
    Groups(Groups),
}

impl Set {
    pub fn name(&self) -> &str {
        match self {
            Set::Spans(s) => &s.name,
            Set::Groups(g) => &g.name,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Column {
    pub field: String,
    pub label: Option<Label>,
}

/// A table's rows, or a `Row` inside it: columns, an order, and the rows each one opens to.
#[derive(Debug, Clone)]
pub struct Level {
    pub columns: Vec<Column>,
    /// Fields to order by, each descending or not.
    pub sort: Vec<(String, bool)>,
    pub row: Option<Box<Level>>,
}

#[derive(Debug, Clone)]
pub struct Tile {
    pub label: Label,
    /// The row set counted.
    pub count: String,
    /// Count only rows of this tone or worse.
    pub tone: Option<Tone>,
    /// The picture beside the label: its own, or the mark of its tone.
    pub icon: Icon,
    /// Count the different values of this field instead of rows.
    pub distinct: Option<String>,
    pub filter: Vec<Cond>,
}

#[derive(Debug, Clone)]
pub struct Table {
    pub of: String,
    pub filter: Vec<Cond>,
    pub level: Level,
}

/// `Timeline`: rows as bars on a time axis.
#[derive(Debug, Clone)]
pub struct Timeline {
    pub of: String,
    /// The field whose values are the lanes; None for one lane.
    pub lane: Option<String>,
    /// The field that names a bar.
    pub label: Option<String>,
    pub filter: Vec<Cond>,
}

/// `Chart`: rows as bars side by side, oldest first.
#[derive(Debug, Clone)]
pub struct Chart {
    pub of: String,
    /// The field a bar is as tall as: one bar per row. None counts rows over time.
    pub value: Option<String>,
    /// The field that names a bar (with `value`).
    pub label: Option<String>,
    /// The chart's heading.
    pub title: Option<Label>,
    pub filter: Vec<Cond>,
}

/// An element of the page.
#[derive(Debug, Clone)]
pub enum Show {
    Section(Label),
    Text(Label),
    Tiles(Vec<Tile>),
    Timeline(Timeline),
    Chart(Chart),
    Table(Table),
}

#[derive(Debug, Clone)]
pub struct Definition {
    pub name: Label,
    /// `about`: what the log records and what is worth noticing in it, in a sentence or two.
    /// Not shown: it is given to Windows' language model with the page (see `digest`).
    pub about: Option<Label>,
    /// Log names; one may end in `*`.
    pub applies: Vec<String>,
    pub events: Events,
    pub fields: Vec<Field>,
    pub sets: Vec<Set>,
    pub page: Vec<Show>,
}

/// The row set that always exists: one row per event read.
pub const EVENTS: &str = "events";
/// The fields every span has besides its events' fields.
pub const SPAN_FIELDS: &[&str] = &["Start", "End", "Duration"];

impl Definition {
    /// Whether this visualisation is for the log named `channel`.
    pub fn applies_to(&self, channel: &str) -> bool {
        self.applies.iter().any(|a| match a.strip_suffix('*') {
            Some(prefix) => channel.get(..prefix.len()).is_some_and(|c| c.eq_ignore_ascii_case(prefix)),
            None => a.eq_ignore_ascii_case(channel),
        })
    }

    pub fn set(&self, name: &str) -> Option<&Set> {
        self.sets.iter().find(|s| s.name() == name)
    }

    /// A field by its name (the first, when it is defined for several sets of events).
    pub fn field(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.name == name)
    }

    /// The field of that name that reads this event: the one whose ids="…" has it.
    pub fn field_for(&self, name: &str, id: u32) -> Option<(usize, &Field)> {
        self.fields.iter().enumerate().find(|(_, f)| f.name == name && f.ids.as_ref().is_none_or(|ids| ids.matches(id)))
    }

    /// The fields the rows of a set have.
    pub fn fields_of(&self, set: &str) -> Vec<String> {
        let mut defined: Vec<String> = Vec::new();
        for f in &self.fields {
            if !defined.contains(&f.name) {
                defined.push(f.name.clone());
            }
        }
        let event_fields = || SYSTEM_FIELDS.iter().map(|s| s.to_string()).chain(defined.iter().cloned());
        match self.set(set) {
            None => event_fields().collect(),
            Some(Set::Spans(_)) => SPAN_FIELDS.iter().map(|s| s.to_string()).chain(event_fields()).collect(),
            Some(Set::Groups(g)) => g.by.iter().cloned().chain(g.totals.iter().map(|t| t.name.clone())).collect(),
        }
    }

    /// The set a row of `set` opens to: a group's members, a span's events.
    pub fn detail_of(&self, set: &str) -> Option<&str> {
        match self.set(set)? {
            Set::Groups(g) => Some(&g.of),
            Set::Spans(s) if s.include != Include::None => Some(EVENTS),
            Set::Spans(_) => None,
        }
    }

    /// Every string table key the definition uses (a key used twice is there twice).
    pub fn keys(&self) -> Vec<&str> {
        fn add<'a>(out: &mut Vec<&'a str>, l: Option<&'a Label>) {
            if let Some(Label::Key(k)) = l {
                out.push(k);
            }
        }
        fn level<'a>(out: &mut Vec<&'a str>, l: &'a Level) {
            l.columns.iter().for_each(|c| add(out, c.label.as_ref()));
            if let Some(r) = &l.row {
                level(out, r);
            }
        }
        let mut out = Vec::new();
        add(&mut out, Some(&self.name));
        add(&mut out, self.about.as_ref());
        for f in &self.fields {
            f.values.iter().chain(&f.otherwise).for_each(|v| add(&mut out, v.text.as_ref()));
        }
        for s in &self.page {
            match s {
                Show::Section(l) | Show::Text(l) => add(&mut out, Some(l)),
                Show::Timeline(_) => {}
                Show::Chart(c) => add(&mut out, c.title.as_ref()),
                Show::Tiles(tiles) => tiles.iter().for_each(|t| add(&mut out, Some(&t.label))),
                Show::Table(t) => level(&mut out, &t.level),
            }
        }
        out
    }

    /// Reads and checks a definition.
    pub fn parse(src: &str) -> Result<Definition, Error> {
        let root = xml::parse(src).ok_or_else(|| Error { line: 1, message: "the file is not well-formed XML".into() })?;
        Reader { src }.definition(&root)
    }
}

struct Reader<'a> {
    src: &'a str,
}

type Res<T> = Result<T, Error>;

impl Reader<'_> {
    fn err<T>(&self, at: &Element, message: impl Into<String>) -> Res<T> {
        let line = self.src[..at.pos.min(self.src.len())].matches('\n').count() + 1;
        Err(Error { line, message: message.into() })
    }

    /// Checks an element's attributes and children against what it may have.
    fn check(&self, e: &Element, children: &[&str]) -> Res<()> {
        let attrs = VOCABULARY.iter().find(|(name, _)| *name == e.name).map_or(&[][..], |(_, a)| a);
        for (name, _) in &e.attrs {
            if !attrs.contains(&name.as_str()) {
                let has = if attrs.is_empty() { "none".to_string() } else { attrs.join(", ") };
                return self.err(e, format!("<{}> has no attribute \"{name}\" (it has: {has})", e.name));
            }
        }
        for c in &e.children {
            if !children.contains(&c.name.as_str()) {
                let allowed = if children.is_empty() { "nothing".to_string() } else { children.join(", ") };
                return self.err(c, format!("<{}> can't be inside <{}> (which holds: {allowed})", c.name, e.name));
            }
        }
        Ok(())
    }

    fn required<'e>(&self, e: &'e Element, attr: &str) -> Res<&'e str> {
        match e.attr(attr).map(str::trim).filter(|v| !v.is_empty()) {
            Some(v) => Ok(v),
            None => self.err(e, format!("<{}> needs {attr}=\"…\"", e.name)),
        }
    }

    fn ids(&self, e: &Element, attr: &str) -> Res<Option<IdSet>> {
        match e.attr(attr) {
            None => Ok(None),
            Some(text) => match filter::parse_ids(text) {
                Ok(set) => Ok(Some(set)),
                Err(_) => self.err(e, format!("{attr}=\"{text}\" is not a list of event IDs (such as \"3006,3008-3011\")")),
            },
        }
    }

    fn tone(&self, e: &Element) -> Res<Option<Tone>> {
        match e.attr("tone") {
            None => Ok(None),
            Some(t) => match Tone::read(t) {
                Some(t) => Ok(Some(t)),
                None => self.err(e, format!("tone=\"{t}\" is not a tone (good, info, warning, bad, critical)")),
            },
        }
    }

    /// A tile's picture: `icon="…"`, or the mark of the tone it counts. Every tile has one.
    fn icon(&self, e: &Element, tone: Option<Tone>) -> Res<Icon> {
        match (e.attr("icon"), tone) {
            (Some(name), _) => match Icon::read(name) {
                Some(icon) => Ok(icon),
                None => {
                    let names: Vec<&str> = Icon::NAMES.iter().map(|(n, _)| *n).collect();
                    self.err(e, format!("icon=\"{name}\" is not an icon (a tone, or {})", names.join(", ")))
                }
            },
            (None, Some(tone)) => Ok(Icon::Tone(tone)),
            (None, None) => self.err(e, "<Tile> has no icon=\"…\" (nor a tone=\"…\", whose mark it would have)"),
        }
    }

    fn names(text: &str) -> Vec<String> {
        text.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect()
    }

    fn definition(&self, root: &Element) -> Res<Definition> {
        if root.name != "Visualisation" {
            return self.err(root, format!("the root element is <{}>, not <Visualisation>", root.name));
        }
        self.check(root, &["AppliesTo", "Events", "Field", "Spans", "Groups", "Page"])?;
        let mut def = Definition {
            name: Label::read(self.required(root, "name")?),
            about: match root.attr("about").map(str::trim) {
                None => None,
                Some("") => return self.err(root, "about=\"\" is empty: leave it out, or say what the log is for"),
                Some(a) => Some(Label::read(a)),
            },
            applies: Vec::new(),
            events: Events {
                ids: IdSet::default(),
                providers: Vec::new(),
                levels: 0,
                last_ms: None,
                max: super::DEFAULT_MAX_EVENTS,
                tone: Vec::new(),
                from: Vec::new(),
            },
            fields: Vec::new(),
            sets: Vec::new(),
            page: Vec::new(),
        };
        let mut seen_events = None;
        let mut seen_page = false;
        for c in &root.children {
            match c.name.as_str() {
                "AppliesTo" => {
                    self.check(c, &[])?;
                    def.applies.push(self.required(c, "channel")?.to_string());
                }
                "Events" => {
                    if seen_events.replace(c).is_some() {
                        return self.err(c, "there is more than one <Events>");
                    }
                    def.events = self.events(c)?;
                }
                "Field" => {
                    let f = self.field(c, &def)?;
                    def.fields.push(f);
                }
                "Spans" => {
                    let s = self.spans(c, &def)?;
                    def.sets.push(Set::Spans(s));
                }
                "Groups" => {
                    let g = self.groups(c, &def)?;
                    def.sets.push(Set::Groups(g));
                }
                _ => {
                    if std::mem::replace(&mut seen_page, true) {
                        return self.err(c, "there is more than one <Page>");
                    }
                    def.page = self.page(c, &def)?;
                }
            }
        }
        if def.applies.is_empty() {
            return self.err(root, "there is no <AppliesTo channel=\"…\">: the visualisation is for no log");
        }
        if !seen_page {
            return self.err(root, "there is no <Page>: the visualisation shows nothing");
        }
        // (The fields an event's tone comes from are defined after <Events>.)
        if let Some(e) = seen_events {
            self.known(e, &def, EVENTS, &def.events.tone, "tone")?;
        }
        Ok(def)
    }

    fn events(&self, e: &Element) -> Res<Events> {
        self.check(e, &["From"])?;
        let mut from = Vec::new();
        for c in &e.children {
            self.check(c, &[])?;
            from.push(Source { provider: self.required(c, "provider")?.to_string(), ids: self.ids(c, "ids")?.unwrap_or_default() });
        }
        let mut levels = 0;
        for l in Self::names(e.attr("levels").unwrap_or_default()) {
            levels |= match l.as_str() {
                "critical" => filter::level::CRITICAL,
                "error" => filter::level::ERROR,
                "warning" => filter::level::WARNING,
                "information" => filter::level::INFORMATION,
                "verbose" => filter::level::VERBOSE,
                _ => return self.err(e, format!("\"{l}\" is not a level (critical, error, warning, information, verbose)")),
            };
        }
        let last_ms = match e.attr("last") {
            None => None,
            Some(text) => {
                let unit = match text.chars().last() {
                    Some('m') => crate::time::MS_PER_MINUTE,
                    Some('h') => crate::time::MS_PER_HOUR,
                    Some('d') => crate::time::MS_PER_DAY,
                    _ => 0,
                };
                match text[..text.len().saturating_sub(1)].parse::<u64>() {
                    Ok(n) if unit > 0 && n > 0 => Some(n * unit),
                    _ => return self.err(e, format!("last=\"{text}\" is not a time span (such as \"30m\", \"1h\", \"7d\")")),
                }
            }
        };
        let max = match e.attr("max") {
            None => super::DEFAULT_MAX_EVENTS,
            Some(text) => match text.parse::<usize>() {
                Ok(n) if n > 0 => n,
                _ => return self.err(e, format!("max=\"{text}\" is not a number of events")),
            },
        };
        Ok(Events {
            ids: self.ids(e, "ids")?.unwrap_or_default(),
            providers: Self::names(e.attr("providers").unwrap_or_default()),
            levels,
            last_ms,
            max,
            tone: Self::names(e.attr("tone").unwrap_or_default()),
            from,
        })
    }

    fn new_field_name(&self, e: &Element) -> Res<String> {
        let name = self.required(e, "name")?;
        if SYSTEM_FIELDS.contains(&name) || SPAN_FIELDS.contains(&name) {
            return self.err(e, format!("\"{name}\" is a field every event or span already has"));
        }
        Ok(name.to_string())
    }

    /// A field may be defined again for other events: each with ids="…", none of the same
    /// event. (Its kind may differ: a setting's value is a number in some events, text in
    /// others.)
    fn again(&self, e: &Element, def: &Definition, field: &Field) -> Res<()> {
        for other in def.fields.iter().filter(|f| f.name == field.name) {
            let (Some(a), Some(b)) = (&field.ids, &other.ids) else {
                return self
                    .err(e, format!("there are two fields named \"{}\" (a field defined again needs ids=\"…\", each time)", field.name));
            };
            if let Some(id) = (0..=u16::MAX as u32).find(|&id| a.matches(id) && b.matches(id)) {
                return self.err(e, format!("the fields named \"{}\" both read event {id}", field.name));
            }
        }
        Ok(())
    }

    fn new_set_name(&self, e: &Element, def: &Definition) -> Res<String> {
        let name = self.required(e, "name")?;
        if name == EVENTS || def.set(name).is_some() {
            return self.err(e, format!("there are two row sets named \"{name}\""));
        }
        Ok(name.to_string())
    }

    fn named(&self, e: &Element, otherwise: bool) -> Res<Named> {
        self.check(e, &[])?;
        let (is, contains, bits) = match (otherwise, e.attr("is"), e.attr("contains"), e.attr("bits")) {
            (true, ..) => (Vec::new(), Vec::new(), None),
            (false, Some(is), None, None) => (Self::names(is), Vec::new(), None),
            (false, None, Some(contains), None) => (Vec::new(), Self::names(contains), None),
            (false, None, None, Some(bits)) => match super::event::parse_number(bits, false) {
                Some(b) if b > 0 => (Vec::new(), Vec::new(), Some(b)),
                _ => return self.err(e, format!("bits=\"{bits}\" is not a number of one or more bits (such as 0x8)")),
            },
            (false, ..) => return self.err(e, "<Value> needs is=\"…\", contains=\"…\" or bits=\"…\" (one of them)"),
        };
        if !otherwise && is.is_empty() && contains.is_empty() && bits.is_none() {
            return self.err(e, "<Value> names no value");
        }
        let text = e.attr("text").map(Label::read);
        let tone = self.tone(e)?;
        if text.is_none() && tone.is_none() {
            return self.err(e, format!("<{}> gives the value neither a text nor a tone", e.name));
        }
        Ok(Named { is, contains, bits, text, tone })
    }

    fn field(&self, e: &Element, def: &Definition) -> Res<Field> {
        self.check(e, &["Value", "Otherwise"])?;
        let name = self.new_field_name(e)?;
        let data = Self::names(e.attr("data").unwrap_or_default());
        let path: Vec<String> = e.attr("path").map(|p| p.split('/').map(str::trim).map(str::to_string).collect()).unwrap_or_default();
        if !data.is_empty() && !path.is_empty() {
            return self.err(e, "a field reads either data=\"…\" or path=\"…\", not both");
        }
        if path.iter().any(String::is_empty) || path.iter().rev().skip(1).any(|s| s.starts_with('@')) {
            return self
                .err(e, format!("path=\"{}\" is not a path: element names separated by /, * for any one, @name last", path.join("/")));
        }
        let of = e.attr("of").map(str::to_string);
        if let Some(of) = &of {
            // Only a field above this one, so that fields can't be defined in a circle.
            if *of == name || !SYSTEM_FIELDS.contains(&of.as_str()) && def.field(of).is_none() {
                return self.err(e, format!("of=\"{of}\" is not a field (one every event has, or one defined above this one)"));
            }
        }
        if data.is_empty() && path.is_empty() && of.is_none() {
            return self.err(e, "a field needs data=\"…\", path=\"…\" or of=\"…\": where its value comes from");
        }
        let mut pick = Vec::new();
        if let Some(text) = e.attr("pick") {
            for p in pick_patterns(text) {
                match Pattern::read(&p) {
                    Some(p) => pick.push(p),
                    None => {
                        let p = p.trim();
                        return self
                            .err(e, format!("pick: \"{p}\" is not a pattern: text, * for any text, and one {{}} for the part kept"));
                    }
                }
            }
        }
        let kind = match e.attr("as") {
            None => Kind::Text,
            Some(k) => match Kind::read(k) {
                Some(k) => k,
                None => {
                    let kinds = "text, number, hex, time, duration, size, win32, hresult, ntstatus, sid, guid";
                    return self.err(e, format!("as=\"{k}\" is not a kind of value ({kinds})"));
                }
            },
        };
        let mut values = Vec::new();
        let mut otherwise = None;
        for c in &e.children {
            if c.name == "Value" {
                values.push(self.named(c, false)?);
            } else if otherwise.replace(self.named(c, true)?).is_some() {
                return self.err(c, "there is more than one <Otherwise>");
            }
        }
        // Flags are named together, every bit the value has: a field's values are flags or not.
        if values.iter().any(|v| v.bits.is_some()) && values.iter().any(|v| v.bits.is_none()) {
            return self.err(e, "a <Field>'s <Value>s name bits=\"…\" all of them, or none");
        }
        let field = Field { name, data, path, of, pick, ids: self.ids(e, "ids")?, kind, values, otherwise };
        self.again(e, def, &field)?;
        Ok(field)
    }

    /// Checks that each name is a field of the rows of `set`.
    fn known(&self, e: &Element, def: &Definition, set: &str, names: &[String], what: &str) -> Res<()> {
        let fields = def.fields_of(set);
        match names.iter().find(|n| !fields.contains(n)) {
            Some(n) => self.err(e, format!("{what}: \"{n}\" is not a field of \"{set}\" (which has: {})", fields.join(", "))),
            None => Ok(()),
        }
    }

    fn set_name<'e>(&self, e: &'e Element, def: &Definition, attr: &str) -> Res<&'e str> {
        let name = self.required(e, attr)?;
        if name != EVENTS && def.set(name).is_none() {
            let sets: Vec<&str> = std::iter::once(EVENTS).chain(def.sets.iter().map(Set::name)).collect();
            return self.err(e, format!("{attr}=\"{name}\" is not a row set (there are: {})", sets.join(", ")));
        }
        Ok(name)
    }

    fn filter(&self, e: &Element, def: &Definition, set: &str) -> Res<Vec<Cond>> {
        let Some(text) = e.attr("where") else { return Ok(Vec::new()) };
        let mut out = Vec::new();
        for part in text.split(" and ") {
            let words: Vec<&str> = part.split_whitespace().collect();
            let op = match words.get(1).copied() {
                Some("=") => Compare::Eq,
                Some("!=") => Compare::Ne,
                Some("<") => Compare::Lt,
                Some("<=") => Compare::Le,
                Some(">") => Compare::Gt,
                Some(">=") => Compare::Ge,
                Some("contains") => Compare::Contains,
                _ => {
                    let how = "a field, one of = != < <= > >= contains, a value";
                    return self.err(e, format!("where: \"{}\" is not a comparison ({how})", part.trim()));
                }
            };
            if words.len() < 3 {
                return self.err(e, format!("where: \"{}\" compares with nothing", part.trim()));
            }
            let field = words[0].to_string();
            self.known(e, def, set, std::slice::from_ref(&field), "where")?;
            out.push(Cond::new(field, op, words[2..].join(" ")));
        }
        Ok(out)
    }

    fn spans(&self, e: &Element, def: &Definition) -> Res<Spans> {
        self.check(e, &[])?;
        let name = self.new_set_name(e, def)?;
        self.required(e, "start")?;
        self.required(e, "end")?;
        let key = Self::names(e.attr("key").unwrap_or_default());
        self.known(e, def, EVENTS, &key, "key")?;
        let include = match e.attr("include").map(str::trim) {
            None | Some("") => Include::None,
            Some("all") => Include::All,
            Some(list) => {
                let fields = Self::names(list);
                self.known(e, def, EVENTS, &fields, "include")?;
                Include::Same(fields)
            }
        };
        let tone = Self::names(e.attr("tone").unwrap_or_default());
        self.known(e, def, EVENTS, &tone, "tone")?;
        let unfinished = match e.attr("unfinished") {
            None => None,
            Some(t) => match Tone::read(t) {
                Some(t) => Some(t),
                None => return self.err(e, format!("unfinished=\"{t}\" is not a tone (good, info, warning, bad, critical)")),
            },
        };
        let spans = Spans {
            name,
            start: self.ids(e, "start")?.unwrap_or_default(),
            end: self.ids(e, "end")?.unwrap_or_default(),
            key,
            include,
            tone,
            unfinished,
            filter: Vec::new(),
        };
        // `where` is about the spans themselves, so it may name Start, End and Duration.
        let mut with = def.clone();
        with.sets.push(Set::Spans(spans.clone()));
        Ok(Spans { filter: self.filter(e, &with, &spans.name)?, ..spans })
    }

    fn groups(&self, e: &Element, def: &Definition) -> Res<Groups> {
        self.check(e, &["Count", "First", "Last", "Min", "Max", "Sum", "Distinct"])?;
        let name = self.new_set_name(e, def)?;
        let of = self.set_name(e, def, "of")?.to_string();
        let by = Self::names(self.required(e, "by")?);
        if by.is_empty() {
            return self.err(e, "by=\"\" names no field to group by");
        }
        self.known(e, def, &of, &by, "by")?;
        if let Some(twice) = by.iter().enumerate().find_map(|(i, b)| by[..i].contains(b).then_some(b)) {
            return self.err(e, format!("by names \"{twice}\" twice"));
        }
        let mut totals: Vec<Total> = Vec::new();
        for c in &e.children {
            let op = match c.name.as_str() {
                "Count" => Op::Count,
                "First" => Op::First,
                "Last" => Op::Last,
                "Min" => Op::Min,
                "Max" => Op::Max,
                "Sum" => Op::Sum,
                _ => Op::Distinct,
            };
            self.check(c, &[])?;
            let total_name = self.required(c, "name")?.to_string();
            if by.contains(&total_name) || totals.iter().any(|t| t.name == total_name) {
                return self.err(c, format!("the group already has a field named \"{total_name}\""));
            }
            let field = match op {
                Op::Count => None,
                _ => {
                    let f = self.required(c, "field")?.to_string();
                    self.known(c, def, &of, std::slice::from_ref(&f), "field")?;
                    Some(f)
                }
            };
            totals.push(Total { name: total_name, op, field, tone: self.tone(c)? });
        }
        let filter = self.filter(e, def, &of)?;
        Ok(Groups { name, of, by, totals, filter })
    }

    fn level(&self, e: &Element, def: &Definition, set: &str, top: bool) -> Res<Level> {
        let mut level = Level { columns: Vec::new(), sort: Vec::new(), row: None };
        for c in &e.children {
            if c.name == "Column" {
                self.check(c, &[])?;
                let field = self.required(c, "field")?.to_string();
                self.known(c, def, set, std::slice::from_ref(&field), "field")?;
                let label = c.attr("label").map(Label::read);
                if top && label.is_none() {
                    return self.err(c, "a table's own columns need label=\"…\": the column's heading");
                }
                level.columns.push(Column { field, label });
            } else {
                self.check(c, &["Column", "Row"])?;
                if level.row.is_some() {
                    return self.err(c, "there is more than one <Row> at this level");
                }
                let Some(detail) = def.detail_of(set) else {
                    let which = "only groups, and spans with include=\"…\", do";
                    return self.err(c, format!("the rows of \"{set}\" open to nothing ({which})"));
                };
                level.row = Some(Box::new(self.level(c, def, detail, false)?));
            }
        }
        if level.columns.is_empty() {
            return self.err(e, format!("<{}> has no <Column>", e.name));
        }
        for part in Self::names(e.attr("sort").unwrap_or_default()) {
            let (field, desc) = match part.split_once(' ') {
                None => (part.as_str(), false),
                Some((f, "desc")) => (f, true),
                Some((f, "asc")) => (f, false),
                Some(_) => return self.err(e, format!("sort: \"{part}\" is not a field, optionally followed by asc or desc")),
            };
            self.known(e, def, set, &[field.to_string()], "sort")?;
            level.sort.push((field.to_string(), desc));
        }
        Ok(level)
    }

    fn page(&self, e: &Element, def: &Definition) -> Res<Vec<Show>> {
        self.check(e, &["Section", "Text", "Tiles", "Table", "Timeline", "Chart"])?;
        let mut out = Vec::new();
        for c in &e.children {
            out.push(match c.name.as_str() {
                "Section" => {
                    self.check(c, &[])?;
                    Show::Section(Label::read(self.required(c, "label")?))
                }
                "Text" => {
                    self.check(c, &[])?;
                    Show::Text(Label::read(self.required(c, "text")?))
                }
                "Tiles" => {
                    self.check(c, &["Tile"])?;
                    let mut tiles = Vec::new();
                    for t in &c.children {
                        self.check(t, &[])?;
                        let count = self.set_name(t, def, "count")?.to_string();
                        let distinct = t.attr("distinct").map(str::to_string);
                        if let Some(d) = &distinct {
                            self.known(t, def, &count, std::slice::from_ref(d), "distinct")?;
                        }
                        let tone = self.tone(t)?;
                        tiles.push(Tile {
                            label: Label::read(self.required(t, "label")?),
                            icon: self.icon(t, tone)?,
                            tone,
                            distinct,
                            filter: self.filter(t, def, &count)?,
                            count,
                        });
                    }
                    if tiles.is_empty() {
                        return self.err(c, "<Tiles> has no <Tile>");
                    }
                    Show::Tiles(tiles)
                }
                "Timeline" => {
                    self.check(c, &[])?;
                    let of = self.set_name(c, def, "of")?.to_string();
                    let field = |attr: &str| -> Res<Option<String>> {
                        match c.attr(attr) {
                            None => Ok(None),
                            Some(f) => {
                                self.known(c, def, &of, &[f.to_string()], attr)?;
                                Ok(Some(f.to_string()))
                            }
                        }
                    };
                    if matches!(def.set(&of), Some(Set::Groups(_))) {
                        return self.err(c, format!("a timeline shows spans or events, and \"{of}\" is groups, which are at no one time"));
                    }
                    Show::Timeline(Timeline { lane: field("lane")?, label: field("label")?, filter: self.filter(c, def, &of)?, of })
                }
                "Chart" => {
                    self.check(c, &[])?;
                    let of = self.set_name(c, def, "of")?.to_string();
                    let field = |attr: &str| -> Res<Option<String>> {
                        match c.attr(attr) {
                            None => Ok(None),
                            Some(f) => {
                                self.known(c, def, &of, &[f.to_string()], attr)?;
                                Ok(Some(f.to_string()))
                            }
                        }
                    };
                    let (value, label) = (field("value")?, field("label")?);
                    if value.is_none() && matches!(def.set(&of), Some(Set::Groups(_))) {
                        return self.err(
                            c,
                            format!("a chart with no value=\"…\" counts rows over time, and \"{of}\" is groups, which are at no one time"),
                        );
                    }
                    if label.is_some() && value.is_none() {
                        return self
                            .err(c, "label=\"…\" names the bars of a chart with value=\"…\": a chart that counts rows has none to name");
                    }
                    Show::Chart(Chart { value, label, title: c.attr("title").map(Label::read), filter: self.filter(c, def, &of)?, of })
                }
                _ => {
                    self.check(c, &["Column", "Row"])?;
                    let of = self.set_name(c, def, "of")?.to_string();
                    Show::Table(Table { filter: self.filter(c, def, &of)?, level: self.level(c, def, &of, true)?, of })
                }
            });
        }
        if out.is_empty() {
            return self.err(e, "<Page> is empty");
        }
        Ok(out)
    }
}

/// Every element of the format with its attributes. The reader checks attributes against it,
/// and a test checks that the reference page (`docs/VISUALISATIONS.md`) lists them all.
pub const VOCABULARY: &[(&str, &[&str])] = &[
    ("Visualisation", &["name", "about"]),
    ("AppliesTo", &["channel"]),
    ("Events", &["ids", "providers", "levels", "last", "max", "tone"]),
    ("From", &["provider", "ids"]),
    ("Field", &["name", "data", "path", "of", "pick", "ids", "as"]),
    ("Value", &["is", "contains", "bits", "text", "tone"]),
    ("Otherwise", &["text", "tone"]),
    ("Spans", &["name", "start", "end", "key", "include", "tone", "unfinished", "where"]),
    ("Groups", &["name", "of", "by", "where"]),
    ("Count", &["name", "tone"]),
    ("First", &["name", "field"]),
    ("Last", &["name", "field"]),
    ("Min", &["name", "field"]),
    ("Max", &["name", "field"]),
    ("Sum", &["name", "field"]),
    ("Distinct", &["name", "field"]),
    ("Page", &[]),
    ("Section", &["label"]),
    ("Text", &["text"]),
    ("Tiles", &[]),
    ("Tile", &["label", "count", "tone", "icon", "distinct", "where"]),
    ("Timeline", &["of", "lane", "label", "where"]),
    ("Chart", &["of", "value", "label", "title", "where"]),
    ("Table", &["of", "sort", "where"]),
    ("Column", &["field", "label"]),
    ("Row", &["sort"]),
];
