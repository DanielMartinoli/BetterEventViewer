//! The Overview's history sections: "Restarts and shutdowns" (when the computer stopped and
//! why) and "App crashes". The data comes from `evtcore::history`; each row opens the event
//! it was read from (`Main::reveal_event`).

use evtcore::history::{AppCrash, CrashKind, Ending, EventRef, Shutdown};

use crate::strings;
use crate::window::Main;
use crate::xaml::esc;

/// How far back the history sections look.
pub const DAYS: u32 = 30;
/// How many rows each section shows (the newest).
const MAX_ROWS: usize = 30;

/// What the history sections show, read in the background with the rest of the overview.
#[derive(Clone, Debug)]
pub struct History {
    pub shutdowns: Result<Vec<Shutdown>, String>,
    pub crashes: Result<Vec<AppCrash>, String>,
}

/// Reads the history (on a background thread).
pub fn read(session: &evtcore::Session) -> History {
    History {
        shutdowns: evtcore::history::shutdowns(session, DAYS).map_err(|e| e.to_string()),
        crashes: evtcore::history::app_crashes(session, DAYS).map_err(|e| e.to_string()),
    }
}

/// A rendered section: its markup, and the event each row button (by x:Name) opens.
pub struct Section {
    pub xaml: String,
    pub links: Vec<(String, EventRef)>,
}

/// A row: what a screen reader says, the cells, the glyph and its brush, and the event.
type Row = (String, Vec<String>, (&'static str, &'static str), EventRef);

fn file_name(path: &str) -> &str {
    // A path, perhaps followed by the computer in brackets, to the file name alone.
    let path = path.split(" (").next().unwrap_or(path);
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

fn ending_text(e: Ending) -> &'static str {
    tr!(match e {
        Ending::Restart => "history.restart",
        Ending::Shutdown => "history.shutdown",
        Ending::Unexpected => "history.unexpected",
        Ending::Crash => "history.crash",
        Ending::Unknown => "history.unknown",
    })
}

fn ending_glyph(e: Ending) -> (&'static str, &'static str) {
    match e {
        Ending::Restart => ("\u{E72C}", "TextFillColorSecondaryBrush"),
        Ending::Shutdown => ("\u{E7E8}", "TextFillColorSecondaryBrush"),
        Ending::Unexpected => ("\u{E7BA}", "SystemFillColorCautionBrush"),
        Ending::Crash => ("\u{E783}", "SystemFillColorCriticalBrush"),
        Ending::Unknown => ("\u{E9CE}", "TextFillColorSecondaryBrush"),
    }
}

fn shutdown_why(s: &Shutdown) -> String {
    match s.ending {
        Ending::Crash => match (s.bugcheck.map(|c| format!("0x{c:08x}")), &s.bugcheck_name) {
            (Some(code), Some(name)) => tr!("history.why.stop.named", name = name, code = code),
            (Some(code), None) => tr!("history.why.stop", code = code),
            _ => tr!("history.why.stop.unknown").to_string(),
        },
        Ending::Unexpected if s.power_button => tr!("history.why.powerbutton").to_string(),
        Ending::Unknown => tr!("history.why.unknown").to_string(),
        _ => {
            let reason = s.reason.clone().or_else(|| (s.ending == Ending::Unexpected).then(|| tr!("history.why.unexpected").to_string()));
            match (reason, &s.comment) {
                (Some(r), Some(c)) => tr!("history.why.comment", reason = r, comment = c),
                (Some(r), None) => r,
                (None, Some(c)) => c.clone(),
                (None, None) => tr!("history.why.none").to_string(),
            }
        }
    }
}

fn shutdown_by(s: &Shutdown) -> String {
    match (s.process.as_deref().map(file_name), &s.user) {
        (Some(p), Some(u)) => tr!("history.by", process = p, user = u),
        (Some(p), None) => p.to_string(),
        (None, Some(u)) => u.clone(),
        (None, None) => String::new(),
    }
}

fn crash_what(kind: CrashKind) -> &'static str {
    tr!(match kind {
        CrashKind::Crash => "crash.crash",
        CrashKind::Hang => "crash.hang",
        CrashKind::UnhandledException => "crash.dotnet",
    })
}

fn crash_why(c: &AppCrash) -> String {
    if c.kind == CrashKind::Hang {
        return tr!("crash.why.hang").to_string();
    }
    let mut why = match (&c.dotnet_exception, &c.exception) {
        (Some(e), _) => e.clone(),
        // What the code means, as Windows words it ("A heap has been corrupted.").
        (None, Some(code)) => match evtcore::names::exception(*code) {
            Some(text) => tr!("crash.why.code", name = text.trim_end_matches('.'), code = format!("0x{code:08x}")),
            None => tr!("crash.why.rawcode", code = format!("0x{code:08x}")),
        },
        (None, None) => tr!("crash.why.none").to_string(),
    };
    if let Some(m) = c.module.as_deref().filter(|m| !m.eq_ignore_ascii_case(&c.app) && *m != "unknown") {
        why = tr!("crash.why.module", why = why, module = m);
    }
    why
}

