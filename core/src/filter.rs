//! The "Filter Current Log" model and its translation to the XPath / QueryList that the
//! event log service evaluates, written the way Event Viewer writes them.

use crate::xml::escape;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Logged {
    #[default]
    Any,
    LastHour,
    Last12Hours,
    Last24Hours,
    Last7Days,
    Last30Days,
    /// UTC FILETIMEs; either end may be open.
    Range {
        from: Option<u64>,
        to: Option<u64>,
    },
}

impl Logged {
    /// How many choices `from_index` takes (the last one is the custom range).
    pub const CHOICES: usize = 7;

    pub fn index(&self) -> usize {
        match self {
            Logged::Any => 0,
            Logged::LastHour => 1,
            Logged::Last12Hours => 2,
            Logged::Last24Hours => 3,
            Logged::Last7Days => 4,
            Logged::Last30Days => 5,
            Logged::Range { .. } => 6,
        }
    }

    pub fn from_index(i: usize) -> Logged {
        match i {
            1 => Logged::LastHour,
            2 => Logged::Last12Hours,
            3 => Logged::Last24Hours,
            4 => Logged::Last7Days,
            5 => Logged::Last30Days,
            6 => Logged::Range { from: None, to: None },
            _ => Logged::Any,
        }
    }

    fn millis(&self) -> Option<u64> {
        Some(match self {
            Logged::LastHour => 3_600_000,
            Logged::Last12Hours => 43_200_000,
            Logged::Last24Hours => 86_400_000,
            Logged::Last7Days => 604_800_000,
            Logged::Last30Days => 2_592_000_000,
            _ => return None,
        })
    }
}

/// Level bits, by Event Viewer's level classes (see `EventRecord::level_class`).
pub mod level {
    pub const CRITICAL: u8 = 1 << 1;
    pub const ERROR: u8 = 1 << 2;
    pub const WARNING: u8 = 1 << 3;
    pub const INFORMATION: u8 = 1 << 4;
    pub const VERBOSE: u8 = 1 << 5;
    pub const ALL: u8 = CRITICAL | ERROR | WARNING | INFORMATION | VERBOSE;

    pub fn bit(class: u8) -> u8 {
        1 << class.min(5)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    pub logged: Logged,
    /// `level::*` bits; 0 for any level.
    pub levels: u8,
    /// Event sources (provider names); empty for any.
    pub sources: Vec<String>,
    /// "1,3,5-99,-76": IDs and ranges to include, and (with a minus sign) to exclude.
    pub ids: String,
    /// Task category numbers, comma separated.
    pub tasks: String,
    /// Keyword mask (any of the bits); 0 for any.
    pub keywords: u64,
    /// Account names or SIDs, comma separated.
    pub users: String,
    /// Computer names, comma separated.
    pub computers: String,
}

/// Inclusive ID ranges to keep and to drop.
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct IdSet {
    pub include: Vec<(u32, u32)>,
    pub exclude: Vec<(u32, u32)>,
}

impl IdSet {
    pub fn matches(&self, id: u32) -> bool {
        let inside = |set: &[(u32, u32)]| set.iter().any(|&(a, b)| id >= a && id <= b);
        (self.include.is_empty() || inside(&self.include)) && !inside(&self.exclude)
    }
}

/// Parses Event Viewer's event ID syntax. The error explains what is wrong.
pub fn parse_ids(text: &str) -> Result<IdSet, String> {
    let mut set = IdSet::default();
    for raw in text.split(',') {
        let t = raw.trim();
        if t.is_empty() {
            continue;
        }
        let (exclude, t) = match t.strip_prefix('-') {
            Some(rest) => (true, rest.trim()),
            None => (false, t),
        };
        let range = match t.split_once('-') {
            Some((a, b)) => (a.trim().parse::<u32>(), b.trim().parse::<u32>()),
            None => (t.parse::<u32>(), t.parse::<u32>()),
        };
        let (Ok(a), Ok(b)) = range else {
            return Err(crate::text::tf("filter.error.id", &[("text", raw.trim())]));
        };
        if a > b || b > 65535 {
            return Err(crate::text::tf("filter.error.range", &[("text", raw.trim())]));
        }
        if exclude { set.exclude.push((a, b)) } else { set.include.push((a, b)) }
    }
    Ok(set)
}

/// The entries of a comma-separated list (sources, logs), trimmed, without empty ones.
pub fn list(text: &str) -> Vec<String> {
    text.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect()
}

fn ors(field: &str, ranges: &[(u32, u32)]) -> String {
    let parts: Vec<String> = ranges
        .iter()
        .map(|&(a, b)| if a == b { format!("{field}={a}") } else { format!("({field} &gt;= {a} and {field} &lt;= {b})") })
        .collect();
    format!("({})", parts.join(" or "))
}

fn quote(s: &str) -> String {
    // XPath string literal inside an XML element.
    if s.contains('\'') { format!("\"{}\"", escape(s)) } else { format!("'{}'", escape(s)) }
}

impl Filter {
    pub fn is_empty(&self) -> bool {
        *self == Filter::default()
    }

