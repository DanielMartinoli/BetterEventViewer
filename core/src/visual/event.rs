//! An event as a visualisation reads it: its system values, and its own data by name or by
//! path, each turned into a cell (a typed value, with a text and a tone where the definition
//! gives them).

use super::definition::{Definition, Field, Kind, Named, Tone};
use crate::xml::{self, Element};
use crate::{names, time, wevt};

/// The fields every event has without a `Field` for them.
pub const SYSTEM_FIELDS: &[&str] = &[
    "Time",
    "EventID",
    "Level",
    "Provider",
    "Log",
    "Computer",
    "User",
    "ProcessID",
    "ThreadID",
    "ActivityID",
    "Task",
    "Opcode",
    "Keywords",
];

/// File time ticks (100 ns) in a millisecond.
const TICKS_PER_MS: i64 = time::TICKS_PER_MS as i64;
/// How many hexadecimal digits a 32-bit code has, and a byte.
const CODE_HEX_DIGITS: usize = 8;
const BYTE_HEX_DIGITS: usize = 2;
/// The bytes of an IPv6 address, and of a UTF-16 code unit.
const IPV6_BYTES: usize = 16;
const UTF16_BYTES: usize = 2;
/// An HRESULT's parts: its code (the low word), and the top word of one that wraps a Win32
/// error (failure, `FACILITY_WIN32`).
const HRESULT_CODE: u32 = 0xFFFF;
const HRESULT_FACILITY_SHIFT: u32 = 16;
const HRESULT_WIN32: u32 = 0x8000 | windows_sys::Win32::System::Diagnostics::Debug::FACILITY_WIN32;

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Value {
    #[default]
    Empty,
    Text(String),
    Number(i64),
    /// A file time.
    Time(u64),
    /// In file time ticks (100 ns).
    Duration(i64),
    /// Bytes.
    Size(i64),
}

/// One value of a row.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Cell {
    pub value: Value,
    /// What to show in place of the value: a name the definition gives it, or Windows' text
    /// for an error code.
    pub text: Option<String>,
    pub tone: Option<Tone>,
    /// How a number is written when it has no text (`hex`, and error codes).
    pub hex: bool,
}

impl Cell {
    pub fn text(s: impl Into<String>) -> Cell {
        let s = s.into();
        if s.is_empty() { Cell::default() } else { Cell { value: Value::Text(s), ..Default::default() } }
    }
    pub fn number(n: i64) -> Cell {
        Cell { value: Value::Number(n), ..Default::default() }
    }
    pub fn of(value: Value) -> Cell {
        Cell { value, ..Default::default() }
    }
    pub fn is_empty(&self) -> bool {
        self.value == Value::Empty
    }
    /// The value as a number, for comparing and adding up.
    pub fn numeric(&self) -> Option<i64> {
        match self.value {
            Value::Number(n) | Value::Duration(n) | Value::Size(n) => Some(n),
            Value::Time(t) => i64::try_from(t).ok(),
            Value::Empty | Value::Text(_) => None,
        }
    }
    /// The value itself as text: what rows are matched and grouped by.
    pub fn key(&self) -> String {
        match &self.value {
            Value::Empty => String::new(),
            Value::Text(s) => s.clone(),
            Value::Number(n) | Value::Duration(n) | Value::Size(n) => n.to_string(),
            Value::Time(t) => t.to_string(),
        }
    }
    /// Orders two cells: numbers by size, anything else as text, as the user's language
    /// orders it and without regard to case; an empty cell comes first.
    pub fn order(&self, other: &Cell) -> std::cmp::Ordering {
        self.sort_key().cmp(&other.sort_key())
    }

    /// What a cell is ordered by, made once for a cell that is compared many times.
    pub fn sort_key(&self) -> SortKey {
        let text = match &self.text {
            Some(t) => crate::text::wide(t),
            None => crate::text::wide(&self.key()),
        };
        SortKey { number: self.numeric(), filled: !self.is_empty(), text }
    }
}

