//! The search box's language: words (all must match), `field:value` terms (with `time:` for a
//! span of local time), "phrases" and `-exclusions`, with the Match Case and Match Whole Word options. Pure logic: parsing,
//! matching an event, and finding what to highlight.

use evtcore::EventRecord;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Field {
    Any,
    Id,
    Source,
    Level,
    User,
    Task,
    Log,
    Computer,
    Message,
    Keywords,
    Time,
}

#[derive(Clone, Debug)]
struct Term {
    field: Field,
    /// As typed (for case-sensitive matching).
    raw: String,
    /// Lowercase (for case-insensitive matching).
    text: String,
    negate: bool,
    ids: Option<evtcore::filter::IdSet>,
    number: Option<u32>,
    /// For `time:`: the span as (start, end), the end exclusive. None when it is not a time.
    span: Option<(u64, u64)>,
}

/// Options from the search box's menu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SearchOptions {
    pub match_case: bool,
    pub whole_word: bool,
}

/// The search box: words (all must match), `field:value` terms and `-term` exclusions.
#[derive(Clone, Debug, Default)]
pub struct Search {
    terms: Vec<Term>,
    options: SearchOptions,
}

impl Search {
    pub fn parse_with(text: &str, options: SearchOptions) -> Search {
        let mut s = Search::parse(text);
        s.options = options;
        s
    }

    /// Where the text terms occur in `text`, as (start, length) in UTF-16 units: for
    /// highlighting them in the preview.
    pub fn highlights(&self, text: &str) -> Vec<(usize, usize)> {
        let mut out: Vec<(usize, usize)> = Vec::new();
        let hay = if self.options.match_case { text.to_string() } else { text.to_lowercase() };
        // Lowercasing can change byte lengths; only highlight when it does not.
        if hay.len() != text.len() {
            return out;
        }
        for t in self.terms.iter().filter(|t| !t.negate && matches!(t.field, Field::Any | Field::Message)) {
            let needle = if self.options.match_case { &t.raw } else { &t.text };
            if needle.is_empty() {
                continue;
            }
            for (i, _) in hay.match_indices(needle.as_str()) {
                if self.options.whole_word && !word_bounded(&hay, i, needle.len()) {
                    continue;
                }
                let start = text[..i].encode_utf16().count();
                let len = text[i..i + needle.len()].encode_utf16().count();
                out.push((start, len));
            }
        }
        out.sort_unstable();
        out
    }

    pub fn parse(text: &str) -> Search {
        let mut terms = Vec::new();
        let mut rest = text.trim();
        while !rest.is_empty() {
            let (mut token, after) = take_token(rest);
            rest = after.trim_start();
            let negate = token.starts_with('-') && token.len() > 1;
            if negate {
                token = token[1..].to_string();
            }
            let (field, value) = match token.split_once(':') {
                Some((f, v)) if !v.is_empty() => match f.to_ascii_lowercase().as_str() {
                    "id" | "eventid" => (Field::Id, v.to_string()),
                    "source" | "src" | "provider" => (Field::Source, v.to_string()),
                    "level" => (Field::Level, v.to_string()),
                    "user" => (Field::User, v.to_string()),
                    "task" => (Field::Task, v.to_string()),
                    "log" | "channel" => (Field::Log, v.to_string()),
                    "computer" | "host" => (Field::Computer, v.to_string()),
                    "message" | "msg" => (Field::Message, v.to_string()),
                    "keywords" | "keyword" => (Field::Keywords, v.to_string()),
                    "time" | "date" => (Field::Time, v.to_string()),
                    _ => (Field::Any, token.clone()),
                },
                _ => (Field::Any, token.clone()),
            };
            let value = value.trim_matches('"').to_string();
            if value.is_empty() {
                continue;
            }
            let ids = (field == Field::Id).then(|| evtcore::filter::parse_ids(&value).ok()).flatten();
            let number = value.parse::<u32>().ok();
            let span = (field == Field::Time).then(|| time_span(&value)).flatten();
            terms.push(Term { field, text: value.to_lowercase(), raw: value, negate, ids, number, span });
        }
        Search { terms, options: SearchOptions::default() }
    }

    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }

    pub fn matches(&self, e: &EventRecord) -> bool {
        self.terms.iter().all(|t| term_matches(t, e, self.options) != t.negate)
    }

    /// Whether an event read for a visualisation matches. `text` is what the visualisation
    /// shows of it (its fields' values and their names, one a line): words are looked for
    /// there, where the event list looks in the message.
    pub fn matches_visual(&self, e: &evtcore::visual::Event, text: &str) -> bool {
        let o = self.options;
        self.terms.iter().all(|t| {
            let s = |v: &str| text_match(v, &t.raw, &t.text, o);
            let level = || evtcore::names::level(e.level).is_some_and(|l| s(&l));
            let found = match t.field {
                Field::Id => t.ids.as_ref().is_some_and(|ids| ids.matches(e.id)),
                Field::Source => s(&e.provider),
                Field::Level => level(),
                Field::User => s(&e.user) || s(text),
                Field::Log => s(&e.channel),
                Field::Computer => s(&e.computer),
                Field::Time => t.span.is_some_and(|(from, to)| (from..to).contains(&e.time)),
                Field::Task | Field::Keywords | Field::Message => s(text),
                Field::Any => {
                    t.number.is_some_and(|n| n == e.id) || s(text) || s(&e.provider) || level() || s(&e.channel) || s(&e.computer)
                }
            };
            found != t.negate
        })
    }
}