    /// The Select and (optional) Suppress XPath, already escaped for embedding in XML.
    /// `resolve_user` turns an account name into a SID string.
    pub fn xpath(&self, resolve_user: &dyn Fn(&str) -> Option<String>) -> Result<(String, Option<String>), String> {
        let mut conds: Vec<String> = Vec::new();
        if !self.sources.is_empty() {
            let names: Vec<String> = self.sources.iter().map(|s| format!("@Name={}", quote(s))).collect();
            conds.push(format!("Provider[{}]", names.join(" or ")));
        }
        if self.levels != 0 && self.levels & level::ALL != level::ALL {
            let mut lv = Vec::new();
            for (bit, values) in [
                (level::CRITICAL, &[1][..]),
                (level::ERROR, &[2]),
                (level::WARNING, &[3]),
                (level::INFORMATION, &[4, 0]),
                (level::VERBOSE, &[5]),
            ] {
                if self.levels & bit != 0 {
                    lv.extend(values.iter().map(|v| format!("Level={v}")));
                }
            }
            conds.push(format!("({})", lv.join(" or ")));
        }
        let ids = parse_ids(&self.ids)?;
        if !ids.include.is_empty() {
            conds.push(ors("EventID", &ids.include));
        }
        let tasks: Vec<(u32, u32)> = list(&self.tasks)
            .iter()
            .map(|t| t.parse::<u32>().map(|n| (n, n)).map_err(|_| crate::text::tf("filter.error.task", &[("text", t)])))
            .collect::<Result<_, _>>()?;
        if !tasks.is_empty() {
            conds.push(ors("Task", &tasks));
        }
        if self.keywords != 0 {
            conds.push(format!("band(Keywords,{})", self.keywords));
        }
        match &self.logged {
            Logged::Any => {}
            Logged::Range { from, to } => {
                let mut t = Vec::new();
                if let Some(f) = from {
                    t.push(format!("@SystemTime&gt;='{}'", crate::time::iso8601(*f)));
                }
                if let Some(e) = to {
                    t.push(format!("@SystemTime&lt;='{}'", crate::time::iso8601(*e)));
                }
                if !t.is_empty() {
                    conds.push(format!("TimeCreated[{}]", t.join(" and ")));
                }
            }
            other => conds.push(format!("TimeCreated[timediff(@SystemTime) &lt;= {}]", other.millis().unwrap())),
        }
        let computers = list(&self.computers);
        if !computers.is_empty() {
            let c: Vec<String> = computers.iter().map(|c| format!("Computer={}", quote(c))).collect();
            conds.push(format!("({})", c.join(" or ")));
        }
        let users = list(&self.users);
        if !users.is_empty() {
            let mut sids = Vec::new();
            for u in &users {
                sids.push(format!("@UserID='{}'", resolve_user(u).ok_or_else(|| crate::text::tf("filter.error.account", &[("name", u)]))?));
            }
            conds.push(format!("Security[{}]", sids.join(" or ")));
        }
        let select = if conds.is_empty() { "*".to_string() } else { format!("*[System[{}]]", conds.join(" and ")) };
        let suppress = (!ids.exclude.is_empty()).then(|| format!("*[System[{}]]", ors("EventID", &ids.exclude)));
        Ok((select, suppress))
    }

    /// A `<QueryList>` over `paths` (channel names, or file paths when `file`).
    pub fn query_list(&self, paths: &[(String, bool)], resolve_user: &dyn Fn(&str) -> Option<String>) -> Result<String, String> {
        let (select, suppress) = self.xpath(resolve_user)?;
        Ok(query_list(paths, &select, suppress.as_deref()))
    }

