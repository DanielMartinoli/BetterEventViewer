//! The command line, the same as Event Viewer's (eventvwr.exe):
//! `[computer] [/c:log] [/l:file] [/v:file] [/f:query] [/?]`. Switches are case-insensitive;
//! a value with spaces is put in double quotes. A path to a log file on its own opens it too
//! (as "Open with" passes it). `/lang:` (see `strings`) is BetterEventViewer's own.

/// What the command line asks for.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// Another computer to read the logs of.
    pub computer: Option<String>,
    /// A log to open (/c:).
    pub channel: Option<String>,
    /// A saved log file to open (/l:).
    pub log_file: Option<String>,
    /// A custom view or query file to open (/v:).
    pub view_file: Option<String>,
    /// An XPath filter for /c: or /l:, or (on its own) a QueryList to open (/f:).
    pub filter: Option<String>,
    /// /?: show what the command line takes.
    pub help: bool,
}

/// Why a command line cannot be used.
#[derive(Debug, PartialEq, Eq)]
pub enum Problem {
    /// A switch that is not one of these, or a second computer name.
    Unknown(String),
    /// More than one of /c:, /l: and /v:.
    Exclusive,
    /// /f: on its own that is not a QueryList, or with /v:.
    Filter,
}

impl Args {
    /// Reads the arguments (without the program's own name). `is_file` tells whether a plain
    /// argument names a file (a log to open) rather than a computer.
    pub fn parse(args: &[String], is_file: impl Fn(&str) -> bool) -> Result<Args, Problem> {
        let mut a = Args::default();
        for arg in args {
            let arg = arg.trim();
            if arg.is_empty() {
                continue;
            }
            if arg == "/?" || arg == "-?" {
                a.help = true;
                continue;
            }
            if let Some(rest) = arg.strip_prefix('/') {
                let (switch, value) = rest.split_once(':').ok_or_else(|| Problem::Unknown(arg.to_string()))?;
                let value = value.trim().trim_matches('"').to_string();
                let slot = match switch.to_ascii_lowercase().as_str() {
                    // BetterEventViewer's own: the language (read by `strings`).
                    "lang" => continue,
                    "c" => &mut a.channel,
                    "l" => &mut a.log_file,
                    "v" => &mut a.view_file,
                    "f" => &mut a.filter,
                    _ => return Err(Problem::Unknown(arg.to_string())),
                };
                if value.is_empty() {
                    return Err(Problem::Unknown(arg.to_string()));
                }
                // As in Event Viewer, double quotes in a filter are XPath's single quotes
                // (a double quote cannot be typed inside a quoted argument).
                let is_filter = switch.eq_ignore_ascii_case("f");
                *slot = Some(if is_filter { value.replace('"', "'") } else { value });
            } else if is_file(arg) && a.log_file.is_none() {
                a.log_file = Some(arg.to_string());
            } else if a.computer.is_none() {
                // Event Viewer takes the name with or without the leading backslashes.
                a.computer = Some(arg.trim_start_matches('\\').to_string());
            } else {
                return Err(Problem::Unknown(arg.to_string()));
            }
        }
        if [a.channel.is_some(), a.log_file.is_some(), a.view_file.is_some()].iter().filter(|&&b| b).count() > 1 {
            return Err(Problem::Exclusive);
        }
        if let Some(f) = &a.filter
            && (a.view_file.is_some() || (a.channel.is_none() && a.log_file.is_none() && !is_query_list(f)))
        {
            return Err(Problem::Filter);
        }
        Ok(a)
    }
}

/// Whether a query is a whole QueryList rather than an XPath expression.
pub fn is_query_list(query: &str) -> bool {
    query.trim_start().get(..10).is_some_and(|s| s.eq_ignore_ascii_case("<QueryList"))
}

/// The computer names that mean this computer.
pub fn is_this_computer(name: &str) -> bool {
    let n = name.trim().trim_start_matches('\\');
    n == "." || n.eq_ignore_ascii_case("localhost") || std::env::var("COMPUTERNAME").is_ok_and(|c| c.eq_ignore_ascii_case(n))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Args, Problem> {
        let v: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        Args::parse(&v, |a| a.ends_with(".evtx"))
    }

    #[test]
    fn event_viewer_switches() {
        let a = parse(&["\\\\server", "/C:System", "/f:*[System[(Level=2)]]"]).unwrap();
        assert_eq!(a.computer.as_deref(), Some("server"));
        assert_eq!(a.channel.as_deref(), Some("System"));
        assert_eq!(a.filter.as_deref(), Some("*[System[(Level=2)]]"));
        let quoted = parse(&["/c:Application", "/f:*[System[Provider[@Name=\"MsiInstaller\"]]]"]).unwrap();
        assert_eq!(quoted.filter.as_deref(), Some("*[System[Provider[@Name='MsiInstaller']]]"));
        assert_eq!(parse(&["/l:\"C:\\logs\\a b.evtx\""]).unwrap().log_file.as_deref(), Some("C:\\logs\\a b.evtx"));
        assert_eq!(parse(&["/v:view.xml"]).unwrap().view_file.as_deref(), Some("view.xml"));
        assert!(parse(&["/?"]).unwrap().help);
        // BetterEventViewer's own switch.
        assert_eq!(parse(&["/lang:qps-ploc", "/c:System"]).unwrap().channel.as_deref(), Some("System"));
        // A log file on its own, as "Open with" passes it.
        assert_eq!(parse(&["C:\\saved.evtx"]).unwrap().log_file.as_deref(), Some("C:\\saved.evtx"));
        assert_eq!(parse(&[]).unwrap(), Args::default());
    }

    #[test]
    fn a_filter_on_its_own_is_a_query() {
        let q = "<QueryList><Query Id='0' Path='System'><Select Path='System'>*</Select></Query></QueryList>";
        assert_eq!(parse(&[&format!("/f:{q}")]).unwrap().filter.as_deref(), Some(q));
        assert_eq!(parse(&["/f:*[System[(Level=2)]]"]), Err(Problem::Filter));
        assert_eq!(parse(&["/v:view.xml", &format!("/f:{q}")]), Err(Problem::Filter));
    }

    #[test]
    fn problems() {
        assert_eq!(parse(&["/c:System", "/l:a.evtx"]), Err(Problem::Exclusive));
        assert_eq!(parse(&["/v:x.xml", "/c:System"]), Err(Problem::Exclusive));
        assert_eq!(parse(&["/x:1"]), Err(Problem::Unknown("/x:1".into())));
        assert_eq!(parse(&["/c"]), Err(Problem::Unknown("/c".into())));
        assert_eq!(parse(&["/c:"]), Err(Problem::Unknown("/c:".into())));
        assert_eq!(parse(&["one", "two"]), Err(Problem::Unknown("two".into())));
    }

    #[test]
    fn this_computer() {
        assert!(is_this_computer("."));
        assert!(is_this_computer("\\\\localhost"));
        assert!(!is_this_computer("some-other-pc"));
    }
}