/// The span a `time:` value names: one date or time ("2026-11-11", "2026-11-11T14:30"), or a
/// range "from..to" that includes all of its last day, minute or second; either end may be
/// left out. Local time.
fn time_span(value: &str) -> Option<(u64, u64)> {
    use evtcore::time::parse_local_span;
    match value.split_once("..") {
        None => parse_local_span(value),
        Some(("", "")) => None,
        Some((from, to)) => {
            let start = if from.is_empty() { 0 } else { parse_local_span(from)?.0 };
            let end = if to.is_empty() { u64::MAX } else { parse_local_span(to)?.1 };
            (start < end).then_some((start, end))
        }
    }
}

fn word_bounded(hay: &str, i: usize, len: usize) -> bool {
    let before = hay[..i].chars().next_back().is_none_or(|c| !c.is_alphanumeric() && c != '_');
    let after = hay[i + len..].chars().next().is_none_or(|c| !c.is_alphanumeric() && c != '_');
    before && after
}

/// Substring test with the search options. `lower` is the needle in lowercase.
fn text_match(hay: &str, raw: &str, lower: &str, o: SearchOptions) -> bool {
    let found = if o.match_case { hay.contains(raw) } else { contains_ci(hay, lower) };
    if !found || !o.whole_word {
        return found;
    }
    if o.match_case {
        hay.match_indices(raw).any(|(i, _)| word_bounded(hay, i, raw.len()))
    } else {
        let h = hay.to_lowercase();
        h.match_indices(lower).any(|(i, _)| word_bounded(&h, i, lower.len()))
    }
}

fn take_token(s: &str) -> (String, &str) {
    let mut out = String::new();
    let mut quoted = false;
    for (i, c) in s.char_indices() {
        if c == '"' {
            quoted = !quoted;
            continue;
        }
        if c.is_whitespace() && !quoted {
            return (out, &s[i..]);
        }
        out.push(c);
    }
    (out, "")
}

/// Case-insensitive substring test; `needle` is already lowercase.
pub fn contains_ci(hay: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    if needle.is_ascii() {
        let (h, n) = (hay.as_bytes(), needle.as_bytes());
        if n.len() > h.len() {
            return false;
        }
        let first = n[0];
        for i in 0..=h.len() - n.len() {
            if h[i].to_ascii_lowercase() == first && h[i..i + n.len()].iter().zip(n).all(|(a, b)| a.to_ascii_lowercase() == *b) {
                return true;
            }
        }
        false
    } else {
        hay.to_lowercase().contains(needle)
    }
}