/// See `Cell::sort_key`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SortKey {
    number: Option<i64>,
    filled: bool,
    text: Vec<u16>,
}

impl Ord for SortKey {
    fn cmp(&self, other: &SortKey) -> std::cmp::Ordering {
        match (self.number, other.number) {
            (Some(a), Some(b)) => a.cmp(&b),
            _ => self.filled.cmp(&other.filled).then_with(|| crate::text::compare(&self.text, &other.text)),
        }
    }
}

impl PartialOrd for SortKey {
    fn partial_cmp(&self, other: &SortKey) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// An event read for a visualisation.
#[derive(Debug, Clone, Default)]
pub struct Event {
    pub id: u32,
    pub level: u8,
    pub time: u64,
    pub record_id: u64,
    pub provider: String,
    pub channel: String,
    pub computer: String,
    /// The user's SID, as text.
    pub user: String,
    pub process_id: u32,
    pub thread_id: u32,
    pub activity_id: String,
    pub task: u32,
    pub opcode: u32,
    pub keywords: String,
    /// The whole event, for its own data.
    pub root: Element,
}

impl Event {
    /// Reads an event's XML.
    pub fn parse(event_xml: &str) -> Option<Event> {
        let mut root = xml::parse(event_xml)?;
        // An event Windows couldn't lay out by its publisher's template has no data, only
        // the bytes as they were written: their strings are read by their place.
        if root.child("EventData").is_none()
            && let Some(strings) =
                root.child("ProcessingErrorData").and_then(|p| p.child("EventPayload")).and_then(|p| payload_strings(&p.all_text()))
        {
            let data = |text: String| Element { name: "Data".into(), attrs: Vec::new(), children: Vec::new(), text, pos: 0 };
            let children = strings.into_iter().map(data).collect();
            root.children.push(Element { name: "EventData".into(), attrs: Vec::new(), children, text: String::new(), pos: 0 });
        }
        let system = root.child("System")?;
        let text = |name: &str| system.child(name).map(|c| c.all_text().trim().to_string()).unwrap_or_default();
        let number = |name: &str| text(name).parse::<u32>().unwrap_or(0);
        let attr = |name: &str, attr: &str| system.child(name).and_then(|c| c.attr(attr)).unwrap_or_default().to_string();
        Some(Event {
            id: text("EventID").parse().ok()?,
            level: number("Level") as u8,
            time: time::parse_iso8601(&attr("TimeCreated", "SystemTime"))?,
            record_id: text("EventRecordID").parse().ok()?,
            provider: attr("Provider", "Name"),
            channel: text("Channel"),
            computer: text("Computer"),
            user: attr("Security", "UserID"),
            process_id: attr("Execution", "ProcessID").parse().unwrap_or(0),
            thread_id: attr("Execution", "ThreadID").parse().unwrap_or(0),
            activity_id: attr("Correlation", "ActivityID"),
            task: number("Task"),
            opcode: number("Opcode"),
            keywords: text("Keywords"),
            root,
        })
    }

    /// A value of the event's data, by the name its publisher gives it, or by its place: `%4`
    /// is the fourth, as in the event's message (for classic sources, whose data has no names).
    pub fn data(&self, name: &str) -> Option<&Element> {
        let mut data = self.root.child("EventData")?.children_named("Data");
        match name.strip_prefix('%').map(str::parse::<usize>) {
            Some(Ok(n)) if n > 0 => data.nth(n - 1),
            _ => data.find(|d| d.attr("Name").is_some_and(|n| n.eq_ignore_ascii_case(name))),
        }
    }

    /// The value at a path into the event: element names, `*` for any one, `@attribute` last.
    /// The first match is used.
    pub fn path(&self, path: &[String]) -> Option<String> {
        fn walk(e: &Element, path: &[String]) -> Option<String> {
            let Some((step, rest)) = path.split_first() else { return Some(e.all_text()) };
            if let Some(attr) = step.strip_prefix('@') {
                return e.attr(attr).map(str::to_string);
            }
            e.children.iter().filter(|c| step == "*" || c.local() == step).find_map(|c| walk(c, rest))
        }
        walk(&self.root, path)
    }