enum Column {
    Fixed(f64),
    Share(u32, f64),
}

impl Main {
    /// The column definitions of a section: a width at the standard text size, scaled with
    /// the system's text size, or a share of what those leave with the least it may have
    /// (text in it is cut short with an ellipsis).
    fn history_columns(&self, widths: &[Column]) -> String {
        let scale = self.text_scale.get();
        widths
            .iter()
            .map(|w| match w {
                Column::Fixed(w) => format!(r#"<ColumnDefinition Width="{:.0}" />"#, w * scale),
                Column::Share(share, least) => format!(r#"<ColumnDefinition Width="{share}*" MinWidth="{:.0}" />"#, least * scale),
            })
            .collect()
    }

    /// A section: heading, hint, column headers and one button per row.
    fn history_section(
        &self,
        heading: &str,
        columns: &str,
        headers: &[&str],
        rows: Vec<Row>,
        total: usize,
        none: &str,
        prefix: &str,
        // In a narrow page: which cell is a row's main text, which is at the end of its line
        // (none: it has no room there), and which follow under it.
        stacked: Option<(usize, Option<usize>, &[usize])>,
    ) -> Section {
        let mut links = Vec::new();
        let mut body = String::new();
        if rows.is_empty() {
            body = format!(
                r#"<TextBlock Text="{}" TextWrapping="Wrap" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" />"#,
                esc(none)
            );
        } else {
            let head: String = headers
                .iter()
                .enumerate()
                .map(|(i, h)| {
                    format!(
                        r#"<TextBlock Grid.Column="{}" Text="{}" FontSize="12" TextTrimming="CharacterEllipsis" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" />"#,
                        i + 1,
                        esc(h)
                    )
                })
                .collect();
            if stacked.is_none() {
                body.push_str(&format!(
                    r#"<Grid ColumnSpacing="10" Padding="10,0,6,4"><Grid.ColumnDefinitions>{columns}</Grid.ColumnDefinitions>{head}</Grid>"#
                ));
            }
            for (i, (say, cells, (glyph, brush), event)) in rows.into_iter().enumerate() {
                let name = format!("{prefix}{i}");
                if let Some((main, aside, under)) = stacked {
                    let cell = |c: usize| cells.get(c).map(String::as_str).unwrap_or_default();
                    let lines: Vec<&str> = under.iter().map(|c| cell(*c)).collect();
                    let aside = aside.map(cell).unwrap_or_default();
                    body.push_str(&crate::overview::stacked_row(
                        &name,
                        &say,
                        "$(overview.history.hint)",
                        glyph,
                        brush,
                        cell(main),
                        aside,
                        &lines,
                    ));
                    links.push((name, event));
                    continue;
                }
                let texts: String = cells
                    .iter()
                    .enumerate()
                    .map(|(c, t)| {
                        format!(
                            r#"<TextBlock Grid.Column="{}" Text="{}" TextTrimming="CharacterEllipsis" ToolTipService.ToolTip="{}" />"#,
                            c + 1,
                            esc(t),
                            esc(t)
                        )
                    })
                    .collect();
                body.push_str(&format!(
                    r#"<Button x:Name="{name}" Style="{{StaticResource HeaderButton}}" MinHeight="28" FontSize="13" HorizontalAlignment="Stretch" HorizontalContentAlignment="Stretch"
                            AutomationProperties.Name="{say}" AutomationProperties.HelpText="$(overview.history.hint)">
                        <Grid ColumnSpacing="10"><Grid.ColumnDefinitions>{columns}</Grid.ColumnDefinitions>
                            <TextBlock Text="{glyph}" Style="{{StaticResource Glyph}}" FontSize="12" Foreground="{{ThemeResource {brush}}}" />
                            {texts}
                        </Grid>
                    </Button>"#,
                    say = esc(&say),
                    glyph = esc(glyph),
                ));
                links.push((name, event));
            }
            if total > links.len() {
                body.push_str(&format!(
                    r#"<TextBlock Text="{}" FontSize="12" Margin="10,4,0,0" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" />"#,
                    esc(&tr!("overview.more", shown = links.len(), total = strings::number(total as u64)))
                ));
            }
        }
        let xaml = format!(
            r#"<TextBlock Text="{}" Style="{{StaticResource Section}}" Margin="0,6,0,0" />
               <TextBlock Text="$(overview.history.hint)" FontSize="12" TextWrapping="Wrap" Foreground="{{ThemeResource TextFillColorSecondaryBrush}}" Margin="0,-10,0,0" />
               <StackPanel Spacing="2">{body}</StackPanel>"#,
            esc(heading)
        );
        Section { xaml, links }
    }

    /// "Restarts and shutdowns": one row per end of a session, newest first.
    /// `stacked`: the page is narrow and rows are stacked, with (true) or without room for
    /// the time at the end of a row's first line.
    pub fn shutdowns_section(&self, history: Option<&History>, stacked: Option<bool>) -> Section {
        let heading = trn!("overview.history", DAYS);
        use Column::{Fixed, Share};
        let columns = self.history_columns(&[Fixed(20.0), Fixed(170.0), Share(2, 80.0), Share(3, 110.0), Share(3, 110.0), Fixed(170.0)]);
        let headers =
            [tr!("history.col.when"), tr!("history.col.what"), tr!("history.col.why"), tr!("history.col.by"), tr!("history.col.started")];
        let (rows, total, none) = match history.map(|h| &h.shutdowns) {
            None => (Vec::new(), 0, tr!("overview.reading").to_string()),
            Some(Err(e)) => (Vec::new(), 0, tr!("overview.history.error", error = e)),
            Some(Ok(list)) => {
                let rows = list
                    .iter()
                    .take(MAX_ROWS)
                    .map(|s| {
                        let when = s.time.map(|t| self.format_time(t)).or_else(|| s.time_text.clone()).unwrap_or_else(|| "—".into());
                        let cells =
                            vec![when, ending_text(s.ending).to_string(), shutdown_why(s), shutdown_by(s), self.format_time(s.started)];
                        let say = cells.iter().filter(|c| !c.is_empty()).cloned().collect::<Vec<_>>().join(", ");
                        let event = s.event.clone().unwrap_or_else(|| s.start_event.clone());
                        (say, cells, ending_glyph(s.ending), event)
                    })
                    .collect();
                (rows, list.len(), tr!("overview.history.none").to_string())
            }
        };
        // Stacked: what happened and when, then why and who.
        let stack = stacked.map(|roomy| if roomy { (1, Some(0), &[2, 3][..]) } else { (1, None, &[0, 2, 3][..]) });
        self.history_section(&heading, &columns, &headers, rows, total, &none, "Shutdown", stack)
    }

    /// "App crashes": one row per crash or hang, newest first.
    pub fn crashes_section(&self, history: Option<&History>, stacked: Option<bool>) -> Section {
        let heading = trn!("overview.crashes", DAYS);
        use Column::{Fixed, Share};
        let columns = self.history_columns(&[Fixed(20.0), Fixed(170.0), Share(3, 130.0), Share(2, 90.0), Share(5, 150.0)]);
        let headers = [tr!("history.col.when"), tr!("history.col.app"), tr!("history.col.what"), tr!("history.col.why")];
        let (rows, total, none) = match history.map(|h| &h.crashes) {
            None => (Vec::new(), 0, tr!("overview.reading").to_string()),
            Some(Err(e)) => (Vec::new(), 0, tr!("overview.history.error", error = e)),
            Some(Ok(list)) => {
                let rows = list
                    .iter()
                    .take(MAX_ROWS)
                    .map(|c| {
                        let app = match &c.version {
                            Some(v) => tr!("crash.app.version", app = c.app, version = v),
                            None => c.app.clone(),
                        };
                        let cells = vec![self.format_time(c.time), app, crash_what(c.kind).to_string(), crash_why(c)];
                        let say = cells.join(", ");
                        let glyph = if c.kind == CrashKind::Hang {
                            ("\u{E916}", "SystemFillColorCautionBrush")
                        } else {
                            ("\u{E783}", "SystemFillColorCriticalBrush")
                        };
                        (say, cells, glyph, c.event.clone())
                    })
                    .collect();
                (rows, list.len(), tr!("overview.crashes.none").to_string())
            }
        };
        // Stacked: the app and when, then what happened and why.
        let stack = stacked.map(|roomy| if roomy { (1, Some(0), &[2, 3][..]) } else { (1, None, &[0, 2, 3][..]) });
        self.history_section(&heading, &columns, &headers, rows, total, &none, "Crash", stack)
    }
}

#[cfg(test)]
mod tests {
    use super::file_name;

    #[test]
    fn process_names_are_shortened() {
        assert_eq!(file_name(r"C:\WINDOWS\system32\winlogon.exe (PC01)"), "winlogon.exe");
        assert_eq!(file_name("shutdown.exe"), "shutdown.exe");
    }
}