fn term_matches(t: &Term, e: &EventRecord, o: SearchOptions) -> bool {
    let s = |v: &str| text_match(v, &t.raw, &t.text, o);
    match t.field {
        Field::Id => match &t.ids {
            Some(ids) => ids.matches(e.event_id as u32),
            None => false,
        },
        Field::Source => s(&e.provider),
        Field::Level => s(&e.level_name),
        Field::User => e.user.as_deref().is_some_and(s) || e.user_sid.as_deref().is_some_and(s),
        Field::Task => s(&e.task_name),
        Field::Log => s(&e.channel),
        Field::Computer => s(&e.computer),
        Field::Message => s(&e.message),
        Field::Keywords => s(&e.keywords_name),
        Field::Time => t.span.is_some_and(|(from, to)| (from..to).contains(&e.time)),
        Field::Any => {
            t.number.is_some_and(|n| n == e.event_id as u32)
                || s(&e.message)
                || s(&e.provider)
                || s(&e.task_name)
                || s(&e.level_name)
                || s(&e.keywords_name)
                || s(&e.channel)
                || e.user.as_deref().is_some_and(s)
                || s(&e.computer)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    fn event(id: u16, source: &str, level: &str, message: &str) -> EventRecord {
        EventRecord {
            record_id: 1,
            time: 0,
            event_id: id,
            qualifiers: None,
            version: 0,
            level: 2,
            opcode: 0,
            task: 0,
            keywords: 0,
            pid: 0,
            tid: 0,
            provider: Arc::from(source),
            channel: Arc::from("System"),
            computer: Arc::from("PC01"),
            user: Some(Arc::from(r"CONTOSO\alice")),
            user_sid: None,
            level_name: Arc::from(level),
            task_name: Arc::from("None"),
            opcode_name: Arc::from("Info"),
            keywords_name: Arc::from("Classic"),
            activity: None,
            related: None,
            message: message.into(),
        }
    }

    fn matches(query: &str, e: &EventRecord) -> bool {
        Search::parse(query).matches(e)
    }

    #[test]
    fn words_must_all_match_in_any_field() {
        let e = event(7, "disk", "Error", "The device has a bad block.");
        assert!(matches("bad block", &e));
        assert!(matches("DISK device", &e), "words match the source too, whatever their case");
        assert!(!matches("bad sector", &e));
        assert!(Search::parse("   ").is_empty());
    }

    #[test]
    fn a_number_also_matches_the_event_id() {
        let e = event(4624, "Security", "Information", "An account was logged on.");
        assert!(matches("4624", &e));
        assert!(!matches("4625", &e));
    }

    #[test]
    fn field_terms() {
        let e = event(1001, "Windows Error Reporting", "Information", "Fault bucket 123");
        assert!(matches("id:1001", &e));
        assert!(matches("id:1000-1100", &e));
        assert!(matches("id:7,1001", &e));
        assert!(!matches("id:7", &e));
        assert!(matches("source:error", &e));
        assert!(matches("source:\"Error Reporting\"", &e));
        assert!(matches("level:info user:alice computer:pc01 log:system", &e));
        assert!(!matches("level:warning", &e));
        assert!(matches("message:bucket", &e));
        assert!(!matches("message:reporting", &e), "message: looks at the message only");
    }

    #[test]
    fn time_terms() {
        let at = |t: &str| EventRecord { time: evtcore::time::parse_local(t).unwrap(), ..event(1, "App", "Error", "x") };
        let e = at("2026-11-11 14:30:05");
        assert!(matches("time:2026-11-11", &e));
        assert!(matches("time:2026-11-11T14:30", &e));
        assert!(!matches("time:2026-11-11T14:31", &e));
        assert!(matches("time:2026-11-11T14:25:00..2026-11-11T14:35:00", &e));
        assert!(matches("time:2026-11-11T14:00..2026-11-11T14:30", &e), "the range includes its last minute");
        assert!(!matches("time:2026-11-11T14:00..2026-11-11T14:29", &e));
        assert!(matches("time:2026-11-11T14:30..", &e));
        assert!(!matches("time:..2026-11-10", &e));
        assert!(matches("-time:2026-11-12 x", &e));
        assert!(!matches("time:soon", &e), "not a time: nothing matches");
    }

    #[test]
    fn phrases_and_exclusions() {
        let e = event(7036, "Service Control Manager", "Information", "The Print Spooler service entered the running state.");
        assert!(matches("\"print spooler\"", &e));
        assert!(!matches("\"spooler print\"", &e));
        assert!(!matches("-spooler", &e));
        assert!(matches("-stopped", &e));
        assert!(!matches("service -id:7036", &e));
        assert!(matches("service -id:7040", &e));
    }

    #[test]
    fn match_case_and_whole_word() {
        let e = event(1, "App", "Error", "Printer offline; reprint the job.");
        let case = SearchOptions { match_case: true, whole_word: false };
        assert!(Search::parse_with("Printer", case).matches(&e));
        assert!(!Search::parse_with("printer", case).matches(&e));
        let word = SearchOptions { match_case: false, whole_word: true };
        assert!(Search::parse_with("printer", word).matches(&e));
        assert!(!Search::parse_with("print", word).matches(&e), "print is only part of other words");
    }

    #[test]
    fn highlights_are_utf16_ranges_of_the_text_terms() {
        let s = Search::parse("naïve id:5 -skip");
        // "é" is one UTF-16 unit; the range counts units, as XAML's text ranges do.
        assert_eq!(s.highlights("café naïve"), vec![(5, 5)]);
        assert!(Search::parse("id:5").highlights("5 naïve").is_empty(), "field terms are not highlighted");
    }
}