    /// One of the fields every event has.
    pub fn system(&self, name: &str) -> Option<Cell> {
        Some(match name {
            "Time" => Cell::of(Value::Time(self.time)),
            "EventID" => Cell::number(i64::from(self.id)),
            "Level" => Cell {
                text: names::level(self.level).map(|n| n.to_string()),
                tone: Some(Tone::of_level(self.level)),
                ..Cell::number(i64::from(self.level))
            },
            "Provider" => Cell::text(&self.provider),
            "Log" => Cell::text(&self.channel),
            "Computer" => Cell::text(&self.computer),
            "User" => Cell::text(&self.user),
            "ProcessID" => Cell::number(i64::from(self.process_id)),
            "ThreadID" => Cell::number(i64::from(self.thread_id)),
            "ActivityID" => Cell::text(&self.activity_id),
            "Task" => Cell::number(i64::from(self.task)),
            "Opcode" => Cell::number(i64::from(self.opcode)),
            "Keywords" => Cell::text(&self.keywords),
            _ => return None,
        })
    }
}

/// Reads a number: decimal, or hexadecimal with `0x`. A code (`hex_code`) of exactly eight
/// hexadecimal digits is hexadecimal without it, as some publishers write them ("80092013").
pub fn parse_number(text: &str, hex_code: bool) -> Option<i64> {
    let t = text.trim();
    if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        return i64::from_str_radix(h, 16).ok();
    }
    if hex_code && t.len() == CODE_HEX_DIGITS && t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return i64::from_str_radix(t, 16).ok();
    }
    t.parse().ok()
}

/// Windows' text for an error code, when it has one.
fn code_text(kind: Kind, code: u32) -> Option<String> {
    // A code Windows has no text for shows as its number alone.
    let clean = |s: Option<String>| s.map(|s| s.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|s| !s.is_empty());
    match kind {
        Kind::Win32 => clean(wevt::system_text(code)),
        // An HRESULT that wraps a Win32 error has that error's text.
        Kind::Hresult if code >> HRESULT_FACILITY_SHIFT == HRESULT_WIN32 => clean(wevt::system_text(code & HRESULT_CODE)),
        Kind::Hresult => clean(wevt::system_text(code)),
        Kind::Ntstatus => names::exception(code),
        _ => None,
    }
}

/// Turns a field's text in the event into a cell of the field's kind.
fn typed(kind: Kind, raw: &str) -> Cell {
    let raw = raw.trim();
    if raw.is_empty() {
        return Cell::default();
    }
    let code = matches!(kind, Kind::Win32 | Kind::Hresult | Kind::Ntstatus);
    // A code written as a signed number ("-2147418113") is the same code as its unsigned form.
    let number = parse_number(raw, matches!(kind, Kind::Hresult | Kind::Ntstatus))
        .map(|n| if code && (i64::from(i32::MIN)..0).contains(&n) { n & i64::from(u32::MAX) } else { n });
    match (kind, number) {
        (Kind::Text | Kind::Sid | Kind::Guid, _) => Cell::text(raw),
        (Kind::Time, _) => match time::parse_iso8601(raw) {
            Some(t) => Cell::of(Value::Time(t)),
            None => Cell::text(raw),
        },
        (Kind::Ipv6, _) => Cell::text(ipv6(raw).unwrap_or_else(|| raw.to_string())),
        (_, None) => Cell::text(raw),
        // As it travels, first byte lowest: 0x0102A8C0 is 192.168.2.1.
        (Kind::Ipv4, Some(n)) => Cell::text(std::net::Ipv4Addr::from((n as u32).to_le_bytes()).to_string()),
        (Kind::Duration, Some(n)) => Cell::of(Value::Duration(n.saturating_mul(TICKS_PER_MS))),
        (Kind::Size, Some(n)) => Cell::of(Value::Size(n)),
        (_, Some(n)) => Cell {
            // Success needs no text: "The operation completed successfully" is noise.
            text: if code && n != 0 { code_text(kind, n as u32) } else { None },
            hex: (code && n != 0) || kind == Kind::Hex,
            ..Cell::number(n)
        },
    }
}