    /// One line of `key=value` pairs, for settings and view files.
    pub fn encode(&self) -> String {
        let logged = match &self.logged {
            Logged::Range { from, to } => format!("range:{}:{}", from.unwrap_or(0), to.unwrap_or(0)),
            other => other.index().to_string(),
        };
        let esc = |s: &str| s.replace('%', "%25").replace(';', "%3B").replace('=', "%3D");
        format!(
            "logged={};levels={};sources={};ids={};tasks={};keywords={};users={};computers={}",
            logged,
            self.levels,
            esc(&self.sources.join(",")),
            esc(&self.ids),
            esc(&self.tasks),
            self.keywords,
            esc(&self.users),
            esc(&self.computers)
        )
    }

    pub fn decode(s: &str) -> Filter {
        let unesc = |s: &str| s.replace("%3D", "=").replace("%3B", ";").replace("%25", "%");
        let mut f = Filter::default();
        for part in s.split(';') {
            let Some((k, v)) = part.split_once('=') else { continue };
            let v = unesc(v);
            match k {
                "logged" => {
                    f.logged = match v.strip_prefix("range:").and_then(|r| r.split_once(':')) {
                        Some((a, b)) => {
                            Logged::Range { from: a.parse().ok().filter(|&x: &u64| x != 0), to: b.parse().ok().filter(|&x: &u64| x != 0) }
                        }
                        None => Logged::from_index(v.parse().unwrap_or(0)),
                    }
                }
                "levels" => f.levels = v.parse().unwrap_or(0),
                "sources" => f.sources = list(&v),
                "ids" => f.ids = v,
                "tasks" => f.tasks = v,
                "keywords" => f.keywords = v.parse().unwrap_or(0),
                "users" => f.users = v,
                "computers" => f.computers = v,
                _ => {}
            }
        }
        f
    }
}

/// Path attribute for a channel or a file.
pub fn query_path(path: &str, file: bool) -> String {
    if file { format!("file://{path}") } else { path.to_string() }
}

/// Builds a QueryList from an already-escaped Select / Suppress XPath.
pub fn query_list(paths: &[(String, bool)], select: &str, suppress: Option<&str>) -> String {
    let first = paths.first().map(|(p, f)| query_path(p, *f)).unwrap_or_default();
    let mut s = format!("<QueryList>\n  <Query Id=\"0\" Path=\"{}\">\n", escape(&first));
    for (p, f) in paths {
        s.push_str(&format!("    <Select Path=\"{}\">{select}</Select>\n", escape(&query_path(p, *f))));
    }
    if let Some(sup) = suppress {
        for (p, f) in paths {
            s.push_str(&format!("    <Suppress Path=\"{}\">{sup}</Suppress>\n", escape(&query_path(p, *f))));
        }
    }
    s.push_str("  </Query>\n</QueryList>");
    s
}

/// The channel (or file) paths a QueryList reads.
pub fn query_list_paths(xml: &str) -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> = Vec::new();
    if let Some(root) = crate::xml::parse(xml) {
        for q in root.children_named("Query") {
            for s in q.children_named("Select") {
                let p = s.attr("Path").or(q.attr("Path")).unwrap_or("").to_string();
                let entry = match p.strip_prefix("file://") {
                    Some(f) => (f.to_string(), true),
                    None => (p, false),
                };
                if !entry.0.is_empty() && !out.contains(&entry) {
                    out.push(entry);
                }
            }
        }
    }
    out
}

/// Whether a QueryList asks for only some of its logs' events: a Select other than "*", or a
/// Suppress.
pub fn query_list_narrows(xml: &str) -> bool {
    crate::xml::parse(xml).is_some_and(|root| {
        root.children_named("Query")
            .any(|q| q.child("Suppress").is_some() || q.children_named("Select").any(|s| s.all_text().trim() != "*"))
    })
}

/// "Administrative Events": errors and warnings from every Admin channel, like the built-in
/// custom view. Critical, Error and Warning.
pub fn administrative_events(admin_channels: &[String]) -> String {
    let paths: Vec<(String, bool)> = admin_channels.iter().map(|c| (c.clone(), false)).collect();
    query_list(&paths, "*[System[(Level=1  or Level=2 or Level=3)]]", None)
}