/// Whether a `Value is="…"` (or `contains="…"`) names this cell's value.
fn names_value(named: &Named, cell: &Cell, raw: &str) -> bool {
    let lower = raw.to_lowercase();
    named.contains.iter().any(|c| lower.contains(&c.to_lowercase()))
        || named.is.iter().any(|is| match (cell.numeric(), parse_number(is, false)) {
            (Some(a), Some(b)) if !matches!(cell.value, Value::Text(_)) => a == b,
            _ => is.eq_ignore_ascii_case(raw.trim()),
        })
}

/// Gives the account a SID (as text, "S-1-5-18") belongs to, when it is known.
pub type Account<'a> = &'a dyn Fn(&str) -> Option<String>;
/// A search: whether an event is wanted, given the event and the text of its defined fields
/// (one a line).
pub type Wanted<'a> = &'a dyn Fn(&Event, &str) -> bool;

/// What reading events needs from outside the engine.
pub struct Context<'a> {
    /// Turns a string key into its text.
    pub translate: &'a dyn Fn(&str) -> String,
    /// The account a SID (as text, "S-1-5-18") belongs to, when it is known.
    pub account: Option<Account<'a>>,
    /// A search: whether an event is wanted, given the event and the text of its defined
    /// fields (one a line). None for every event.
    pub wanted: Option<Wanted<'a>>,
}

impl<'a> Context<'a> {
    pub fn new(translate: &'a dyn Fn(&str) -> String) -> Context<'a> {
        Context { translate, account: None, wanted: None }
    }

    /// A SID as a cell: the SID is the value (what rows are grouped and compared by), the
    /// account's name what is shown.
    fn sid(&self, sid: &str) -> Cell {
        let mut cell = Cell::text(sid.trim());
        if !cell.is_empty() {
            cell.text = self.account.and_then(|account| account(sid.trim())).filter(|name| !name.is_empty());
        }
        cell
    }
}

/// The value of a defined field for an event.
pub fn field_cell(def: &Definition, field: &Field, event: &Event, ctx: &Context) -> Cell {
    if field.ids.as_ref().is_some_and(|ids| !ids.matches(event.id)) {
        return Cell::default();
    }
    let own = field
        .data
        .iter()
        // (The first of the names that has a value: a field that is there but empty is no value.)
        .find_map(|name| event.data(name).map(Element::all_text).filter(|v| !v.trim().is_empty()))
        .or_else(|| if field.path.is_empty() { None } else { event.path(&field.path) })
        .filter(|v| !v.trim().is_empty());
    // The other field's own value, not its text: this field names the values itself.
    let raw = own.or_else(|| field.of.as_deref().map(|of| cell(def, of, event, ctx).key()));
    // pick: the part of the value the first matching pattern keeps; none matching, no value.
    let raw = match raw {
        Some(r) if !field.pick.is_empty() => field.pick.iter().find_map(|p| p.pick(r.trim())).map(str::to_string),
        raw => raw,
    };
    let Some(raw) = raw.filter(|r| !r.trim().is_empty()) else { return Cell::default() };
    let mut out = if field.kind == Kind::Sid { ctx.sid(&raw) } else { typed(field.kind, &raw) };
    if field.values.first().is_some_and(|v| v.bits.is_some()) {
        name_flags(field, &mut out, ctx);
    } else if let Some(named) = field.values.iter().find(|n| names_value(n, &out, &raw)).or(field.otherwise.as_ref()) {
        if let Some(text) = &named.text {
            out.text = Some(text.text(ctx.translate));
        }
        out.tone = named.tone.or(out.tone);
    }
    out
}

/// A value that is flags (`Value bits="…"`): the names of the bits it has, in the order the
/// definition gives them, as a list in the user's language ("Client, Special poll interval"),
/// with the worst of their tones. A value with none of them (or not a number) is `Otherwise`.
fn name_flags(field: &Field, out: &mut Cell, ctx: &Context) {
    let n = out.numeric();
    let set: Vec<_> = field.values.iter().filter(|v| v.bits.zip(n).is_some_and(|(b, n)| n & b == b)).collect();
    if set.is_empty() {
        if let Some(named) = &field.otherwise {
            if let Some(text) = &named.text {
                out.text = Some(text.text(ctx.translate));
            }
            out.tone = named.tone.or(out.tone);
        }
        return;
    }
    // "{list}, {item}": a list one more item at a time, as the language writes one.
    let pattern = (ctx.translate)("visual.list");
    let texts = set.iter().filter_map(|v| v.text.as_ref()).map(|t| t.text(ctx.translate));
    out.text = texts.reduce(|list, item| pattern.replace("{list}", &list).replace("{item}", &item)).or(out.text.take());
    out.tone = set.iter().filter_map(|v| v.tone).max().or(out.tone);
}

/// The value of any field of an event: one every event has, or a defined one.
pub fn cell(def: &Definition, name: &str, event: &Event, ctx: &Context) -> Cell {
    match system_cell(event, name, ctx) {
        Some(c) => c,
        None => def.field_for(name, event.id).map(|(_, f)| field_cell(def, f, event, ctx)).unwrap_or_default(),
    }
}

/// One of the fields every event has, with the user as an account.
pub fn system_cell(event: &Event, name: &str, ctx: &Context) -> Option<Cell> {
    if name == "User" { Some(ctx.sid(&event.user)) } else { event.system(name) }
}

/// "FE800000000000000000000000000001" is fe80::1: 16 bytes in hex, first byte first.
fn ipv6(raw: &str) -> Option<String> {
    let hex = raw.trim();
    if hex.len() != IPV6_BYTES * BYTE_HEX_DIGITS || !hex.is_ascii() {
        return None;
    }
    let mut bytes = [0u8; IPV6_BYTES];
    for (b, digits) in bytes.iter_mut().zip(hex.as_bytes().chunks(BYTE_HEX_DIGITS)) {
        *b = hex_byte(digits)?;
    }
    Some(std::net::Ipv6Addr::from(bytes).to_string())
}

/// The strings of an event's raw data (`EventPayload`: bytes in hex), as a publisher that
/// writes only strings lays them out: UTF-16, each ended by a zero. None when it isn't that.
fn payload_strings(hex: &str) -> Option<Vec<String>> {
    let hex = hex.trim();
    let unit_digits = UTF16_BYTES * BYTE_HEX_DIGITS;
    if hex.is_empty() || !hex.len().is_multiple_of(unit_digits) || !hex.is_ascii() {
        return None;
    }
    // Each unit's low byte is first.
    let mut units = Vec::with_capacity(hex.len() / unit_digits);
    for unit in hex.as_bytes().chunks(unit_digits) {
        units.push(u16::from_le_bytes([hex_byte(&unit[..BYTE_HEX_DIGITS])?, hex_byte(&unit[BYTE_HEX_DIGITS..])?]));
    }
    // The last string's zero ends the data; an empty string in the middle keeps its place.
    let mut strings: Vec<String> = units.split(|u| *u == 0).map(String::from_utf16_lossy).collect();
    if strings.last().is_some_and(String::is_empty) {
        strings.pop();
    }
    Some(strings)
}

/// A byte written as two hexadecimal digits.
fn hex_byte(digits: &[u8]) -> Option<u8> {
    u8::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()
}
